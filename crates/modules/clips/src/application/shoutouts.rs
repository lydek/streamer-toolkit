//! Shoutouts from the SO page: a Twitch shoutout and the channel's most viewed recent clip in the queue, both at
//! once. Twitch refusing the shoutout never stops the clip. Each one is kept with the stream session it was made in.

use std::{future::Future, io, path::PathBuf, pin::Pin, sync::Arc};

use toolkit_core::{
    commands::{Allowed, CommandTable, Declared},
    events::{Alert, AlertKind, ChatMessage, Source},
    modules, settings, time,
};

use super::{ClipsService, LookupError};
use crate::domain::{ChatCommand, Clip, chat_command, parse_login, pick_clip};

/// The moderator commands, declared so no other feature takes their names. Their names and who may use them are
/// fixed: the broadcaster and moderators only.
pub const COMMANDS: &[Declared] = &[
    Declared {
        key: "clips.so",
        module: modules::CLIPS,
        default_name: "so",
        fixed: Some(Allowed::Moderator),
    },
    Declared {
        key: "clips.replay",
        module: modules::CLIPS,
        default_name: "replay",
        fixed: Some(Allowed::Moderator),
    },
];

type Answer<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Shortest and longest clip length the broadcaster can set, in seconds (Twitch clips are at most 60 s).
pub const CLIP_SECONDS: std::ops::RangeInclusive<u32> = 5..=60;
/// Fewest and most days back a clip may come from.
pub const CLIP_DAYS: std::ops::RangeInclusive<u32> = 1..=365;

/// A Twitch channel. `display_name` is third-party text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub login: String,
    pub display_name: String,
}

/// Twitch for shoutouts; the host implements it with Helix and the broadcaster's sign-in.
pub trait ShoutoutTwitch: Send + Sync + 'static {
    /// The channel with this login (Get Users); `None` when Twitch has none.
    fn channel<'a>(&'a self, login: &'a str) -> Answer<'a, Result<Option<Channel>, LookupError>>;
    /// The channel's clips made in the last `days` days, each with its view count (Get Clips).
    fn recent_clips<'a>(
        &'a self,
        broadcaster_id: &'a str,
        days: u32,
    ) -> Answer<'a, Result<Vec<(Clip, u64)>, LookupError>>;
    /// Sends a Twitch shoutout to the channel; `Err` holds the code of why it did not go out.
    fn shoutout<'a>(&'a self, to_broadcaster_id: &'a str) -> Answer<'a, Result<(), String>>;
}

/// The clip a shoutout queued. `title` is third-party text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShoutoutClip {
    pub id: String,
    pub title: String,
    pub duration_ms: u64,
}

/// One shoutout as it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shoutout {
    /// UUID v7.
    pub id: String,
    /// The stream session it was made in; `None` before the first stream.
    pub session: Option<String>,
    /// RFC 3339 with milliseconds.
    pub at: String,
    pub channel: Channel,
    /// `None` when the channel had no clip that fits, or it could not be queued.
    pub clip: Option<ShoutoutClip>,
    /// `None` when the Twitch shoutout went out, else the code of why it did not.
    pub shoutout_error: Option<String>,
    /// Sent by itself for a raid.
    pub raid: bool,
}

/// A channel shouted out before, with its latest login and name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShoutoutChannel {
    pub channel: Channel,
    /// Every shoutout kept, including ones Twitch refused.
    pub count: u32,
    /// RFC 3339 with milliseconds.
    pub last_at: String,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct RepositoryError(pub String);

pub trait ShoutoutRepository: Send + Sync + 'static {
    fn insert(&self, s: &Shoutout) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// The shoutouts of `session` (`None`: made before any stream), newest first.
    fn list(
        &self,
        session: Option<&str>,
    ) -> impl Future<Output = Result<Vec<Shoutout>, RepositoryError>> + Send;
    fn get(
        &self,
        id: &str,
    ) -> impl Future<Output = Result<Option<Shoutout>, RepositoryError>> + Send;
    /// The channels shouted out in any session, one each (by ID), latest shoutout first; at most `limit`.
    fn channels(
        &self,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<ShoutoutChannel>, RepositoryError>> + Send;
}

