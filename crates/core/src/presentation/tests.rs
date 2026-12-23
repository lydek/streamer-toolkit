use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::{sync::mpsc, time::Instant};

fn item(stage: Stage, show_ms: u64, tx: &mpsc::UnboundedSender<(u32, Instant)>, n: u32) -> Item {
    let tx = tx.clone();
    Item {
        stage,
        show: Duration::from_millis(show_ms),
        subject: Subject::Sound {
            sound: format!("item {n}"),
            viewer: "viewer".into(),
        },
        simulated: false,
        ready: None,
        present: Box::new(move || match tx.send((n, Instant::now())) {
            Ok(()) => Shown::Yes,
            Err(_) => Shown::No,
        }),
        done: None,
    }
}

/// An item for `stage` that shows as `shown` says, with its outcome recorded in `recent`.
fn recorded(stage: Stage, shown: Shown, recent: &Recent, n: u32) -> Item {
    let subject = Subject::Sound {
        sound: format!("item {n}"),
        viewer: "viewer".into(),
    };
    Item {
        stage,
        show: Duration::from_millis(1000),
        done: Some(recent.record(
            Some(format!("k{n}")),
            subject.clone(),
            crate::events::Source::Twitch,
        )),
        subject,
        simulated: false,
        ready: None,
        present: Box::new(move || shown),
    }
}

#[tokio::test(start_paused = true)]
async fn recent_items_record_every_outcome_and_keep_fifty() {
    let open = Arc::new(AtomicBool::new(true));
    let on_air = open.clone();
    let presenter = Presenter::start(Duration::from_millis(100), move |_| {
        on_air.load(Ordering::Relaxed)
    });
    let recent = Recent::default();
    let outcome_of = |n: u32| {
        recent
            .list()
            .into_iter()
            .find(|r| {
                r.subject
                    == Subject::Sound {
                        sound: format!("item {n}"),
                        viewer: "viewer".into(),
                    }
            })
            .unwrap()
            .outcome
    };
    presenter.push(recorded(Stage::Sound, Shown::Yes, &recent, 1));
    presenter.push(recorded(Stage::Sound, Shown::WithoutSound, &recent, 2));
    presenter.push(recorded(Stage::Sound, Shown::No, &recent, 3));
    assert_eq!(outcome_of(1), None, "queued");
    tokio::time::sleep(Duration::from_millis(3500)).await;
    assert_eq!(
        [outcome_of(1), outcome_of(2), outcome_of(3)],
        [
            Some(Outcome::Played),
            Some(Outcome::SoundMissing),
            Some(Outcome::Declined)
        ]
    );

    open.store(false, Ordering::Relaxed);
    presenter.push(recorded(Stage::Sound, Shown::Yes, &recent, 4));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(outcome_of(4), Some(Outcome::OffAir));
    open.store(true, Ordering::Relaxed);

    presenter.push(recorded(Stage::Sound, Shown::Yes, &recent, 5));
    presenter.push(recorded(Stage::Sound, Shown::Yes, &recent, 6));
    tokio::time::sleep(Duration::from_millis(200)).await;
    presenter.skip(None, |_| {});
    presenter.clear(None);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        [outcome_of(5), outcome_of(6)],
        [Some(Outcome::Skipped), Some(Outcome::Cleared)]
    );

    presenter.push(recorded(Stage::Sound, Shown::Yes, &recent, 7));
    presenter.push(recorded(Stage::Sound, Shown::Yes, &recent, 8));
    tokio::time::sleep(Duration::from_millis(200)).await;
    presenter.stop(|_, _| {});
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        [outcome_of(7), outcome_of(8)],
        [Some(Outcome::Stopped), Some(Outcome::Stopped)]
    );

    for n in 100..160 {
        let _ = recent.record(
            None,
            Subject::Sound {
                sound: format!("item {n}"),
                viewer: "v".into(),
            },
            crate::events::Source::Twitch,
        );
    }
    let all = recent.list();
    assert_eq!(all.len(), Recent::KEEP);
    assert_eq!(
        all[0].subject,
        Subject::Sound {
            sound: "item 159".into(),
            viewer: "v".into()
        },
        "newest first"
    );
}

