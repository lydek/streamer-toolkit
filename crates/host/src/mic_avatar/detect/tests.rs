use std::{sync::Mutex, time::Duration};

use super::*;
use axum::{body::Body, http::Request};
use futures_util::StreamExt;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use toolkit_core::streaming::{Input, Scene};
use tower::ServiceExt;

const LOUD: f32 = -20.0;
const QUIET: f32 = -80.0;

/// 30 % is -42 dB.
fn tune(smoothing: u8, afk_minutes: u8) -> Tune {
    Tune::from(&MicAvatarSettings {
        input: None,
        threshold: 30,
        smoothing,
        afk_minutes,
        ..MicAvatarSettings::default()
    })
}

/// Feeds `level` every 50 ms from `from` to `to` (inclusive) and returns the track after the last one.
fn run(mut track: Track, level: Option<f32>, from: u64, to: u64, tune: Tune) -> Track {
    for now in (from..=to).step_by(50) {
        track = step(track, level, now, tune);
    }
    track
}

#[test]
fn the_threshold_sits_on_the_mixers_meter_scale() {
    let at = |threshold| {
        Tune::from(&MicAvatarSettings {
            threshold,
            ..MicAvatarSettings::default()
        })
        .threshold_db
    };
    assert_eq!((at(0), at(50), at(100)), (-60.0, -30.0, 0.0));
    let t = tune(60, 3);
    assert_eq!((t.rise_ms, t.fall_ms, t.afk_ms), (120, 300, 180_000));
}

#[test]
fn a_short_sound_at_60_percent_smoothing_is_not_talking() {
    let t = tune(60, 0);
    // 100 ms of keyboard clack, then quiet.
    let track = run(Track::new(0), Some(LOUD), 0, 100, t);
    assert_eq!(track.mood, Mood::Idle);
    let track = run(track, Some(QUIET), 150, 1000, t);
    assert_eq!(track.mood, Mood::Idle);
    // The clack started over: the next one is short again.
    assert_eq!(
        run(track, Some(LOUD), 1050, 1100, t).mood,
        Mood::Idle,
        "the earlier clack is forgotten"
    );
}

#[test]
fn speech_becomes_talking_after_the_smoothing_time_and_a_pause_holds_for_the_fall_time() {
    let t = tune(60, 0);
    let track = run(Track::new(0), Some(LOUD), 0, 100, t);
    assert_eq!(track.mood, Mood::Idle, "100 ms is under 120 ms");
    let track = step(track, Some(LOUD), 150, t);
    assert_eq!(track.mood, Mood::Talking);
    // A breath: under 300 ms below the threshold keeps talking, 300 ms ends it.
    let track = run(track, Some(QUIET), 200, 450, t);
    assert_eq!(track.mood, Mood::Talking);
    assert_eq!(step(track, Some(QUIET), 500, t).mood, Mood::Idle);
    // Speech again within the pause starts the hold over.
    let track = run(track, Some(LOUD), 500, 600, t);
    assert_eq!(run(track, Some(QUIET), 650, 850, t).mood, Mood::Talking);
}

#[test]
fn zero_smoothing_follows_the_level_at_once() {
    let t = tune(0, 0);
    let track = step(Track::new(0), Some(LOUD), 0, t);
    assert_eq!(track.mood, Mood::Talking);
    assert_eq!(step(track, Some(QUIET), 50, t).mood, Mood::Idle);
}

#[test]
fn no_talking_for_the_set_minutes_is_afk_counted_from_the_last_talking() {
    let t = tune(0, 2);
    let talked = run(Track::new(0), Some(LOUD), 0, 1000, t);
    assert_eq!(talked.mood, Mood::Talking);
    let almost = run(talked, Some(QUIET), 1050, 120_950, t);
    assert_eq!(
        almost.mood,
        Mood::Idle,
        "119.95 s since the last loud level"
    );
    let away = step(almost, Some(QUIET), 121_000, t);
    assert_eq!(away.mood, Mood::Afk);
    // Silence keeps it AFK; talking brings it back.
    assert_eq!(step(away, Some(QUIET), 121_050, t).mood, Mood::Afk);
    assert_eq!(step(away, Some(LOUD), 121_050, t).mood, Mood::Talking);
}