/// The stream session now (the live one, or the last one after it ended; `None` before any).
pub type CurrentSession =
    Box<dyn Fn() -> Pin<Box<dyn Future<Output = Option<String>> + Send>> + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum ShoutoutError {
    #[error("shoutout.invalid_channel")]
    InvalidChannel,
    #[error("shoutout.channel_not_found")]
    ChannelNotFound,
    #[error("shoutout.not_found")]
    NotFound,
    #[error("shoutout.no_clip")]
    NoClip,
    #[error("shoutout.invalid_settings")]
    InvalidSettings,
    #[error("settings.save_failed")]
    SaveFailed(#[from] io::Error),
    #[error("shoutout.storage_failed")]
    Storage(#[from] RepositoryError),
    #[error("{code}")]
    Twitch { status: u16, code: String },
    #[error("{0}")]
    Clip(#[from] super::ClipError),
}

impl From<LookupError> for ShoutoutError {
    fn from(e: LookupError) -> Self {
        match e {
            LookupError::NotFound => Self::ChannelNotFound,
            LookupError::Twitch { status, code } => Self::Twitch { status, code },
        }
    }
}

/// What a shoutout did; `clip_error` says why no clip was queued when looking or queueing failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub shoutout: Shoutout,
    pub clip_error: Option<String>,
    /// `false` when it went out but the history could not keep it.
    pub recorded: bool,
}

/// Called after a shoutout is kept, so the SO page reads its list again.
pub type Changed = Box<dyn Fn() + Send + Sync>;

pub struct ShoutoutService<R> {
    repo: R,
    twitch: Arc<dyn ShoutoutTwitch>,
    clips: Arc<ClipsService>,
    session: CurrentSession,
    data_dir: PathBuf,
    changed: Changed,
    /// Keys of the chat commands left off because another command already had their name.
    off: Vec<&'static str>,
}

impl<R: ShoutoutRepository> ShoutoutService<R> {
    pub fn new(
        repo: R,
        twitch: Arc<dyn ShoutoutTwitch>,
        clips: Arc<ClipsService>,
        session: CurrentSession,
        data_dir: PathBuf,
        changed: Changed,
    ) -> Self {
        Self {
            repo,
            twitch,
            clips,
            session,
            data_dir,
            changed,
            off: Vec::new(),
        }
    }

    /// Leaves off each chat command whose name another command already has (saved before these were declared, e.g. a
    /// bot command `!so`), so that command keeps doing only what it did.
    pub fn without_clashing_commands(mut self, commands: &CommandTable) -> Self {
        for d in COMMANDS {
            if let Some(other) = commands.clash(d.key) {
                tracing::warn!(command = d.key, other = %other, "SO chat command off: another command has its name");
                self.off.push(d.key);
            }
        }
        self
    }

    /// Sends a shoutout to the channel `input` names and queues its most viewed clip that fits the settings. A
    /// refused shoutout is kept in `shoutout_error`; the clip plays all the same.
    pub async fn send(&self, input: &str) -> Result<Sent, ShoutoutError> {
        self.send_as(input, false).await
    }

    async fn send_as(&self, input: &str, raid: bool) -> Result<Sent, ShoutoutError> {
        let login = parse_login(input).ok_or(ShoutoutError::InvalidChannel)?;
        // The session and time when asked, not after Twitch answers: a stream starting meanwhile is not this one's.
        let session = (self.session)();
        let at = time::millis(time::Timestamp::now());
        let channel = self
            .twitch
            .channel(&login)
            .await?
            .ok_or(ShoutoutError::ChannelNotFound)?;
        let (max_secs, days) = self.settings();
        let (sent, clips) = tokio::join!(
            self.twitch.shoutout(&channel.id),
            self.twitch.recent_clips(&channel.id, days)
        );
        let shoutout_error = sent.err();
        if let Some(code) = &shoutout_error {
            tracing::warn!(code = %code, "shoutout not sent; the clip still plays");
        }
        let (clip, clip_error) = match clips {
            Ok(clips) => match pick_clip(clips, u64::from(max_secs) * 1000) {
                Some(c) => match self.clips.add(&c.id).await {
                    Ok(entry) => (
                        Some(ShoutoutClip {
                            id: entry.clip.id,
                            title: entry.clip.title,
                            duration_ms: entry.clip.duration_ms,
                        }),
                        None,
                    ),
                    Err(e) => (None, Some(e.to_string())),
                },
                None => (None, None),
            },
            Err(e) => (None, Some(ShoutoutError::from(e).to_string())),
        };
        let shoutout = Shoutout {
            id: uuid::Uuid::now_v7().to_string(),
            session: session.await,
            at,
            channel,
            clip,
            shoutout_error,
            raid,
        };
        let recorded = match self.repo.insert(&shoutout).await {
            Ok(()) => {
                (self.changed)();
                true
            }
            // Once something went out, asking again would queue the clip twice: that is a success, said as unkept.
            Err(e) if shoutout.shoutout_error.is_none() || shoutout.clip.is_some() => {
                tracing::warn!(code = %e, "shoutout sent but not recorded");
                false
            }
            Err(e) => return Err(e.into()),
        };
        Ok(Sent {
            shoutout,
            clip_error,
            recorded,
        })
    }

    /// A raid from Twitch gets a shoutout by itself while `so_on_raid` is on and the module is enabled. Simulated
    /// raids never do: no real shoutout, no record. Runs beside the caller; a failure is only logged.
    pub fn receive_alert(self: &Arc<Self>, alert: &Alert, source: Source) {
        let AlertKind::Raid { .. } = alert.kind else {
            return;
        };
        if source != Source::Twitch || !self.auto_on_raid() || !self.clips.enabled() {
            return;
        }
        let Some(login) = alert.user_login.clone() else {
            return;
        };
        let service = self.clone();
        tokio::spawn(async move {
            if let Err(e) = service.send_as(&login, true).await {
                tracing::warn!(code = %e, "raid shoutout failed");
            }
        });
    }

    /// `!so <login>` and `!replay` from the broadcaster or a moderator of this channel; anyone else, a
    /// shared chat's other channel and chat not from Twitch (simulated) are ignored. Nothing is said back in chat, so an unknown
    /// channel only shows in the log.
    pub fn receive_chat(self: &Arc<Self>, message: &ChatMessage, source: Source) {
        if source != Source::Twitch || message.shared_from.is_some() || !self.clips.enabled() {
            return;
        }
        let Some(command) = chat_command(&message.text) else {
            return;
        };
        let key = match command {
            ChatCommand::Shoutout(_) => "clips.so",
            ChatCommand::Replay => "clips.replay",
        };
        if self.off.contains(&key) {
            return;
        }
        if !Allowed::Moderator.permits(message) {
            return;
        }
        match command {
            ChatCommand::Shoutout(login) => {
                let service = self.clone();
                tokio::spawn(async move {
                    if let Err(e) = service.send(&login).await {
                        tracing::warn!(code = %e, "chat shoutout failed");
                    }
                });
            }
            ChatCommand::Replay => {
                if let Some(session) = self.clips.playback().session_id {
                    self.clips.replay(&session);
                }
            }
        }
    }

    /// This stream session's shoutouts, newest first.
    pub async fn list(&self) -> Result<Vec<Shoutout>, ShoutoutError> {
        let session = (self.session)().await;
        Ok(self.repo.list(session.as_deref()).await?)
    }

    /// The channels shouted out in any session, latest shoutout first; at most `limit`.
    pub async fn channels(&self, limit: u32) -> Result<Vec<ShoutoutChannel>, ShoutoutError> {
        Ok(self.repo.channels(limit).await?)
    }

    /// Queues the clip of shoutout `id` again; no shoutout is sent.
    pub async fn replay(&self, id: &str) -> Result<(), ShoutoutError> {
        let shoutout = self.repo.get(id).await?.ok_or(ShoutoutError::NotFound)?;
        let clip = shoutout.clip.ok_or(ShoutoutError::NoClip)?;
        self.clips.add(&clip.id).await?;
        Ok(())
    }

    /// Longest clip in seconds and how many days back, as saved.
    pub fn settings(&self) -> (u32, u32) {
        let s = settings::load(&self.data_dir).clips;
        (
            s.so_max_secs
                .clamp(*CLIP_SECONDS.start(), *CLIP_SECONDS.end()),
            s.so_days.clamp(*CLIP_DAYS.start(), *CLIP_DAYS.end()),
        )
    }

    /// Raids get a shoutout by itself.
    pub fn auto_on_raid(&self) -> bool {
        settings::load(&self.data_dir).clips.so_on_raid
    }

    pub fn set_settings(
        &self,
        max_secs: u32,
        days: u32,
        on_raid: bool,
    ) -> Result<(), ShoutoutError> {
        if !CLIP_SECONDS.contains(&max_secs) || !CLIP_DAYS.contains(&days) {
            return Err(ShoutoutError::InvalidSettings);
        }
        settings::update(&self.data_dir, |s| {
            s.clips.so_max_secs = max_secs;
            s.clips.so_days = days;
            s.clips.so_on_raid = on_raid;
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