#[tokio::test(start_paused = true)]
async fn an_item_past_the_cap_is_not_played_and_reports_a_full_queue() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    // One plays, the cap's worth waits.
    presenter.push(item(Stage::Alerts, 1000, &tx, 0));
    assert_eq!(rx.recv().await.unwrap().0, 0);
    for n in 1..=u32::try_from(MAX_WAITING).unwrap() {
        presenter.push(item(Stage::Alerts, 1000, &tx, n));
    }
    assert_eq!(
        presenter.subscribe(Stage::Alerts).borrow().waiting.len(),
        MAX_WAITING
    );

    let recent = Recent::default();
    presenter.push(recorded(Stage::Alerts, Shown::Yes, &recent, 999));
    assert_eq!(recent.list()[0].outcome, Some(Outcome::QueueFull));
    assert_eq!(
        presenter.subscribe(Stage::Alerts).borrow().waiting.len(),
        MAX_WAITING
    );
    assert_eq!(PlayResult::from(Outcome::QueueFull), PlayResult::QueueFull);

    // Below the cap again, an item queues as before.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(rx.recv().await.unwrap().0, 1);
    presenter.push(recorded(Stage::Alerts, Shown::Yes, &recent, 1000));
    assert_eq!(recent.list()[0].outcome, None, "queued");
    assert_eq!(
        presenter.subscribe(Stage::Alerts).borrow().waiting.len(),
        MAX_WAITING
    );
}

#[tokio::test(start_paused = true)]
async fn plays_in_order_one_at_a_time_up_to_the_cap() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let start = Instant::now();
    let cap = u32::try_from(MAX_WAITING).unwrap();
    for n in 0..cap {
        presenter.push(item(Stage::Alerts, 1000, &tx, n));
    }
    for n in 0..cap {
        let (got, at) = rx.recv().await.unwrap();
        assert_eq!(got, n, "in arrival order, none dropped");
        // Each waits for the one before: show time plus the gap.
        assert_eq!(at - start, Duration::from_millis(1100) * n);
    }
}

#[tokio::test(start_paused = true)]
async fn an_overlay_that_is_not_open_is_skipped_without_waiting() {
    let alerts_open = Arc::new(AtomicBool::new(false));
    let open = alerts_open.clone();
    let presenter = Presenter::start(Duration::from_millis(100), move |stage| {
        stage != Stage::Alerts || open.load(Ordering::Relaxed)
    });
    let (tx, mut rx) = mpsc::unbounded_channel();
    let start = Instant::now();
    presenter.push(item(Stage::Alerts, 1000, &tx, 0));
    presenter.push(item(Stage::Checkin, 1000, &tx, 1));
    assert_eq!(
        rx.recv().await.unwrap(),
        (1, start),
        "the alert is skipped and costs no time"
    );

    // A simulated one still shows: the admin window's preview gets it without OBS.
    presenter.push(Item {
        simulated: true,
        ..item(Stage::Alerts, 1000, &tx, 9)
    });
    let (n, at) = rx.recv().await.unwrap();
    assert_eq!((n, at - start), (9, Duration::ZERO), "its overlay is free");
    let start = at;

    alerts_open.store(true, Ordering::Relaxed);
    presenter.push(item(Stage::Alerts, 1000, &tx, 2));
    let (n, at) = rx.recv().await.unwrap();
    assert_eq!((n, at - start), (2, Duration::from_millis(1100)));
}

#[tokio::test(start_paused = true)]
async fn an_item_that_declines_costs_no_time() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let start = Instant::now();
    presenter.push(Item {
        stage: Stage::Alerts,
        show: Duration::from_secs(5),
        subject: Subject::Sound {
            sound: "declines".into(),
            viewer: "v".into(),
        },
        simulated: false,
        ready: None,
        present: Box::new(|| Shown::No),
        done: None,
    });
    presenter.push(item(Stage::Alerts, 1000, &tx, 1));
    assert_eq!(rx.recv().await.unwrap(), (1, start));
}

