//! Song requests (docs/modules/songs.md 點歌, 狀態轉換, 回覆): from chat (`!點歌`) or by hand, the queue and its
//! states, and the chat bot's replies. Storage is a port; replies and change notices go out through closures the
//! Host gives.

use std::{future::Future, path::PathBuf, sync::Arc};

use toolkit_core::{
    commands::{CommandTable, Declared},
    events::{ChatMessage, Source},
    modules::{self, Modules},
    settings::{self, SongReplies, SongRules},
};

use super::{RepositoryError, SongRepository, new_id};
use crate::domain::{
    SONGS_MAX, Song, checked_song,
    matching::{Guess, guess},
    normalize,
    requests::{
        BLOCKED_MAX, BLOCKED_NAME_MAX_CHARS, Found, Outcome, PER_VIEWER_MAX, QUEUE_MAX,
        REPLY_MAX_CHARS, REVIEW_MAX, ReplyVars, Request, RequestState, Review, SAME_SONG_DAYS_MAX,
        cooldown_left, fill, find, is_blocked, open,
    },
    song_key,
};
use toolkit_core::time::Timestamp;

/// The request command's key in the shared command table.
pub const COMMAND_KEY: &str = "songs.request";
pub const COMMANDS: &[Declared] = &[Declared {
    key: COMMAND_KEY,
    module: modules::SONGS,
    default_name: "點歌",
    fixed: None,
}];

/// Sung requests listed at most.
pub(crate) const SUNG_SHOWN: u32 = 50;
/// A viewer's words kept for `{輸入}`, in characters.
const WORDS_MAX_CHARS: usize = 100;
/// A name the streamer types for whom a song is, in characters.
pub(crate) const VIEWER_MAX_CHARS: usize = 25;

/// Posts a reply through the chat bot, which drops it while it is off.
pub type Say = Arc<dyn Fn(String) + Send + Sync>;
/// Tells the admin page the queue changed.
pub type Changed = Arc<dyn Fn() + Send + Sync>;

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
    /// Writes these requests' states, positions and times in order, in one transaction; one that became sung also
    /// sets its song's last sung time.
    fn save_requests(
        &self,
        rs: &[Request],
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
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
    /// `false` when there was none.
    fn delete_review(&self, id: &str)
    -> impl Future<Output = Result<bool, RepositoryError>> + Send;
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
    Ready(Request, usize),
    Refused(Outcome),
}

