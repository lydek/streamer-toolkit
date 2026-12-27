//! What the streamer does to the queue: start, finish, remove, redraw, reorder, review, and adding by hand.

use super::*;

impl<R: SongRepository + RequestRepository + Clone> RequestsService<R> {
    /// The streamer queues `song_id` on the page, for `viewer` (a typed name, with or without an @) or nobody; closed categories do not
    /// matter. Nothing is posted in chat.
    pub(crate) async fn request_by_hand(
        &self,
        song_id: &str,
        viewer: Option<String>,
    ) -> Result<(), RequestError> {
        let viewer = viewer
            .map(|v| v.trim().trim_start_matches('@').trim().to_owned())
            .filter(|v| !v.is_empty());
        if viewer
            .as_ref()
            .is_some_and(|v| v.chars().count() > VIEWER_MAX_CHARS)
        {
            return Err(RequestError::Invalid);
        }
        let _one = self.lock.lock().await;
        let viewer = Viewer {
            id: None,
            login: None,
            name: viewer,
        };
        match self.queue(Pick::Id(song_id), viewer, true, None).await?.0 {
            Outcome::Queued(_) => {}
            Outcome::NotFound | Outcome::Several => return Err(RequestError::NotFound),
            Outcome::AlreadyQueued => return Err(RequestError::AlreadyQueued),
            Outcome::Full => return Err(RequestError::QueueFull),
            Outcome::NotOpen
            | Outcome::Picked(_)
            | Outcome::NothingToPick
            | Outcome::Review
            | Outcome::TooMany
            | Outcome::Cooldown(_)
            | Outcome::Blocked => {
                unreachable!("by hand picks a song and ignores closed categories")
            }
        }
        self.tell_changed().await;
        Ok(())
    }

    /// At startup: tells the Host what the queue is, so the overlay has it before anything changes.
    pub async fn announce(&self) {
        let _one = self.lock.lock().await;
        self.tell_changed().await;
    }

    /// The request being sung, then the queued ones in order.
    pub async fn upcoming(&self) -> Result<Vec<Upcoming>, RepositoryError> {
        let (active, songs) = (self.repo.active_requests().await?, self.repo.songs().await?);
        let mut upcoming: Vec<Upcoming> = active
            .into_iter()
            .map(|r| Upcoming {
                youtube_url: r
                    .song_id
                    .as_ref()
                    .and_then(|id| songs.iter().find(|s| &s.id == id))
                    .and_then(|s| s.youtube_url.clone()),
                singing: r.state == RequestState::Singing,
                id: r.id,
                song_id: r.song_id,
                key_shift: r.key_shift,
                title: r.title,
                artist: r.artist,
            })
            .collect();
        // Stable: the queued ones keep their order.
        upcoming.sort_by_key(|u| !u.singing);
        Ok(upcoming)
    }

    /// At startup and after each sign-in: sends the settlements decided but not sent yet.
    pub async fn resume(&self) {
        match self.repo.pending_settlements().await {
            Ok(list) => self.send(list),
            Err(e) => tracing::error!(code = %e, "unsent song redemption settlements not read"),
        }
    }

    /// Starts singing queued request `id`; only while nothing is being sung.
    pub(crate) async fn start(&self, id: &str) -> Result<(), RequestError> {
        let _one = self.lock.lock().await;
        let active = self.repo.active_requests().await?;
        let mut r = active
            .iter()
            .find(|r| r.id == id)
            .cloned()
            .ok_or(RequestError::NotFound)?;
        if active.iter().any(|r| r.state == RequestState::Singing)
            || !r.move_to(RequestState::Singing, Timestamp::now())
        {
            return Err(RequestError::NotAllowed);
        }
        self.save(&[r]).await
    }

    /// 唱完了: request `id`, being sung, is sung, and the first queued one starts. Naming it keeps a second press
    /// from ending the song that just started.
    pub(crate) async fn finish(&self, id: &str) -> Result<(), RequestError> {
        let _one = self.lock.lock().await;
        let active = self.repo.active_requests().await?;
        let now = Timestamp::now();
        let mut sung = active
            .iter()
            .find(|r| r.state == RequestState::Singing && r.id == id)
            .cloned()
            .ok_or(RequestError::NotAllowed)?;
        sung.move_to(RequestState::Sung, now);
        let mut changed = vec![sung];
        if let Some(mut next) = active.into_iter().find(|r| r.state == RequestState::Queued) {
            next.move_to(RequestState::Singing, now);
            changed.push(next);
        }
        self.save(&changed).await
    }

    /// Removes queued or singing request `id`; the rest keep their order.
    pub(crate) async fn remove(&self, id: &str) -> Result<(), RequestError> {
        let _one = self.lock.lock().await;
        let mut r = self
            .repo
            .active_requests()
            .await?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or(RequestError::NotFound)?;
        r.move_to(RequestState::Removed, Timestamp::now());
        self.save(&[r]).await
    }

