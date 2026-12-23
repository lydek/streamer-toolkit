//! Telling Twitch and chat how a request ended: the redemption outcome, the reply and the saved change.

use super::*;
use std::collections::hash_map::Entry;
use toolkit_core::writes;

impl<R: SongRepository + RequestRepository + Clone> RequestsService<R> {
    /// A redemption completed or refunded on Twitch (by this module, the reward queue or another tool): the requests
    /// and reviews holding it no longer say 頻道點數, and nothing more is sent to Twitch for it. A refund of a song
    /// reward's redemption is kept even when nothing holds it: Twitch can tell of it before the redemption itself, or
    /// while that waits for the database, and its song must not queue then. Tried again for as long as the app runs
    /// when the database fails: Twitch tells of it once.
    pub(super) async fn settled_elsewhere(&self, s: Settlement, song_reward: bool) {
        let id = &s.redemption.id;
        let refunded = song_reward && !s.fulfil;
        if refunded {
            self.unstored.lock().unwrap().insert(id.clone());
        }
        loop {
            {
                let _one = self.lock.lock().await;
                let mut let_go = self.repo.settled_elsewhere(&s).await;
                if let Ok(false) = let_go
                    && refunded
                {
                    let_go = self.repo.add_settlement(&s, true).await.map(|_| false);
                }
                match let_go {
                    Ok(let_go) => {
                        self.unstored.lock().unwrap().remove(id);
                        if let_go {
                            self.tell_changed().await;
                        }
                        return;
                    }
                    Err(e) => {
                        tracing::warn!(code = %e, redemption = %id, retry_in = ?UNSTORED_RETRY, "song redemption settled elsewhere not kept");
                    }
                }
            }
            tokio::time::sleep(UNSTORED_RETRY).await;
        }
    }

