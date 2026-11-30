//! The clip queue and its player. Clips are looked up when added and wait in memory (a restart empties the queue).
//! One player task owns the timing: it estimates each clip's end from its Helix duration, because the official
//! clip embed reports nothing back (no start, end or error events) and the overlay stays read-only in video mode too.

use std::{
    collections::VecDeque,
    future::Future,
    io,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use tokio::time::{Instant, sleep_until};
use toolkit_core::{
    modules::{self, Modules},
    settings,
    writes::{self, QueueReceiver, QueueSender},
};

use crate::domain::{Clip, ClipId, QUEUE_MAX, parse_clip_id};

pub mod shoutouts;

/// Time the overlay gets to load the embed before the clip's duration starts counting.
const LOAD_ALLOWANCE: Duration = Duration::from_secs(3);
/// Pause on a clip that no longer exists before the next one.
const ERROR_PAUSE: Duration = Duration::from_secs(2);
/// Largest switch buffer the broadcaster can set, in seconds.
const BUFFER_MAX: u32 = 30;

/// Why a lookup gave no clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LookupError {
    NotFound,
    /// A Twitch or sign-in error, with the HTTP status and `twitch.*` code the host maps it to.
    Twitch {
        status: u16,
        code: String,
    },
}

/// Looks clips and channels up on Twitch; the host implements it with Helix.
pub trait ClipLookup: Send + Sync + 'static {
    /// The clip, without labels (Get Clips).
    fn clip<'a>(
        &'a self,
        id: &'a ClipId,
    ) -> Pin<Box<dyn Future<Output = Result<Clip, LookupError>> + Send + 'a>>;

    /// A channel's content classification labels (Get Channel Information). Only adding a clip needs them, so
    /// the lookup when a clip starts stays one request.
    fn labels<'a>(
        &'a self,
        broadcaster_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, LookupError>> + Send + 'a>>;

    /// The clip's signed video file URL, for video mode. Any error means the official embed plays.
    fn video_url<'a>(
        &'a self,
        id: &'a ClipId,
    ) -> Pin<Box<dyn Future<Output = Result<String, LookupError>> + Send + 'a>>;
}

#[derive(Debug, thiserror::Error)]
pub enum ClipError {
    #[error("clip.invalid_input")]
    InvalidInput,
    #[error("clip.not_found")]
    NotFound,
    #[error("clip.queue_full")]
    QueueFull,
    #[error("clip.invalid_buffer")]
    InvalidBuffer,
    #[error("clip.content_labels")]
    ContentLabels,
    #[error("settings.save_failed")]
    SaveFailed(#[from] io::Error),
    #[error("{code}")]
    Twitch { status: u16, code: String },
}

/// Errors are equal when their codes are (`io::Error` has no equality of its own).
impl PartialEq for ClipError {
    fn eq(&self, other: &Self) -> bool {
        self.to_string() == other.to_string()
    }
}

impl From<LookupError> for ClipError {
    fn from(e: LookupError) -> Self {
        match e {
            LookupError::NotFound => Self::NotFound,
            LookupError::Twitch { status, code } => Self::Twitch { status, code },
        }
    }
}

/// A queued clip. `entry` tells apart the same clip queued twice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub entry: String,
    pub clip: Clip,
}

/// What the player is doing. Only `Error` comes from something the Host saw; the playing states are estimates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Loading,
    EstimatedPlaying,
    Transitioning,
    Stopped,
    Error,
}

impl State {
    fn active(self) -> bool {
        matches!(
            self,
            Self::Loading | Self::EstimatedPlaying | Self::Transitioning | Self::Error
        )
    }
}

/// How the overlay shows the current clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Media {
    /// Video mode is looking the video file up; the overlay waits.
    Resolving,
    /// The clip's video file; the overlay falls back to the embed by itself if it does not play.
    Video(String),
    /// The official embed: video mode is off or the lookup failed.
    Embed,
}

/// The player's state for the admin UI and the overlays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playback {
    pub state: State,
    /// New for every play; kept in `Idle` and `Stopped`; `None` only before the first clip.
    pub session_id: Option<String>,
    /// The current clip, or the last one in `Stopped`; `None` in `Idle`.
    pub clip: Option<Clip>,
    /// Estimated, from the start of `EstimatedPlaying`; the clip's duration in `Transitioning`; else `None`.
    pub elapsed_ms: Option<u64>,
    /// How the current or last clip plays; `Embed` before the first clip.
    pub media: Media,
    /// Whether a video that cannot play may fall back to the official embed: not for a labelled clip while labelled
    /// clips are skipped, since the embed would wait at Twitch's warning.
    pub embed_fallback: bool,
}

