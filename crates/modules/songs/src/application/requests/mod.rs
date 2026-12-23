//! Song requests (docs/modules/songs.md 點歌, 狀態轉換, 回覆): from chat (`!點歌`) or by hand, the queue and its
//! states, and the chat bot's replies. Storage is a port; replies and change notices go out through closures the
//! Host gives.

mod intake;
mod manage;
mod rules;
mod settling;

use std::{
    collections::{HashMap, HashSet},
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

use super::{RepositoryError, SongRepository, SongsService, new_id};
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
        default_name: toolkit_core::zh_tw::commands::SONG_REQUEST,
        fixed: None,
    },
    Declared {
        key: RANDOM_KEY,
        module: modules::SONGS,
        default_name: toolkit_core::zh_tw::commands::RANDOM_SONG,
        fixed: None,
    },
];

/// Sung requests listed at most.
pub(crate) const SUNG_SHOWN: u32 = 50;
/// A viewer's words kept for `{輸入}`, in characters.
const WORDS_MAX_CHARS: usize = 100;
/// A name the streamer types for whom a song is, in characters.
pub(crate) const VIEWER_MAX_CHARS: usize = toolkit_core::twitch::MAX_LOGIN_LEN;
/// A Twitch reward ID, in characters.
const REWARD_ID_MAX_CHARS: usize = toolkit_core::twitch::MAX_REWARD_ID_LEN;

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
    /// Refused for good (a reward the toolkit did not make): not tried again, and shown on the page.
    Refused(String),
    /// Signed out or without the permission: kept, and sent again once that is put right.
    Waiting(String),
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
const SETTLE_RETRY_DELAYS: [Duration; 5] = toolkit_core::twitch::settle_retry_delays(SECOND_MS);
/// Waits before each retry of a write. A fifth of them in tests, still long enough to tell a queue they hold up.
#[cfg(not(test))]
const WRITE_RETRY_DELAYS: [Duration; 3] = toolkit_core::writes::RETRY_DELAYS;
#[cfg(test)]
pub(crate) const WRITE_RETRY_DELAYS: [Duration; 3] = [
    Duration::from_millis(200),
    Duration::from_millis(400),
    Duration::from_millis(800),
];
/// Wait between tries at a refund the database could not take.
const UNSTORED_RETRY: Duration = Duration::from_millis(60 * SECOND_MS);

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
    /// Adds a queued request and counts it on its song, in one transaction; with `fulfilled`, its redemption is kept
    /// as settled in the same one.
    fn add_request(
        &self,
        r: &Request,
        fulfilled: bool,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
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
    /// Keeps a request for review; `fulfilled` as in [`Self::add_request`].
    fn add_review(
        &self,
        r: &Review,
        fulfilled: bool,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Queues `r` as [`Self::add_request`] does and drops review `review_id`, adding `new_song` to the list first, in
    /// one transaction; `false` when that review is gone (nothing is written then).
    fn accept_review(
        &self,
        review_id: &str,
        r: &Request,
        new_song: Option<&Song>,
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
    /// Keeps what a redemption came to, to send to Twitch unless Twitch has it `done`; `false` when it was decided
    /// already.
    fn add_settlement(
        &self,
        s: &Settlement,
        done: bool,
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
    /// Settlements Twitch refused for good, the latest first, at most `limit`.
    fn refused_settlements(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<Unsettled>, RepositoryError>> + Send;
    /// The streamer has dealt with these refused redemptions on Twitch.
    fn dismiss_refused_settlements(
        &self,
        redemption_ids: &[String],
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}

/// A redemption Twitch would not fulfill or refund, so the streamer does it there.
pub struct Unsettled {
    pub(crate) redemption_id: String,
    pub(crate) fulfil: bool,
    pub(crate) viewer: Option<String>,
    /// The song's title, or the viewer's words when none was found; `None` for a random one never drawn.
    pub(crate) asked: Option<String>,
}

/// What the 點歌 page shows.
pub(crate) struct Board {
    pub(crate) singing: Option<Request>,
    pub(crate) queued: Vec<Request>,
    pub(crate) sung: Vec<Request>,
    /// Waiting for review, the oldest first, each with its suggested song while that is on the list.
    pub(crate) reviews: Vec<(Review, Option<Song>)>,
    pub(crate) unsettled: Vec<Unsettled>,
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

/// The redemption a request was paid with.
#[derive(Clone)]
struct Paid {
    redemption: Redemption,
    /// Twitch fulfilled it on arrival (its reward skips the queue): it cannot be refunded, and nothing is ever sent
    /// for it.
    fulfilled: bool,
}

/// Who a request is for.
#[derive(Clone)]
struct Viewer {
    id: Option<String>,
    /// The Twitch login, for the blocked list; `None` when the streamer typed a name.
    login: Option<String>,
    name: Option<String>,
}

#[derive(Clone)]
pub struct RequestsService<R> {
    repo: R,
    /// One change at a time, so the queue is checked against what is stored.
    lock: Arc<tokio::sync::Mutex<()>>,
    /// The song list's own ([`SongsService`]), taken after `lock`: accepting a review may add a song.
    songs_lock: Arc<tokio::sync::Mutex<()>>,
    /// Redemptions being sent to Twitch now, and whether a resend was asked for meanwhile.
    sending: Arc<Mutex<HashMap<String, bool>>>,
    /// Song redemptions refunded on Twitch (or being refunded there) that the database has not taken yet: one coming
    /// again must not queue its song.
    unstored: Arc<Mutex<HashSet<String>>>,
    modules: Arc<Modules>,
    commands: Arc<CommandTable>,
    data_dir: PathBuf,
    say: Say,
    changed: Changed,
    settle: Settle,
    hinted: Hinted,
    requested: Requested,
    /// When each song was last hinted.
    hints: Arc<Mutex<HashMap<String, Instant>>>,
}

impl<R: SongRepository + RequestRepository + Clone> RequestsService<R> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        songs: &SongsService<R>,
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
            repo: songs.repo.clone(),
            lock: Arc::default(),
            songs_lock: songs.lock.clone(),
            sending: Arc::default(),
            unstored: Arc::default(),
            modules,
            commands,
            data_dir,
            say,
            changed,
            settle,
            hinted,
            requested,
            hints: Arc::default(),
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
            unsettled: self.repo.refused_settlements(SUNG_SHOWN).await?,
        })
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
