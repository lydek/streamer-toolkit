use super::*;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering::SeqCst},
    time::Duration,
};
use toolkit_core::{commands::Declared, events::AlertKind, writes::RETRY_DELAYS};

/// One counter and the marathon in memory; adding a count and saving the marathon fail while `failing` is above 0,
/// each failure taking one off.
#[derive(Default)]
struct Flaky {
    value: Mutex<i64>,
    marathon: Mutex<Option<Marathon>>,
    failing: AtomicU32,
}

impl Flaky {
    fn fail(&self) -> Result<(), RepositoryError> {
        match self
            .failing
            .fetch_update(SeqCst, SeqCst, |left| left.checked_sub(1))
        {
            Ok(_) => Err(RepositoryError("database is locked".into())),
            Err(_) => Ok(()),
        }
    }
}

impl CounterRepository for Arc<Flaky> {
    async fn list(&self) -> Result<Vec<Counter>, RepositoryError> {
        Ok(vec![Counter {
            id: "c1".into(),
            name: "Deaths".into(),
            value: *self.value.lock().unwrap(),
            per_stream: false,
            reset_session: None,
        }])
    }
    async fn insert(&self, _: &Counter) -> Result<(), RepositoryError> {
        unreachable!()
    }
    async fn update(&self, _: &Counter) -> Result<bool, RepositoryError> {
        unreachable!()
    }
    async fn delete(&self, _: &str) -> Result<bool, RepositoryError> {
        unreachable!()
    }
    async fn add(&self, _: &str, delta: i64) -> Result<bool, RepositoryError> {
        self.fail()?;
        *self.value.lock().unwrap() += delta;
        Ok(true)
    }
    async fn reset(&self, _: &str) -> Result<bool, RepositoryError> {
        unreachable!()
    }
    async fn reset_for_session(&self, _: &str) -> Result<u64, RepositoryError> {
        unreachable!()
    }
    async fn viewer_counters(&self) -> Result<Vec<ViewerCounter>, RepositoryError> {
        unreachable!()
    }
    async fn insert_viewer_counter(&self, _: &ViewerCounter) -> Result<(), RepositoryError> {
        unreachable!()
    }
    async fn rename_viewer_counter(&self, _: &str, _: &str) -> Result<bool, RepositoryError> {
        unreachable!()
    }
    async fn delete_viewer_counter(&self, _: &str) -> Result<bool, RepositoryError> {
        unreachable!()
    }
    async fn add_for_viewer(&self, _: &str, _: &str, _: i64) -> Result<bool, RepositoryError> {
        unreachable!()
    }
    async fn viewer_counts(
        &self,
        _: &str,
        _: Option<u32>,
    ) -> Result<Vec<ViewerCount>, RepositoryError> {
        unreachable!()
    }
    async fn viewer_total(&self, _: &str) -> Result<i64, RepositoryError> {
        unreachable!()
    }
    async fn search_viewers(&self, _: &str) -> Result<Vec<ViewerCount>, RepositoryError> {
        unreachable!()
    }
    async fn viewer_known(&self, _: &str) -> Result<bool, RepositoryError> {
        unreachable!()
    }
    async fn load_marathon(&self) -> Result<Option<Marathon>, RepositoryError> {
        Ok(self.marathon.lock().unwrap().clone())
    }
    async fn save_marathon(&self, marathon: &Marathon) -> Result<(), RepositoryError> {
        self.fail()?;
        *self.marathon.lock().unwrap() = Some(marathon.clone());
        Ok(())
    }
}