#[tokio::test(start_paused = true)]
async fn the_status_follows_what_plays_and_what_waits() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let mut status = presenter.subscribe(Stage::Alerts);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let fan = Subject::Alert {
        alert: "follow".into(),
        viewer: Some("Fan".into()),
    };
    let raid = Subject::Alert {
        alert: "raid".into(),
        viewer: Some("Kai".into()),
    };
    presenter.push(Item {
        subject: fan.clone(),
        ..item(Stage::Alerts, 1000, &tx, 0)
    });
    presenter.push(Item {
        subject: raid.clone(),
        ..item(Stage::Alerts, 2000, &tx, 1)
    });
    rx.recv().await.unwrap();
    let now = status.borrow_and_update().clone();
    let current = now.current.unwrap();
    assert_eq!(
        (
            current.stage,
            current.subject,
            current.show_ms,
            current.problem
        ),
        (Stage::Alerts, fan, 1000, None)
    );
    assert_eq!(
        now.waiting,
        [Waiting {
            stage: Stage::Alerts,
            subject: raid,
            show_ms: 2000,
            on_air: true,
        }]
    );
    assert_eq!(now.gap_ms, 100);

    rx.recv().await.unwrap();
    tokio::time::sleep(Duration::from_millis(2200)).await;
    assert_eq!(
        *status.borrow_and_update(),
        QueueStatus {
            stage: Stage::Alerts,
            current: None,
            waiting: vec![],
            gap_ms: 100
        },
        "empty once both have played"
    );
}

#[tokio::test(start_paused = true)]
async fn clear_drops_what_waits_and_the_one_playing_finishes() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let start = Instant::now();
    for n in 0..3 {
        presenter.push(item(Stage::Alerts, 1000, &tx, n));
    }
    rx.recv().await.unwrap();
    assert_eq!(presenter.clear(None), 2);
    presenter.push(item(Stage::Alerts, 1000, &tx, 9));
    let (n, at) = rx.recv().await.unwrap();
    assert_eq!(
        (n, at - start),
        (9, Duration::from_millis(1100)),
        "the cleared ones never play; the one playing keeps its time"
    );
}

#[tokio::test(start_paused = true)]
async fn an_item_getting_ready_keeps_its_place_and_a_stop_ends_it() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let start = Instant::now();
    presenter.push(Item {
        ready: Some(Box::pin(tokio::time::sleep(Duration::from_millis(500)))),
        ..item(Stage::Checkin, 1000, &tx, 0)
    });
    presenter.push(item(Stage::Checkin, 1000, &tx, 1));
    let (n, at) = rx.recv().await.unwrap();
    assert_eq!(
        (n, at - start),
        (0, Duration::from_millis(500)),
        "the second card waited behind the first"
    );
    assert_eq!(rx.recv().await.unwrap().0, 1);

    presenter.push(Item {
        ready: Some(Box::pin(tokio::time::sleep(Duration::from_secs(3)))),
        ..item(Stage::Checkin, 1000, &tx, 2)
    });
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(
        presenter.stop(|_, _| {}),
        (true, 0),
        "the card getting ready counts as playing"
    );
    presenter.push(item(Stage::Checkin, 1000, &tx, 3));
    assert_eq!(
        rx.recv().await.unwrap().0,
        3,
        "the stopped card never shows"
    );
}

#[tokio::test(start_paused = true)]
async fn an_item_queued_after_a_stop_plays() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    // The player is idle (waiting for work) when the stop comes.
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(presenter.stop(|_, _| {}), (false, 0));
    presenter.push(item(Stage::Alerts, 1000, &tx, 1));
    assert_eq!(rx.recv().await.unwrap().0, 1);
}

#[tokio::test(start_paused = true)]
async fn the_stop_is_announced_before_anything_after_it_can_play() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let log = Arc::new(Mutex::new(Vec::new()));
    presenter.push(item(Stage::Alerts, 5000, &tx, 0));
    rx.recv().await.unwrap();
    let (stop_log, play_log) = (log.clone(), log.clone());
    presenter.stop(move |_, _| stop_log.lock().unwrap().push("stopped"));
    let tx2 = tx.clone();
    presenter.push(Item {
        present: Box::new(move || {
            play_log.lock().unwrap().push("played");
            tx2.send((1, Instant::now())).unwrap();
            Shown::Yes
        }),
        ..item(Stage::Alerts, 1000, &tx, 1)
    });
    rx.recv().await.unwrap();
    assert_eq!(*log.lock().unwrap(), ["stopped", "played"]);
}