/// Hands the player's state to the overlays; `infrastructure` publishes it on the bus.
type Publish = Box<dyn Fn(&Playback) + Send + Sync>;

enum Command {
    /// A clip was queued: start it if nothing is playing.
    Added,
    Skip(String),
    Stop,
    Play,
    Replay(String),
    /// The lookup made when a clip starts; dropped when its session is over.
    Looked {
        session: String,
        result: Result<Clip, LookupError>,
    },
    /// The video file lookup made when a clip starts in video mode; dropped when its session is over.
    Video {
        session: String,
        result: Result<String, LookupError>,
    },
}

struct Shared {
    queue: VecDeque<Entry>,
    state: State,
    session_id: Option<String>,
    /// The current clip, or the last one played; replay plays it again.
    clip: Option<Clip>,
    media: Media,
    phase_started: Instant,
}

struct Inner {
    lookup: Arc<dyn ClipLookup>,
    modules: Arc<Modules>,
    data_dir: PathBuf,
    publish: Publish,
    shared: Mutex<Shared>,
    commands: QueueSender<Command>,
}

impl Inner {
    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn playback(&self) -> Playback {
        let s = self.shared();
        let elapsed_ms = match (s.state, &s.clip) {
            (State::EstimatedPlaying, _) => Some(s.phase_started.elapsed().as_millis() as u64),
            (State::Transitioning, Some(clip)) => Some(clip.duration_ms),
            _ => None,
        };
        let labeled = s.clip.as_ref().is_some_and(|c| !c.labels.is_empty());
        Playback {
            state: s.state,
            session_id: s.session_id.clone(),
            clip: (s.state != State::Idle).then(|| s.clip.clone()).flatten(),
            elapsed_ms,
            media: s.media.clone(),
            embed_fallback: !(labeled && settings::load(&self.data_dir).clips.skip_labeled),
        }
    }

    fn buffer(&self) -> u32 {
        settings::load(&self.data_dir)
            .clips
            .buffer_secs
            .min(BUFFER_MAX)
    }

    fn send(&self, command: Command) {
        // The player task holds the receiver as long as the runtime runs, so sending cannot fail.
        let _ = self.commands.send(command);
    }
}

pub struct ClipsService(Arc<Inner>);

impl ClipsService {
    /// Starts the player task; needs a Tokio runtime. Publishes `Idle` at once so overlays always get a state.
    pub(crate) fn with_publisher(
        lookup: Arc<dyn ClipLookup>,
        modules: Arc<Modules>,
        data_dir: PathBuf,
        publish: impl Fn(&Playback) + Send + Sync + 'static,
    ) -> Self {
        let (commands, receiver) = writes::queue("clips");
        let inner = Arc::new(Inner {
            lookup,
            modules,
            data_dir,
            publish: Box::new(publish),
            shared: Mutex::new(Shared {
                queue: VecDeque::new(),
                state: State::Idle,
                session_id: None,
                clip: None,
                media: Media::Embed,
                phase_started: Instant::now(),
            }),
            commands,
        });
        (inner.publish)(&inner.playback());
        tokio::spawn(
            Player {
                inner: inner.clone(),
                deadline: None,
                loaded: false,
                looked: false,
                resolved: false,
            }
            .run(receiver),
        );
        Self(inner)
    }

    pub fn list(&self) -> Vec<Entry> {
        self.0.shared().queue.iter().cloned().collect()
    }

    pub fn playback(&self) -> Playback {
        self.0.playback()
    }

    /// Looks the clip up and queues it at the end; an idle player starts it.
    pub async fn add(&self, input: &str) -> Result<Entry, ClipError> {
        let id = parse_clip_id(input).ok_or(ClipError::InvalidInput)?;
        // Checked before the lookup to spare a Helix call, and again below because adds run concurrently.
        if self.0.shared().queue.len() >= QUEUE_MAX {
            return Err(ClipError::QueueFull);
        }
        let mut clip = self.0.lookup.clip(&id).await?;
        clip.labels = self.0.lookup.labels(&clip.broadcaster_id).await?;
        // Twitch's warning only comes with the embed; video mode plays the file without it.
        let settings = settings::load(&self.0.data_dir).clips;
        if !clip.labels.is_empty() && settings.skip_labeled && !settings.video_mode {
            return Err(ClipError::ContentLabels);
        }
        let entry = Entry {
            entry: uuid::Uuid::now_v7().to_string(),
            clip,
        };
        let mut shared = self.0.shared();
        if shared.queue.len() >= QUEUE_MAX {
            return Err(ClipError::QueueFull);
        }
        shared.queue.push_back(entry.clone());
        drop(shared);
        self.0.send(Command::Added);
        Ok(entry)
    }

