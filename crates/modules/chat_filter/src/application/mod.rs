//! Checks the channel's own chat and hands what breaks a rule to one worker, which asks Twitch to take it down.

use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use tokio::sync::mpsc;
use toolkit_core::{
    events::{ChatMessage, Source},
    modules::{self, Modules},
    settings::{self, ChatFilterSettings},
};

use crate::domain::{self, Invalid, Recent};

#[cfg(test)]
mod tests;

/// Messages waiting to be taken down; a flood past this is dropped.
const QUEUE: usize = 200;
/// At most 300 calls a minute, which leaves most of Helix's 800-point bucket to everything else.
const BETWEEN_CALLS: Duration = Duration::from_millis(200);
/// The wait after a 429 that names no reset time.
const RATE_LIMIT_WAIT: Duration = Duration::from_secs(5);

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModerationError {
    /// 429: try again after the wait, when Twitch gave one.
    RateLimited(Option<Duration>),
    /// Anything else; not tried again.
    Refused(String),
}

/// What the Host does for the filter on Twitch.
pub trait Moderation: Send + Sync + 'static {
    /// Accounts nothing is ever done about, by Twitch user ID, besides the channel's own.
    fn exempt_ids(&self) -> Vec<String>;
    /// Whether the sign-in has the permission to delete; without it nothing is sent.
    fn can_delete(&self) -> bool;
    fn delete(&self, message_id: String) -> BoxFuture<Result<(), ModerationError>>;
}

pub struct ChatFilter {
    data_dir: PathBuf,
    modules: Arc<Modules>,
    settings: RwLock<ChatFilterSettings>,
    recent: Mutex<Recent>,
    moderation: Arc<dyn Moderation>,
    queue: mpsc::Sender<String>,
    dropped: AtomicU64,
}

/// Why new settings were not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveError {
    Invalid(Invalid),
    Storage,
}

impl ChatFilter {
    /// Needs a Tokio runtime.
    pub fn start(
        data_dir: PathBuf,
        modules: Arc<Modules>,
        moderation: Arc<dyn Moderation>,
    ) -> Arc<Self> {
        let (queue, waiting) = mpsc::channel(QUEUE);
        let filter = Arc::new(Self {
            settings: RwLock::new(settings::load(&data_dir).chat_filter),
            data_dir,
            modules,
            recent: Mutex::default(),
            moderation,
            queue,
            dropped: AtomicU64::new(0),
        });
        tokio::spawn(work(
            waiting,
            filter.modules.clone(),
            filter.moderation.clone(),
        ));
        filter
    }

    fn on(&self) -> bool {
        self.modules.is_enabled(modules::CHAT_FILTER)
    }

    /// Takes a message of the channel's own chat. Simulated and rehearsal chat is left alone.
    pub fn receive_chat(&self, message: &ChatMessage, source: Source) {
        if !self.on()
            || source != Source::Twitch
            || domain::exempt(message, &self.moderation.exempt_ids())
        {
            return;
        }
        let broken = domain::broken(
            message,
            &self.settings.read().unwrap(),
            &mut self.recent.lock().unwrap(),
            Instant::now(),
        );
        if !broken.is_empty() && self.queue.try_send(message.id.clone()).is_err() {
            let dropped = self.dropped.fetch_add(1, Ordering::Relaxed) + 1;
            tracing::warn!(dropped, "chat filter queue full; message not deleted");
        }
    }

    pub(crate) fn settings(&self) -> ChatFilterSettings {
        self.settings.read().unwrap().clone()
    }

    /// Checks, tidies and saves; the rules apply from the next message.
    pub(crate) fn set_settings(
        &self,
        mut next: ChatFilterSettings,
    ) -> Result<ChatFilterSettings, SaveError> {
        domain::check(&mut next).map_err(SaveError::Invalid)?;
        let mut current = self.settings.write().unwrap();
        let saved = next.clone();
        settings::update(&self.data_dir, move |all| all.chat_filter = saved)
            .map_err(|_| SaveError::Storage)?;
        *current = next.clone();
        Ok(next)
    }
}

async fn work(
    mut waiting: mpsc::Receiver<String>,
    modules: Arc<Modules>,
    moderation: Arc<dyn Moderation>,
) {
    while let Some(message_id) = waiting.recv().await {
        // Switched off, or the permission gone, since it was queued.
        while modules.is_enabled(modules::CHAT_FILTER) && moderation.can_delete() {
            let done = moderation.delete(message_id.clone()).await;
            tokio::time::sleep(BETWEEN_CALLS).await;
            match done {
                Err(ModerationError::RateLimited(wait)) => {
                    tokio::time::sleep(wait.unwrap_or(RATE_LIMIT_WAIT)).await;
                    continue;
                }
                Err(ModerationError::Refused(error)) => {
                    tracing::warn!(%error, "chat message not deleted");
                }
                Ok(()) => {}
            }
            break;
        }
    }
}