#[test]
fn a_sound_too_short_to_be_talking_does_not_stop_the_afk_timer() {
    let t = tune(60, 1);
    let track = run(Track::new(0), Some(QUIET), 0, 59_000, t);
    let track = run(track, Some(LOUD), 59_050, 59_100, t);
    assert_eq!(track.mood, Mood::Idle);
    let track = run(track, Some(QUIET), 59_150, 60_000, t);
    assert_eq!(
        track.mood,
        Mood::Afk,
        "counted from the start, not from the clack"
    );
}

#[test]
fn afk_counts_from_when_reading_started_and_zero_minutes_never_switches() {
    let t = tune(60, 1);
    assert_eq!(
        run(Track::new(10_000), Some(QUIET), 10_000, 69_950, t).mood,
        Mood::Idle
    );
    assert_eq!(
        step(Track::new(10_000), Some(QUIET), 70_000, t).mood,
        Mood::Afk
    );
    let never = tune(60, 0);
    assert_eq!(
        step(Track::new(0), Some(QUIET), 86_400_000, never).mood,
        Mood::Idle
    );
    // Turned to 0 while AFK: back to idle.
    let afk = step(Track::new(0), Some(QUIET), 60_000, t);
    assert_eq!(afk.mood, Mood::Afk);
    assert_eq!(step(afk, Some(QUIET), 60_050, never).mood, Mood::Idle);
}

#[test]
fn nothing_to_read_is_idle_and_starts_the_afk_timer_over() {
    let t = tune(0, 1);
    let afk = step(Track::new(0), Some(QUIET), 60_000, t);
    assert_eq!(afk.mood, Mood::Afk);
    let lost = step(afk, None, 61_000, t);
    assert_eq!((lost.mood, lost.quiet_since), (Mood::Idle, 61_000));
    assert_eq!(step(lost, Some(QUIET), 120_950, t).mood, Mood::Idle);
    assert_eq!(step(lost, Some(QUIET), 121_000, t).mood, Mood::Afk);
    // Talking is cut short too.
    let talking = step(Track::new(0), Some(LOUD), 0, t);
    assert_eq!(step(talking, None, 50, t).mood, Mood::Idle);
}

fn state(inputs: &[(&str, bool)]) -> StreamingState {
    StreamingState {
        scene: Some("main".into()),
        scenes: vec![Scene {
            name: "main".into(),
            items: vec![],
        }],
        inputs: inputs
            .iter()
            .map(|(name, muted)| Input {
                name: (*name).into(),
                muted: *muted,
                ..Input::default()
            })
            .collect(),
        ..StreamingState::default()
    }
}

fn meter(name: &str, peak_db: f32) -> InputMeter {
    InputMeter {
        name: name.into(),
        peak_db,
    }
}

#[test]
fn the_chosen_inputs_level_is_read_unless_there_is_nothing_to_read() {
    let on = state(&[("Mic", false), ("Game", false)]);
    let meters = [meter("Game", -5.0), meter("Mic", -33.5)];
    assert_eq!(reading(Some("Mic"), &on, &meters), Some(-33.5));
    // No mic chosen, OBS not connected, or the input gone from OBS: nothing to read.
    assert_eq!(reading(None, &on, &meters), None);
    assert_eq!(
        reading(Some("Mic"), &StreamingState::default(), &meters),
        None
    );
    assert_eq!(reading(Some("Old mic"), &on, &meters), None);
}

#[test]
fn a_muted_or_unmetered_input_is_silent_not_gone() {
    let meters = [meter("Mic", -10.0)];
    // Muted: whatever its meter reads.
    assert_eq!(
        reading(Some("Mic"), &state(&[("Mic", true)]), &meters),
        Some(SILENT_DB)
    );
    // In OBS's list but not metered (OBS meters active inputs only).
    assert_eq!(
        reading(Some("Mic"), &state(&[("Mic", false)]), &[]),
        Some(SILENT_DB)
    );
}

