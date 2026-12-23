//! Checks the channel's own chat and hands what breaks a rule to one worker, which acts on Twitch and records what
//! it did; and lifts a timeout or ban again when asked.

use std::{
    collections::{HashMap, VecDeque},
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use tokio::sync::Notify;
use toolkit_core::{
    events::{ChatMessage, Source},
    modules::{self, Modules},
    settings::{self, ChatFilterSettings},
    time::Timestamp,
    writes,
};

use crate::domain::{self, Invalid, Penalty, Recent, Rule};

#[cfg(test)]
mod tests;

/// Deletes waiting, and timeouts and bans waiting (which go first); a flood past either is dropped.
const QUEUE: usize = 200;
/// At most 300 calls a minute, which leaves most of Helix's 800-point bucket to everything else.
const BETWEEN_CALLS: Duration = Duration::from_millis(200);
/// The wait after a 429 that names no reset time.
const RATE_LIMIT_WAIT: Duration = Duration::from_secs(5);
/// After a timeout or ban is placed, what the viewer had already sent is still arriving.
const SETTLING: Duration = Duration::from_secs(10);
/// The record shows this many.
const LISTED: u32 = 100;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModerationError {
    /// 429: try again after the wait, when Twitch gave one.
    RateLimited(Option<Duration>),
    /// Anything else; not tried again.
    Refused(String),
}

/// A timeout or ban as Twitch describes it: when it was placed and, for a timeout, when it ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ban {
    pub created_at: String,
    pub ends_at: Option<String>,
}

/// What the Host does for the filter: the calls to Twitch, and who is in which group.
pub trait Moderation: Send + Sync + 'static {
    /// Accounts nothing is ever done about, by Twitch user ID, besides the channel's own.
    fn exempt_ids(&self) -> Vec<String>;
    /// Whether the sign-in has the permission to delete; without it nothing is sent.
    fn can_delete(&self) -> bool;
    /// Likewise for timing out, banning and lifting either.
    fn can_ban(&self) -> bool;
    /// The IDs of the custom groups a viewer is in, shown in chat or not, whatever features are switched off.
    fn group_ids(&self, user_id: String) -> BoxFuture<Result<Vec<String>, String>>;
    fn delete(&self, message_id: String) -> BoxFuture<Result<(), ModerationError>>;
    /// A timeout of `seconds`, or a ban with none.
    fn ban(&self, user_id: String, seconds: Option<u32>)
    -> BoxFuture<Result<Ban, ModerationError>>;
    /// The timeout or ban in place on a viewer, if any.
    fn banned(&self, user_id: String) -> BoxFuture<Result<Option<Ban>, ModerationError>>;
    /// Lifts whatever is in place; nothing in place is success.
    fn unban(&self, user_id: String) -> BoxFuture<Result<(), ModerationError>>;
}

/// One thing the filter did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub id: String,
    pub at: Timestamp,
    pub user_id: String,
    pub user_name: String,
    pub message: String,
    pub rule: String,
    /// `delete`, `timeout` or `ban`.
    pub action: String,
    pub timeout_seconds: Option<u32>,
    pub failed: bool,
    /// The timeout or ban it placed.
    pub ban: Option<Ban>,
    pub undone: bool,
}

/// Storage could not be read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageError;

/// Where what was done is kept.
pub trait Records: Send + Sync + 'static {
    /// Kept under a new ID; `action.id` is ignored.
    fn add(&self, action: Action) -> BoxFuture<Result<(), StorageError>>;
    fn get(&self, id: String) -> BoxFuture<Result<Option<Action>, StorageError>>;
    /// Newest first.
    fn latest(&self, limit: u32) -> BoxFuture<Result<Vec<Action>, StorageError>>;
    /// How many succeeded from `since` on.
    fn done_since(&self, since: Timestamp) -> BoxFuture<Result<u32, StorageError>>;
    fn set_undone(&self, id: String) -> BoxFuture<Result<(), StorageError>>;
}

