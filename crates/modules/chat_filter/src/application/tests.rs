use std::collections::{HashMap, VecDeque};

use toolkit_core::{
    events::{ChatBadge, Fragment},
    settings::ChatFilterAction,
};

use super::*;

#[derive(Default)]
struct Twitch {
    deleted: Mutex<Vec<String>>,
    /// Every call in order: deletes by message ID, the rest by viewer.
    calls: Mutex<Vec<String>>,
    /// Errors to answer with first.
    fail: Mutex<VecDeque<ModerationError>>,
    no_scope: bool,
    /// What `banned` answers.
    current: Mutex<Option<Ban>>,
    /// The groups `group_ids` answers by viewer; `None` when they can't be read.
    groups: Mutex<Option<HashMap<String, Vec<String>>>>,
}

fn placed(created_at: &str, ends_at: Option<&str>) -> Ban {
    Ban {
        created_at: created_at.into(),
        ends_at: ends_at.map(Into::into),
    }
}

impl Twitch {
    fn call<T: Send + 'static>(
        &self,
        call: String,
        ok: T,
    ) -> BoxFuture<Result<T, ModerationError>> {
        self.calls.lock().unwrap().push(call);
        let answer = self.fail.lock().unwrap().pop_front().map_or(Ok(ok), Err);
        Box::pin(async move { answer })
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Moderation for Arc<Twitch> {
    fn exempt_ids(&self) -> Vec<String> {
        vec!["bot".into()]
    }
    fn can_delete(&self) -> bool {
        !self.no_scope
    }
    fn can_ban(&self) -> bool {
        !self.no_scope
    }
    fn group_ids(&self, user_id: String) -> BoxFuture<Result<Vec<String>, String>> {
        let of = self.groups.lock().unwrap();
        let answer = of
            .as_ref()
            .map(|of| of.get(&user_id).cloned().unwrap_or_default())
            .ok_or_else(|| "unreadable".into());
        Box::pin(async move { answer })
    }
    fn delete(&self, message_id: String) -> BoxFuture<Result<(), ModerationError>> {
        self.deleted.lock().unwrap().push(message_id.clone());
        self.call(format!("delete {message_id}"), ())
    }
    fn ban(
        &self,
        user_id: String,
        seconds: Option<u32>,
    ) -> BoxFuture<Result<Ban, ModerationError>> {
        let call = match seconds {
            Some(seconds) => format!("timeout {user_id} {seconds}"),
            None => format!("ban {user_id}"),
        };
        self.call(call, placed("2026-12-13T10:00:00Z", None))
    }
    fn banned(&self, user_id: String) -> BoxFuture<Result<Option<Ban>, ModerationError>> {
        let current = self.current.lock().unwrap().clone();
        self.call(format!("banned {user_id}"), current)
    }
    fn unban(&self, user_id: String) -> BoxFuture<Result<(), ModerationError>> {
        self.call(format!("unban {user_id}"), ())
    }
}

#[derive(Default)]
struct Kept(
    Mutex<Vec<Action>>,
    /// Writes to fail first.
    std::sync::atomic::AtomicU32,
);

impl Kept {
    /// `action message outcome`, oldest first.
    fn lines(&self) -> Vec<String> {
        let line = |a: &Action| {
            let outcome = if a.failed { "failed" } else { "done" };
            format!("{} {} {outcome}", a.action, a.message)
        };
        self.0.lock().unwrap().iter().map(line).collect()
    }
}

impl Records for Arc<Kept> {
    fn add(&self, mut action: Action) -> BoxFuture<Result<(), StorageError>> {
        use std::sync::atomic::Ordering::SeqCst;
        if self
            .1
            .fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Box::pin(async { Err(StorageError) });
        }
        let mut kept = self.0.lock().unwrap();
        action.id = kept.len().to_string();
        kept.push(action);
        Box::pin(async { Ok(()) })
    }
    fn get(&self, id: String) -> BoxFuture<Result<Option<Action>, StorageError>> {
        let found = self.0.lock().unwrap().iter().find(|a| a.id == id).cloned();
        Box::pin(async move { Ok(found) })
    }
    fn latest(&self, limit: u32) -> BoxFuture<Result<Vec<Action>, StorageError>> {
        let latest = self
            .0
            .lock()
            .unwrap()
            .iter()
            .rev()
            .take(limit as usize)
            .cloned()
            .collect();
        Box::pin(async move { Ok(latest) })
    }
    fn done_since(&self, since: Timestamp) -> BoxFuture<Result<u32, StorageError>> {
        let kept = self.0.lock().unwrap();
        let count = kept.iter().filter(|a| !a.failed && a.at >= since).count() as u32;
        Box::pin(async move { Ok(count) })
    }
    fn set_undone(&self, id: String) -> BoxFuture<Result<(), StorageError>> {
        for action in self.0.lock().unwrap().iter_mut().filter(|a| a.id == id) {
            action.undone = true;
        }
        Box::pin(async { Ok(()) })
    }
}