    /// Puts another song in queued request `id` picked at random (隨機點歌), drawn as 隨機點歌 draws; never the same
    /// one. Its place, viewer and redemption stay, and the viewer's rules are not checked again: the streamer chose it.
    pub(crate) async fn redraw(&self, id: &str) -> Result<(), RequestError> {
        let _one = self.lock.lock().await;
        let active = self.repo.active_requests().await?;
        let r = active
            .iter()
            .find(|r| r.id == id)
            .ok_or(RequestError::NotFound)?;
        if r.state != RequestState::Queued || !r.random {
            return Err(RequestError::NotAllowed);
        }
        let rules = settings::load(&self.data_dir).songs.rules;
        let (songs, categories) = (self.repo.songs().await?, self.repo.categories().await?);
        let history = self.repo.history().await?;
        let now = Timestamp::now();
        // The request's own song is queued, so it is never drawn again.
        let song = random::pick(
            drawable(&songs, &categories, &active, rules.same_song_days, now),
            &history,
            rules.random_days,
            rules.favor_old,
            now,
            |n| fastrand::u64(..n),
        )
        .ok_or(RequestError::NothingToPick)?;
        if !self.repo.redraw(id, song).await? {
            return Err(RequestError::NotFound);
        }
        self.tell_changed().await;
        Ok(())
    }

    /// Sets queued or singing request `id`'s KEY shift (−6 to +6) and tells the page; refused, nothing changes.
    pub(crate) async fn set_key_shift(&self, id: &str, key_shift: i8) -> Result<(), RequestError> {
        if !(-KEY_SHIFT_MAX..=KEY_SHIFT_MAX).contains(&key_shift) {
            return Err(RequestError::InvalidKey);
        }
        let _one = self.lock.lock().await;
        match self.repo.set_key_shift(id, key_shift).await? {
            None => Err(RequestError::NotFound),
            Some(false) => Err(RequestError::Finished),
            Some(true) => {
                self.tell_changed().await;
                Ok(())
            }
        }
    }

    /// Puts the queued requests in the order of `ids`, which must name each of them once.
    pub(crate) async fn reorder(&self, ids: &[String]) -> Result<(), RequestError> {
        let _one = self.lock.lock().await;
        let queued: Vec<Request> = self
            .repo
            .active_requests()
            .await?
            .into_iter()
            .filter(|r| r.state == RequestState::Queued)
            .collect();
        let mut sorted = ids.to_vec();
        sorted.sort();
        sorted.dedup();
        if sorted.len() != ids.len() || ids.len() != queued.len() {
            return Err(RequestError::Invalid);
        }
        let mut changed = Vec::with_capacity(ids.len());
        for (i, id) in ids.iter().enumerate() {
            let r = queued
                .iter()
                .find(|r| &r.id == id)
                .ok_or(RequestError::Invalid)?;
            changed.push(Request {
                position: i as i64 + 1,
                ..r.clone()
            });
        }
        self.save(&changed).await
    }

    /// Queues review `id` as the song `title` by `artist`, adding it to the list (uncategorised) when it is not
    /// there; the streamer decided, so closed categories do not matter, but the request stays the viewer's.
    pub(crate) async fn accept_review(
        &self,
        id: &str,
        title: &str,
        artist: &str,
    ) -> Result<(), RequestError> {
        let (title, artist, _) =
            checked_song(title, artist, "").map_err(|_| RequestError::Invalid)?;
        let _one = self.lock.lock().await;
        let _songs = self.songs_lock.lock().await;
        let review = self
            .repo
            .reviews()
            .await?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or(RequestError::NotFound)?;
        let key = song_key(&title, &artist);
        let songs = self.repo.songs().await?;
        let listed = songs.iter().find(|s| song_key(&s.title, &s.artist) == key);
        let is_new = listed.is_none();
        let song = match listed {
            Some(s) => s.clone(),
            None if songs.len() >= SONGS_MAX => return Err(RequestError::Invalid),
            None => Song {
                id: new_id(),
                title,
                artist,
                category_id: None,
                youtube_url: None,
                last_sung_at: None,
                request_count: 0,
            },
        };
        let viewer = Viewer {
            id: review.viewer_id,
            login: None,
            name: review.viewer_name,
        };
        match self.admit(&song, viewer, false, false).await? {
            Admit::Ready(mut r, _) => {
                r.redemption = review.redemption;
                // Only now that it has a place in the queue does a new song join the list.
                let new_song = is_new.then_some(&song);
                if !self.repo.accept_review(id, &r, new_song).await? {
                    return Err(RequestError::NotFound);
                }
                (self.requested)();
            }
            Admit::Refused(Outcome::AlreadyQueued) => return Err(RequestError::AlreadyQueued),
            Admit::Refused(_) => return Err(RequestError::QueueFull),
        }
        self.tell_changed().await;
        Ok(())
    }

    /// Forgets these refused settlements, once the streamer has dealt with them on Twitch.
    pub(crate) async fn dismiss_unsettled(
        &self,
        redemption_ids: &[String],
    ) -> Result<(), RequestError> {
        let _one = self.lock.lock().await;
        self.repo
            .dismiss_refused_settlements(redemption_ids)
            .await?;
        self.tell_changed().await;
        Ok(())
    }

    /// Drops review `id` without queueing anything; one requested with channel points is refunded.
    pub(crate) async fn skip_review(&self, id: &str) -> Result<(), RequestError> {
        let _one = self.lock.lock().await;
        let refund = self
            .repo
            .reviews()
            .await?
            .into_iter()
            .find(|r| r.id == id)
            .and_then(|r| {
                Some(Settlement {
                    redemption: r.redemption?,
                    fulfil: false,
                    viewer: r.viewer_name,
                    asked: Some(r.words),
                })
            });
        let Some(refund_kept) = self.repo.delete_review(id, refund.as_ref()).await? else {
            return Err(RequestError::NotFound);
        };
        if refund_kept {
            self.send(refund.into_iter().collect());
        }
        self.tell_changed().await;
        Ok(())
    }
}