/// A message waiting for its action.
#[derive(Debug)]
struct Job {
    message_id: String,
    user_id: String,
    user_name: String,
    text: String,
    rule: Rule,
    penalty: Penalty,
}

#[derive(Debug, Default)]
struct Lanes {
    /// Timeouts and bans.
    urgent: VecDeque<Job>,
    deletes: VecDeque<Job>,
}

impl Lanes {
    fn of(&mut self, penalty: Penalty) -> &mut VecDeque<Job> {
        match penalty {
            Penalty::Delete => &mut self.deletes,
            Penalty::Timeout(_) | Penalty::Ban => &mut self.urgent,
        }
    }
}

/// Why new settings were not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveError {
    Invalid(Invalid),
    Storage,
}

/// Why a timeout or ban was not lifted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UndoError {
    NotFound,
    /// A delete or a failed action has nothing to lift.
    NotUndoable,
    /// The viewer has another timeout or ban by now.
    Newer,
    NoScope,
    RateLimited,
    Twitch,
    Storage,
}

impl From<ModerationError> for UndoError {
    fn from(e: ModerationError) -> Self {
        match e {
            ModerationError::RateLimited(_) => Self::RateLimited,
            ModerationError::Refused(error) => {
                tracing::warn!(%error, "timeout or ban not lifted");
                Self::Twitch
            }
        }
    }
}

impl From<StorageError> for UndoError {
    fn from(_: StorageError) -> Self {
        Self::Storage
    }
}

pub struct ChatFilter {
    data_dir: PathBuf,
    modules: Arc<Modules>,
    settings: RwLock<ChatFilterSettings>,
    recent: Mutex<Recent>,
    moderation: Arc<dyn Moderation>,
    records: Arc<dyn Records>,
    /// Told whenever the record changes.
    changed: Box<dyn Fn() + Send + Sync>,
    lanes: Mutex<Lanes>,
    waiting: Notify,
    /// Viewers with a timeout or ban on the way (`None`) or just placed: nothing more is done about them until then.
    held: Mutex<HashMap<String, Option<tokio::time::Instant>>>,
    dropped: AtomicU64,
    /// What was done, on its way to the record: a write that is retried never holds up the next action.
    done: writes::QueueSender<Action>,
    failed: writes::FailedWrites,
}

impl ChatFilter {
    /// Needs a Tokio runtime.
    pub(crate) fn start(
        data_dir: PathBuf,
        modules: Arc<Modules>,
        moderation: Arc<dyn Moderation>,
        records: Arc<dyn Records>,
        changed: Box<dyn Fn() + Send + Sync>,
    ) -> Arc<Self> {
        let (done, records_due) = writes::queue("chat_filter");
        let filter = Arc::new(Self {
            settings: RwLock::new(settings::load(&data_dir).chat_filter),
            data_dir,
            modules,
            recent: Mutex::default(),
            moderation,
            records,
            changed,
            lanes: Mutex::default(),
            waiting: Notify::new(),
            failed: writes::FailedWrites::default(),
            held: Mutex::default(),
            dropped: AtomicU64::new(0),
            done,
        });
        tokio::spawn(filter.clone().work());
        tokio::spawn(filter.clone().keep(records_due));
        filter
    }

    fn on(&self) -> bool {
        self.modules.is_enabled(modules::CHAT_FILTER)
    }

    fn is_held(&self, user_id: &str) -> bool {
        let mut held = self.held.lock().unwrap();
        let now = tokio::time::Instant::now();
        held.retain(|_, until| until.is_none_or(|until| until > now));
        held.contains_key(user_id)
    }