fn message(id: &str, user_id: &str, text: &str) -> ChatMessage {
    ChatMessage {
        id: id.into(),
        broadcaster_id: "42".into(),
        user_id: user_id.into(),
        user_login: "viewer".into(),
        user_name: "Viewer".into(),
        color: None,
        text: text.into(),
        fragments: vec![Fragment::Text(text.into())],
        badges: vec![],
        highlighted: false,
        bits: 0,
        reply: None,
        twitch_badges: Vec::new(),
        shared_from: None,
        sent_at: "2026-12-13T10:00:00Z".into(),
    }
}

fn filter(dir: &tempfile::TempDir, twitch: Arc<Twitch>) -> Arc<ChatFilter> {
    keeping(dir, twitch, Arc::default())
}

/// A filter with the link rule on and the module switched on.
fn keeping(dir: &tempfile::TempDir, twitch: Arc<Twitch>, kept: Arc<Kept>) -> Arc<ChatFilter> {
    let modules = Arc::new(Modules::load(dir.path().to_path_buf()));
    modules.set_enabled(modules::CHAT_FILTER, true).unwrap();
    let filter = ChatFilter::start(
        dir.path().to_path_buf(),
        modules,
        Arc::new(twitch),
        Arc::new(kept),
        Box::new(|| {}),
    );
    let mut settings = filter.settings();
    settings.links.enabled = true;
    filter.set_settings(settings).unwrap();
    filter
}

/// Lets the worker finish; the paused clock jumps over its waits.
async fn settle() {
    tokio::time::sleep(Duration::from_secs(600)).await;
}