    /// Requests what `viewer` asked for, refunds a redemption that did not get in, and replies.
    pub(super) async fn answer(
        &self,
        ask: Ask,
        viewer: Viewer,
        paid: Option<Paid>,
    ) -> Result<(), RepositoryError> {
        let name = viewer.name.clone().unwrap_or_default();
        let answered = match &paid {
            None => self.attempt(&ask, &viewer, None).await?,
            // Paid for, so tried again when the database fails; the queue is free for others in between.
            Some(p) => {
                loop {
                    let tried = writes::retrying_after(
                        &WRITE_RETRY_DELAYS,
                        "songs.storage_failed",
                        &writes::FailedWrites::default(),
                        || self.attempt(&ask, &viewer, Some(p)),
                    )
                    .await;
                    match tried {
                        Ok(answered) => break answered,
                        // Twitch gives no points back for it, so it is tried for as long as the app runs.
                        Err(_) if p.fulfilled => tokio::time::sleep(UNSTORED_RETRY).await,
                        Err(e) => {
                            self.refund_unstored(refund(p, &viewer, &ask));
                            return Err(e);
                        }
                    }
                }
            }
        };
        // Delivered twice: answered already.
        let Some((outcome, named)) = answered else {
            return Ok(());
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

    /// One try at taking a request in, and at deciding the refund of a redemption that did not get in. `None` for a
    /// redemption that already came here; an error leaves nothing kept.
    async fn attempt(
        &self,
        ask: &Ask,
        viewer: &Viewer,
        paid: Option<&Paid>,
    ) -> Result<Option<(Outcome, Named)>, RepositoryError> {
        let _one = self.lock.lock().await;
        if let Some(p) = paid {
            if self.unstored.lock().unwrap().contains(&p.redemption.id) {
                return Ok(None);
            }
            if self.repo.known_redemption(&p.redemption.id).await? {
                return Ok(None);
            }
        }
        let answered = match ask {
            Ask::Words(words) if words.is_empty() => (Outcome::NotFound, None),
            Ask::Words(words) => {
                self.queue(Pick::Words(words), viewer.clone(), false, paid.cloned())
                    .await?
            }
            Ask::Random => self.queue_random(viewer.clone(), paid.cloned()).await?,
        };
        if matches!(
            answered.0,
            Outcome::Queued(_) | Outcome::Picked(_) | Outcome::Review
        ) {
            self.tell_changed().await;
        } else if let Some(p) = paid {
            let mut settled = refund(p, viewer, ask);
            settled.fulfil = p.fulfilled;
            if self.repo.add_settlement(&settled, p.fulfilled).await? && !p.fulfilled {
                self.send(vec![settled]);
            }
        }
        Ok(Some(answered))
    }

    /// Gives back the points of a redemption the database can take neither in nor as a refund, for as long as the app
    /// runs: stored once that works, or sent to Twitch as it is, whichever works first. It is sent only right after
    /// the database told that it did not come before, as its song may be queued meanwhile.
    fn refund_unstored(&self, refund: Settlement) {
        let me = self.clone();
        tokio::spawn(async move {
            let r = refund.redemption.clone();
            // Twitch's no is final: only the database is tried from then on, which keeps the refund and its failure.
            let mut refused = false;
            loop {
                let new = {
                    let _one = me.lock.lock().await;
                    match me.repo.known_redemption(&r.id).await {
                        Ok(true) => {
                            me.unstored.lock().unwrap().remove(&r.id);
                            return;
                        }
                        Ok(false) => {
                            if me.repo.add_settlement(&refund, false).await.is_ok() {
                                me.unstored.lock().unwrap().remove(&r.id);
                                return me.send(vec![refund]);
                            }
                            me.unstored.lock().unwrap().insert(r.id.clone());
                            true
                        }
                        Err(_) => false,
                    }
                };
                if new && !refused {
                    match (me.settle)(r.id.clone(), r.reward_id.clone(), false).await {
                        // Kept once the database works again, so the same redemption coming again stays refunded.
                        Settled::Done => return me.settled_elsewhere(refund, true).await,
                        Settled::Refused(code) => {
                            refused = true;
                            tracing::warn!(code = %code, redemption = %r.id, "song refund refused, and not stored yet");
                        }
                        Settled::Waiting(code) | Settled::Failed(code) => {
                            tracing::warn!(code = %code, redemption = %r.id, retry_in = ?UNSTORED_RETRY, "song refund neither stored nor sent");
                        }
                    }
                }
                tokio::time::sleep(UNSTORED_RETRY).await;
            }
        });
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

    /// Sends the stored `settle` to Twitch, each retried while Twitch is unreachable or busy, then kept as done or
    /// failed. One already on its way is not sent beside itself.
    pub(super) fn send(&self, settle: Vec<Settlement>) {
        for s in settle {
            match self.sending.lock().unwrap().entry(s.redemption.id.clone()) {
                Entry::Occupied(mut sending) => {
                    sending.insert(true);
                    continue;
                }
                Entry::Vacant(free) => free.insert(false),
            };
            let me = self.clone();
            tokio::spawn(async move { me.send_one(s).await });
        }
    }

    async fn send_one(&self, s: Settlement) {
        let id = s.redemption.id;
        let failed = 'sent: loop {
            let mut delays = SETTLE_RETRY_DELAYS.iter();
            loop {
                match (self.settle)(id.clone(), s.redemption.reward_id.clone(), s.fulfil).await {
                    Settled::Done => break 'sent None,
                    Settled::Refused(code) => break 'sent Some(code),
                    Settled::Waiting(code) => {
                        tracing::warn!(code = %code, redemption = %id, "song redemption waits for the Twitch sign-in");
                        break;
                    }
                    Settled::Failed(code) => match delays.next() {
                        Some(delay) => {
                            tracing::warn!(code = %code, redemption = %id, retry_in = ?delay, "song redemption not settled yet");
                            tokio::time::sleep(*delay).await;
                            // Settled on Twitch elsewhere meanwhile: nothing more to send.
                            let pending = self.repo.pending_settlements().await;
                            if !pending.map_or(true, |p| p.iter().any(|x| x.redemption.id == id)) {
                                self.sending.lock().unwrap().remove(&id);
                                return;
                            }
                        }
                        None => {
                            // Still pending: the next sign-in or start sends it again.
                            tracing::warn!(code = %code, redemption = %id, "song redemption not settled; sent again later");
                            break;
                        }
                    },
                }
            }
            // A resend asked for since (a new sign-in) counts now; otherwise it stays pending.
            let mut sending = self.sending.lock().unwrap();
            if sending.remove(&id) != Some(true) {
                return;
            }
            sending.insert(id.clone(), false);
        };
        if let Some(code) = &failed {
            tracing::warn!(code = %code, redemption = %id, "song redemption not settled");
        }
        let kept = self.repo.finish_settlement(&id, failed.as_deref()).await;
        self.sending.lock().unwrap().remove(&id);
        match kept {
            // The page lists what Twitch refused.
            Ok(()) if failed.is_some() => {
                let _one = self.lock.lock().await;
                self.tell_changed().await;
            }
            Ok(()) => {}
            Err(e) => {
                tracing::error!(code = %e, redemption = %id, "song redemption settlement not kept");
            }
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

/// The refund of what `viewer` paid for `ask`.
fn refund(paid: &Paid, viewer: &Viewer, ask: &Ask) -> Settlement {
    Settlement {
        redemption: paid.redemption.clone(),
        fulfil: false,
        viewer: viewer.name.clone(),
        asked: match ask {
            Ask::Words(words) => Some(words.clone()),
            Ask::Random => None,
        },
    }
}
