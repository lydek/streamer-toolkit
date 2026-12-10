use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use super::*;
use crate::domain::{Action, Amount, Items};

#[derive(Default)]
struct Repo;

impl InteractionRepository for Repo {
    async fn list(&self) -> Result<Vec<Interaction>, RepositoryError> {
        Ok(vec![])
    }
    async fn insert(&self, _: &Interaction) -> Result<(), RepositoryError> {
        Ok(())
    }
    async fn update(&self, _: &Interaction) -> Result<bool, RepositoryError> {
        Ok(false)
    }
    async fn delete(&self, _: &str) -> Result<bool, RepositoryError> {
        Ok(false)
    }
}

#[derive(Clone, Default)]
struct FakeLink {
    down: Arc<AtomicBool>,
    sent: Arc<Mutex<Vec<String>>>,
}

impl Link for FakeLink {
    fn connected(&self) -> bool {
        !self.down.load(Ordering::SeqCst)
    }
    fn send(&self, command: String) -> Result<(), LinkError> {
        if !self.connected() {
            return Err(LinkError::NotConnected);
        }
        self.sent.lock().unwrap().push(command);
        Ok(())
    }
    fn express(&self, face: Face) -> Result<(), LinkError> {
        self.send(face.command())
    }
}

type Running = Arc<Mutex<Vec<Option<String>>>>;

fn start() -> (Arc<Avatar<Repo>>, FakeLink, Running) {
    let link = FakeLink::default();
    let running = Running::default();
    let seen = running.clone();
    let avatar = Avatar::start(Repo, link.clone(), move |key| {
        seen.lock().unwrap().push(key.map(Into::into));
    });
    (avatar, link, running)
}

fn spin() -> Vec<Step> {
    vec![Step::Action {
        action: Action::Spin,
    }]
}

fn rain(seconds: u32) -> Vec<Step> {
    vec![Step::Throw(Items {
        item: 0,
        amount: Amount::ForSeconds { seconds },
        damage: 0,
    })]
}

/// Lets the runner go on for `secs` seconds of paused time.
async fn after(secs: f64) {
    tokio::time::sleep(Duration::from_secs_f64(secs)).await;
}

#[tokio::test(start_paused = true)]
async fn runs_one_at_a_time_in_order_and_says_which_is_running() {
    let (avatar, link, running) = start();
    avatar.test("a", &rain(3)).unwrap();
    avatar.test("b", &spin()).unwrap();
    after(0.5).await;
    assert_eq!(*link.sent.lock().unwrap(), ["VTP_Throw:1:0:0:0"]);
    assert_eq!(*running.lock().unwrap(), [Some("a".into())]);
    after(3.0).await;
    assert_eq!(
        *link.sent.lock().unwrap(),
        [
            "VTP_Throw:1:0:0:0",
            "VTP_Throw:1:0:0:0",
            "VTP_Throw:1:0:0:0",
            "VTP_Spin"
        ]
    );
    assert_eq!(
        *running.lock().unwrap(),
        [Some("a".into()), Some("b".into()), None]
    );
}

#[tokio::test(start_paused = true)]
async fn stop_ends_the_current_run_and_drops_the_same_one_waiting() {
    let (avatar, link, _) = start();
    avatar.test(DRAFT, &rain(10)).unwrap();
    avatar.test("other", &spin()).unwrap();
    avatar.test(DRAFT, &rain(10)).unwrap();
    after(2.5).await;
    avatar.stop(DRAFT);
    after(30.0).await;
    let sent = link.sent.lock().unwrap();
    assert_eq!(sent.len(), 4, "{sent:?}");
    assert_eq!(sent[3], "VTP_Spin");
}

#[tokio::test(start_paused = true)]
async fn a_disconnect_stops_the_run_and_clears_the_queue_and_nothing_is_sent_late() {
    let (avatar, link, running) = start();
    avatar.test("a", &rain(10)).unwrap();
    avatar.test("b", &spin()).unwrap();
    after(1.5).await;
    link.down.store(true, Ordering::SeqCst);
    after(1.0).await;
    link.down.store(false, Ordering::SeqCst);
    after(30.0).await;
    assert_eq!(link.sent.lock().unwrap().len(), 2);
    assert_eq!(running.lock().unwrap().last(), Some(&None));
}

#[tokio::test(start_paused = true)]
async fn the_host_can_stop_everything_when_vtuber_plus_goes_away() {
    let (avatar, link, _) = start();
    avatar.test("a", &rain(10)).unwrap();
    avatar.test("b", &spin()).unwrap();
    after(0.5).await;
    avatar.stop_all();
    after(30.0).await;
    assert_eq!(link.sent.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_test_fails_while_not_connected_or_with_a_full_queue_and_is_not_queued() {
    let (avatar, link, _) = start();
    link.down.store(true, Ordering::SeqCst);
    assert!(matches!(
        avatar.test("a", &spin()),
        Err(AvatarError::NotConnected)
    ));
    link.down.store(false, Ordering::SeqCst);
    assert!(matches!(avatar.test("a", &[]), Err(AvatarError::Invalid)));
    // One running and 20 waiting.
    avatar.test("long", &rain(30)).unwrap();
    after(0.1).await;
    for _ in 0..20 {
        avatar.test("a", &spin()).unwrap();
    }
    assert!(matches!(
        avatar.test("a", &spin()),
        Err(AvatarError::QueueFull)
    ));
    after(60.0).await;
    assert_eq!(link.sent.lock().unwrap().len(), 30 + 20);
}

#[tokio::test(start_paused = true)]
async fn an_expression_step_goes_through_the_link_as_the_current_face() {
    let (avatar, link, _) = start();
    avatar
        .test("a", &[Step::Expression { face: Face::Joy }])
        .unwrap();
    after(0.1).await;
    assert_eq!(*link.sent.lock().unwrap(), ["VTP_Expression:Joy"]);
}
