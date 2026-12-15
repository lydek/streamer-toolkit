//! Telling Twitch and chat how a request ended: the redemption outcome, the reply and the saved change.

use super::*;

impl<R: SongRepository + RequestRepository + Clone> RequestsService<R> {
    /// A redemption completed or refunded on Twitch (by this module, the reward queue or another tool): the requests
    /// and reviews holding it no longer say 頻道點數, and nothing more is sent to Twitch for it.
    pub(super) async fn settled_elsewhere(&self, s: Settlement) {
        let _one = self.lock.lock().await;
        match self.repo.settled_elsewhere(&s).await {
            Ok(true) => self.tell_changed().await,
            Ok(false) => {}
            Err(e) => {
                tracing::warn!(code = %e, redemption = %s.redemption.id, "song redemption settled elsewhere not kept");
            }
        }
    }

    /// Requests what `viewer` asked for, refunds a redemption that did not get in, and replies.
    pub(super) async fn answer(
        &self,
        ask: Ask,
        viewer: Viewer,
        redemption: Option<Redemption>,
    ) -> Result<(), RepositoryError> {
        let name = viewer.name.clone().unwrap_or_default();
        let (outcome, named) = {
            let _one = self.lock.lock().await;
            // Twitch may deliver a redemption twice.
            if let Some(r) = &redemption
                && self.repo.known_redemption(&r.id).await?
            {
                return Ok(());
            }
            let answered = match &ask {
                Ask::Words(words) if words.is_empty() => Ok((Outcome::NotFound, None)),
                Ask::Words(words) => {
                    self.queue(Pick::Words(words), viewer, false, redemption.clone())
                        .await
                }
                Ask::Random => self.queue_random(viewer, redemption.clone()).await,
            };
            let answered = match answered {
                Ok(answered) => answered,
                Err(e) => {
                    // A new redemption that could not be taken in (keeping it is the last step, so nothing was
                    // kept) gets its points back.
                    if let Some(r) = redemption {
                        let refund = Settlement::refund(r);
                        if self.repo.add_settlement(&refund).await? {
                            self.send(vec![refund]);
                        }
                    }
                    return Err(e);
                }
            };
            let kept = matches!(
                answered.0,
                Outcome::Queued(_) | Outcome::Picked(_) | Outcome::Review
            );
            if !kept && let Some(r) = redemption {
                let refund = Settlement::refund(r);
                if self.repo.add_settlement(&refund).await? {
                    self.send(vec![refund]);
                }
            }
            if kept {
                self.tell_changed().await;
            }
            answered
        };
        let words = match &ask {
            Ask::Words(w) => w.as_str(),
            Ask::Random => "",
        };
        let (title, artist) = named.unwrap_or_default();
        let replies = settings::load(&self.data_dir).songs.replies;
        let vars = ReplyVars {
            viewer: &name,
            title: &title,
            artist: &artist,
            position: match outcome {
                Outcome::Queued(p) | Outcome::Picked(p) => Some(p),
                _ => None,
            },
            words,
            days: match outcome {
                Outcome::Cooldown(d) => Some(d),
                _ => None,
            },
        };
        let text = fill(reply(&replies, outcome), &vars);
        // An empty reply posts nothing.
        if !text.is_empty() {
            (self.say)(text);
        }
        Ok(())
    }

    /// Saves `changed` requests and tells the page; the ones requested with channel points that left are settled
    /// on Twitch.
    pub(super) async fn save(&self, changed: &[Request]) -> Result<(), RequestError> {
        let settle: Vec<Settlement> = changed.iter().filter_map(Request::settlement).collect();
        let kept = self.repo.save_requests(changed, &settle).await?;
        self.send(kept);
        self.tell_changed().await;
        Ok(())
    }

    /// Sends `settle` to Twitch, each retried while Twitch is unreachable or busy, then kept as done or failed.
    pub(super) fn send(&self, settle: Vec<Settlement>) {
        for s in settle {
            let (repo, port) = (self.repo.clone(), self.settle.clone());
            tokio::spawn(async move {
                let id = s.redemption.id.clone();
                let mut delays = SETTLE_RETRY_DELAYS.iter();
                let failed = loop {
                    match port(id.clone(), s.redemption.reward_id.clone(), s.fulfil).await {
                        Settled::Done => break None,
                        Settled::Refused(code) => break Some(code),
                        Settled::Failed(code) => match delays.next() {
                            Some(delay) => {
                                tracing::warn!(code = %code, redemption = %id, retry_in = ?delay, "song redemption not settled yet");
                                tokio::time::sleep(*delay).await;
                                // Settled on Twitch elsewhere meanwhile: nothing more to send.
                                let pending = repo.pending_settlements().await;
                                if !pending
                                    .map_or(true, |p| p.iter().any(|x| x.redemption.id == id))
                                {
                                    return;
                                }
                            }
                            None => {
                                // Still pending: the next start sends it again.
                                tracing::warn!(code = %code, redemption = %id, "song redemption not settled; sent again at the next start");
                                return;
                            }
                        },
                    }
                };
                if let Some(code) = &failed {
                    tracing::warn!(code = %code, redemption = %id, "song redemption not settled");
                }
                if let Err(e) = repo.finish_settlement(&id, failed.as_deref()).await {
                    tracing::error!(code = %e, redemption = %id, "song redemption settlement not kept");
                }
            });
        }
    }

    /// Tells the Host what the queue is now. Called under the lock, so the notices go out in the order of the changes.
    pub(super) async fn tell_changed(&self) {
        match self.repo.active_requests().await {
            Ok(active) => (self.changed)(Some(Queue::of(active))),
            Err(e) => {
                tracing::warn!(code = %e, "song queue not read for the overlay");
                (self.changed)(None);
            }
        }
    }
}
