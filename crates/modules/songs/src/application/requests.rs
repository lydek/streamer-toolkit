//! Song requests (docs/modules/songs.md 點歌, 狀態轉換, 回覆): from chat (`!點歌`) or by hand, the queue and its
//! states, and the chat bot's replies. Storage is a port; replies and change notices go out through closures the
//! Host gives.

use std::{
    collections::HashMap,
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use toolkit_core::{
    commands::{CommandTable, Declared},
    events::{ChannelPointsRedemption, ChatMessage, RedemptionChange, RedemptionStatus, Source},
    modules::{self, Modules},
    settings::{self, SongReplies, SongRules},
};

use super::{RepositoryError, SongRepository, new_id};
use crate::domain::{
    Category, SONGS_MAX, Song, checked_song,
    matching::{Guess, guess, mentioned},
    normalize,
    random::{self, History},
    requests::{
        BLOCKED_MAX, BLOCKED_NAME_MAX_CHARS, Found, KEY_SHIFT_MAX, Outcome, PER_VIEWER_MAX,
        QUEUE_MAX, REPLY_MAX_CHARS, REVIEW_MAX, Redemption, ReplyVars, Request, RequestState,
        Review, SAME_SONG_DAYS_MAX, Settlement, cooldown_left, fill, find, is_blocked, open,
    },
    song_key,
};
use toolkit_core::time::Timestamp;

/// The request command's key in the shared command table.
pub const COMMAND_KEY: &str = "songs.request";
/// 隨機點歌's key in the shared command table.
pub const RANDOM_KEY: &str = "songs.random";
pub const COMMANDS: &[Declared] = &[
    Declared {
        key: COMMAND_KEY,
        module: modules::SONGS,
        default_name: "點歌",
        fixed: None,
    },
    Declared {
        key: RANDOM_KEY,
        module: modules::SONGS,
        default_name: "隨機點歌",
        fixed: None,
    },
];

/// Sung requests listed at most.
pub(crate) const SUNG_SHOWN: u32 = 50;
/// A viewer's words kept for `{輸入}`, in characters.
const WORDS_MAX_CHARS: usize = 100;
/// A name the streamer types for whom a song is, in characters.
pub(crate) const VIEWER_MAX_CHARS: usize = 25;
/// A Twitch reward ID, in characters.
const REWARD_ID_MAX_CHARS: usize = 64;

/// A viewer's words, trimmed and kept to [`WORDS_MAX_CHARS`].
fn words(text: &str) -> String {
    text.trim().chars().take(WORDS_MAX_CHARS).collect()
}

/// Posts a reply through the chat bot, which drops it while it is off.
pub type Say = Arc<dyn Fn(String) + Send + Sync>;
/// Tells the Host the queue changed (the admin page reads it again), with what the overlay shows now; `None` when
/// that could not be read (the overlay keeps what it had until the next change).
pub type Changed = Arc<dyn Fn(Option<Queue>) + Send + Sync>;

/// A song chat named, sung before and not queued: the overlay shows when it was last sung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hint {
    pub title: String,
    /// Empty: no artist.
    pub artist: String,
    /// When it was last sung.
    pub sung_at: Timestamp,
}

/// Shows a [`Hint`] on the song overlay.
pub type Hinted = Arc<dyn Fn(Hint) + Send + Sync>;
/// Tells the Host a viewer's request entered the queue: from chat or a reward, or approved after review; never the
/// streamer's own.
pub type Requested = Arc<dyn Fn() + Send + Sync>;

/// How long the same song is not hinted again.
#[cfg(not(test))]
const HINT_AGAIN_AFTER: Duration = Duration::from_secs(60);
#[cfg(test)]
const HINT_AGAIN_AFTER: Duration = Duration::from_millis(300);

/// Queued requests the overlay lists after the one being sung.
const NEXT_SHOWN: usize = 5;

/// A request as the 點歌 overlay shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub title: String,
    /// Empty: no artist.
    pub artist: String,
    /// Who it is for; `None` for nobody.
    pub viewer: Option<String>,
}