/// Counter `c1` counts `!die` from everyone; a sub adds 5 marathon minutes.
async fn start(name: &str) -> (Arc<CounterService<Arc<Flaky>>>, Arc<Flaky>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("st-counter-retry-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let modules = Arc::new(Modules::load(dir.clone()));
    modules.set_enabled(modules::MARATHON, true).unwrap();
    let commands = Arc::new(CommandTable::load(
        dir.clone(),
        vec![Declared {
            key: "counter.c1",
            module: modules::COUNTER,
            default_name: "die",
        }],
    ));
    let mut marathon = Marathon::new(Timestamp::now());
    marathon.set_options(MarathonOptions {
        sub_minutes: 5,
        ..MarathonOptions::default()
    });
    let repo = Arc::new(Flaky {
        marathon: Mutex::new(Some(marathon)),
        ..Flaky::default()
    });
    let service = CounterService::start(
        repo.clone(),
        commands,
        modules,
        Box::new(|| Box::pin(async { None })),
        Box::new(|_| {}),
        Box::new(|_| {}),
    );
    // Let the counters load.
    tokio::time::sleep(Duration::from_millis(10)).await;
    (service, repo, dir)
}

fn die(id: &str) -> ChatMessage {
    ChatMessage {
        id: id.into(),
        broadcaster_id: "42".into(),
        user_id: "7".into(),
        user_login: "kai".into(),
        user_name: "Kai".into(),
        color: None,
        text: "!die".into(),
        fragments: Vec::new(),
        badges: Vec::new(),
        highlighted: false,
        bits: 0,
        reply: None,
        twitch_badges: Vec::new(),
        shared_from: None,
        sent_at: "2026-11-19T10:00:00Z".into(),
    }
}

fn sub(id: &str) -> Alert {
    Alert {
        id: id.into(),
        user_id: Some("7".into()),
        user_login: Some("kai".into()),
        user_name: Some("Kai".into()),
        kind: AlertKind::Subscribe {
            tier: 1,
            gifted: false,
        },
        occurred_at: "2026-11-19T10:00:00Z".into(),
    }
}

fn remaining_minutes(repo: &Flaky) -> i64 {
    repo.marathon.lock().unwrap().as_ref().unwrap().remaining_ms / 60_000
}

/// Paused time: sleeping past every retry delay runs them all at once.
async fn settle() {
    tokio::time::sleep(Duration::from_secs(60)).await;
}

#[tokio::test(start_paused = true)]
async fn a_chat_count_that_failed_before_its_commit_is_retried_and_counted_once() {
    let (service, repo, dir) = start("chat-once").await;
    repo.failing.store(1, SeqCst);
    service.receive_chat(&die("m1"), Source::Twitch);
    service.receive_chat(&die("m2"), Source::Twitch);
    settle().await;
    assert_eq!(*repo.value.lock().unwrap(), 2);
    assert_eq!(service.failed_writes(), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(start_paused = true)]
async fn a_chat_count_still_failing_after_the_retries_is_counted_and_the_next_one_goes_on() {
    let (service, repo, dir) = start("chat-gave-up").await;
    repo.failing.store(1 + RETRY_DELAYS.len() as u32, SeqCst);
    service.receive_chat(&die("m1"), Source::Twitch);
    service.receive_chat(&die("m2"), Source::Twitch);
    settle().await;
    assert_eq!(*repo.value.lock().unwrap(), 1, "only the second");
    assert_eq!(service.failed_writes(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(start_paused = true)]
async fn marathon_time_that_failed_to_save_is_retried_and_added_once() {
    let (service, repo, dir) = start("marathon-once").await;
    repo.failing.store(2, SeqCst);
    service.receive_alert(&sub("a1"), Source::Twitch);
    settle().await;
    assert_eq!(remaining_minutes(&repo), 5);
    assert_eq!(service.failed_writes(), 0);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(start_paused = true)]
async fn marathon_time_still_failing_after_the_retries_is_counted_and_added_on_redelivery() {
    let (service, repo, dir) = start("marathon-gave-up").await;
    repo.failing.store(1 + RETRY_DELAYS.len() as u32, SeqCst);
    service.receive_alert(&sub("a1"), Source::Twitch);
    settle().await;
    assert_eq!(remaining_minutes(&repo), 0);
    assert_eq!(service.failed_writes(), 1);
    // Twitch sends the same alert again.
    service.receive_alert(&sub("a1"), Source::Twitch);
    settle().await;
    assert_eq!(remaining_minutes(&repo), 5);
    service.receive_alert(&sub("a1"), Source::Twitch);
    settle().await;
    assert_eq!(
        remaining_minutes(&repo),
        5,
        "a redelivery after it was added adds nothing"
    );
    let _ = std::fs::remove_dir_all(dir);
}