    /// Removing an entry that is not queued does nothing. The playing clip has already left the queue.
    pub fn remove(&self, entry: &str) {
        self.0.shared().queue.retain(|e| e.entry != entry);
    }

    /// Empties the queue; the playing clip plays on.
    pub fn clear(&self) {
        self.0.shared().queue.clear();
    }

    /// Moves on to the next clip if `session_id` is still the current one, so a repeated skip moves on once.
    pub fn skip(&self, session_id: &str) {
        self.0.send(Command::Skip(session_id.into()));
    }

    pub fn stop(&self) {
        self.0.send(Command::Stop);
    }

    /// Plays the next queued clip after a stop, or when idle.
    pub fn play(&self) {
        self.0.send(Command::Play);
    }

    /// Plays the current or last clip again if `session_id` is still the current one.
    pub fn replay(&self, session_id: &str) {
        self.0.send(Command::Replay(session_id.into()));
    }

    pub fn buffer_secs(&self) -> u32 {
        self.0.buffer()
    }

    pub fn skip_labeled(&self) -> bool {
        settings::load(&self.0.data_dir).clips.skip_labeled
    }

    /// The clips module is turned on.
    pub fn enabled(&self) -> bool {
        self.0.modules.is_enabled(modules::CLIPS)
    }

    pub fn video_mode(&self) -> bool {
        settings::load(&self.0.data_dir).clips.video_mode
    }

    pub fn set_settings(
        &self,
        buffer_secs: u32,
        skip_labeled: bool,
        video_mode: bool,
    ) -> Result<(), ClipError> {
        if buffer_secs > BUFFER_MAX {
            return Err(ClipError::InvalidBuffer);
        }
        settings::update(&self.0.data_dir, |s| {
            s.clips.buffer_secs = buffer_secs;
            s.clips.skip_labeled = skip_labeled;
            s.clips.video_mode = video_mode;
        })?;
        Ok(())
    }
}

/// The player task: the only place that changes the state, so no two timers ever run.
struct Player {
    inner: Arc<Inner>,
    deadline: Option<Instant>,
    /// The load allowance of the current clip has passed.
    loaded: bool,
    /// The lookup of the current clip has answered.
    looked: bool,
    /// The video file lookup of the current clip has answered, or none was needed.
    resolved: bool,
}