#[tokio::test(start_paused = true)]
async fn only_a_real_message_of_a_viewer_who_is_not_exempt_is_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let twitch = Arc::new(Twitch::default());
    let filter = filter(&dir, twitch.clone());
    filter.receive_chat(&message("clean", "7", "hello"), Source::Twitch);
    filter.receive_chat(&message("sim", "7", "abc.com"), Source::Simulation);
    filter.receive_chat(&message("broadcaster", "42", "abc.com"), Source::Twitch);
    filter.receive_chat(&message("bot", "bot", "abc.com"), Source::Twitch);
    let mut shared = message("shared", "7", "abc.com");
    shared.shared_from = Some(toolkit_core::events::SharedChannel {
        user_id: "99".into(),
        login: "partner".into(),
        name: "Partner".into(),
    });
    filter.receive_chat(&shared, Source::Twitch);
    let mut moderator = message("mod", "8", "abc.com");
    moderator.badges = vec![ChatBadge::Moderator];
    filter.receive_chat(&moderator, Source::Twitch);
    filter.receive_chat(&message("link", "7", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(*twitch.deleted.lock().unwrap(), ["link"]);

    filter
        .modules
        .set_enabled(modules::CHAT_FILTER, false)
        .unwrap();
    filter.receive_chat(&message("off", "7", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(*twitch.deleted.lock().unwrap(), ["link"]);
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_is_waited_out_and_a_refusal_is_not_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let twitch = Arc::new(Twitch::default());
    twitch.fail.lock().unwrap().extend([
        ModerationError::RateLimited(Some(Duration::from_secs(30))),
        ModerationError::RateLimited(None),
    ]);
    let filter = filter(&dir, twitch.clone());
    filter.receive_chat(&message("a", "7", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(*twitch.deleted.lock().unwrap(), ["a", "a", "a"]);

    twitch.deleted.lock().unwrap().clear();
    twitch
        .fail
        .lock()
        .unwrap()
        .push_back(ModerationError::Refused("403".into()));
    filter.receive_chat(&message("b", "7", "abc.com"), Source::Twitch);
    filter.receive_chat(&message("c", "7", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(*twitch.deleted.lock().unwrap(), ["b", "c"]);
}

#[tokio::test(start_paused = true)]
async fn nothing_is_sent_without_the_permission() {
    let dir = tempfile::tempdir().unwrap();
    let twitch = Arc::new(Twitch {
        no_scope: true,
        ..Default::default()
    });
    let filter = filter(&dir, twitch.clone());
    filter.receive_chat(&message("a", "7", "abc.com"), Source::Twitch);
    settle().await;
    assert!(twitch.deleted.lock().unwrap().is_empty());
}

fn set(filter: &ChatFilter, change: impl FnOnce(&mut ChatFilterSettings)) {
    let mut settings = filter.settings();
    change(&mut settings);
    filter.set_settings(settings).unwrap();
}

#[tokio::test(start_paused = true)]
async fn timeouts_and_bans_go_first_and_clear_the_viewers_waiting_deletes() {
    let dir = tempfile::tempdir().unwrap();
    let twitch = Arc::new(Twitch::default());
    let kept = Arc::new(Kept::default());
    let filter = keeping(&dir, twitch.clone(), kept.clone());
    set(&filter, |s| {
        s.terms.enabled = true;
        s.terms.action = ChatFilterAction::Ban;
        s.blocked_terms = vec!["banme".into()];
        s.chars.enabled = true;
    });
    // All queued before the worker gets to run.
    filter.receive_chat(&message("a", "7", "abc.com"), Source::Twitch);
    filter.receive_chat(&message("b", "8", "abc.com"), Source::Twitch);
    filter.receive_chat(&message("c", "7", "aaaaaaaaaaaaaaaa"), Source::Twitch);
    // Delete and ban at once: only the ban.
    filter.receive_chat(&message("d", "9", "banme abc.com"), Source::Twitch);
    // Already on the way: nothing more.
    filter.receive_chat(&message("e", "9", "banme"), Source::Twitch);
    settle().await;
    assert_eq!(twitch.calls(), ["timeout 7 30", "ban 9", "delete b"]);
    assert_eq!(
        kept.lines(),
        [
            "timeout aaaaaaaaaaaaaaaa done",
            "ban banme abc.com done",
            "delete abc.com done"
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_viewer_just_timed_out_is_left_alone_until_it_settles() {
    let dir = tempfile::tempdir().unwrap();
    let twitch = Arc::new(Twitch::default());
    let filter = filter(&dir, twitch.clone());
    set(&filter, |s| s.links.action = ChatFilterAction::Timeout);
    filter.receive_chat(&message("a", "7", "abc.com"), Source::Twitch);
    tokio::time::sleep(Duration::from_secs(5)).await;
    filter.receive_chat(&message("b", "7", "abc.com"), Source::Twitch);
    tokio::time::sleep(Duration::from_secs(6)).await;
    filter.receive_chat(&message("c", "7", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(twitch.calls(), ["timeout 7 600", "timeout 7 600"]);
}

#[tokio::test(start_paused = true)]
async fn what_fails_is_recorded_as_failed_and_can_be_tried_on_the_next_message() {
    let dir = tempfile::tempdir().unwrap();
    let twitch = Arc::new(Twitch::default());
    twitch
        .fail
        .lock()
        .unwrap()
        .push_back(ModerationError::Refused("400".into()));
    let kept = Arc::new(Kept::default());
    let filter = keeping(&dir, twitch.clone(), kept.clone());
    set(&filter, |s| s.links.action = ChatFilterAction::Ban);
    filter.receive_chat(&message("a", "7", "abc.com"), Source::Twitch);
    settle().await;
    filter.receive_chat(&message("b", "7", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(kept.lines(), ["ban abc.com failed", "ban abc.com done"]);
    assert_eq!(filter.actions(Timestamp::UNIX_EPOCH).await.unwrap().1, 1);
}

#[tokio::test(start_paused = true)]
async fn only_the_timeout_or_ban_the_row_placed_is_lifted() {
    let dir = tempfile::tempdir().unwrap();
    let twitch = Arc::new(Twitch::default());
    let kept = Arc::new(Kept::default());
    let filter = keeping(&dir, twitch.clone(), kept.clone());
    filter.receive_chat(&message("a", "8", "abc.com"), Source::Twitch);
    set(&filter, |s| s.links.action = ChatFilterAction::Ban);
    filter.receive_chat(&message("b", "7", "abc.com"), Source::Twitch);
    settle().await;
    let id = |action: &str| {
        let kept = kept.0.lock().unwrap();
        kept.iter().find(|a| a.action == action).unwrap().id.clone()
    };
    assert_eq!(filter.undo("none".into()).await, Err(UndoError::NotFound));
    assert_eq!(filter.undo(id("delete")).await, Err(UndoError::NotUndoable));

    // Banned again since, by hand or by the filter.
    *twitch.current.lock().unwrap() = Some(placed("2026-12-13T11:00:00Z", None));
    assert_eq!(filter.undo(id("ban")).await, Err(UndoError::Newer));
    twitch.calls.lock().unwrap().clear();

    // The list writes the same moment differently.
    *twitch.current.lock().unwrap() = Some(placed("2026-12-13T10:00:00.000Z", None));
    assert_eq!(filter.undo(id("ban")).await, Ok(()));
    assert_eq!(twitch.calls(), ["banned 7", "unban 7"]);
    assert_eq!(filter.undo(id("ban")).await, Ok(()), "already undone");
    assert_eq!(twitch.calls().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_timeout_that_is_gone_counts_as_lifted() {
    let dir = tempfile::tempdir().unwrap();
    let twitch = Arc::new(Twitch::default());
    let kept = Arc::new(Kept::default());
    let filter = keeping(&dir, twitch.clone(), kept.clone());
    set(&filter, |s| s.links.action = ChatFilterAction::Timeout);
    filter.receive_chat(&message("a", "7", "abc.com"), Source::Twitch);
    settle().await;
    let id = kept.0.lock().unwrap()[0].id.clone();
    assert_eq!(filter.undo(id).await, Ok(()));
    assert_eq!(twitch.calls(), ["timeout 7 600", "banned 7"]);
    assert!(kept.0.lock().unwrap()[0].undone);
}

#[tokio::test(start_paused = true)]
async fn only_the_ticked_roles_and_groups_are_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let twitch = Arc::new(Twitch::default());
    let kept = Arc::new(Kept::default());
    let filter = keeping(&dir, twitch.clone(), kept.clone());
    *twitch.groups.lock().unwrap() = Some(HashMap::from([
        ("7".into(), vec!["friends".into()]),
        ("8".into(), vec!["others".into()]),
    ]));
    set(&filter, |s| {
        s.links.action = ChatFilterAction::Ban;
        s.exempt.groups = vec!["friends".into()];
        s.exempt.vips = false;
    });
    filter.receive_chat(&message("friend", "7", "abc.com"), Source::Twitch);
    let mut subscriber = message("subscriber", "5", "abc.com");
    subscriber.badges = vec![ChatBadge::Subscriber];
    filter.receive_chat(&subscriber, Source::Twitch);
    let mut vip = message("vip", "6", "abc.com");
    vip.badges = vec![ChatBadge::Vip];
    filter.receive_chat(&vip, Source::Twitch);
    filter.receive_chat(&message("other", "8", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(twitch.calls(), ["ban 6", "ban 8"]);
    assert_eq!(kept.lines().len(), 2, "nothing is recorded for the exempt");

    // Out of the group (or the group deleted): the same viewer is no longer left alone.
    *twitch.groups.lock().unwrap() = Some(HashMap::new());
    filter.receive_chat(&message("after", "7", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(twitch.calls().last().unwrap(), "ban 7");

    // Unreadable: nothing is done.
    *twitch.groups.lock().unwrap() = None;
    filter.receive_chat(&message("unknown", "9", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(twitch.calls().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn what_was_done_is_recorded_even_when_the_first_write_fails() {
    let dir = tempfile::tempdir().unwrap();
    let kept = Arc::new(Kept::default());
    kept.1.store(1, std::sync::atomic::Ordering::SeqCst);
    let filter = keeping(&dir, Arc::default(), kept.clone());
    filter.receive_chat(&message("a", "7", "abc.com"), Source::Twitch);
    settle().await;
    assert_eq!(kept.lines(), ["delete abc.com done"]);
}

#[tokio::test(start_paused = true)]
async fn a_record_that_cannot_be_written_never_holds_up_the_next_action() {
    let dir = tempfile::tempdir().unwrap();
    let kept = Arc::new(Kept::default());
    kept.1.store(u32::MAX, std::sync::atomic::Ordering::SeqCst);
    let twitch: Arc<Twitch> = Arc::default();
    let filter = keeping(&dir, twitch.clone(), kept);
    for (id, user) in [("a", "7"), ("b", "8"), ("c", "9")] {
        filter.receive_chat(&message(id, user, "abc.com"), Source::Twitch);
    }
    tokio::time::sleep(BETWEEN_CALLS * 4).await;
    assert_eq!(twitch.calls().len(), 3);
    assert_eq!(filter.failed_writes(), 0, "still trying");
    settle().await;
    assert_eq!(filter.failed_writes(), 3);
}