#[tokio::test(start_paused = true)]
async fn stop_ends_the_one_playing_and_drops_what_waits() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let start = Instant::now();
    for n in 0..3 {
        presenter.push(item(Stage::Alerts, 5000, &tx, n));
    }
    rx.recv().await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(presenter.stop(|_, _| {}), (true, 2));
    assert_eq!(presenter.subscribe(Stage::Alerts).borrow().current, None);
    presenter.push(item(Stage::Alerts, 1000, &tx, 9));
    let (n, at) = rx.recv().await.unwrap();
    assert_eq!(
        (n, at - start),
        (9, Duration::from_millis(500)),
        "the next item plays at once, without the stopped one's wait"
    );
    assert_eq!(presenter.stop(|_, _| {}), (true, 0));
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(
        presenter.stop(|_, _| {}),
        (false, 0),
        "nothing left to stop"
    );
}

#[tokio::test(start_paused = true)]
async fn skip_ends_the_one_playing_and_the_next_follows_after_the_gap() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    presenter.push(item(Stage::Alerts, 5000, &tx, 0));
    presenter.push(item(Stage::Alerts, 1000, &tx, 1));
    let (_, started) = rx.recv().await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    let announced = Arc::new(Mutex::new(None));
    let log = announced.clone();
    assert!(presenter.skip(None, move |stage| *log.lock().unwrap() = Some(stage)));
    assert_eq!(*announced.lock().unwrap(), Some(Stage::Alerts));
    assert_eq!(presenter.subscribe(Stage::Alerts).borrow().current, None);
    assert_eq!(
        presenter.subscribe(Stage::Alerts).borrow().waiting.len(),
        1,
        "what waits stays"
    );
    let (n, at) = rx.recv().await.unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        at - started,
        Duration::from_millis(600),
        "skipped at 500 ms, then the gap"
    );
    // Nothing playing: nothing to skip, nothing announced.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(!presenter.skip(None, |_| panic!("nothing to announce")));
}

#[tokio::test(start_paused = true)]
async fn a_skip_in_the_gap_after_an_item_leaves_it_played() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (out_tx, mut outcomes) = mpsc::unbounded_channel();
    for n in 0..2 {
        let out = out_tx.clone();
        presenter.push(Item {
            done: Some(Box::new(move |o| out.send((n, o)).unwrap())),
            ..item(Stage::Alerts, 1000, &tx, n)
        });
    }
    rx.recv().await.unwrap();
    tokio::time::sleep(Duration::from_millis(1050)).await;
    assert_eq!(
        outcomes.recv().await.unwrap(),
        (0, Outcome::Played),
        "it finished before the gap"
    );
    assert_eq!(presenter.subscribe(Stage::Alerts).borrow().current, None);
    assert!(
        !presenter.skip(None, |_| panic!("nothing is playing in the gap")),
        "nothing to skip in the gap"
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(rx.recv().await.unwrap().0, 1, "the next one still follows");
}

#[tokio::test(start_paused = true)]
async fn a_skip_while_getting_ready_ends_it_unseen() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    presenter.push(Item {
        ready: Some(Box::pin(std::future::pending())),
        ..item(Stage::Checkin, 5000, &tx, 0)
    });
    presenter.push(item(Stage::Checkin, 1000, &tx, 1));
    tokio::time::sleep(Duration::from_millis(10)).await;
    let skipped = Instant::now();
    assert!(presenter.skip(None, |_| {}));
    let (n, at) = rx.recv().await.unwrap();
    assert_eq!(n, 1, "the card never showed");
    assert_eq!(
        at - skipped,
        Duration::from_millis(100),
        "the gap still comes first"
    );
}

