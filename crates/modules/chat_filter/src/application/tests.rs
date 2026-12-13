use std::collections::VecDeque;

use toolkit_core::events::{ChatBadge, Fragment};

use super::*;

#[derive(Default)]
struct Twitch {
    deleted: Mutex<Vec<String>>,
    /// Errors to answer with first.
    fail: Mutex<VecDeque<ModerationError>>,
    no_scope: bool,
}

impl Moderation for Arc<Twitch> {
    fn exempt_ids(&self) -> Vec<String> {
        vec!["bot".into()]
    }
    fn can_delete(&self) -> bool {
        !self.no_scope
    }
    fn delete(&self, message_id: String) -> BoxFuture<Result<(), ModerationError>> {
        self.deleted.lock().unwrap().push(message_id);
        let answer = self.fail.lock().unwrap().pop_front().map_or(Ok(()), Err);
        Box::pin(async move { answer })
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

/// A filter with the link rule on and the module switched on.
fn filter(dir: &tempfile::TempDir, twitch: Arc<Twitch>) -> Arc<ChatFilter> {
    let modules = Arc::new(Modules::load(dir.path().to_path_buf()));
    modules.set_enabled(modules::CHAT_FILTER, true).unwrap();
    let filter = ChatFilter::start(dir.path().to_path_buf(), modules, Arc::new(twitch));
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