    /// Takes a message of the channel's own chat. Simulated and rehearsal chat, and other channels' messages in a
    /// shared chat, are left alone.
    pub fn receive_chat(&self, message: &ChatMessage, source: Source) {
        if !self.on()
            || source != Source::Twitch
            || message.shared_from.is_some()
            || domain::exempt(
                message,
                &self.moderation.exempt_ids(),
                &self.settings.read().unwrap().exempt,
            )
            || self.is_held(&message.user_id)
        {
            return;
        }
        let verdict = {
            let settings = self.settings.read().unwrap();
            let mut recent = self.recent.lock().unwrap();
            let broken = domain::broken(message, &settings, &mut recent, Instant::now());
            domain::verdict(&broken, &settings)
        };
        let Some((rule, penalty)) = verdict else {
            return;
        };
        let job = Job {
            message_id: message.id.clone(),
            user_id: message.user_id.clone(),
            user_name: message.user_name.clone(),
            text: message.text.clone(),
            rule,
            penalty,
        };
        {
            let mut lanes = self.lanes.lock().unwrap();
            if lanes.of(penalty).len() >= QUEUE {
                let dropped = self.dropped.fetch_add(1, Ordering::Relaxed) + 1;
                tracing::warn!(dropped, "chat filter queue full; message left alone");
                return;
            }
            if penalty != Penalty::Delete {
                self.held.lock().unwrap().insert(job.user_id.clone(), None);
                // Twitch clears their messages with it.
                lanes
                    .deletes
                    .retain(|waiting| waiting.user_id != job.user_id);
            }
            lanes.of(penalty).push_back(job);
        }
        self.waiting.notify_one();
    }

    fn next(&self) -> Option<Job> {
        let mut lanes = self.lanes.lock().unwrap();
        lanes
            .urgent
            .pop_front()
            .or_else(|| lanes.deletes.pop_front())
    }

    /// Whether a ticked group leaves this viewer alone; an error when that can't be told.
    async fn in_exempt_group(&self, user_id: &str) -> Result<bool, String> {
        let ticked = self.settings.read().unwrap().exempt.groups.clone();
        if ticked.is_empty() {
            return Ok(false);
        }
        let groups = self.moderation.group_ids(user_id.into()).await?;
        Ok(groups.iter().any(|group| ticked.contains(group)))
    }

    /// Lets go of a viewer whose timeout or ban is not going to happen. A delete holds nobody.
    fn release(&self, job: &Job) {
        if job.penalty != Penalty::Delete {
            self.held.lock().unwrap().remove(&job.user_id);
        }
    }

    async fn act(&self, job: &Job) -> Result<Option<Ban>, ModerationError> {
        let seconds = match job.penalty {
            Penalty::Delete => {
                if !self.moderation.can_delete() {
                    return Err(ModerationError::Refused("twitch.scope_required".into()));
                }
                self.moderation.delete(job.message_id.clone()).await?;
                return Ok(None);
            }
            Penalty::Timeout(seconds) => Some(seconds),
            Penalty::Ban => None,
        };
        if !self.moderation.can_ban() {
            return Err(ModerationError::Refused("twitch.scope_required".into()));
        }
        self.moderation
            .ban(job.user_id.clone(), seconds)
            .await
            .map(Some)
    }

    async fn work(self: Arc<Self>) {
        loop {
            let Some(job) = self.next() else {
                self.waiting.notified().await;
                continue;
            };
            // Switched off since it was queued.
            if !self.on() {
                self.release(&job);
                continue;
            }
            match self.in_exempt_group(&job.user_id).await {
                Ok(false) => {}
                // Exempt, or it can't be told: nothing is done.
                answer => {
                    if let Err(error) = answer {
                        tracing::warn!(%error, "viewer groups not read; message left alone");
                    }
                    self.release(&job);
                    continue;
                }
            }
            let done = self.act(&job).await;
            tokio::time::sleep(BETWEEN_CALLS).await;
            if let Err(ModerationError::RateLimited(wait)) = done {
                tokio::time::sleep(wait.unwrap_or(RATE_LIMIT_WAIT)).await;
                // Back to the front of its lane: a timeout or ban that came meanwhile still goes before a delete.
                self.lanes.lock().unwrap().of(job.penalty).push_front(job);
                continue;
            }
            self.record(job, done);
        }
    }