/// How a request names its song.
enum Pick<'a> {
    /// Picked on the page.
    Id(&'a str),
    /// A viewer's words in chat.
    Words(&'a str),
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
}

impl<R: SongRepository + RequestRepository> RequestsService<R> {
    pub(crate) fn new(
        repo: R,
        modules: Arc<Modules>,
        commands: Arc<CommandTable>,
        data_dir: PathBuf,
        say: Say,
        changed: Changed,
    ) -> Self {
        Self {
            repo,
            lock: tokio::sync::Mutex::new(()),
            modules,
            commands,
            data_dir,
            say,
            changed,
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
    ) -> Result<(Outcome, Named), RepositoryError> {
        let rules = settings::load(&self.data_dir).songs.rules;
        if !by_hand {
            let (login, name) = (
                viewer.login.as_deref().unwrap_or_default(),
                viewer.name.as_deref().unwrap_or_default(),
            );
            if is_blocked(&rules.blocked, login, name) {
                return Ok((Outcome::Blocked, None));
            }
            if self.held_by(&viewer).await? >= rules.per_viewer as usize {
                return Ok((Outcome::TooMany, None));
            }
        }
        let songs = self.repo.songs().await?;
        let song = match pick {
            Pick::Id(id) => songs.iter().find(|s| s.id == id),
            Pick::Words(words) => match find(&songs, words) {
                Found::One(s) => Some(s),
                Found::Several => return Ok((Outcome::Several, None)),
                Found::None => match self.fuzzy(&songs, words, rules.fuzzy).await? {
                    Guess::Sure(s) => Some(s),
                    Guess::Unsure(suggestion) => return self.hold(words, viewer, suggestion).await,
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
            Admit::Ready(r, place) => {
                self.repo.add_request(&r).await?;
                (Outcome::Queued(place), named)
            }
            Admit::Refused(outcome) => (outcome, named),
        })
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
            Request {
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
            },
            queued + 1,
        ))
    }

    /// A chat message from Twitch: a request when it is the request command and its sender may use it. Simulated
    /// chat, and chat while the module is off, never queue; the Host leaves out the chat bot's own messages.
    pub fn receive_chat(self: &Arc<Self>, m: &ChatMessage, source: Source) {
        if source != Source::Twitch || !self.modules.is_enabled(modules::SONGS) {
            return;
        }
        let entry = self.commands.get(COMMAND_KEY);
        if !entry.matches(&m.text) || !entry.allowed.permits(m) {
            return;
        }
        let words: String = m
            .text
            .trim()
            .split_once(char::is_whitespace)
            .map_or("", |(_, w)| w.trim())
            .chars()
            .take(WORDS_MAX_CHARS)
            .collect();
        if words.is_empty() {
            return;
        }
        let me = self.clone();
        let viewer = Viewer {
            id: Some(m.user_id.clone()),
            login: Some(m.user_login.clone()),
            name: Some(m.user_name.clone()),
        };
        tokio::spawn(async move {
            if let Err(e) = me.answer_chat(&words, viewer).await {
                tracing::warn!(code = "songs.storage_failed", error = %e, "song request failed");
            }
        });
    }

    async fn answer_chat(&self, words: &str, viewer: Viewer) -> Result<(), RepositoryError> {
        let name = viewer.name.clone().unwrap_or_default();
        let (outcome, named) = {
            let _one = self.lock.lock().await;
            self.queue(Pick::Words(words), viewer, false).await?
        };
        let (title, artist) = named.unwrap_or_default();
        let replies = settings::load(&self.data_dir).songs.replies;
        let vars = ReplyVars {
            viewer: &name,
            title: &title,
            artist: &artist,
            position: match outcome {
                Outcome::Queued(p) => Some(p),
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
        if matches!(outcome, Outcome::Queued(_) | Outcome::Review) {
            (self.changed)();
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
        match self.queue(Pick::Id(song_id), viewer, true).await?.0 {
            Outcome::Queued(_) => {}
            Outcome::NotFound | Outcome::Several => return Err(RequestError::NotFound),
            Outcome::AlreadyQueued => return Err(RequestError::AlreadyQueued),
            Outcome::Full => return Err(RequestError::QueueFull),
            Outcome::NotOpen
            | Outcome::Review
            | Outcome::TooMany
            | Outcome::Cooldown(_)
            | Outcome::Blocked => {
                unreachable!("by hand picks a song and ignores closed categories")
            }
        }
        (self.changed)();
        Ok(())
    }

    /// Saves `changed` requests and tells the page.
    async fn save(&self, changed: &[Request]) -> Result<(), RequestError> {
        self.repo.save_requests(changed).await?;
        (self.changed)();
        Ok(())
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
            Admit::Ready(r, _) => {
                if !self.repo.accept_review(id, &r).await? {
                    return Err(RequestError::NotFound);
                }
            }
            Admit::Refused(Outcome::AlreadyQueued) => return Err(RequestError::AlreadyQueued),
            Admit::Refused(_) => return Err(RequestError::QueueFull),
        }
        (self.changed)();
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
                return Err(RequestError::Invalid);
            }
            if !blocked.iter().any(|b| normalize(b) == normalize(name)) {
                blocked.push(name.to_owned());
            }
        }
        let texts = [
            &replies.queued,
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
            return Err(RequestError::Invalid);
        }
        rules.blocked = blocked;
        let saved = settings::update(&self.data_dir, |s| {
            s.songs.rules = rules;
            s.songs.replies = replies;
        })
        .map_err(|_| RequestError::SaveFailed)?;
        Ok((saved.songs.rules, saved.songs.replies))
    }

    /// Drops review `id` without queueing anything.
    pub(crate) async fn skip_review(&self, id: &str) -> Result<(), RequestError> {
        let _one = self.lock.lock().await;
        if !self.repo.delete_review(id).await? {
            return Err(RequestError::NotFound);
        }
        (self.changed)();
        Ok(())
    }
}

fn reply(replies: &SongReplies, outcome: Outcome) -> &str {
    match outcome {
        Outcome::Queued(_) => &replies.queued,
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