/// What the 點歌 overlay shows: the song being sung and the next [`NEXT_SHOWN`] queued, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queue {
    pub singing: Option<Shown>,
    pub next: Vec<Shown>,
}

impl Queue {
    /// From the queued and singing requests, in queue order.
    fn of(active: Vec<Request>) -> Self {
        let shown = |r: Request| Shown {
            title: r.title,
            artist: r.artist,
            viewer: r.viewer_name,
        };
        let (singing, queued): (Vec<_>, Vec<_>) = active
            .into_iter()
            .partition(|r| r.state == RequestState::Singing);
        Self {
            singing: singing.into_iter().next().map(shown),
            next: queued.into_iter().take(NEXT_SHOWN).map(shown).collect(),
        }
    }
}

/// A queued or singing request with its song's YouTube link, for 練唱台 to prepare the accompaniment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upcoming {
    pub id: String,
    /// `None` once the song was deleted from the list.
    pub song_id: Option<String>,
    pub title: String,
    /// Empty: no artist.
    pub artist: String,
    /// `None` when the song has none, or was deleted from the list.
    pub youtube_url: Option<String>,
    pub singing: bool,
    /// Semitones up (+) or down (−) to sing it in; 0: the song's own key.
    pub key_shift: i8,
}

/// What Twitch made of a settlement; error values are stable `<area>.<reason>` codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
    /// Done, or no longer waiting on Twitch (handled there already).
    Done,
    /// Refused for good (signed out, scope missing, a reward the toolkit did not make): not tried again.
    Refused(String),
    /// Worth trying again (Twitch unreachable or busy).
    Failed(String),
}

/// Marks a redemption fulfilled or refunds it on Twitch: `(redemption ID, reward ID, fulfil)`. The Host implements
/// it with Helix.
pub type Settle = Arc<
    dyn Fn(String, String, bool) -> Pin<Box<dyn Future<Output = Settled> + Send>> + Send + Sync,
>;

/// One second; a hundredth of that in tests.
#[cfg(not(test))]
const SECOND_MS: u64 = 1000;
#[cfg(test)]
const SECOND_MS: u64 = 10;
/// Waits before each retry of a settlement Twitch could not take.
const SETTLE_RETRY_DELAYS: [Duration; 5] = [
    Duration::from_millis(SECOND_MS),
    Duration::from_millis(2 * SECOND_MS),
    Duration::from_millis(4 * SECOND_MS),
    Duration::from_millis(8 * SECOND_MS),
    Duration::from_millis(16 * SECOND_MS),
];