impl Player {
    async fn run(mut self, mut commands: QueueReceiver<Command>) {
        loop {
            let deadline = self.deadline;
            tokio::select! {
                // The task's `Inner` holds the sender, so the channel never closes.
                command = commands.recv() => self.command(command.expect("sender alive")),
                () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                    self.deadline = None;
                    self.timeout();
                }
            }
        }
    }

    fn set(&mut self, state: State, clip: Option<Clip>, new_session: bool) {
        let mut s = self.inner.shared();
        s.state = state;
        if clip.is_some() {
            s.clip = clip;
        }
        if new_session {
            s.session_id = Some(uuid::Uuid::now_v7().to_string());
        }
        s.phase_started = Instant::now();
        drop(s);
        self.publish();
    }

    fn publish(&self) {
        (self.inner.publish)(&self.inner.playback());
    }

    /// Playing starts once the load allowance is over and both lookups have answered.
    fn ready(&self) -> bool {
        self.loaded && self.looked && self.resolved
    }

    fn state(&self) -> State {
        self.inner.shared().state
    }

    fn current_session(&self, session_id: &str) -> bool {
        self.inner.shared().session_id.as_deref() == Some(session_id)
    }

    fn command(&mut self, command: Command) {
        let state = self.state();
        match command {
            Command::Added if state == State::Idle => self.next(),
            Command::Skip(id) if state.active() && self.current_session(&id) => self.next(),
            Command::Stop => self.halt(),
            Command::Play
                if matches!(state, State::Idle | State::Stopped)
                    && !self.inner.shared().queue.is_empty() =>
            {
                self.next()
            }
            Command::Replay(id) if self.current_session(&id) => {
                let last = self.inner.shared().clip.clone();
                if let Some(clip) = last {
                    self.start(clip);
                }
            }
            Command::Looked { session, result }
                if state == State::Loading && self.current_session(&session) =>
            {
                self.looked = true;
                match result {
                    Err(LookupError::NotFound) => {
                        self.set(State::Error, None, false);
                        self.deadline = Some(Instant::now() + ERROR_PAUSE);
                        return;
                    }
                    Err(LookupError::Twitch { code, .. }) => {
                        // Signed out or Twitch unreachable: play with the data saved when it was queued.
                        tracing::warn!(code = %code, "clip lookup failed; playing the queued data");
                    }
                    // The saved duration stays; only a deleted clip changes anything.
                    Ok(_) => {}
                }
                if self.ready() {
                    self.playing();
                }
            }
            Command::Video { session, result }
                if state == State::Loading && self.current_session(&session) =>
            {
                self.resolved = true;
                let media = match result {
                    Ok(url) => Media::Video(url),
                    Err(e) => {
                        let code = match e {
                            LookupError::NotFound => "clip.not_found".to_owned(),
                            LookupError::Twitch { code, .. } => code,
                        };
                        tracing::warn!(code = %code, "clip video lookup failed; playing the official embed");
                        // The embed would stop at Twitch's warning for a labelled channel: skip it as an add would.
                        let labeled = self
                            .inner
                            .shared()
                            .clip
                            .as_ref()
                            .is_some_and(|c| !c.labels.is_empty());
                        if labeled && settings::load(&self.inner.data_dir).clips.skip_labeled {
                            tracing::info!(
                                "labelled clip skipped: its embed would wait at Twitch's warning"
                            );
                            return self.next();
                        }
                        Media::Embed
                    }
                };
                self.inner.shared().media = media;
                if self.ready() {
                    self.playing();
                } else {
                    self.publish();
                }
            }
            _ => {}
        }
    }

    fn timeout(&mut self) {
        match self.state() {
            State::Loading => {
                self.loaded = true;
                if self.ready() {
                    self.playing();
                }
            }
            State::EstimatedPlaying => {
                self.set(State::Transitioning, None, false);
                let buffer = Duration::from_secs(self.inner.buffer().into());
                self.deadline = Some(Instant::now() + buffer);
            }
            State::Transitioning | State::Error => self.next(),
            State::Idle | State::Stopped => {}
        }
    }

    /// Stops a playing clip; it stays as the last clip for replay. Does nothing unless a clip is playing.
    fn halt(&mut self) {
        if self.state().active() {
            self.deadline = None;
            self.set(State::Stopped, None, false);
        }
    }

    fn enabled(&self) -> bool {
        self.inner.modules.is_enabled(modules::CLIPS)
    }

    /// Starts the next queued clip, or goes idle when there is none. A disabled module starts nothing.
    fn next(&mut self) {
        if !self.enabled() {
            return self.halt();
        }
        let next = self.inner.shared().queue.pop_front();
        match next {
            Some(entry) => self.start(entry.clip),
            None => {
                // The last clip is kept for replay; `playback` hides it while idle.
                self.deadline = None;
                self.set(State::Idle, None, false);
            }
        }
    }

    fn start(&mut self, clip: Clip) {
        if !self.enabled() {
            return self.halt();
        }
        self.loaded = false;
        self.deadline = Some(Instant::now() + LOAD_ALLOWANCE);
        let id = parse_clip_id(&clip.id);
        let video = id.is_some() && settings::load(&self.inner.data_dir).clips.video_mode;
        self.looked = id.is_none();
        self.resolved = !video;
        self.inner.shared().media = if video {
            Media::Resolving
        } else {
            Media::Embed
        };
        self.set(State::Loading, Some(clip), true);
        let Some(id) = id else { return };
        let session = self.inner.shared().session_id.clone().unwrap_or_default();
        // The lookups run beside the loop, so skip and stop never wait for Twitch.
        let inner = self.inner.clone();
        if video {
            let (inner, id, session) = (inner.clone(), id.clone(), session.clone());
            tokio::spawn(async move {
                let result = inner.lookup.video_url(&id).await;
                inner.send(Command::Video { session, result });
            });
        }
        tokio::spawn(async move {
            let result = inner.lookup.clip(&id).await;
            inner.send(Command::Looked { session, result });
        });
    }

    fn playing(&mut self) {
        let duration = self
            .inner
            .shared()
            .clip
            .as_ref()
            .map_or(0, |c| c.duration_ms);
        self.set(State::EstimatedPlaying, None, false);
        self.deadline = Some(Instant::now() + Duration::from_millis(duration));
    }
}

#[cfg(test)]
pub(crate) mod tests;
