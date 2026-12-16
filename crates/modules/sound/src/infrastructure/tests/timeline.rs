//! A combo wherever a sound plays: the cue and its volumes, the presentation queue, a random pick, a lost member
//! file and the test button.

use super::*;
use crate::domain::Cue;
use serde_json::{Value, json};
use std::time::Duration;
use toolkit_core::{
    events::RedemptionChange::Added,
    presentation::{Presenter, Problem},
};

const REWARD: &str = "92af127c-7326-4483-a52b-b0da0be61c01";

struct Rig {
    _tmp: tempfile::TempDir,
    service: Arc<SoundService>,
    app: Router,
    bus: Arc<EventBus>,
    presenter: Arc<Presenter>,
}

fn rig(gap: Duration) -> Rig {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let bus = Arc::new(EventBus::default());
    let modules = Arc::new(toolkit_core::modules::Modules::load(dir.clone()));
    let presenter = Presenter::start(gap, |_| true);
    let service = Arc::new(SoundService::new(
        dir,
        modules,
        bus.clone(),
        presenter.clone(),
    ));
    Rig {
        _tmp: tmp,
        app: routes(service.clone()).merge(console_routes(service.clone())),
        service,
        bus,
        presenter,
    }
}

impl Rig {
    async fn call(&self, method: &str, uri: &str, body: Option<Value>) -> Value {
        let req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
            .unwrap();
        let (status, res) = send(&self.app, req).await;
        assert!(status.is_success(), "{method} {uri}: {status}");
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    }

    /// An imported file, with its length when given.
    async fn file(&self, name: &str, ms: Option<u32>) -> String {
        let id = json(send(&self.app, upload(name, WAV)).await.1).await["id"]
            .as_str()
            .unwrap()
            .to_owned();
        if let Some(ms) = ms {
            self.service.set_duration(&id, ms).unwrap();
        }
        id
    }

