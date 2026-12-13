//! Receives chat messages from Twitch or the simulator and hands them on while the module is enabled; stores the
//! ones from Twitch with the stream session they arrived in, clears what moderators take down, and marks a viewer's
//! first message in the channel. What was received but not saved is recorded as a gap, never dropped silently.

use std::{
    collections::VecDeque,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use tokio::{
    sync::{
        Notify,
        mpsc::{self, error::TrySendError},
        oneshot,
    },
    time::{Instant, timeout_at},
};
use toolkit_core::time::{SignedDuration, Timestamp};
use toolkit_core::{
    events::{ChatMessage, ChatRemoval, Source},
    modules::{self, Modules},
};

/// Hands a message to the overlays (and whether it is the sender's first); `infrastructure` publishes it on the
/// bus.
type Publish = Box<dyn Fn(ChatMessage, Source, bool) + Send + Sync>;

/// Tells the overlays and the admin window what a moderator took down.
type PublishRemoval = Box<dyn Fn(&Removal) + Send + Sync>;

/// Tells the admin window that a message already shown is the sender's first.
type PublishFirst = Box<dyn Fn(&str) + Send + Sync>;

/// Asks the stream module for the session a message arriving now belongs to.
pub(crate) type SessionAsk = Arc<dyn Fn() -> SessionAnswer + Send + Sync>;
pub(crate) type SessionAnswer = Pin<Box<dyn Future<Output = Option<String>> + Send>>;

#[derive(Debug, thiserror::Error)]
#[error("chat.storage_failed: {0}")]
pub(crate) struct RepositoryError(pub(crate) String);

/// A message to store: the message, its session, and whether it is the sender's first.
pub(crate) type ToStore = (ChatMessage, Option<String>, bool);

/// Clearing a viewer or the whole chat reaches back this far: Twitch clears what its chat window still shows, not
/// the broadcaster's history. shortcut: a fixed window, not Twitch's own; widen it if older messages show up.
const CLEAR_REACH: SignedDuration = SignedDuration::from_hours(24);

/// What a moderator took down, in which channel (broadcaster user ID), and for a viewer or the whole chat the
/// oldest message it reaches; the admin window and storage use the same boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub channel: String,
    pub removal: ChatRemoval,
    /// `None` for one message, which is taken down whatever its age.
    pub since: Option<Timestamp>,
}

/// A time range in which received chat may not be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gap {
    pub from: Timestamp,
    pub to: Timestamp,
    pub messages: u64,
    pub removals: u64,
    pub first_marks: u64,
    /// A run ended without having saved everything: the range is a guess and nothing was counted.
    pub estimated: bool,
}

/// What a missed write would have saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lost {
    Message,
    Removal,
    FirstMark,
}