#[tokio::test(start_paused = true)]
async fn a_missing_sound_file_marks_the_item_and_it_still_shows() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let mut status = presenter.subscribe(Stage::Alerts);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let tx2 = tx.clone();
    presenter.push(Item {
        present: Box::new(move || {
            tx2.send((0, Instant::now())).unwrap();
            Shown::WithoutSound
        }),
        ..item(Stage::Alerts, 1000, &tx, 0)
    });
    let (_, started) = rx.recv().await.unwrap();
    status
        .wait_for(|s| s.current.as_ref().is_some_and(|c| c.problem.is_some()))
        .await
        .unwrap();
    presenter.push(item(Stage::Alerts, 1000, &tx, 1));
    let (_, next) = rx.recv().await.unwrap();
    assert_eq!(
        next - started,
        Duration::from_millis(1100),
        "it kept its time"
    );
}

#[tokio::test(start_paused = true)]
async fn waiting_items_say_whether_their_overlay_is_open_and_refresh_follows_obs() {
    let open = Arc::new(AtomicBool::new(false));
    let on_air = open.clone();
    let presenter = Presenter::start(Duration::from_millis(100), move |stage| {
        stage != Stage::Sound || on_air.load(Ordering::Relaxed)
    });
    let (tx, mut rx) = mpsc::unbounded_channel();
    // A simulated item holds the queue, so the next ones wait.
    presenter.push(Item {
        simulated: true,
        ..item(Stage::Sound, 5000, &tx, 0)
    });
    rx.recv().await.unwrap();
    presenter.push(item(Stage::Sound, 1000, &tx, 1));
    presenter.push(Item {
        simulated: true,
        ..item(Stage::Sound, 1000, &tx, 2)
    });
    let on_air = |p: &Presenter| -> Vec<bool> {
        p.subscribe(Stage::Sound)
            .borrow()
            .waiting
            .iter()
            .map(|w| w.on_air)
            .collect()
    };
    assert_eq!(
        on_air(&presenter),
        [false, true],
        "simulated items always show"
    );
    open.store(true, Ordering::Relaxed);
    presenter.refresh();
    assert_eq!(on_air(&presenter), [true, true]);
}

#[tokio::test(start_paused = true)]
async fn each_item_is_told_what_became_of_it() {
    let open = Arc::new(AtomicBool::new(true));
    let on_air = open.clone();
    let presenter = Presenter::start(Duration::from_millis(100), move |stage| {
        stage != Stage::Checkin || on_air.load(Ordering::Relaxed)
    });
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (out_tx, mut outcomes) = mpsc::unbounded_channel();
    let tracked = |item: Item, n: u32| {
        let out = out_tx.clone();
        Item {
            done: Some(Box::new(move |o| out.send((n, o)).unwrap())),
            ..item
        }
    };
    open.store(false, Ordering::Relaxed);
    presenter.push(tracked(item(Stage::Checkin, 1000, &tx, 0), 0));
    presenter.push(tracked(item(Stage::Alerts, 1000, &tx, 1), 1));
    presenter.push(tracked(
        Item {
            present: Box::new(|| Shown::WithoutSound),
            ..item(Stage::Alerts, 1000, &tx, 2)
        },
        2,
    ));
    presenter.push(tracked(
        Item {
            present: Box::new(|| Shown::No),
            ..item(Stage::Alerts, 1000, &tx, 3)
        },
        3,
    ));
    presenter.push(tracked(item(Stage::Alerts, 5000, &tx, 4), 4));
    assert_eq!(outcomes.recv().await.unwrap(), (0, Outcome::OffAir));
    assert_eq!(outcomes.recv().await.unwrap(), (1, Outcome::Played));
    assert_eq!(outcomes.recv().await.unwrap(), (2, Outcome::SoundMissing));
    assert_eq!(outcomes.recv().await.unwrap(), (3, Outcome::Declined));
    rx.recv().await.unwrap();
    rx.recv().await.unwrap();
    presenter.push(tracked(item(Stage::Alerts, 1000, &tx, 5), 5));
    presenter.push(tracked(item(Stage::Alerts, 1000, &tx, 6), 6));
    assert!(presenter.skip(None, |_| {}));
    assert_eq!(outcomes.recv().await.unwrap(), (4, Outcome::Skipped));
    rx.recv().await.unwrap();
    presenter.clear(None);
    assert_eq!(outcomes.recv().await.unwrap(), (6, Outcome::Cleared));
    presenter.push(tracked(item(Stage::Alerts, 1000, &tx, 7), 7));
    presenter.stop(|_, _| {});
    let mut rest = vec![
        outcomes.recv().await.unwrap(),
        outcomes.recv().await.unwrap(),
    ];
    rest.sort_by_key(|(n, _)| *n);
    assert_eq!(rest, [(5, Outcome::Stopped), (7, Outcome::Stopped)]);
}