    async fn combo(&self, volume: u8, steps: Vec<Value>) -> String {
        let body = json!({ "label": "Combo", "volume": volume, "steps": steps });
        self.call("POST", "/api/admin/sounds/combos", Some(body))
            .await["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    async fn choose(&self, slot: &str, sound: Value) {
        self.call(
            "PUT",
            &format!("/api/admin/sounds/slots/{slot}"),
            Some(json!({ "sound": sound })),
        )
        .await;
    }
}

fn play(id: &str, volume: u8, repeat: u8, gap_ms: u16) -> Value {
    json!({ "type": "sound", "sound_id": id, "volume": volume, "repeat": repeat, "gap_ms": gap_ms })
}

fn point(id: &str, at_ms: u64, volume: u8) -> Value {
    json!({ "url": format!("/sounds/{id}"), "atMs": at_ms, "volume": volume })
}

#[tokio::test]
async fn a_combo_plays_as_a_timeline_at_step_times_combo_times_master_volume() {
    let r = rig(Duration::ZERO);
    let a = r.file("a.wav", Some(1000)).await;
    let b = r.file("b.wav", None).await;
    // `a` has its own volume (30) that must not count.
    r.call(
        "PUT",
        &format!("/api/admin/sounds/{a}"),
        Some(json!({ "label": "a", "volume": 30 })),
    )
    .await;
    let steps = vec![
        play(&a, 50, 3, 75),
        json!({ "type": "wait", "ms": 100 }),
        play(&b, 100, 1, 100),
    ];
    let combo = r.combo(80, steps).await;
    r.call(
        "PUT",
        "/api/admin/sounds/volume",
        Some(json!({ "volume": 50 })),
    )
    .await;
    r.choose("alert.follow", combo.clone().into()).await;

    let cue = r.service.alert("follow");
    // 50% × 80% × 50% = 20%, and 100% × 80% × 50% = 40%; `b` is not measured, so it counts as 5 s.
    let Cue::Timeline { id, points, length } = &cue else {
        panic!("a timeline, not {cue:?}")
    };
    assert_eq!(id, &combo);
    let got: Vec<(&str, u64, u8)> = points
        .iter()
        .map(|p| (p.id.as_str(), p.at_ms, p.volume))
        .collect();
    assert_eq!(
        got,
        [
            (a.as_str(), 0, 20),
            (a.as_str(), 75, 20),
            (a.as_str(), 150, 20),
            (b.as_str(), 250, 40)
        ]
    );
    assert_eq!(*length, Duration::from_millis(250 + 5000));
    assert_eq!(r.service.length(&cue), Some(Duration::from_millis(5250)));
    assert!(!r.service.cue_missing(&cue));

    // The payloads carry the whole timeline; a single sound's stays `{url, volume}`.
    let timeline = json!([
        point(&a, 0, 20),
        point(&a, 75, 20),
        point(&a, 150, 20),
        point(&b, 250, 40)
    ]);
    assert_eq!(
        serde_json::to_value(AlertSound::from(cue.clone())).unwrap(),
        json!({ "kind": "timeline", "timeline": timeline, "durationMs": 5250 })
    );
    assert_eq!(
        serde_json::to_value(SoundCue::from_cue(cue)).unwrap(),
        json!({ "timeline": timeline, "durationMs": 5250 })
    );
    r.choose("checkin", a.clone().into()).await;
    assert_eq!(
        serde_json::to_value(SoundCue::from_cue(r.service.checkin(false))).unwrap(),
        json!({ "url": format!("/sounds/{a}"), "volume": 15 })
    );
}

#[tokio::test]
async fn a_redeemed_combo_is_sent_whole_and_holds_the_queue_for_its_length() {
    let r = rig(Duration::from_millis(10));
    let a = r.file("a.wav", Some(300)).await;
    let combo = r
        .combo(
            100,
            vec![
                play(&a, 100, 1, 0),
                json!({ "type": "wait", "ms": 50 }),
                play(&a, 100, 1, 0),
            ],
        )
        .await;
    r.choose(&format!("reward.{REWARD}"), combo.clone().into())
        .await;
    let (_, mut rx) = r.bus.subscribe();

    assert!(
        r.service
            .receive_redemption(&redemption(REWARD, Added), Source::Twitch)
    );
    assert!(
        r.service
            .receive_redemption(&redemption(REWARD, Added), Source::Twitch)
    );
    let event: Value = serde_json::from_str(&rx.recv().await.unwrap()).unwrap();
    let first = std::time::Instant::now();
    assert_eq!(
        (event["type"].as_str(), event["source"].as_str()),
        (Some("sound.play"), Some("twitch"))
    );
    assert_eq!(
        event["payload"],
        json!({ "timeline": [point(&a, 0, 100), point(&a, 50, 100)], "durationMs": 350 })
    );
    // The schema type reads the real event, and writes it back unchanged.
    let typed: SoundPlayEvent = serde_json::from_value(event.clone()).unwrap();
    assert_eq!(serde_json::to_value(typed).unwrap(), event);

    rx.recv().await.unwrap();
    assert!(
        first.elapsed() >= Duration::from_millis(350),
        "the second waits for the whole timeline"
    );
}

#[tokio::test]
async fn a_combo_is_one_of_several_a_reward_picks_from_and_is_never_taken_for_a_missing_file() {
    let r = rig(Duration::ZERO);
    let a = r.file("a.wav", Some(500)).await;
    let combo = r.combo(100, vec![play(&a, 100, 2, 100)]).await;
    r.call(
        "PUT",
        &format!("/api/admin/sounds/slots/reward.{REWARD}"),
        Some(json!({ "sound": null, "sounds": [a, combo] })),
    )
    .await;
    // A combo has no file of its own, yet is not missing.
    assert!(!r.service.file_missing(&combo));
    let (mut files, mut timelines) = (0, 0);
    for _ in 0..40 {
        match r.service.cue(&format!("reward.{REWARD}")) {
            Cue::File { .. } => files += 1,
            cue @ Cue::Timeline { .. } => {
                assert!(!r.service.cue_missing(&cue));
                timelines += 1;
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(
        files > 0 && timelines > 0,
        "{files} files, {timelines} combos"
    );
}

#[tokio::test]
async fn a_member_file_deleted_outside_the_app_is_skipped_and_only_all_of_them_gone_is_missing() {
    let r = rig(Duration::ZERO);
    let mut status = r
        .presenter
        .subscribe(toolkit_core::presentation::Stage::Sound);
    let a = r.file("a.wav", Some(1000)).await;
    let b = r.file("b.wav", Some(200)).await;
    let combo = r
        .combo(
            100,
            vec![
                play(&a, 100, 1, 0),
                json!({ "type": "wait", "ms": 400 }),
                play(&b, 100, 1, 0),
            ],
        )
        .await;
    r.choose(&format!("reward.{REWARD}"), combo.clone().into())
        .await;

    std::fs::remove_file(r.service.file(&a).unwrap().0).unwrap();
    let cue = r.service.cue(&format!("reward.{REWARD}"));
    let Cue::Timeline { points, length, .. } = &cue else {
        panic!("{cue:?}")
    };
    // The rest plays on schedule, and the length follows what still plays.
    assert_eq!(
        points
            .iter()
            .map(|p| (p.id.as_str(), p.at_ms))
            .collect::<Vec<_>>(),
        [(b.as_str(), 400)]
    );
    assert_eq!(*length, Duration::from_millis(600));
    assert!(!r.service.cue_missing(&cue) && !r.service.file_missing(&combo));

    std::fs::remove_file(r.service.file(&b).unwrap().0).unwrap();
    let cue = r.service.cue(&format!("reward.{REWARD}"));
    assert!(matches!(&cue, Cue::Timeline { points, .. } if points.is_empty()));
    assert!(r.service.cue_missing(&cue) && r.service.file_missing(&combo));
    assert_eq!(r.service.length(&cue), None);

    // A redemption keeps its turn, marked as missing, and sends nothing.
    let (_, mut rx) = r.bus.subscribe();
    assert!(
        r.service
            .receive_redemption(&redemption(REWARD, Added), Source::Twitch)
    );
    let playing = status
        .wait_for(|s| s.current.as_ref().is_some_and(|c| c.problem.is_some()))
        .await
        .unwrap()
        .current
        .clone()
        .unwrap();
    assert_eq!(playing.problem, Some(Problem::SoundMissing));
    assert!(rx.try_recv().is_err());
}

#[tokio::test]
async fn the_test_button_and_the_console_play_a_combo_as_a_simulation() {
    let r = rig(Duration::ZERO);
    let a = r.file("a.wav", Some(400)).await;
    let combo = r.combo(50, vec![play(&a, 100, 2, 100)]).await;
    r.call(
        "PUT",
        "/api/admin/sounds/volume",
        Some(json!({ "volume": 80 })),
    )
    .await;
    let (_, mut rx) = r.bus.subscribe();

    for uri in [
        format!("/api/admin/sounds/{combo}/play"),
        format!("/api/console/sounds/{combo}/play"),
    ] {
        r.call("POST", &uri, None).await;
        let event: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(
            (event["type"].as_str(), event["source"].as_str()),
            (Some("sound.play"), Some("simulation"))
        );
        // 100% × 50% × 80% = 40%.
        assert_eq!(
            event["payload"],
            json!({ "timeline": [point(&a, 0, 40), point(&a, 100, 40)], "durationMs": 500 })
        );
    }
}
