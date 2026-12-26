//! Taking requests in: from chat lines and redemptions, the checks they pass, and the song hints.

use super::*;

impl<R: SongRepository + RequestRepository + Clone> RequestsService<R> {
    /// Queues the song picked for `viewer` unless the queue rules say no (with `by_hand`, closed categories do not
    /// matter); words no song matches for sure wait for review. The outcome, and the song's title and artist when
    /// one was found or suggested.
    pub(super) async fn queue(
        &self,
        pick: Pick<'_>,
        viewer: Viewer,
        by_hand: bool,
        paid: Option<Paid>,
    ) -> Result<(Outcome, Named), RepositoryError> {
        let rules = settings::load(&self.data_dir).songs.rules;
        if !by_hand && let Some(refused) = self.refused(&rules, &viewer).await? {
            return Ok((refused, None));
        }
        let songs = self.repo.songs().await?;
        let song = match pick {
            Pick::Id(id) => songs.iter().find(|s| s.id == id),
            Pick::Words(words) => match find(&songs, words) {
                Found::One(s) => Some(s),
                Found::Several => return Ok((Outcome::Several, None)),
                Found::None => match self.fuzzy(&songs, words, rules.fuzzy).await? {
                    Guess::Sure(s) => Some(s),
                    Guess::Unsure(suggestion) => {
                        return self.hold(words, viewer, suggestion, paid).await;
                    }
                },
            },
        };
        let Some(song) = song else {
            return Ok((Outcome::NotFound, None));
        };
        let named = Some((song.title.clone(), song.artist.clone()));
        if !by_hand
            && let Some(days) =
                cooldown_left(song.last_sung_at, rules.same_song_days, Timestamp::now())
        {
            return Ok((Outcome::Cooldown(days), named));
        }
        Ok(match self.admit(song, viewer, by_hand, !by_hand).await? {
            Admit::Ready(mut r, place) => {
                let fulfilled = paid.as_ref().is_some_and(|p| p.fulfilled);
                r.redemption = paid.map(|p| p.redemption);
                self.repo.add_request(&r, fulfilled).await?;
                if !by_hand {
                    (self.requested)();
                }
                (Outcome::Queued(place), named)
            }
            Admit::Refused(outcome) => (outcome, named),
        })
    }

    /// 隨機點歌: queues an open song for `viewer` that is not queued, not waiting after being sung and not picked at
    /// random lately, under the viewer's rules.
    pub(super) async fn queue_random(
        &self,
        viewer: Viewer,
        paid: Option<Paid>,
    ) -> Result<(Outcome, Named), RepositoryError> {
        let rules = settings::load(&self.data_dir).songs.rules;
        if let Some(refused) = self.refused(&rules, &viewer).await? {
            return Ok((refused, None));
        }
        let (songs, categories) = (self.repo.songs().await?, self.repo.categories().await?);
        let active = self.repo.active_requests().await?;
        let history = self.repo.history().await?;
        let now = Timestamp::now();
        let Some(song) = random::pick(
            drawable(&songs, &categories, &active, rules.same_song_days, now),
            &history,
            rules.random_days,
            rules.favor_old,
            now,
            |n| fastrand::u64(..n),
        ) else {
            return Ok((Outcome::NothingToPick, None));
        };
        let named = Some((song.title.clone(), song.artist.clone()));
        Ok(match self.admit(song, viewer, false, true).await? {
            Admit::Ready(mut r, place) => {
                r.random = true;
                let fulfilled = paid.as_ref().is_some_and(|p| p.fulfilled);
                r.redemption = paid.map(|p| p.redemption);
                self.repo.add_request(&r, fulfilled).await?;
                (self.requested)();
                (Outcome::Picked(place), named)
            }
            Admit::Refused(outcome) => (outcome, named),
        })
    }

    /// Why the rules refuse any request from `viewer` (blocked, or as many requests as allowed), if they do.
    async fn refused(
        &self,
        rules: &SongRules,
        viewer: &Viewer,
    ) -> Result<Option<Outcome>, RepositoryError> {
        let (login, name) = (
            viewer.login.as_deref().unwrap_or_default(),
            viewer.name.as_deref().unwrap_or_default(),
        );
        if is_blocked(&rules.blocked, login, name) {
            return Ok(Some(Outcome::Blocked));
        }
        if self.held_by(viewer).await? >= rules.per_viewer as usize {
            return Ok(Some(Outcome::TooMany));
        }
        Ok(None)
    }