/// Blocking the thread of this single-threaded runtime lets the show time pass while the player cannot run, so
/// what ends the item is decided by when the skip or stop came, not by which wake the player sees first.
#[tokio::test]
async fn a_skip_or_stop_after_the_show_time_is_up_does_not_end_the_item() {
    let show = Duration::from_millis(200);
    let skip: fn(&Presenter) -> bool = |p| p.skip(None, |_| panic!("nothing to announce"));
    let stop: fn(&Presenter) -> bool = |p| p.stop(|playing, _| assert!(!playing)).0;
    for end in [skip, stop] {
        let presenter = Presenter::start(Duration::from_millis(1), |_| true);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let (out_tx, mut outcomes) = mpsc::unbounded_channel();
        presenter.push(Item {
            show,
            done: Some(Box::new(move |o| out_tx.send(o).unwrap())),
            ..item(Stage::Sound, 0, &tx, 0)
        });
        rx.recv().await.unwrap();
        std::thread::sleep(show + Duration::from_millis(50));
        assert!(!end(&presenter), "it had finished");
        assert_eq!(outcomes.recv().await.unwrap(), Outcome::Played);
    }
}

/// The other way round: the skip came in time and only the player is late.
#[tokio::test]
async fn a_skip_before_the_show_time_is_up_counts_even_when_the_player_runs_late() {
    let presenter = Presenter::start(Duration::from_millis(1), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let (out_tx, mut outcomes) = mpsc::unbounded_channel();
    presenter.push(Item {
        done: Some(Box::new(move |o| out_tx.send(o).unwrap())),
        ..item(Stage::Sound, 500, &tx, 0)
    });
    rx.recv().await.unwrap();
    assert!(presenter.skip(None, |_| {}));
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(outcomes.recv().await.unwrap(), Outcome::Skipped);
}

#[test]
fn reporting_records_the_outcome_then_reports_what_played_once_connected() {
    let reporter = PlayedReporter::default();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let outcomes = Arc::new(Mutex::new(Vec::new()));
    let record = |outcomes: Arc<Mutex<Vec<Outcome>>>| -> Box<dyn FnOnce(Outcome) + Send> {
        Box::new(move |o| outcomes.lock().unwrap().push(o))
    };
    // Not connected yet: nothing is sent, the outcome is still recorded.
    reporting(
        record(outcomes.clone()),
        reporter.clone(),
        "r0".into(),
        PlayedKind::Sound,
        PlayResult::from,
    )(Outcome::Played);
    let into = sent.clone();
    reporter.connect(Arc::new(move |p| into.lock().unwrap().push(p)));
    reporting(
        record(outcomes.clone()),
        reporter,
        "r1".into(),
        PlayedKind::Media,
        |_| PlayResult::FileMissing,
    )(Outcome::Declined);
    assert_eq!(
        *outcomes.lock().unwrap(),
        vec![Outcome::Played, Outcome::Declined]
    );
    assert_eq!(
        *sent.lock().unwrap(),
        vec![RedemptionPlayed {
            redemption_id: "r1".into(),
            what: PlayedKind::Media,
            result: PlayResult::FileMissing,
        }]
    );
}

#[tokio::test(start_paused = true)]
async fn a_play_started_before_an_emergency_stop_never_goes_out_after_it() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let seen = presenter.stops();
    let ran = AtomicBool::new(false);
    assert!(presenter.unless_stopped_since(seen, || ran.store(true, Ordering::SeqCst)));
    assert!(ran.swap(false, Ordering::SeqCst));

    presenter.stop(|_, _| {});
    assert!(!presenter.unless_stopped_since(seen, || ran.store(true, Ordering::SeqCst)));
    assert!(!ran.load(Ordering::SeqCst), "stopped since: dropped");
    assert!(presenter.unless_stopped_since(presenter.stops(), || ()));
}