#[derive(Debug, thiserror::Error)]
pub(crate) enum RequestError {
    #[error("songs.not_found")]
    NotFound,
    #[error("songs.already_queued")]
    AlreadyQueued,
    #[error("songs.queue_full")]
    QueueFull,
    /// The state table does not allow it (e.g. starting a song while another is sung).
    #[error("songs.not_allowed")]
    NotAllowed,
    #[error("songs.invalid")]
    Invalid,
    /// A KEY shift that is not −6 to +6.
    #[error("songs.invalid_key")]
    InvalidKey,
    /// The request was sung or removed, so it no longer changes.
    #[error("songs.request_finished")]
    Finished,
    /// 隨機點歌 has no other song to draw.
    #[error("songs.nothing_to_pick")]
    NothingToPick,
    /// Request rules or replies out of their limits.
    #[error("songs.invalid_rules")]
    InvalidRules,
    /// The list changed meanwhile (the same song was just added); trying again finds it.
    #[error("songs.conflict")]
    Conflict,
    #[error("settings.save_failed")]
    SaveFailed,
    #[error(transparent)]
    Storage(#[from] RepositoryError),
}

/// Storage port for requests.
pub trait RequestRepository: Send + Sync + 'static {
    /// Queued and singing requests, the queued ones in order.
    fn active_requests(&self)
    -> impl Future<Output = Result<Vec<Request>, RepositoryError>> + Send;
    /// Sung requests, the latest first, at most `limit`.
    fn sung_requests(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<Request>, RepositoryError>> + Send;
    /// Adds a queued request and counts it on its song, in one transaction.
    fn add_request(&self, r: &Request) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Writes these requests' states, positions and times in order, and keeps `settle` to send to Twitch, in one
    /// transaction; one that became sung also sets its song's last sung time. The settlements newly kept (one
    /// decided already stays as it was).
    fn save_requests(
        &self,
        rs: &[Request],
        settle: &[Settlement],
    ) -> impl Future<Output = Result<Vec<Settlement>, RepositoryError>> + Send;
    /// Requests waiting for review, the oldest first.
    fn reviews(&self) -> impl Future<Output = Result<Vec<Review>, RepositoryError>> + Send;
    fn add_review(&self, r: &Review) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Queues `r` as [`Self::add_request`] does and drops review `review_id`, in one transaction; `false` when that
    /// review is gone (nothing is written then).
    fn accept_review(
        &self,
        review_id: &str,
        r: &Request,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;
    /// Drops review `id` and keeps `settle` to send to Twitch, in one transaction: whether `settle` was newly kept,
    /// or `None` when there was no such review.
    fn delete_review(
        &self,
        id: &str,
        settle: Option<&Settlement>,
    ) -> impl Future<Output = Result<Option<bool>, RepositoryError>> + Send;
    /// Puts `song` in queued request `id` in one transaction: its title and artist change, its place, viewer, request
    /// time and redemption stay; the song it had counts one request less, `song` one more. `false` when there is no
    /// such queued request.
    fn redraw(
        &self,
        id: &str,
        song: &Song,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;
    /// Sets request `id`'s KEY shift while it is queued or singing, checked and written in one transaction: whether it
    /// was (`false`: sung or removed, nothing is written), or `None` when there is no such request.
    fn set_key_shift(
        &self,
        id: &str,
        key_shift: i8,
    ) -> impl Future<Output = Result<Option<bool>, RepositoryError>> + Send;
    /// When each song was last requested and last picked at random.
    fn history(&self) -> impl Future<Output = Result<History, RepositoryError>> + Send;
    /// Whether redemption `id` already came here (a request, a review, or settled).
    fn known_redemption(
        &self,
        id: &str,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;
    /// Keeps what a redemption came to, to send to Twitch; `false` when it was decided already.
    fn add_settlement(
        &self,
        s: &Settlement,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;
    /// Settlements not sent to Twitch yet, the oldest first.
    fn pending_settlements(
        &self,
    ) -> impl Future<Output = Result<Vec<Settlement>, RepositoryError>> + Send;
    /// Twitch took the settlement (`error` `None`) or refused it for good; one no longer pending stays as it was.
    fn finish_settlement(
        &self,
        redemption_id: &str,
        error: Option<&str>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Redemption `s` was settled on Twitch elsewhere, in one transaction: queued and singing requests and reviews
    /// let go of it, it is kept as settled when they did (so it is still known), and a settlement still pending is
    /// done. Whether a request or review let go of it; nothing is written for a redemption never seen here.
    fn settled_elsewhere(
        &self,
        s: &Settlement,
    ) -> impl Future<Output = Result<bool, RepositoryError>> + Send;
}

/// What the 點歌 page shows.
pub(crate) struct Board {
    pub(crate) singing: Option<Request>,
    pub(crate) queued: Vec<Request>,
    pub(crate) sung: Vec<Request>,
    /// Waiting for review, the oldest first, each with its suggested song while that is on the list.
    pub(crate) reviews: Vec<(Review, Option<Song>)>,
}

/// A song's title and artist.
type Named = Option<(String, String)>;

/// Whether a song may be queued.
enum Admit {
    /// Yes: this request, at this place among the queued ones.
    Ready(Box<Request>, usize),
    Refused(Outcome),
}

/// How a request names its song.
enum Pick<'a> {
    /// Picked on the page.
    Id(&'a str),
    /// A viewer's words in chat.
    Words(&'a str),
}

/// What a viewer asked for.
enum Ask {
    Words(String),
    /// 隨機點歌.
    Random,
}

/// Who a request is for.
struct Viewer {
    id: Option<String>,
    /// The Twitch login, for the blocked list; `None` when the streamer typed a name.
    login: Option<String>,
    name: Option<String>,
}

pub struct RequestsService<R> {
    repo: R,
    /// One change at a time, so the queue is checked against what is stored.
    lock: tokio::sync::Mutex<()>,
    modules: Arc<Modules>,
    commands: Arc<CommandTable>,
    data_dir: PathBuf,
    say: Say,
    changed: Changed,
    settle: Settle,
    hinted: Hinted,
    requested: Requested,
    /// When each song was last hinted.
    hints: Mutex<HashMap<String, Instant>>,
}

impl<R: SongRepository + RequestRepository + Clone> RequestsService<R> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        repo: R,
        modules: Arc<Modules>,
        commands: Arc<CommandTable>,
        data_dir: PathBuf,
        say: Say,
        changed: Changed,
        settle: Settle,
        hinted: Hinted,
        requested: Requested,
    ) -> Self {
        Self {
            repo,
            lock: tokio::sync::Mutex::new(()),
            modules,
            commands,
            data_dir,
            say,
            changed,
            settle,
            hinted,
            requested,
            hints: Mutex::default(),
        }
    }

    pub(crate) async fn board(&self) -> Result<Board, RepositoryError> {
        let active = self.repo.active_requests().await?;
        let (singing, queued) = active
            .into_iter()
            .partition::<Vec<_>, _>(|r| r.state == RequestState::Singing);
        let songs = self.repo.songs().await?;
        let reviews = self
            .repo
            .reviews()
            .await?
            .into_iter()
            .map(|r| {
                let song = r
                    .song_id
                    .as_ref()
                    .and_then(|id| songs.iter().find(|s| &s.id == id))
                    .cloned();
                (r, song)
            })
            .collect();
        Ok(Board {
            singing: singing.into_iter().next(),
            queued,
            sung: self.repo.sung_requests(SUNG_SHOWN).await?,
            reviews,
        })
    }

    /// Queues the song picked for `viewer` unless the queue rules say no (with `by_hand`, closed categories do not
    /// matter); words no song matches for sure wait for review. The outcome, and the song's title and artist when
    /// one was found or suggested.
    async fn queue(
        &self,
        pick: Pick<'_>,
        viewer: Viewer,
        by_hand: bool,
        redemption: Option<Redemption>,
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
                        return self.hold(words, viewer, suggestion, redemption).await;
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
                r.redemption = redemption;
                self.repo.add_request(&r).await?;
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
    async fn queue_random(
        &self,
        viewer: Viewer,
        redemption: Option<Redemption>,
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
                r.redemption = redemption;
                self.repo.add_request(&r).await?;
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
        redemption: Option<Redemption>,
    ) -> Result<(Outcome, Named), RepositoryError> {
        if self.repo.reviews().await?.len() >= REVIEW_MAX {
            return Ok((Outcome::NotFound, None));
        }
        self.repo
            .add_review(&Review {
                id: new_id(),
                words: words.to_owned(),
                viewer_id: viewer.id,
                viewer_name: viewer.name,
                song_id: suggestion.map(|(s, _)| s.id.clone()),
                score: suggestion.map_or(0, |(_, p)| p),
                requested_at: Timestamp::now(),
                redemption,
            })
            .await?;
        Ok((
            Outcome::Review,
            suggestion.map(|(s, _)| (s.title.clone(), s.artist.clone())),
        ))
    }

    /// Whether `song` may be queued for `viewer` now (closed categories matter only with `check_open`), and the
    /// request to store if so, with its place among the queued ones.
    async fn admit(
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
                },
                fulfil: r.status == RedemptionStatus::Fulfilled,
            };
            tokio::spawn(async move { me.settled_elsewhere(settled).await });
        }
        let rules = settings::load(&self.data_dir).songs.rules;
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
            || r.status != RedemptionStatus::Unfulfilled
        {
            return true;
        }
        let me = self.clone();
        let viewer = Viewer {
            id: Some(r.user_id.clone()),
            login: Some(r.user_login.clone()),
            name: Some(r.user_name.clone()),
        };
        let redemption = Redemption {
            id: r.id.clone(),
            reward_id: r.reward_id.clone(),
        };
        tokio::spawn(async move {
            if let Err(e) = me.answer(ask, viewer, Some(redemption)).await {
                tracing::warn!(code = "songs.storage_failed", error = %e, "song request failed");
            }
        });
        true
    }

    /// A redemption completed or refunded on Twitch (by this module, the reward queue or another tool): the requests
    /// and reviews holding it no longer say 頻道點數, and nothing more is sent to Twitch for it.
    async fn settled_elsewhere(&self, s: Settlement) {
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
    async fn answer(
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

    /// The streamer queues `song_id` on the page, for `viewer` (a typed name) or nobody; closed categories do not
    /// matter. Nothing is posted in chat.
    pub(crate) async fn request_by_hand(
        &self,
        song_id: &str,
        viewer: Option<String>,
    ) -> Result<(), RequestError> {
        let viewer = viewer
            .map(|v| v.trim().to_owned())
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

    /// Saves `changed` requests and tells the page; the ones requested with channel points that left are settled
    /// on Twitch.
    async fn save(&self, changed: &[Request]) -> Result<(), RequestError> {
        let settle: Vec<Settlement> = changed.iter().filter_map(Request::settlement).collect();
        let kept = self.repo.save_requests(changed, &settle).await?;
        self.send(kept);
        self.tell_changed().await;
        Ok(())
    }

    /// Sends `settle` to Twitch, each retried while Twitch is unreachable or busy, then kept as done or failed.
    fn send(&self, settle: Vec<Settlement>) {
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
    async fn tell_changed(&self) {
        match self.repo.active_requests().await {
            Ok(active) => (self.changed)(Some(Queue::of(active))),
            Err(e) => {
                tracing::warn!(code = %e, "song queue not read for the overlay");
                (self.changed)(None);
            }
        }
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

    /// At startup: sends the settlements the last run decided but did not send.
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

    /// 唱完了: the song being sung is sung, and the first queued one starts.
    pub(crate) async fn finish(&self) -> Result<(), RequestError> {
        let _one = self.lock.lock().await;
        let active = self.repo.active_requests().await?;
        let now = Timestamp::now();
        let mut sung = active
            .iter()
            .find(|r| r.state == RequestState::Singing)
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
        let review = self
            .repo
            .reviews()
            .await?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or(RequestError::NotFound)?;
        let key = song_key(&title, &artist);
        let songs = self.repo.songs().await?;
        let song = match songs.iter().find(|s| song_key(&s.title, &s.artist) == key) {
            Some(s) => s.clone(),
            None if songs.len() >= SONGS_MAX => return Err(RequestError::Invalid),
            None => {
                let song = Song {
                    id: new_id(),
                    title,
                    artist,
                    category_id: None,
                    youtube_url: None,
                    last_sung_at: None,
                    request_count: 0,
                };
                if !self.repo.save_song(&song).await? {
                    // Added on the song list page meanwhile.
                    return Err(RequestError::Conflict);
                }
                song
            }
        };
        let viewer = Viewer {
            id: review.viewer_id,
            login: None,
            name: review.viewer_name,
        };
        match self.admit(&song, viewer, false, false).await? {
            Admit::Ready(mut r, _) => {
                r.redemption = review.redemption;
                if !self.repo.accept_review(id, &r).await? {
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

    /// The request rules and the replies.
    pub(crate) fn rules(&self) -> (SongRules, SongReplies) {
        let songs = settings::load(&self.data_dir).songs;
        (songs.rules, songs.replies)
    }

    /// Saves the request rules and replies once they are within the limits (blocked names trimmed, without a
    /// leading `@`, each once); they apply to requests from now on, never to what is queued. What was saved.
    pub(crate) fn set_rules(
        &self,
        mut rules: SongRules,
        replies: SongReplies,
    ) -> Result<(SongRules, SongReplies), RequestError> {
        let mut blocked: Vec<String> = Vec::new();
        for name in &rules.blocked {
            let name = name.trim().trim_start_matches('@').trim();
            if name.is_empty() || name.chars().count() > BLOCKED_NAME_MAX_CHARS {
                return Err(RequestError::InvalidRules);
            }
            if !blocked.iter().any(|b| normalize(b) == normalize(name)) {
                blocked.push(name.to_owned());
            }
        }
        let reward = |id: &Option<String>| {
            id.as_deref().is_none_or(|id| {
                (1..=REWARD_ID_MAX_CHARS).contains(&id.len())
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        };
        if !reward(&rules.reward_id)
            || !reward(&rules.random_reward_id)
            || (rules.reward_id.is_some() && rules.reward_id == rules.random_reward_id)
            || rules.random_days > SAME_SONG_DAYS_MAX
        {
            return Err(RequestError::InvalidRules);
        }
        let texts = [
            &replies.queued,
            &replies.random_queued,
            &replies.random_none,
            &replies.review,
            &replies.not_found,
            &replies.several,
            &replies.not_open,
            &replies.already_queued,
            &replies.full,
            &replies.too_many,
            &replies.cooldown,
            &replies.blocked,
        ];
        if !(1..=PER_VIEWER_MAX).contains(&rules.per_viewer)
            || rules.same_song_days > SAME_SONG_DAYS_MAX
            || blocked.len() > BLOCKED_MAX
            || texts.iter().any(|t| t.chars().count() > REPLY_MAX_CHARS)
        {
            return Err(RequestError::InvalidRules);
        }
        rules.blocked = blocked;
        let saved = settings::update(&self.data_dir, |s| {
            s.songs.rules = rules;
            s.songs.replies = replies;
        })
        .map_err(|_| RequestError::SaveFailed)?;
        Ok((saved.songs.rules, saved.songs.replies))
    }

    /// Points the 點歌 and 隨機點歌 settings at reward `to` where they used `from` (a reward taken over): which of
    /// the two used it, and why saving failed if it did.
    pub fn repoint_reward(&self, from: &str, to: &str) -> (bool, bool, Result<(), String>) {
        let rules = settings::load(&self.data_dir).songs.rules;
        let (song, random) = (
            rules.reward_id.as_deref() == Some(from),
            rules.random_reward_id.as_deref() == Some(from),
        );
        if !song && !random {
            return (false, false, Ok(()));
        }
        // Checked again inside the update, against the settings it writes.
        let (mut song, mut random) = (false, false);
        let saved = settings::update(&self.data_dir, |s| {
            let rules = &mut s.songs.rules;
            song = rules.reward_id.as_deref() == Some(from);
            random = rules.random_reward_id.as_deref() == Some(from);
            if song {
                rules.reward_id = Some(to.to_owned());
            }
            if random {
                rules.random_reward_id = Some(to.to_owned());
            }
        });
        (song, random, saved.map(|_| ()).map_err(|e| e.to_string()))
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
            .and_then(|r| r.redemption)
            .map(Settlement::refund);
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

fn reply(replies: &SongReplies, outcome: Outcome) -> &str {
    match outcome {
        Outcome::Queued(_) => &replies.queued,
        Outcome::Picked(_) => &replies.random_queued,
        Outcome::NothingToPick => &replies.random_none,
        Outcome::Review => &replies.review,
        Outcome::NotFound => &replies.not_found,
        Outcome::Several => &replies.several,
        Outcome::NotOpen => &replies.not_open,
        Outcome::AlreadyQueued => &replies.already_queued,
        Outcome::Full => &replies.full,
        Outcome::TooMany => &replies.too_many,
        Outcome::Cooldown(_) => &replies.cooldown,
        Outcome::Blocked => &replies.blocked,
    }
}

/// The songs 隨機點歌 can draw: open, not queued or being sung, and not waiting after being sung.
fn drawable<'a>(
    songs: &'a [Song],
    categories: &'a [Category],
    active: &'a [Request],
    same_song_days: u32,
    now: Timestamp,
) -> impl Iterator<Item = &'a Song> {
    songs.iter().filter(move |s| {
        open(s, categories)
            && !active.iter().any(|r| r.song_id.as_deref() == Some(&s.id))
            && cooldown_left(s.last_sung_at, same_song_days, now).is_none()
    })
}