    /// Requests `viewer` has queued, singing or waiting for review; none for nobody or a typed name.
    async fn held_by(&self, viewer: &Viewer) -> Result<usize, RepositoryError> {
        let Some(id) = viewer.id.as_deref() else {
            return Ok(0);
        };
        let mine = |v: &Option<String>| v.as_deref() == Some(id);
        let active = self.repo.active_requests().await?;
        let reviews = self.repo.reviews().await?;
        Ok(active.iter().filter(|r| mine(&r.viewer_id)).count()
            + reviews.iter().filter(|r| mine(&r.viewer_id)).count())
    }

    /// The open song closest to `words` when fuzzy matching is `on`; otherwise nothing is sure or suggested.
    async fn fuzzy<'a>(
        &self,
        songs: &'a [Song],
        words: &str,
        on: bool,
    ) -> Result<Guess<'a>, RepositoryError> {
        if !on {
            return Ok(Guess::Unsure(None));
        }
        let categories = self.repo.categories().await?;
        Ok(guess(songs.iter().filter(|s| open(s, &categories)), words))
    }

    /// Keeps `words` for review with the suggested song, unless the reviews are full (then not found).
    async fn hold(
        &self,
        words: &str,
        viewer: Viewer,
        suggestion: Option<(&Song, u8)>,
        paid: Option<Paid>,
    ) -> Result<(Outcome, Named), RepositoryError> {
        if self.repo.reviews().await?.len() >= REVIEW_MAX {
            return Ok((Outcome::NotFound, None));
        }
        let fulfilled = paid.as_ref().is_some_and(|p| p.fulfilled);
        let review = Review {
            id: new_id(),
            words: words.to_owned(),
            viewer_id: viewer.id,
            viewer_name: viewer.name,
            song_id: suggestion.map(|(s, _)| s.id.clone()),
            score: suggestion.map_or(0, |(_, p)| p),
            requested_at: Timestamp::now(),
            redemption: paid.map(|p| p.redemption),
        };
        self.repo.add_review(&review, fulfilled).await?;
        Ok((
            Outcome::Review,
            suggestion.map(|(s, _)| (s.title.clone(), s.artist.clone())),
        ))
    }

    /// Whether `song` may be queued for `viewer` now (closed categories matter only with `check_open`), and the
    /// request to store if so, with its place among the queued ones.
    pub(super) async fn admit(
        &self,
        song: &Song,
        viewer: Viewer,
        by_hand: bool,
        check_open: bool,
    ) -> Result<Admit, RepositoryError> {
        if check_open && !open(song, &self.repo.categories().await?) {
            return Ok(Admit::Refused(Outcome::NotOpen));
        }
        let active = self.repo.active_requests().await?;
        if active
            .iter()
            .any(|r| r.song_id.as_deref() == Some(&song.id))
        {
            return Ok(Admit::Refused(Outcome::AlreadyQueued));
        }
        let queued = active
            .iter()
            .filter(|r| r.state == RequestState::Queued)
            .count();
        if queued >= QUEUE_MAX {
            return Ok(Admit::Refused(Outcome::Full));
        }
        Ok(Admit::Ready(
            Box::new(Request {
                id: new_id(),
                song_id: Some(song.id.clone()),
                title: song.title.clone(),
                artist: song.artist.clone(),
                viewer_id: viewer.id,
                viewer_name: viewer.name,
                by_hand,
                state: RequestState::Queued,
                position: active.iter().map(|r| r.position).max().unwrap_or(0) + 1,
                requested_at: Timestamp::now(),
                started_at: None,
                finished_at: None,
                random: false,
                redemption: None,
                key_shift: 0,
            }),
            queued + 1,
        ))
    }

    /// A chat message from Twitch: a request when it is the request command and its sender may use it; any other
    /// line may name a song for a hint. Simulated chat, and chat while the module is off, never queue or hint; the
    /// Host leaves out the chat bot's own messages.
    pub fn receive_chat(self: &Arc<Self>, m: &ChatMessage, source: Source) {
        if source != Source::Twitch || !self.modules.is_enabled(modules::SONGS) {
            return;
        }
        let (request, random) = (
            self.commands.get(COMMAND_KEY),
            self.commands.get(RANDOM_KEY),
        );
        let ask = if request.matches(&m.text) && request.allowed.permits(m) {
            let words = words(
                m.text
                    .trim()
                    .split_once(char::is_whitespace)
                    .map_or("", |(_, w)| w),
            );
            if words.is_empty() {
                return;
            }
            Ask::Words(words)
        } else if random.matches(&m.text) && random.allowed.permits(m) {
            Ask::Random
        } else {
            // A request command, even one its sender may not use, is never a hint.
            if !request.matches(&m.text) && !random.matches(&m.text) {
                self.hint_for(&m.text);
            }
            return;
        };
        let me = self.clone();
        let viewer = Viewer {
            id: Some(m.user_id.clone()),
            login: Some(m.user_login.clone()),
            name: Some(m.user_name.clone()),
        };
        tokio::spawn(async move {
            if let Err(e) = me.answer(ask, viewer, None).await {
                tracing::warn!(code = "songs.storage_failed", error = %e, "song request failed");
            }
        });
    }

    /// Looks for a song `line` names when hints are on.
    fn hint_for(self: &Arc<Self>, line: &str) {
        if !settings::load(&self.data_dir).songs.rules.hints {
            return;
        }
        let (me, line) = (self.clone(), line.to_owned());
        tokio::spawn(async move {
            if let Err(e) = me.hint(&line).await {
                tracing::warn!(code = %e, "song hint not checked");
            }
        });
    }

    /// Hints the song `line` names when it was sung before and is not queued or singing, at most once per song in
    /// [`HINT_AGAIN_AFTER`].
    // shortcut: reads and folds every song per chat line (at most 5,000); keep the folded titles if busy chats show it.
    async fn hint(&self, line: &str) -> Result<(), RepositoryError> {
        // Under the lock, so a song just finished is seen sung now, not queued a moment ago and sung days ago.
        let _one = self.lock.lock().await;
        let (songs, active) = (self.repo.songs().await?, self.repo.active_requests().await?);
        let sung = songs.iter().filter(|s| {
            s.last_sung_at.is_some() && !active.iter().any(|r| r.song_id.as_ref() == Some(&s.id))
        });
        let Some(song) = mentioned(sung, line) else {
            return Ok(());
        };
        let Some(sung_at) = song.last_sung_at else {
            return Ok(());
        };
        let now = Instant::now();
        {
            let mut hinted = self.hints.lock().unwrap_or_else(|e| e.into_inner());
            hinted.retain(|_, at| now.duration_since(*at) < HINT_AGAIN_AFTER);
            if hinted.contains_key(&song.id) {
                return Ok(());
            }
            hinted.insert(song.id.clone(), now);
        }
        (self.hinted)(Hint {
            title: song.title.clone(),
            artist: song.artist.clone(),
            sung_at,
        });
        Ok(())
    }

    /// A channel point redemption from Twitch: `true` when its reward is the 點歌 or 隨機點歌 one, so the Host
    /// leaves settling it to this module. A new, unfulfilled redemption is then requested like `!點歌` with what the
    /// viewer typed (or picked at random), and refunded on every way out without being sung. Simulated
    /// redemptions, and redemptions while the module is off, never queue.
    pub fn receive_redemption(
        self: &Arc<Self>,
        r: &ChannelPointsRedemption,
        source: Source,
    ) -> bool {
        let rules = settings::load(&self.data_dir).songs.rules;
        // Found by its ID, not the rewards set now: requests from a reward changed since let go too.
        if source == Source::Twitch
            && r.change == RedemptionChange::Updated
            && matches!(
                r.status,
                RedemptionStatus::Fulfilled | RedemptionStatus::Canceled
            )
        {
            let me = self.clone();
            let settled = Settlement {
                redemption: Redemption {
                    id: r.id.clone(),
                    reward_id: r.reward_id.clone(),
                    cost: None,
                },
                fulfil: r.status == RedemptionStatus::Fulfilled,
                viewer: Some(r.user_name.clone()),
                asked: None,
            };
            let song_reward = [&rules.reward_id, &rules.random_reward_id]
                .iter()
                .any(|id| id.as_deref() == Some(r.reward_id.as_str()));
            tokio::spawn(async move { me.settled_elsewhere(settled, song_reward).await });
        }
        let ask = if rules.reward_id.as_deref() == Some(r.reward_id.as_str()) {
            Ask::Words(words(&r.user_input))
        } else if rules.random_reward_id.as_deref() == Some(r.reward_id.as_str()) {
            Ask::Random
        } else {
            return false;
        };
        if source != Source::Twitch
            || !self.modules.is_enabled(modules::SONGS)
            || r.change != RedemptionChange::Added
            // Fulfilled on arrival: its reward skips the queue. The viewer paid, so it is queued too.
            || !matches!(
                r.status,
                RedemptionStatus::Unfulfilled | RedemptionStatus::Fulfilled
            )
        {
            return true;
        }
        let me = self.clone();
        let viewer = Viewer {
            id: Some(r.user_id.clone()),
            login: Some(r.user_login.clone()),
            name: Some(r.user_name.clone()),
        };
        let paid = Paid {
            redemption: Redemption {
                id: r.id.clone(),
                reward_id: r.reward_id.clone(),
                cost: Some(r.reward_cost),
            },
            fulfilled: r.status == RedemptionStatus::Fulfilled,
        };
        tokio::spawn(async move {
            if let Err(e) = me.answer(ask, viewer, Some(paid)).await {
                tracing::warn!(code = "songs.storage_failed", error = %e, "song request failed");
            }
        });
        true
    }
}