#[tokio::test(start_paused = true)]
async fn each_stage_plays_at_once_and_its_own_items_queue_in_order() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let start = Instant::now();
    presenter.push(item(Stage::Alerts, 1000, &tx, 0));
    presenter.push(item(Stage::Alerts, 1000, &tx, 1));
    presenter.push(item(Stage::Checkin, 1000, &tx, 10));
    presenter.push(item(Stage::Sound, 1000, &tx, 20));
    presenter.push(item(Stage::Sound, 1000, &tx, 21));
    let mut got = Vec::new();
    for _ in 0..5 {
        let (n, at) = rx.recv().await.unwrap();
        got.push((n, (at - start).as_millis()));
    }
    got.sort();
    assert_eq!(
        got,
        [(0, 0), (1, 1100), (10, 0), (20, 0), (21, 1100)],
        "the first of each stage starts together; the second waits for the first of its own stage only"
    );
}

#[tokio::test(start_paused = true)]
async fn the_cap_is_per_stage() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    presenter.push(item(Stage::Alerts, 5000, &tx, 0));
    assert_eq!(rx.recv().await.unwrap().0, 0);
    for n in 1..=u32::try_from(MAX_WAITING).unwrap() {
        presenter.push(item(Stage::Alerts, 1000, &tx, n));
    }
    let recent = Recent::default();
    presenter.push(recorded(Stage::Alerts, Shown::Yes, &recent, 900));
    assert_eq!(recent.list()[0].outcome, Some(Outcome::QueueFull));

    presenter.push(recorded(Stage::Checkin, Shown::Yes, &recent, 901));
    assert_eq!(
        recent.list()[0].outcome,
        None,
        "a full alerts queue does not turn a card away"
    );
}

#[tokio::test(start_paused = true)]
async fn each_stage_publishes_its_own_status() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    presenter.push(item(Stage::Sound, 5000, &tx, 0));
    presenter.push(item(Stage::Sound, 1000, &tx, 1));
    rx.recv().await.unwrap();
    let sound = presenter.subscribe(Stage::Sound).borrow().clone();
    assert_eq!(sound.stage, Stage::Sound);
    assert!(sound.current.is_some());
    assert_eq!(sound.waiting.len(), 1);
    for other in [Stage::Alerts, Stage::Checkin] {
        let status = presenter.subscribe(other).borrow().clone();
        assert_eq!(
            status,
            QueueStatus::empty(other, Duration::from_millis(100))
        );
    }
}

#[tokio::test(start_paused = true)]
async fn skip_and_clear_can_target_one_stage() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let recent = Recent::default();
    for stage in [Stage::Alerts, Stage::Sound] {
        presenter.push(item(stage, 5000, &tx, 0));
        rx.recv().await.unwrap();
    }
    presenter.push(recorded(Stage::Alerts, Shown::Yes, &recent, 1));
    presenter.push(recorded(Stage::Sound, Shown::Yes, &recent, 2));

    let announced = Arc::new(Mutex::new(Vec::new()));
    let log = announced.clone();
    assert!(presenter.skip(Some(Stage::Alerts), move |s| log.lock().unwrap().push(s)));
    assert_eq!(*announced.lock().unwrap(), [Stage::Alerts]);
    assert!(
        presenter.subscribe(Stage::Sound).borrow().current.is_some(),
        "the other stage keeps playing"
    );
    assert!(
        !presenter.skip(Some(Stage::Checkin), |_| panic!("nothing plays there")),
        "nothing to skip on a quiet stage"
    );

    assert_eq!(presenter.clear(Some(Stage::Sound)), 1);
    let outcomes: Vec<_> = recent.list().into_iter().map(|r| r.outcome).collect();
    assert_eq!(
        outcomes,
        [Some(Outcome::Cleared), None],
        "newest first: the sound item was cleared; the alerts item still waits (or already plays)"
    );
}