/// A bus, the connection counts and fake OBS around a running [`start`], with the overlay socket served.
struct Rig {
    bus: Arc<EventBus>,
    modules: Arc<Modules>,
    obs: watch::Sender<StreamingState>,
    meters: Arc<Mutex<Vec<InputMeter>>>,
    port: u16,
    _tmp: tempfile::TempDir,
    _detection: Arc<Detection>,
}

impl Rig {
    async fn new(mic: Option<&str>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        settings::update(tmp.path(), |s| {
            s.mic_avatar = MicAvatarSettings {
                input: mic.map(str::to_owned),
                threshold: 30,
                smoothing: 0,
                afk_minutes: 0,
                ..MicAvatarSettings::default()
            };
        })
        .unwrap();
        let bus = Arc::new(EventBus::default());
        let modules = Arc::new(Modules::load(tmp.path().to_path_buf()));
        let watchers = Arc::new(OverlayConnections::default());
        let (obs, states) = watch::channel(state(&[("Mic", false)]));
        let meters = Arc::new(Mutex::new(vec![meter("Mic", QUIET)]));
        let read = meters.clone();
        let detection = start(
            tmp.path().to_path_buf(),
            bus.clone(),
            modules.clone(),
            watchers.clone(),
            states,
            Arc::new(move || read.lock().unwrap().clone()),
        );
        let app = Router::new()
            .route("/ws/overlay", get(crate::overlay::ws))
            .with_state(crate::overlay::OverlayState {
                bus: bus.clone(),
                connections: watchers,
            });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await });
        Self {
            bus,
            modules,
            obs,
            meters,
            port,
            _tmp: tmp,
            _detection: detection,
        }
    }

    async fn socket(&self, kind: &str) -> Socket {
        let url = format!("ws://127.0.0.1:{}/ws/overlay?kind={kind}", self.port);
        tokio_tungstenite::connect_async(url).await.unwrap().0
    }

    fn speak(&self, db: f32) {
        *self.meters.lock().unwrap() = vec![meter("Mic", db)];
    }
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn next_json(socket: &mut Socket) -> Value {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .expect("a frame in time")
            .expect("the socket stays open")
            .unwrap();
        if let WsMessage::Text(text) = frame {
            return serde_json::from_str(text.as_str()).unwrap();
        }
    }
}

/// The next `mic-avatar.state` after the snapshot, as its state.
async fn next_state(socket: &mut Socket) -> String {
    loop {
        let msg = next_json(socket).await;
        if msg["type"] == STATE_EVENT {
            return msg["payload"]["state"].as_str().unwrap().to_owned();
        }
    }
}