pub(crate) trait ChatRepository: Send + Sync + 'static {
    /// Starts a run at `now`. When the last one did not finish, records an estimated gap from what it had saved
    /// to `now`.
    fn begin_run(&self, now: Timestamp)
    -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Saves `gap` and that everything received up to `through` is now saved or in a gap.
    fn checkpoint(
        &self,
        gap: Option<Gap>,
        through: Timestamp,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Saves `gap` and removes the run's mark, together: nothing received before is left unsaved.
    fn finish_run(
        &self,
        gap: Option<Gap>,
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Stores messages in one transaction; one already stored (same Twitch message ID) is left as it is.
    fn store(
        &self,
        messages: &[ToStore],
    ) -> impl Future<Output = Result<(), RepositoryError>> + Send;
    /// Clears the text of the messages `removal` names, keeping that they were there.
    fn remove(
        &self,
        removal: &Removal,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;
    /// Marks a stored message as its sender's first.
    fn mark_first(&self, id: &str) -> impl Future<Output = Result<(), RepositoryError>> + Send;
}

enum Job {
    Store(Box<ChatMessage>, SessionAnswer, bool),
    Remove(Removal),
    First(String),
    Drained(oneshot::Sender<()>),
}

/// How many messages one write takes at most when chat is busy.
const BATCH: usize = 200;
const BATCH_WINDOW: Duration = Duration::from_millis(75);
// Leave room for moderation even if ordinary chat has filled its share of the queue.
const STORAGE_CAPACITY: usize = 2048;
const MODERATION_RESERVE: usize = 64;
/// How many shown messages a late first-chat mark can still find.
const RECENT_IDS: usize = 500;
/// How many first-chat marks wait for a message that has not arrived yet.
const EARLY_MARKS: usize = 200;
const MAX_RETRY: Duration = Duration::from_secs(30);
const FIRST_RETRY: Duration = Duration::from_millis(500);

/// The IDs of messages shown lately (and whether each already has its first-chat mark), and first-chat marks that came before their message.
#[derive(Default)]
struct Firsts {
    shown: VecDeque<(String, bool)>,
    early: VecDeque<String>,
}

/// Whether storage is behind, what was missed and is not yet saved as a gap, and a tick whenever delayed or the
/// missed-write count changes.
#[derive(Default)]
struct WriteState {
    delayed: AtomicBool,
    /// The run is marked in the database.
    begun: tokio::sync::watch::Sender<bool>,
    unsaved_gap: Mutex<Option<Gap>>,
    changes: tokio::sync::watch::Sender<()>,
    /// Removals (and the end of the run) that found the storage queue full, in arrival order; the worker takes them
    /// once the queue is empty. Unbounded: moderation is rare and is never recorded as a gap. While any wait, chat
    /// messages are not queued, so a removal never clears a message that arrived after it.
    held: Mutex<VecDeque<(Timestamp, Job)>>,
    held_ready: Notify,
}

impl WriteState {
    fn unsaved_gap(&self) -> Option<Gap> {
        *self.unsaved_gap.lock().unwrap()
    }

    fn add_to_gap(&self, lost: Lost) {
        let now = Timestamp::now();
        let mut gap = self.unsaved_gap.lock().unwrap();
        let gap = gap.get_or_insert(Gap {
            from: now,
            to: now,
            messages: 0,
            removals: 0,
            first_marks: 0,
            estimated: false,
        });
        gap.to = now;
        match lost {
            Lost::Message => gap.messages += 1,
            Lost::Removal => gap.removals += 1,
            Lost::FirstMark => gap.first_marks += 1,
        }
    }

    /// `saved` is now in the database; what was added to the gap since stays.
    fn gap_saved(&self, saved: Option<Gap>) {
        let Some(saved) = saved else {
            return;
        };
        let mut gap = self.unsaved_gap.lock().unwrap();
        if let Some(left) = gap.as_mut() {
            left.from = saved.to;
            left.messages -= saved.messages;
            left.removals -= saved.removals;
            left.first_marks -= saved.first_marks;
            if left.messages + left.removals + left.first_marks == 0 {
                *gap = None;
            }
        }
    }

    fn set_delayed(&self, delayed: bool) {
        if self.delayed.swap(delayed, Ordering::Relaxed) != delayed {
            self.changes.send_replace(());
        }
    }
}

pub struct ChatService {
    modules: Arc<Modules>,
    publish: Publish,
    publish_removal: PublishRemoval,
    publish_first: PublishFirst,
    firsts: Mutex<Firsts>,
    write_state: Arc<WriteState>,
    /// The storage worker (each job with when it was received) and the session question; absent when nothing is
    /// stored (tests).
    storage: Option<(mpsc::Sender<(Timestamp, Job)>, SessionAsk)>,
    missed_writes: AtomicU64,
    stopping: AtomicBool,
    moderation: tokio::sync::Mutex<()>,
}

impl ChatService {
    pub(crate) fn with_publisher(
        modules: Arc<Modules>,
        publish: impl Fn(ChatMessage, Source, bool) + Send + Sync + 'static,
        publish_removal: impl Fn(&Removal) + Send + Sync + 'static,
        publish_first: impl Fn(&str) + Send + Sync + 'static,
    ) -> Self {
        Self {
            modules,
            publish: Box::new(publish),
            publish_removal: Box::new(publish_removal),
            publish_first: Box::new(publish_first),
            firsts: Mutex::default(),
            write_state: Arc::default(),
            storage: None,
            missed_writes: AtomicU64::new(0),
            stopping: AtomicBool::new(false),
            moderation: tokio::sync::Mutex::new(()),
        }
    }

    /// Also stores messages from Twitch and applies removals in `repo`, in arrival order, a batch per write; needs a
    /// Tokio runtime. A run that does not end with [`Self::drain`] is reported as an estimated gap by the next one.
    pub(crate) fn storing<R: ChatRepository>(mut self, repo: R, ask: SessionAsk) -> Self {
        let (tx, mut rx) = mpsc::channel::<(Timestamp, Job)>(STORAGE_CAPACITY);
        let state = self.write_state.clone();
        let started = Timestamp::now();
        tokio::spawn(async move {
            retry(&state, "chat run not started", || repo.begin_run(started)).await;
            state.begun.send_replace(true);
            let mut through = started;
            while let Some(first) = next_job(&mut rx, &state).await {
                let mut jobs = vec![first];
                let deadline = Instant::now() + BATCH_WINDOW;
                while jobs.len() < BATCH && matches!(jobs.last(), Some((_, Job::Store(..)))) {
                    match timeout_at(deadline, rx.recv()).await {
                        Ok(Some(job)) => jobs.push(job),
                        _ => break,
                    }
                }
                let mut batch = Vec::new();
                let mut drained = None;
                for (at, job) in jobs {
                    through = through.max(at);
                    match job {
                        Job::Store(message, session, first) => {
                            batch.push((*message, session.await, first));
                        }
                        Job::Remove(removal) => {
                            flush(&repo, &mut batch, &state).await;
                            retry(&state, "deleted chat not cleared", || repo.remove(&removal))
                                .await;
                        }
                        Job::First(id) => {
                            flush(&repo, &mut batch, &state).await;
                            retry(&state, "first chat not marked", || repo.mark_first(&id)).await;
                        }
                        Job::Drained(done) => drained = Some(done),
                    }
                }
                flush(&repo, &mut batch, &state).await;
                // After the writes, so what was refused while they ran is saved before the progress passes it.
                if let Some(done) = drained {
                    // One write ends the run: what is missed so far is saved and the mark removed together, so
                    // the mark stays while any of it cannot be saved. What it takes is the cut-off.
                    let mut gap = None;
                    retry(&state, "chat run not ended", || {
                        gap = state.unsaved_gap();
                        repo.finish_run(gap)
                    })
                    .await;
                    state.gap_saved(gap);
                    // What arrived during that write is past the cut-off: tried once, never holding up the quit.
                    if let Some(late) = state.unsaved_gap() {
                        match repo.checkpoint(Some(late), through).await {
                            Ok(()) => state.gap_saved(Some(late)),
                            Err(e) => tracing::warn!(error = %e, gap = ?late,
                                "chat that arrived as the run ended was not recorded"),
                        }
                    }
                    let _ = done.send(());
                } else {
                    let gap = state.unsaved_gap();
                    retry(&state, "chat progress not stored", || {
                        repo.checkpoint(gap, through)
                    })
                    .await;
                    state.gap_saved(gap);
                }
            }
        });
        self.storage = Some((tx, ask));
        self
    }

    /// Dropped while the chat module is disabled. Simulated messages are shown but never stored.
    pub fn receive(&self, message: ChatMessage, source: Source) {
        self.take(message, source, false);
    }

    /// Like `receive`, for the bot account's messages: shown and logged, never a first chat.
    pub fn receive_from_bot(&self, message: ChatMessage, source: Source) {
        self.take(message, source, true);
    }

    fn take(&self, message: ChatMessage, source: Source, bot: bool) {
        if !self.modules.is_enabled(modules::CHAT) {
            return;
        }
        // Held until the message is queued and published, so a first-chat mark for it can only follow both.
        let mut firsts = self.firsts.lock().unwrap();
        if self.stopping.load(Ordering::Relaxed) {
            if source == Source::Twitch {
                self.record_missed_write(Lost::Message);
            }
            return;
        }
        // A partner channel's Shared Chat message is never a first chat here, nor is the bot's: both count as
        // already marked.
        let unmarked = bot || message.shared_from.is_some();
        let early = firsts
            .early
            .iter()
            .position(|id| *id == message.id)
            .and_then(|i| firsts.early.remove(i))
            .filter(|_| !unmarked);
        let first = early.is_some();
        if firsts.shown.len() == RECENT_IDS {
            firsts.shown.pop_front();
        }
        firsts
            .shown
            .push_back((message.id.clone(), first || unmarked));
        if source == Source::Twitch
            && let Some((tx, ask)) = &self.storage
        {
            // Under the held lock: a message never goes ahead of a removal held back before it.
            let held = self.write_state.held.lock().unwrap();
            // Asked now, not when stored, so a stream start that arrived just before counts.
            if !held.is_empty()
                || tx.capacity() <= MODERATION_RESERVE
                || tx
                    .try_send((
                        Timestamp::now(),
                        Job::Store(Box::new(message.clone()), ask(), first),
                    ))
                    .is_err()
            {
                drop(held);
                self.record_missed_write(Lost::Message);
            }
        }
        (self.publish)(message, source, first);
        // The chat bot greets on the mark, so one that came early is said again, after its message.
        if let Some(id) = early {
            (self.publish_first)(&id);
        }
        drop(firsts);
    }

    /// The message with Twitch message ID `id` is its sender's first in the channel. It may come before or after
    /// the message itself; a mark for a message never seen is forgotten after a while.
    pub fn first_chat(&self, id: String) {
        // Held while publishing and queueing, as in `receive`, so the mark never overtakes its message.
        let mut firsts = self.firsts.lock().unwrap();
        let shown = firsts.shown.iter().position(|(m, _)| *m == id);
        if self.stopping.load(Ordering::Relaxed) {
            if shown.is_some_and(|i| !firsts.shown[i].1) {
                self.record_missed_write(Lost::FirstMark);
            }
            return;
        }
        if let Some(i) = shown {
            // Marked once: a second mark would greet the sender again.
            if std::mem::replace(&mut firsts.shown[i].1, true) {
                return;
            }
            (self.publish_first)(&id);
            if let Some((tx, _)) = &self.storage
                && (tx.capacity() <= MODERATION_RESERVE
                    || tx.try_send((Timestamp::now(), Job::First(id))).is_err())
            {
                self.record_missed_write(Lost::FirstMark);
            }
        } else if !firsts.early.contains(&id) {
            if firsts.early.len() == EARLY_MARKS {
                firsts.early.pop_front();
            }
            firsts.early.push_back(id);
        }
    }

    fn record_missed_write(&self, lost: Lost) {
        if self.storage.is_none() {
            return;
        }
        self.write_state.add_to_gap(lost);
        if self.missed_writes.fetch_add(1, Ordering::Relaxed) == 0 {
            tracing::error!("some chat could not be saved; recording it as a gap");
        }
        self.write_state.changes.send_replace(());
    }

    pub fn missed_writes(&self) -> u64 {
        self.missed_writes.load(Ordering::Relaxed)
    }

    pub fn write_delayed(&self) -> bool {
        self.write_state.delayed.load(Ordering::Relaxed)
    }

    /// Waits until this run is marked in the database. Chat received before that would leave no trace if the program
    /// were killed, so the caller connects to Twitch after it. Pending for as long as the database cannot be written.
    pub async fn ready(&self) {
        if self.storage.is_some() {
            let _ = self
                .write_state
                .begun
                .subscribe()
                .wait_for(|begun| *begun)
                .await;
        }
    }

    /// What was missed and is not yet in the database (it is saved with the next write).
    pub(crate) fn unsaved_gap(&self) -> Option<Gap> {
        self.write_state.unsaved_gap()
    }

    /// Ticks whenever [`Self::write_delayed`] or [`Self::missed_writes`] changes.
    pub fn write_changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.write_state.changes.subscribe()
    }

    /// A moderator took chat down in `channel` (the broadcaster's user ID): overlays and the admin window drop it,
    /// and the stored text is cleared, whether or not the module is enabled.
    pub async fn remove(&self, channel: String, removal: ChatRemoval) {
        // Asked before waiting too: a drain holds the lock until it is done.
        if self.stopping.load(Ordering::Relaxed) {
            return self.record_missed_write(Lost::Removal);
        }
        let _moderation = self.moderation.lock().await;
        if self.stopping.load(Ordering::Relaxed) {
            return self.record_missed_write(Lost::Removal);
        }
        let since = match removal {
            ChatRemoval::Message { .. } => None,
            ChatRemoval::User { .. } | ChatRemoval::All => Some(Timestamp::now() - CLEAR_REACH),
        };
        let removal = Removal {
            channel,
            removal,
            since,
        };
        (self.publish_removal)(&removal);
        let Some((tx, _)) = &self.storage else {
            return;
        };
        // Never waits for room, so the Twitch connection that delivered it keeps reading while storage is behind.
        let job = (Timestamp::now(), Job::Remove(removal));
        let mut held = self.write_state.held.lock().unwrap();
        if held.is_empty() {
            match tx.try_send(job) {
                Ok(()) => return,
                Err(TrySendError::Full(job)) => held.push_back(job),
                Err(TrySendError::Closed(_)) => {
                    drop(held);
                    return self.record_missed_write(Lost::Removal);
                }
            }
        } else {
            held.push_back(job);
        }
        drop(held);
        self.write_state.held_ready.notify_one();
    }

    /// Stops taking chat updates (what still arrives is recorded as a gap) and waits up to `within` for all accepted
    /// writes to finish and the run to end; `false` when some are still pending (a database that keeps failing is
    /// retried forever) or the worker is gone.
    pub async fn drain(&self, within: Duration) -> bool {
        tokio::time::timeout(within, async {
            let _moderation = self.moderation.lock().await;
            {
                let _firsts = self.firsts.lock().unwrap();
                self.stopping.store(true, Ordering::Relaxed);
            }
            let Some((tx, _)) = &self.storage else {
                return true;
            };
            let (done, drained) = oneshot::channel();
            let job = (Timestamp::now(), Job::Drained(done));
            // Behind the removals held back, which must be written before the run ends.
            let job = {
                let mut held = self.write_state.held.lock().unwrap();
                if held.is_empty() {
                    Some(job)
                } else {
                    held.push_back(job);
                    None
                }
            };
            let queued = match job {
                Some(job) => tx.send(job).await.is_ok(),
                None => {
                    self.write_state.held_ready.notify_one();
                    // A worker that is gone never takes it; give up now instead of at `within`.
                    !tx.is_closed()
                }
            };
            queued && drained.await.is_ok()
        })
        .await
        .unwrap_or(false)
    }
}

/// The next job for the worker: the queue's first, or once the queue is empty, the oldest one held back.
async fn next_job(
    rx: &mut mpsc::Receiver<(Timestamp, Job)>,
    state: &WriteState,
) -> Option<(Timestamp, Job)> {
    loop {
        if let Ok(job) = rx.try_recv() {
            return Some(job);
        }
        if let Some(job) = state.held.lock().unwrap().pop_front() {
            return Some(job);
        }
        tokio::select! {
            job = rx.recv() => return job,
            () = state.held_ready.notified() => {}
        }
    }
}

async fn flush<R: ChatRepository>(repo: &R, batch: &mut Vec<ToStore>, state: &WriteState) {
    if batch.is_empty() {
        return;
    }
    let messages = &*batch;
    retry(state, "chat messages not stored", || repo.store(messages)).await;
    batch.clear();
}

/// Runs `write` until it succeeds, with a capped backoff in between, so a database that is
/// briefly locked or failing loses nothing; the jobs behind it wait and keep their order.
async fn retry<T, F: Future<Output = Result<T, RepositoryError>>>(
    delayed: &WriteState,
    what: &str,
    mut write: impl FnMut() -> F,
) {
    let mut wait = FIRST_RETRY;
    loop {
        match write().await {
            Ok(_) => {
                delayed.set_delayed(false);
                return;
            }
            Err(e) => {
                delayed.set_delayed(true);
                tracing::error!(error = %e, retry_in = ?wait, "{what}; trying again");
                tokio::time::sleep(wait).await;
                wait = (wait * 2).min(MAX_RETRY);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    };

    type Hook = Box<dyn FnMut() + Send>;

    /// Records what reaches storage, in order; the first `fail` writes fail.
    #[derive(Clone, Default)]
    struct FakeRepo {
        fail: Arc<AtomicU32>,
        log: Arc<Mutex<Vec<String>>>,
        fail_begin: Arc<AtomicU32>,
        /// The messages of each saved gap, and `None` for the end of the run, in order.
        ending: Arc<Mutex<Vec<Option<u64>>>>,
        fail_gaps: Arc<AtomicBool>,
        /// Runs inside every write that ends the run or saves a gap: something arrives during each.
        during_ending: Arc<Mutex<Option<Hook>>>,
    }

    impl FakeRepo {
        /// A write of a gap or of the end of the run.
        fn end_write(&self, gap: Option<Gap>, ends: bool) -> Result<(), RepositoryError> {
            if gap.is_some() && self.fail_gaps.load(Ordering::SeqCst) {
                return Err(RepositoryError("locked".into()));
            }
            let mut ending = self.ending.lock().unwrap();
            ending.extend(gap.map(|g| Some(g.messages)));
            if ends {
                ending.push(None);
            }
            drop(ending);
            if let Some(during) = self.during_ending.lock().unwrap().as_mut() {
                during();
            }
            Ok(())
        }

        fn write(&self, what: String) -> Result<(), RepositoryError> {
            let failing = self
                .fail
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                .is_ok();
            if failing {
                return Err(RepositoryError("locked".into()));
            }
            self.log.lock().unwrap().push(what);
            Ok(())
        }
    }

    impl ChatRepository for FakeRepo {
        async fn begin_run(&self, _: Timestamp) -> Result<(), RepositoryError> {
            match self
                .fail_begin
                .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            {
                Ok(_) => Err(RepositoryError("locked".into())),
                Err(_) => Ok(()),
            }
        }
        async fn checkpoint(&self, gap: Option<Gap>, _: Timestamp) -> Result<(), RepositoryError> {
            match gap {
                Some(_) => self.end_write(gap, false),
                None => Ok(()),
            }
        }
        async fn finish_run(&self, gap: Option<Gap>) -> Result<(), RepositoryError> {
            self.end_write(gap, true)
        }
        async fn store(&self, messages: &[ToStore]) -> Result<(), RepositoryError> {
            let ids: Vec<&str> = messages.iter().map(|(m, ..)| m.id.as_str()).collect();
            self.write(format!("store {}", ids.join(",")))
        }
        async fn remove(&self, removal: &Removal) -> Result<u64, RepositoryError> {
            self.write(format!("remove {:?}", removal.removal))
                .map(|_| 0)
        }
        async fn mark_first(&self, id: &str) -> Result<(), RepositoryError> {
            self.write(format!("first {id}"))
        }
    }

    fn message(id: &str) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            broadcaster_id: "42".into(),
            user_id: "7".into(),
            user_login: "u7".into(),
            user_name: "U7".into(),
            color: None,
            text: "hi".into(),
            fragments: Vec::new(),
            badges: Vec::new(),
            highlighted: false,
            bits: 0,
            reply: None,
            twitch_badges: Vec::new(),
            shared_from: None,
            sent_at: "2026-11-20T10:00:00Z".into(),
        }
    }

    fn modules() -> (tempfile::TempDir, Arc<Modules>) {
        let tmp = tempfile::tempdir().unwrap();
        let modules = Arc::new(Modules::load(tmp.path().to_path_buf()));
        (tmp, modules)
    }

    async fn wait_for(log: &Mutex<Vec<String>>, n: usize) -> Vec<String> {
        for _ in 0..1000 {
            if log.lock().unwrap().len() >= n {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        log.lock().unwrap().clone()
    }

    #[tokio::test(start_paused = true)]
    async fn a_write_that_fails_for_a_while_is_tried_again_in_order() {
        let (_tmp, modules) = modules();
        let repo = FakeRepo::default();
        repo.fail.store(2, Ordering::SeqCst);
        let chat = ChatService::with_publisher(modules, |_, _, _| {}, |_| {}, |_| {})
            .storing(repo.clone(), Arc::new(|| Box::pin(async { None })));
        chat.receive(message("m1"), Source::Twitch);
        tokio::time::sleep(Duration::from_millis(1)).await;
        chat.remove("42".into(), ChatRemoval::Message { id: "m1".into() })
            .await;
        assert_eq!(
            wait_for(&repo.log, 2).await,
            ["store m1", "remove Message { id: \"m1\" }"],
            "nothing lost and the removal still comes after the message"
        );
    }

    #[test]
    fn a_first_chat_mark_is_said_once_after_its_message_whichever_arrives_first() {
        let (_tmp, modules) = modules();
        let published = Arc::new(Mutex::new(Vec::new()));
        let (on_message, on_first) = (published.clone(), published.clone());
        let chat = ChatService::with_publisher(
            modules,
            move |m, _, first| {
                on_message
                    .lock()
                    .unwrap()
                    .push(format!("message {} {first}", m.id))
            },
            |_| {},
            move |id| on_first.lock().unwrap().push(format!("first {id}")),
        );
        chat.first_chat("early".into());
        chat.receive(message("early"), Source::Twitch);
        chat.first_chat("early".into());
        chat.receive(message("late"), Source::Twitch);
        chat.first_chat("late".into());
        chat.first_chat("late".into());

        assert_eq!(
            *published.lock().unwrap(),
            [
                "message early true",
                "first early",
                "message late false",
                "first late"
            ]
        );
    }

    #[test]
    fn a_partner_channels_shared_message_is_shown_but_never_a_first_chat() {
        let (_tmp, modules) = modules();
        let published = Arc::new(Mutex::new(Vec::new()));
        let (on_message, on_first) = (published.clone(), published.clone());
        let chat = ChatService::with_publisher(
            modules,
            move |m, _, first| {
                on_message
                    .lock()
                    .unwrap()
                    .push(format!("message {} {first}", m.id))
            },
            |_| {},
            move |id| on_first.lock().unwrap().push(format!("first {id}")),
        );
        let shared = |id: &str| ChatMessage {
            shared_from: Some(toolkit_core::events::SharedChannel {
                user_id: "99".into(),
                login: "partner".into(),
                name: "Partner".into(),
            }),
            ..message(id)
        };
        chat.first_chat("early".into());
        chat.receive(shared("early"), Source::Twitch);
        chat.receive(shared("late"), Source::Twitch);
        chat.first_chat("late".into());

        assert_eq!(
            *published.lock().unwrap(),
            ["message early false", "message late false"]
        );
    }

    #[tokio::test]
    async fn a_first_chat_mark_arriving_while_its_message_is_published_never_overtakes_it() {
        let (_tmp, modules) = modules();
        let repo = FakeRepo::default();
        let published = Arc::new(Mutex::new(Vec::new()));
        let (on_message, on_first) = (published.clone(), published.clone());
        let chat: Arc<OnceLock<Arc<ChatService>>> = Arc::default();
        let mark = chat.clone();
        // The session question runs between taking the message in and publishing it: the mark arrives right there,
        // from another thread, and gets a moment to overtake.
        let ask: SessionAsk = Arc::new(move || {
            let chat = mark.get().unwrap().clone();
            let (done_tx, done) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                chat.first_chat("m1".into());
                let _ = done_tx.send(());
            });
            let _ = done.recv_timeout(Duration::from_millis(100));
            Box::pin(async { None })
        });
        let service = ChatService::with_publisher(
            modules,
            move |m, _, _| on_message.lock().unwrap().push(format!("message {}", m.id)),
            |_| {},
            move |id| on_first.lock().unwrap().push(format!("first {id}")),
        )
        .storing(repo.clone(), ask);
        let _ = chat.set(Arc::new(service));
        chat.get().unwrap().receive(message("m1"), Source::Twitch);

        assert_eq!(
            wait_for(&repo.log, 2).await,
            ["store m1", "first m1"],
            "stored before it is marked"
        );
        assert_eq!(*published.lock().unwrap(), ["message m1", "first m1"]);
    }

    #[tokio::test(start_paused = true)]
    async fn storage_backlog_is_bounded_and_reserves_space_for_moderation() {
        let (_tmp, modules) = modules();
        let repo = FakeRepo::default();
        repo.fail.store(u32::MAX, Ordering::SeqCst);
        let chat = Arc::new(
            ChatService::with_publisher(modules, |_, _, _| {}, |_| {}, |_| {})
                .storing(repo.clone(), Arc::new(|| Box::pin(async { None }))),
        );
        chat.receive(message("blocked"), Source::Twitch);
        tokio::time::sleep(BATCH_WINDOW + Duration::from_millis(1)).await;
        assert!(chat.write_delayed());
        for _ in 0..STORAGE_CAPACITY {
            chat.receive(message("m"), Source::Twitch);
        }
        assert_eq!(chat.missed_writes(), MODERATION_RESERVE as u64);
        for _ in 0..MODERATION_RESERVE {
            chat.remove("42".into(), ChatRemoval::All).await;
        }
        assert_eq!(chat.missed_writes(), MODERATION_RESERVE as u64);
        // The queue is full: the next removal is held back instead of waiting for room, and a message after it is
        // not queued ahead of it.
        tokio::time::timeout(
            Duration::from_millis(1),
            chat.remove("42".into(), ChatRemoval::All),
        )
        .await
        .expect("a removal never waits for room");
        chat.receive(message("after"), Source::Twitch);
        assert_eq!(chat.missed_writes(), MODERATION_RESERVE as u64 + 1);
        let shutdown = tokio::spawn({
            let chat = chat.clone();
            async move { chat.drain(Duration::from_secs(3600)).await }
        });
        tokio::task::yield_now().await;
        assert!(!shutdown.is_finished());
        repo.fail.store(0, Ordering::SeqCst);
        assert!(shutdown.await.unwrap());
        assert_eq!(chat.missed_writes(), MODERATION_RESERVE as u64 + 1);
        let log = repo.log.lock().unwrap().clone();
        assert_eq!(
            log.iter().filter(|entry| *entry == "remove All").count(),
            MODERATION_RESERVE + 1,
            "the held removal is written before the run ends"
        );
        let first_removal = log.iter().position(|e| e.starts_with("remove")).unwrap();
        assert!(
            log[first_removal..].iter().all(|e| e == "remove All"),
            "every removal comes after the messages queued before it: {log:?}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_held_removal_follows_the_stored_messages_and_chat_is_queued_again_after_it() {
        let (_tmp, modules) = modules();
        let repo = FakeRepo::default();
        repo.fail.store(u32::MAX, Ordering::SeqCst);
        let chat = Arc::new(
            ChatService::with_publisher(modules, |_, _, _| {}, |_| {}, |_| {})
                .storing(repo.clone(), Arc::new(|| Box::pin(async { None }))),
        );
        chat.receive(message("blocked"), Source::Twitch);
        tokio::time::sleep(BATCH_WINDOW + Duration::from_millis(1)).await;
        chat.receive(message("target"), Source::Twitch);
        for _ in 1..STORAGE_CAPACITY - MODERATION_RESERVE {
            chat.receive(message("m"), Source::Twitch);
        }
        for _ in 0..MODERATION_RESERVE {
            chat.remove("42".into(), ChatRemoval::Message { id: "m".into() })
                .await;
        }
        assert_eq!(chat.missed_writes(), 0, "the queue is exactly full");
        chat.remove(
            "42".into(),
            ChatRemoval::Message {
                id: "target".into(),
            },
        )
        .await;
        chat.receive(message("late"), Source::Twitch);
        assert_eq!(
            chat.missed_writes(),
            1,
            "a message behind a held removal is a gap"
        );
        // While the queue empties, chat keeps arriving with every saved gap: none of it may go ahead of the held
        // removal, even once the queue has room again.
        *repo.during_ending.lock().unwrap() = Some(Box::new({
            let chat = chat.clone();
            move || chat.receive(message("mid"), Source::Twitch)
        }));

        repo.fail.store(0, Ordering::SeqCst);
        let held = "remove Message { id: \"target\" }";
        for _ in 0..1000 {
            if repo.log.lock().unwrap().iter().any(|e| e == held) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(chat.drain(Duration::from_secs(3600)).await);
        let log = repo.log.lock().unwrap().clone();
        let stored = |id: &str| {
            log.iter()
                .position(|e| e.starts_with("store") && e.split([' ', ',']).any(|i| i == id))
        };
        let removed = log
            .iter()
            .position(|e| e == held)
            .expect("the held removal is written");
        assert!(
            stored("target").expect("the target is stored") < removed,
            "cleared only after it is stored"
        );
        assert!(
            stored("mid").expect("chat is queued again after it") > removed,
            "no chat goes ahead of the held removal"
        );
        assert_eq!(stored("late"), None);
    }

    #[tokio::test(start_paused = true)]
    async fn draining_gives_up_when_the_database_keeps_failing() {
        let (_tmp, modules) = modules();
        let repo = FakeRepo::default();
        repo.fail.store(u32::MAX, Ordering::SeqCst);
        let chat = ChatService::with_publisher(modules, |_, _, _| {}, |_| {}, |_| {})
            .storing(repo, Arc::new(|| Box::pin(async { None })));
        chat.receive(message("stuck"), Source::Twitch);
        assert!(
            !chat.drain(Duration::from_secs(10)).await,
            "quitting still quits"
        );
    }

    #[tokio::test]
    async fn a_viewer_or_whole_chat_removal_reaches_back_a_day_and_one_message_any_age() {
        let (_tmp, modules) = modules();
        let removals = Arc::new(Mutex::new(Vec::new()));
        let seen = removals.clone();
        let chat = ChatService::with_publisher(
            modules,
            |_, _, _| {},
            move |r: &Removal| seen.lock().unwrap().push(r.clone()),
            |_| {},
        );
        chat.remove("42".into(), ChatRemoval::Message { id: "m1".into() })
            .await;
        chat.remove("42".into(), ChatRemoval::All).await;
        let removals = removals.lock().unwrap();
        assert_eq!(removals[0].since, None);
        assert_eq!(removals[1].channel, "42");
        let reach = Timestamp::now() - removals[1].since.unwrap();
        assert!(
            reach >= CLEAR_REACH && reach < CLEAR_REACH + SignedDuration::from_secs(5),
            "{reach}"
        );
    }

    #[tokio::test]
    async fn chat_that_keeps_arriving_never_holds_up_the_end_of_the_run() {
        let (_tmp, modules) = modules();
        let repo = FakeRepo::default();
        let chat = Arc::new(
            ChatService::with_publisher(modules, |_, _, _| {}, |_| {}, |_| {})
                .storing(repo.clone(), Arc::new(|| Box::pin(async { None }))),
        );
        let late = chat.clone();
        *repo.during_ending.lock().unwrap() = Some(Box::new(move || {
            late.receive(message("late"), Source::Twitch);
        }));
        assert!(chat.drain(Duration::from_secs(5)).await);
        // The end, then what arrived during it, once; what arrived during that is only counted.
        assert_eq!(*repo.ending.lock().unwrap(), [None, Some(1)]);
        assert_eq!(chat.missed_writes(), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn ready_waits_until_the_run_is_marked() {
        let (_tmp, modules) = modules();
        let repo = FakeRepo::default();
        repo.fail_begin.store(2, Ordering::SeqCst);
        let chat = ChatService::with_publisher(modules, |_, _, _| {}, |_| {}, |_| {})
            .storing(repo.clone(), Arc::new(|| Box::pin(async { None })));
        let early = tokio::time::timeout(Duration::from_millis(100), chat.ready()).await;
        assert!(early.is_err(), "the mark is not written yet");
        tokio::time::timeout(Duration::from_secs(10), chat.ready())
            .await
            .unwrap();
        assert_eq!(repo.fail_begin.load(Ordering::SeqCst), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn the_run_is_not_ended_while_a_gap_cannot_be_saved() {
        let (_tmp, modules) = modules();
        let repo = FakeRepo::default();
        repo.fail_begin.store(u32::MAX, Ordering::SeqCst);
        repo.fail_gaps.store(true, Ordering::SeqCst);
        let chat = Arc::new(
            ChatService::with_publisher(modules, |_, _, _| {}, |_| {}, |_| {})
                .storing(repo.clone(), Arc::new(|| Box::pin(async { None }))),
        );
        let draining = tokio::spawn({
            let chat = chat.clone();
            async move { chat.drain(Duration::from_secs(60)).await }
        });
        tokio::task::yield_now().await;
        chat.receive(message("late"), Source::Twitch);
        repo.fail_begin.store(0, Ordering::SeqCst);
        assert!(!draining.await.unwrap());
        assert!(repo.ending.lock().unwrap().is_empty(), "the mark stays");
    }

    #[tokio::test]
    async fn past_the_end_of_the_run_a_gap_that_cannot_be_saved_does_not_hold_up_the_quit() {
        let (_tmp, modules) = modules();
        let repo = FakeRepo::default();
        let chat = Arc::new(
            ChatService::with_publisher(modules, |_, _, _| {}, |_| {}, |_| {})
                .storing(repo.clone(), Arc::new(|| Box::pin(async { None }))),
        );
        let (late, fail) = (chat.clone(), repo.fail_gaps.clone());
        *repo.during_ending.lock().unwrap() = Some(Box::new(move || {
            fail.store(true, Ordering::SeqCst);
            late.receive(message("late"), Source::Twitch);
        }));
        assert!(chat.drain(Duration::from_secs(5)).await);
        assert_eq!(*repo.ending.lock().unwrap(), [None]);
        assert_eq!(chat.missed_writes(), 1, "still counted");
    }
}