#[tokio::test(start_paused = true)]
async fn an_emergency_stop_reaches_every_stage() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let (tx, mut rx) = mpsc::unbounded_channel();
    for (n, stage) in (0..).zip(Stage::ALL) {
        presenter.push(item(stage, 5000, &tx, n));
        presenter.push(item(stage, 5000, &tx, n + 10));
    }
    for _ in 0..3 {
        rx.recv().await.unwrap();
    }
    assert_eq!(presenter.stop(|_, _| {}), (true, 3));
    for stage in Stage::ALL {
        let status = presenter.subscribe(stage).borrow().clone();
        assert_eq!((status.current, status.waiting), (None, vec![]));
    }
    assert_eq!(presenter.stops(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_rehearsals_stop_leaves_real_items_alone() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let recent = Recent::default();
    let push = |stage, n, simulated| {
        presenter.push(Item {
            simulated,
            ..recorded(stage, Shown::Yes, &recent, n)
        });
    };
    // A real alert plays with one of each kind behind it; a simulated card plays with a real one behind it.
    push(Stage::Alerts, 0, false);
    push(Stage::Alerts, 1, true);
    push(Stage::Alerts, 2, false);
    push(Stage::Checkin, 3, true);
    push(Stage::Checkin, 4, false);
    tokio::time::sleep(Duration::from_millis(10)).await;
    let mut told = Vec::new();
    presenter.stop_simulated(|stage| told.push(stage));
    assert_eq!(told, [Stage::Checkin], "the real alert is not stopped");
    tokio::time::sleep(Duration::from_secs(5)).await;
    let outcomes: Vec<_> = recent.list().iter().rev().map(|r| r.outcome).collect();
    assert_eq!(
        outcomes,
        [
            Outcome::Played,
            Outcome::Stopped,
            Outcome::Played,
            Outcome::Stopped,
            Outcome::Played,
        ]
        .map(Some)
    );
}

#[tokio::test(start_paused = true)]
async fn a_simulated_item_stopped_while_getting_ready_is_recorded_as_stopped() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let recent = Recent::default();
    presenter.push(Item {
        simulated: true,
        ready: Some(Box::pin(std::future::pending())),
        ..recorded(Stage::Alerts, Shown::Yes, &recent, 0)
    });
    tokio::time::sleep(Duration::from_millis(10)).await;
    presenter.stop_simulated(|_| {});
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(recent.list()[0].outcome, Some(Outcome::Stopped));
}

#[tokio::test(start_paused = true)]
async fn simulated_items_never_take_every_place() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let recent = Recent::default();
    for n in 0..=u32::try_from(MAX_WAITING_SIMULATED).unwrap() {
        presenter.push(Item {
            simulated: true,
            ..recorded(Stage::Alerts, Shown::Yes, &recent, n)
        });
    }
    assert_eq!(recent.list()[0].outcome, Some(Outcome::QueueFull));
    presenter.push(recorded(Stage::Alerts, Shown::Yes, &recent, 999));
    assert_eq!(recent.list()[0].outcome, None, "a real one still queues");
}

#[tokio::test(start_paused = true)]
async fn a_real_item_takes_the_place_of_the_latest_simulated_one_when_the_queue_is_full() {
    let presenter = Presenter::start(Duration::from_millis(100), |_| true);
    let ended = Arc::new(Mutex::new(Vec::new()));
    let full = u32::try_from(MAX_WAITING).unwrap();
    let push = |n: u32| {
        let ended = ended.clone();
        presenter.push(Item {
            simulated: n % 2 == 1 && n < full,
            done: Some(Box::new(move |outcome| {
                ended.lock().unwrap().push((n, outcome))
            })),
            ..recorded(Stage::Alerts, Shown::Yes, &Recent::default(), n)
        });
    };
    // Not awaited, so nothing starts playing: every other one is simulated.
    for n in 0..=full {
        push(n);
    }
    assert_eq!(
        *ended.lock().unwrap(),
        [(full - 1, Outcome::QueueFull)],
        "the latest simulated one"
    );
}