fn snapshot_state(snapshot: &Value) -> Vec<&str> {
    snapshot["payload"][STATE_EVENT]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["payload"]["state"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn every_snapshot_has_the_state_idle_from_the_start() {
    let rig = Rig::new(Some("Mic")).await;
    let mut socket = rig.socket("mic-avatar").await;
    let snapshot = next_json(&mut socket).await;
    assert_eq!(snapshot["type"], "snapshot");
    assert_eq!(snapshot_state(&snapshot), ["idle"]);
}

#[tokio::test]
async fn an_overlay_socket_gets_the_state_from_the_mic_and_idle_again_when_the_module_goes_off() {
    let rig = Rig::new(Some("Mic")).await;
    let mut socket = rig.socket("mic-avatar").await;
    assert_eq!(next_json(&mut socket).await["type"], "snapshot");
    rig.speak(LOUD);
    assert_eq!(next_state(&mut socket).await, "talking");
    rig.speak(QUIET);
    assert_eq!(next_state(&mut socket).await, "idle");
    rig.speak(LOUD);
    assert_eq!(next_state(&mut socket).await, "talking");
    rig.modules.set_enabled(modules::MIC_AVATAR, false).unwrap();
    assert_eq!(next_state(&mut socket).await, "idle");
    // Off, it stays idle however loud the mic is.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut late = rig.socket("mic-avatar").await;
    assert_eq!(snapshot_state(&next_json(&mut late).await), ["idle"]);
}

#[tokio::test]
async fn a_muted_mic_or_one_gone_from_obs_is_idle_and_closing_the_socket_stops_the_reading() {
    let rig = Rig::new(Some("Mic")).await;
    let mut socket = rig.socket("mic-avatar").await;
    next_json(&mut socket).await;
    rig.speak(LOUD);
    assert_eq!(next_state(&mut socket).await, "talking");
    rig.obs.send_replace(state(&[("Mic", true)]));
    assert_eq!(next_state(&mut socket).await, "idle");
    rig.obs.send_replace(state(&[("Mic", false)]));
    assert_eq!(next_state(&mut socket).await, "talking");
    rig.obs.send_replace(state(&[("Other", false)]));
    assert_eq!(next_state(&mut socket).await, "idle");
    rig.obs.send_replace(state(&[("Mic", false)]));
    assert_eq!(next_state(&mut socket).await, "talking");
    // Nobody shows it any more: idle at once, so a later snapshot is not stale.
    drop(socket);
    tokio::time::sleep(Duration::from_millis(300)).await;
    rig.speak(LOUD);
    let snapshot: Value = serde_json::from_str(&rig.bus.subscribe().0).unwrap();
    assert_eq!(snapshot_state(&snapshot), ["idle"]);
}

#[tokio::test]
async fn without_a_chosen_mic_the_state_stays_idle() {
    let rig = Rig::new(None).await;
    let mut socket = rig.socket("mic-avatar").await;
    next_json(&mut socket).await;
    rig.speak(LOUD);
    let quiet = tokio::time::timeout(Duration::from_millis(400), next_json(&mut socket)).await;
    assert!(quiet.is_err(), "no state change: {quiet:?}");
}

async fn call(app: &Router, method: &str, body: Option<Value>) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri("/api/admin/mic-avatar/detect")
        .header("content-type", "application/json")
        .body(Body::from(body.map(|b| b.to_string()).unwrap_or_default()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn the_mic_and_tuning_are_saved_in_settings_and_followed_at_once() {
    let rig = Rig::new(None).await;
    let dir = rig._tmp.path();
    let app = routes(rig._detection.clone());
    let (status, defaults) = call(&app, "GET", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        defaults,
        json!({ "input": null, "threshold": 30, "smoothing": 0, "afkMinutes": 0 })
    );
    let mut socket = rig.socket("mic-avatar").await;
    next_json(&mut socket).await;
    rig.speak(LOUD);
    let body = json!({ "input": "Mic", "threshold": 50, "smoothing": 0, "afkMinutes": 5 });
    assert_eq!(
        call(&app, "PUT", Some(body.clone())).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(next_state(&mut socket).await, "talking");
    // 50 % is -30 dB: a level below it no longer talks.
    rig.speak(-35.0);
    assert_eq!(next_state(&mut socket).await, "idle");
    assert_eq!(call(&app, "GET", None).await.1, body);
    let saved = settings::load(dir).mic_avatar;
    assert_eq!(
        (saved.input.as_deref(), saved.threshold, saved.afk_minutes),
        (Some("Mic"), 50, 5)
    );
    // Not the mixer's mic.
    assert_eq!(settings::load(dir).mixer_mic, None);
}

#[tokio::test]
async fn values_out_of_range_are_refused_and_nothing_changes() {
    let rig = Rig::new(Some("Mic")).await;
    let app = routes(rig._detection.clone());
    let ok = json!({ "input": "Mic", "threshold": 30, "smoothing": 0, "afkMinutes": 0 });
    for (field, bad) in [
        ("threshold", json!(101)),
        ("smoothing", json!(101)),
        ("afkMinutes", json!(61)),
        ("afkMinutes", json!(-1)),
        ("input", json!("")),
        ("input", json!("a\nb")),
        ("input", json!("x".repeat(257))),
    ] {
        let mut body = ok.clone();
        body[field] = bad.clone();
        let (status, err) = call(&app, "PUT", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field} {bad}");
        assert_eq!(err["code"], "mic_avatar.invalid_detect");
    }
    assert_eq!(
        call(&app, "PUT", Some(json!("nope"))).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(call(&app, "GET", None).await.1, ok);
    // Clearing the mic with null is fine.
    let cleared = json!({ "input": null, "threshold": 0, "smoothing": 100, "afkMinutes": 60 });
    assert_eq!(
        call(&app, "PUT", Some(cleared.clone())).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(call(&app, "GET", None).await.1, cleared);
}