    fn record(&self, job: Job, done: Result<Option<Ban>, ModerationError>) {
        let timeout_seconds = match job.penalty {
            Penalty::Timeout(seconds) => Some(seconds),
            Penalty::Delete | Penalty::Ban => None,
        };
        if job.penalty != Penalty::Delete {
            let mut held = self.held.lock().unwrap();
            if done.is_ok() {
                let settling = timeout_seconds
                    .map_or(SETTLING, |s| SETTLING.min(Duration::from_secs(s.into())));
                held.insert(
                    job.user_id.clone(),
                    Some(tokio::time::Instant::now() + settling),
                );
            } else {
                held.remove(&job.user_id);
            }
        }
        if let Err(error) = &done {
            tracing::warn!(
                ?error,
                action = job.penalty.key(),
                "chat filter action failed"
            );
        }
        let action = Action {
            id: String::new(),
            at: Timestamp::now(),
            user_id: job.user_id,
            user_name: job.user_name,
            message: job.text,
            rule: job.rule.key().into(),
            action: job.penalty.key().into(),
            timeout_seconds,
            failed: done.is_err(),
            ban: done.ok().flatten(),
            undone: false,
        };
        if self.done.send(action).is_err() {
            tracing::error!("chat filter action not recorded: the record task ended");
        }
    }

    /// Records what was done, in order. What Twitch already did must show in the list, where it can be undone.
    async fn keep(self: Arc<Self>, mut due: writes::QueueReceiver<Action>) {
        while let Some(action) = due.recv().await {
            let _ = writes::retrying("chat_filter.storage_failed", &self.failed, || {
                let added = self.records.add(action.clone());
                async { added.await.map_err(|_| "not written") }
            })
            .await;
            (self.changed)();
        }
    }

    /// Actions that could not be recorded this session, even after retries; the admin UI warns about them.
    pub(crate) fn failed_writes(&self) -> u64 {
        self.failed.count()
    }

    /// The latest actions, and how many succeeded from `since` on.
    pub(crate) async fn actions(
        &self,
        since: Timestamp,
    ) -> Result<(Vec<Action>, u32), StorageError> {
        // Counted first: an action recorded between the two reads is then listed, never only counted.
        let done = self.records.done_since(since).await?;
        Ok((self.records.latest(LISTED).await?, done))
    }

    /// Lifts the timeout or ban one action placed, and only that one.
    // shortcut: Twitch's Unban lifts whatever is in place, so one placed between the read and the unban goes too.
    pub(crate) async fn undo(&self, id: String) -> Result<(), UndoError> {
        let action = self
            .records
            .get(id.clone())
            .await?
            .ok_or(UndoError::NotFound)?;
        let Some(placed) = &action.ban else {
            return Err(UndoError::NotUndoable);
        };
        if action.undone {
            return Ok(());
        }
        if !self.moderation.can_ban() {
            return Err(UndoError::NoScope);
        }
        // Nothing in place (a timeout that ran out, or lifted on Twitch) is already undone.
        if let Some(current) = self.moderation.banned(action.user_id.clone()).await? {
            if !same(&current, placed) {
                return Err(UndoError::Newer);
            }
            self.moderation.unban(action.user_id.clone()).await?;
        }
        self.records.set_undone(id).await?;
        (self.changed)();
        Ok(())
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

/// Whether two descriptions are of one timeout or ban, to the second (Twitch's lists and answers may write it
/// differently).
fn same(a: &Ban, b: &Ban) -> bool {
    let second = |text: &str| text.parse::<Timestamp>().ok().map(|t| t.as_second());
    let end = |ban: &Ban| ban.ends_at.as_deref().and_then(second);
    second(&a.created_at).is_some()
        && second(&a.created_at) == second(&b.created_at)
        && end(a) == end(b)
}
