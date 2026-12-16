use super::*;
use crate::domain::MAX_BYTES;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
    response::Response,
};
use std::collections::BTreeMap;
use toolkit_core::settings::SoundEntry;
use tower::ServiceExt;

mod combos;
mod timeline;

pub(crate) const WAV: &[u8] = b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0";

fn app(dir: &std::path::Path) -> Router {
    let modules = Arc::new(toolkit_core::modules::Modules::load(dir.to_path_buf()));
    let service = Arc::new(SoundService::new(
        dir.to_path_buf(),
        modules,
        Arc::new(EventBus::default()),
        toolkit_core::presentation::Presenter::start(
            toolkit_core::presentation::DEFAULT_GAP,
            |_| true,
        ),
    ));
    routes(service.clone()).merge(file_routes(service))
}

async fn send(app: &Router, req: Request<Body>) -> (StatusCode, Response) {
    let res = app.clone().oneshot(req).await.unwrap();
    (res.status(), res)
}

async fn json(res: Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn upload(name: &str, body: impl Into<Body>) -> Request<Body> {
    Request::post(format!("/api/admin/sounds?name={name}"))
        .body(body.into())
        .unwrap()
}

#[tokio::test]
async fn import_copies_the_file_under_a_new_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app = app(&dir);
    let (status, res) = send(&app, upload("..%2F..%2Fbell.WAV", WAV)).await;
    assert_eq!(status, StatusCode::OK);
    let sound = json(res).await;
    assert_eq!(sound["label"], "bell");
    assert_eq!(sound["volume"], 100);
    let id = sound["id"].as_str().unwrap();
    assert_eq!(uuid::Uuid::parse_str(id).unwrap().get_version_num(), 7);
    let files: Vec<_> = std::fs::read_dir(dir.join("sounds"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(
        files,
        [format!("{id}.wav")],
        "named by the ID, never the file name"
    );
    assert!(!dir.join("bell.WAV").exists() && !dir.parent().unwrap().join("bell.WAV").exists());

    let (status, res) = send(
        &app,
        Request::get(format!("/sounds/{id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let h = res.headers();
    assert_eq!(h[header::CONTENT_TYPE], "audio/wav");
    assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    let body = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(&body[..], WAV);

    let (_, res) = send(
        &app,
        Request::get("/api/admin/sounds")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(json(res).await["sounds"][0]["id"], id);
}

#[tokio::test]
async fn only_mp3_wav_and_ogg_up_to_10_mb_are_taken() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app = app(&dir);
    for (name, body) in [
        ("x.mp3", WAV.to_vec()),
        ("x.html", b"<script>".to_vec()),
        ("x.wav", Vec::new()),
    ] {
        let (status, res) = send(&app, upload(name, body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name}");
        assert_eq!(json(res).await["code"], "sound.unsupported_type");
    }
    let mut big = WAV.to_vec();
    big.resize(MAX_BYTES + 1, 0);
    let (status, res) = send(&app, upload("x.wav", big.clone())).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(json(res).await["code"], "sound.too_large");
    big.truncate(MAX_BYTES);
    assert_eq!(
        send(&app, upload("x.wav", big)).await.0,
        StatusCode::OK,
        "exactly 10 MB"
    );
}

#[tokio::test]
async fn rename_change_volume_and_delete() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app = app(&dir);
    let id = json(send(&app, upload("a.wav", WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let put = |body: serde_json::Value| {
        Request::put(format!("/api/admin/sounds/{id}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let (status, res) = send(
        &app,
        put(serde_json::json!({ "label": " Ding ", "volume": 40 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        json(res).await,
        serde_json::json!({
            "id": id, "label": "Ding", "volume": 40, "kind": "file", "steps": [], "used_by": [],
            "used_by_combos": [], "duration_ms": null
        })
    );
    for bad in [
        serde_json::json!({ "label": " ", "volume": 40 }),
        serde_json::json!({ "label": "a", "volume": 101 }),
    ] {
        assert_eq!(send(&app, put(bad)).await.0, StatusCode::BAD_REQUEST);
    }

    let delete = || {
        Request::delete(format!("/api/admin/sounds/{id}"))
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(send(&app, delete()).await.0, StatusCode::NO_CONTENT);
    assert_eq!(send(&app, delete()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        std::fs::read_dir(dir.join("sounds")).unwrap().count(),
        0,
        "file removed"
    );
    let file = Request::get(format!("/sounds/{id}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, file).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_file_route_serves_library_sounds_only() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app = app(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("settings.json"), "{}").unwrap();
    for path in [
        "/sounds/settings.json",
        "/sounds/..%2Fsettings.json",
        "/sounds/x",
    ] {
        let req = Request::get(path).body(Body::empty()).unwrap();
        assert_eq!(send(&app, req).await.0, StatusCode::NOT_FOUND, "{path}");
    }
    // An edited settings.json cannot point the route outside `sounds/`.
    toolkit_core::settings::update(&dir, |s| {
        s.sound.library.push(SoundEntry {
            id: "../settings".into(),
            label: "x".into(),
            volume: 100,
            format: "json".into(),
            duration_ms: None,
            ..Default::default()
        })
    })
    .unwrap();
    let req = Request::get("/sounds/..%2Fsettings")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, req).await.0, StatusCode::NOT_FOUND);
}

fn choose(slot: &str, sound: serde_json::Value) -> Request<Body> {
    Request::put(format!("/api/admin/sounds/slots/{slot}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            serde_json::json!({ "sound": sound }).to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn the_master_volume_applies_to_reward_alert_and_check_in_sounds() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let bus = Arc::new(EventBus::default());
    let service = Arc::new(SoundService::new(
        dir.clone(),
        Arc::new(toolkit_core::modules::Modules::load(dir.clone())),
        bus.clone(),
        toolkit_core::presentation::Presenter::start(
            toolkit_core::presentation::DEFAULT_GAP,
            |_| true,
        ),
    ));
    let app = routes(service.clone());
    let id = json(send(&app, upload("a.wav", WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for slot in ["alert.follow", "checkin", "reward.r1"] {
        send(&app, choose(slot, id.as_str().into())).await;
    }
    let volume = |v: serde_json::Value| {
        Request::put("/api/admin/sounds/volume")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::json!({ "volume": v }).to_string()))
            .unwrap()
    };
    assert_eq!(
        json(
            send(
                &app,
                Request::get("/api/admin/sounds")
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .1
        )
        .await["volume"],
        100
    );
    assert_eq!(
        send(&app, volume(101.into())).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(&app, volume(50.into())).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        json(
            send(
                &app,
                Request::get("/api/admin/sounds")
                    .body(Body::empty())
                    .unwrap()
            )
            .await
            .1
        )
        .await["volume"],
        50
    );

    let half = |kind| Cue::File {
        id: id.clone(),
        volume: kind,
    };
    assert_eq!(service.alert("follow"), half(50));
    assert_eq!(service.checkin(false), half(50));
    assert_eq!(service.cue("reward.r1"), half(50));
    // The built-in alert sound too.
    assert_eq!(
        AlertSound::from(service.alert("raid")),
        AlertSound::BuiltIn { volume: 30 }
    );
    // The test button plays it as OBS would.
    let (_, mut events) = bus.subscribe();
    service.play_test(&id).unwrap();
    let played: serde_json::Value = serde_json::from_str(&events.recv().await.unwrap()).unwrap();
    assert_eq!(played["payload"]["volume"], 50);
}

#[tokio::test]
async fn each_alert_keeps_its_own_built_in_volume() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app = app(&dir);
    let set = |slot: &str, sound: serde_json::Value, volume: serde_json::Value| {
        Request::put(format!("/api/admin/sounds/slots/{slot}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({ "sound": sound, "built_in_volume": volume }).to_string(),
            ))
            .unwrap()
    };
    let volumes = |app: Router| async move {
        let list = Request::get("/api/admin/sounds")
            .body(Body::empty())
            .unwrap();
        json(send(&app, list).await.1).await["built_in_volumes"].clone()
    };
    assert_eq!(volumes(app.clone()).await["alert.follow"], 60);
    for (slot, volume) in [("alert.follow", 20), ("alert.subscribe", 90)] {
        let res = send(&app, set(slot, serde_json::Value::Null, volume.into())).await;
        assert_eq!(res.0, StatusCode::NO_CONTENT);
    }
    // Muting keeps the volume for when the built-in sound comes back.
    send(&app, choose("alert.follow", "silent".into())).await;
    // Saved: a new service over the same folder reads them.
    let again = self::app(&dir);
    let saved = volumes(again).await;
    assert_eq!(
        (
            &saved["alert.follow"],
            &saved["alert.subscribe"],
            &saved["alert.raid"]
        ),
        (&20.into(), &90.into(), &60.into())
    );
    for (slot, volume) in [("alert.follow", 101), ("checkin", 50), ("reward.r1", 50)] {
        let res = send(&app, set(slot, serde_json::Value::Null, volume.into())).await;
        assert_eq!(res.0, StatusCode::BAD_REQUEST, "{slot} {volume}");
    }
}

#[tokio::test]
async fn slots_play_their_choice_and_fall_back_when_the_sound_is_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let modules = Arc::new(toolkit_core::modules::Modules::load(dir.clone()));
    let service = Arc::new(SoundService::new(
        dir.clone(),
        modules.clone(),
        Arc::new(EventBus::default()),
        toolkit_core::presentation::Presenter::start(
            toolkit_core::presentation::DEFAULT_GAP,
            |_| true,
        ),
    ));
    let app = routes(service.clone());
    let id = json(send(&app, upload("a.wav", WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Nothing chosen: alerts keep the built-in sound, check-ins are silent.
    assert_eq!(
        AlertSound::from(service.alert("follow")),
        AlertSound::BuiltIn { volume: 60 }
    );
    assert_eq!(PlaySound::from_cue(service.checkin(false)), None);

    for (slot, choice) in [
        ("alert.follow", id.as_str()),
        ("checkin.full", id.as_str()),
        ("alert.raid", "silent"),
    ] {
        assert_eq!(
            send(&app, choose(slot, choice.into())).await.0,
            StatusCode::NO_CONTENT,
            "{slot}"
        );
    }
    let file = AlertSound::File {
        url: format!("/sounds/{id}"),
        volume: 100,
    };
    assert_eq!(AlertSound::from(service.alert("follow")), file);
    assert_eq!(AlertSound::from(service.alert("raid")), AlertSound::Silent);
    assert_eq!(
        AlertSound::from(service.alert("cheer")),
        AlertSound::BuiltIn { volume: 60 }
    );
    assert_eq!(
        PlaySound::from_cue(service.checkin(true)),
        Some(PlaySound {
            url: format!("/sounds/{id}"),
            volume: 100
        })
    );
    assert_eq!(PlaySound::from_cue(service.checkin(false)), None);

    let (_, res) = send(
        &app,
        Request::get("/api/admin/sounds")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let library = json(res).await;
    assert_eq!(
        library["sounds"][0]["used_by"],
        serde_json::json!(["alert.follow", "checkin.full"])
    );
    assert_eq!(library["slots"]["alert.raid"], "silent");

    for (slot, choice, status, code) in [
        (
            "alert.host",
            serde_json::json!(id),
            StatusCode::BAD_REQUEST,
            "sound.unknown_slot",
        ),
        (
            "checkin.half",
            serde_json::Value::Null,
            StatusCode::BAD_REQUEST,
            "sound.unknown_slot",
        ),
        (
            "checkin",
            serde_json::json!("nope"),
            StatusCode::NOT_FOUND,
            "sound.not_found",
        ),
    ] {
        let (got, res) = send(&app, choose(slot, choice)).await;
        assert_eq!(
            (got, json(res).await["code"].clone()),
            (status, code.into()),
            "{slot}"
        );
    }

    // While the module is off every slot plays its default.
    modules
        .set_enabled(toolkit_core::modules::SOUND, false)
        .unwrap();
    assert_eq!(
        AlertSound::from(service.alert("follow")),
        AlertSound::BuiltIn { volume: 60 }
    );
    assert_eq!(PlaySound::from_cue(service.checkin(true)), None);
    modules
        .set_enabled(toolkit_core::modules::SOUND, true)
        .unwrap();

    let delete = Request::delete(format!("/api/admin/sounds/{id}"))
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, delete).await.0, StatusCode::NO_CONTENT);
    assert_eq!(
        AlertSound::from(service.alert("follow")),
        AlertSound::BuiltIn { volume: 60 }
    );
    assert_eq!(PlaySound::from_cue(service.checkin(true)), None);
    assert_eq!(
        service.slots(),
        BTreeMap::from([("alert.raid".to_owned(), "silent".into())]),
        "only the slots that played it are reset"
    );
    // Back to the default with `null`.
    assert_eq!(
        send(&app, choose("alert.raid", serde_json::Value::Null))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert!(service.slots().is_empty());
}

#[tokio::test]
async fn the_admin_window_records_each_sounds_length() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app = app(&dir);
    let id = json(send(&app, upload("bell.wav", WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let set = |id: &str, body: serde_json::Value| {
        Request::put(format!("/api/admin/sounds/{id}/duration"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let list = || {
        Request::get("/api/admin/sounds")
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(
        json(send(&app, list()).await.1).await["sounds"][0]["duration_ms"],
        serde_json::Value::Null,
        "unmeasured after import"
    );
    let ok = send(&app, set(&id, serde_json::json!({"duration_ms": 1500}))).await;
    assert_eq!(ok.0, StatusCode::NO_CONTENT);
    assert_eq!(
        json(send(&app, list()).await.1).await["sounds"][0]["duration_ms"],
        1500
    );
    for bad in [
        serde_json::json!({"duration_ms": 0}),
        serde_json::json!({"duration_ms": 6 * 60 * 60 * 1000 + 1}),
        serde_json::json!({"duration_ms": "1500"}),
    ] {
        assert_eq!(send(&app, set(&id, bad)).await.0, StatusCode::BAD_REQUEST);
    }
    let missing = set("nope", serde_json::json!({"duration_ms": 1500}));
    assert_eq!(send(&app, missing).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_reward_sound_holds_the_queue_for_its_length() {
    use toolkit_core::events::RedemptionChange::Added;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let bus = Arc::new(EventBus::default());
    let modules = Arc::new(toolkit_core::modules::Modules::load(dir.clone()));
    let gap = std::time::Duration::from_millis(10);
    let service = Arc::new(SoundService::new(
        dir.clone(),
        modules,
        bus.clone(),
        toolkit_core::presentation::Presenter::start(gap, |_| true),
    ));
    let app = routes(service.clone());
    let id = json(send(&app, upload("bell.wav", WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let reward = "92af127c-7326-4483-a52b-b0da0be61c01";
    send(&app, choose(&format!("reward.{reward}"), id.clone().into())).await;
    service.set_duration(&id, 300).unwrap();
    let (_, mut rx) = bus.subscribe();

    service.receive_redemption(&redemption(reward, Added), Source::Twitch);
    service.receive_redemption(&redemption(reward, Added), Source::Twitch);
    rx.recv().await.unwrap();
    let first = std::time::Instant::now();
    rx.recv().await.unwrap();
    assert!(
        first.elapsed() >= std::time::Duration::from_millis(300),
        "the second waits until the first has played"
    );
}

#[tokio::test]
async fn a_reward_sound_whose_file_is_gone_is_marked_and_plays_nothing() {
    use toolkit_core::events::RedemptionChange::Added;
    use toolkit_core::presentation::{Problem, Subject};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let bus = Arc::new(EventBus::default());
    let modules = Arc::new(toolkit_core::modules::Modules::load(dir.clone()));
    let presenter =
        toolkit_core::presentation::Presenter::start(std::time::Duration::ZERO, |_| true);
    let mut status = presenter.subscribe(toolkit_core::presentation::Stage::Sound);
    let service = Arc::new(SoundService::new(
        dir.clone(),
        modules,
        bus.clone(),
        presenter,
    ));
    let app = routes(service.clone());
    let id = json(send(&app, upload("bell.wav", WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let reward = "92af127c-7326-4483-a52b-b0da0be61c01";
    send(&app, choose(&format!("reward.{reward}"), id.clone().into())).await;
    assert!(!service.file_missing(&id));
    std::fs::remove_file(service.file(&id).unwrap().0).unwrap();
    assert!(service.file_missing(&id));
    let (_, mut rx) = bus.subscribe();

    service.receive_redemption(&redemption(reward, Added), Source::Twitch);
    let playing = status
        .wait_for(|s| s.current.as_ref().is_some_and(|c| c.problem.is_some()))
        .await
        .unwrap()
        .current
        .clone()
        .unwrap();
    assert_eq!(playing.problem, Some(Problem::SoundMissing));
    assert_eq!(
        playing.subject,
        Subject::Sound {
            sound: "bell".into(),
            viewer: "Viewer".into()
        }
    );
    assert!(rx.try_recv().is_err(), "nothing sent to the sound overlay");
}

fn redemption(
    reward: &str,
    change: toolkit_core::events::RedemptionChange,
) -> toolkit_core::events::ChannelPointsRedemption {
    toolkit_core::events::ChannelPointsRedemption {
        id: "r-1".into(),
        change,
        user_id: "1".into(),
        user_login: "viewer".into(),
        user_name: "Viewer".into(),
        reward_id: reward.into(),
        reward_title: "Bell".into(),
        reward_cost: 100,
        user_input: String::new(),
        status: toolkit_core::events::RedemptionStatus::Unfulfilled,
        redeemed_at: "2026-11-17T10:00:00Z".into(),
    }
}

#[tokio::test]
async fn new_redemptions_of_a_mapped_reward_play_its_sound_once_and_live_only() {
    use toolkit_core::events::RedemptionChange::{Added, Updated};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let bus = Arc::new(EventBus::default());
    let modules = Arc::new(toolkit_core::modules::Modules::load(dir.clone()));
    let service = Arc::new(SoundService::new(
        dir.clone(),
        modules.clone(),
        bus.clone(),
        toolkit_core::presentation::Presenter::start(
            toolkit_core::presentation::DEFAULT_GAP,
            |_| true,
        ),
    ));
    let app = routes(service.clone());
    let id = json(send(&app, upload("bell.wav", WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let reward = "92af127c-7326-4483-a52b-b0da0be61c01";
    assert_eq!(
        send(&app, choose(&format!("reward.{reward}"), id.clone().into()))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let (_, mut rx) = bus.subscribe();

    service.receive_redemption(&redemption(reward, Updated), Source::Twitch);
    service.receive_redemption(&redemption("other-reward", Added), Source::Twitch);
    assert!(!service.receive_redemption(&redemption(reward, Added), Source::Simulation));
    modules
        .set_enabled(toolkit_core::modules::SOUND, false)
        .unwrap();
    service.receive_redemption(&redemption(reward, Added), Source::Twitch);
    modules
        .set_enabled(toolkit_core::modules::SOUND, true)
        .unwrap();
    assert!(
        rx.try_recv().is_err(),
        "status changes, other rewards, simulated redemptions and a disabled module play nothing"
    );

    service.receive_redemption(&redemption(reward, Added), Source::Twitch);
    // The presentation queue publishes it on its own task.
    let event: serde_json::Value = serde_json::from_str(&rx.recv().await.unwrap()).unwrap();
    assert_eq!(event["type"], "sound.play");
    assert_eq!(event["source"], "twitch");
    assert_eq!(
        event["payload"],
        serde_json::json!({ "url": format!("/sounds/{id}"), "volume": 100 })
    );
    let typed: SoundPlayEvent = serde_json::from_value(event.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(typed).unwrap(),
        event,
        "the schema type matches the bus"
    );
    let (snapshot, _) = bus.subscribe();
    assert!(
        !snapshot.contains("sound.play"),
        "never replayed to an overlay that connects later"
    );

    // The test button plays any library sound as a simulation.
    let play = |id: &str| {
        Request::post(format!("/api/admin/sounds/{id}/play"))
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(send(&app, play(&id)).await.0, StatusCode::NO_CONTENT);
    let event: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(
        (event["type"].as_str(), event["source"].as_str()),
        (Some("sound.play"), Some("simulation"))
    );
    assert_eq!(send(&app, play("nope")).await.0, StatusCode::NOT_FOUND);

    // Its stop reaches the overlay at once, and is never replayed either.
    let stop = Request::post("/api/admin/sounds/stop")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, stop).await.0, StatusCode::NO_CONTENT);
    let event: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(
        (event["type"].as_str(), event["source"].as_str()),
        (Some("sound.stopped"), Some("simulation"))
    );
    let typed: SoundStoppedEvent = serde_json::from_value(event.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(typed).unwrap(),
        event,
        "the schema type matches the bus"
    );
    let (snapshot, _) = bus.subscribe();
    assert!(!snapshot.contains("sound.stopped"));

    let library = json(
        send(
            &app,
            Request::get("/api/admin/sounds")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .1,
    )
    .await;
    assert_eq!(
        library["sounds"][0]["used_by"],
        serde_json::json!([format!("reward.{reward}")])
    );
}

#[tokio::test(start_paused = true)]
async fn reward_sounds_record_what_became_of_each() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use toolkit_core::{events::RedemptionChange::Added, presentation::Outcome};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let modules = Arc::new(toolkit_core::modules::Modules::load(dir.clone()));
    let open = Arc::new(AtomicBool::new(true));
    let on_air = open.clone();
    let presenter = toolkit_core::presentation::Presenter::start(
        std::time::Duration::from_millis(100),
        move |_| on_air.load(Ordering::Relaxed),
    );
    let service = Arc::new(SoundService::new(
        dir.clone(),
        modules.clone(),
        Arc::new(EventBus::default()),
        presenter.clone(),
    ));
    let app = routes(service.clone());
    let bell = json(send(&app, upload("bell.wav", WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let gone = json(send(&app, upload("gone.wav", WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (reward, id) in [("r-bell", &bell), ("r-gone", &gone)] {
        send(
            &app,
            choose(&format!("reward.{reward}"), id.as_str().into()),
        )
        .await;
    }
    std::fs::remove_file(dir.join("sounds").join(format!("{gone}.wav"))).unwrap();
    let outcomes = || {
        service
            .recent()
            .into_iter()
            .rev()
            .map(|r| r.outcome)
            .collect::<Vec<_>>()
    };
    let wait = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));

    // Unmeasured sounds hold the queue 5 s each.
    service.receive_redemption(&redemption("r-bell", Added), Source::Twitch);
    service.receive_redemption(&redemption("r-gone", Added), Source::Twitch);
    service.receive_redemption(&redemption("r-bell", Added), Source::Twitch);
    assert_eq!(outcomes(), [None, None, None], "queued");
    wait(5_500).await;
    modules
        .set_enabled(toolkit_core::modules::SOUND, false)
        .unwrap();
    wait(11_000).await;
    modules
        .set_enabled(toolkit_core::modules::SOUND, true)
        .unwrap();
    open.store(false, Ordering::Relaxed);
    service.receive_redemption(&redemption("r-bell", Added), Source::Twitch);
    wait(500).await;
    open.store(true, Ordering::Relaxed);
    for _ in 0..4 {
        service.receive_redemption(&redemption("r-bell", Added), Source::Twitch);
    }
    wait(500).await;
    presenter.skip(None, |_| {});
    wait(500).await;
    presenter.clear(None);
    service.receive_redemption(&redemption("r-bell", Added), Source::Twitch);
    service.receive_redemption(&redemption("r-bell", Added), Source::Twitch);
    wait(500).await;
    presenter.stop(|_, _| {});
    wait(500).await;
    assert_eq!(
        outcomes(),
        [
            Some(Outcome::Played),
            Some(Outcome::SoundMissing),
            Some(Outcome::Declined),
            Some(Outcome::OffAir),
            Some(Outcome::Skipped),
            // The next one was playing by then: 清空排隊 leaves it, the emergency stop ends it.
            Some(Outcome::Stopped),
            Some(Outcome::Cleared),
            Some(Outcome::Cleared),
            Some(Outcome::Stopped),
            Some(Outcome::Stopped),
        ]
    );
    let first = service.recent().pop().unwrap();
    assert_eq!(
        first.subject,
        toolkit_core::presentation::Subject::Sound {
            sound: "bell".into(),
            viewer: "Viewer".into()
        }
    );
}

#[tokio::test]
async fn a_reward_slot_takes_several_sounds_and_picks_another_each_time() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let service = Arc::new(SoundService::new(
        dir.clone(),
        Arc::new(toolkit_core::modules::Modules::load(dir.clone())),
        Arc::new(EventBus::default()),
        toolkit_core::presentation::Presenter::start(
            toolkit_core::presentation::DEFAULT_GAP,
            |_| true,
        ),
    ));
    let app = routes(service.clone());
    let mut ids = Vec::new();
    for name in ["a.wav", "b.wav", "c.wav"] {
        ids.push(
            json(send(&app, upload(name, WAV)).await.1).await["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let several = |slot: &str, list: serde_json::Value| {
        Request::put(format!("/api/admin/sounds/slots/{slot}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({ "sound": null, "sounds": list }).to_string(),
            ))
            .unwrap()
    };

    assert_eq!(
        send(&app, several("reward.r1", serde_json::json!(ids)))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let library = json(
        send(
            &app,
            Request::get("/api/admin/sounds")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .1,
    )
    .await;
    assert_eq!(
        library["slots"]["reward.r1"],
        serde_json::json!(ids),
        "kept as a list"
    );

    // Thirty picks: all three come up, never the same twice in a row (ten missed one in about 1 run of 256).
    let picks: Vec<String> = (0..30)
        .map(|_| match service.cue("reward.r1") {
            crate::domain::Cue::File { id, .. } => id,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(picks.windows(2).all(|w| w[0] != w[1]), "{picks:?}");
    assert!(ids.iter().all(|id| picks.contains(id)), "{picks:?}");

    // A sound chosen twice is kept once, in the order chosen.
    let twice = serde_json::json!([ids[1], ids[0], ids[1]]);
    send(&app, several("reward.r3", twice)).await;
    assert_eq!(
        service.slots()["reward.r3"],
        toolkit_core::settings::SlotValue::Many(vec![ids[1].clone(), ids[0].clone()])
    );

    // A file gone from disk is never picked while another is there; with all gone one is still picked, to play as
    // missing.
    let (path, _) = service.file(&ids[0]).unwrap();
    std::fs::remove_file(&path).unwrap();
    for _ in 0..10 {
        match service.cue("reward.r1") {
            crate::domain::Cue::File { id, .. } => assert_ne!(id, ids[0]),
            other => panic!("{other:?}"),
        }
    }
    for id in &ids[1..] {
        std::fs::remove_file(service.file(id).unwrap().0).unwrap();
    }
    assert!(matches!(
        service.cue("reward.r1"),
        crate::domain::Cue::File { .. }
    ));

    // Only reward slots take a list, of 1 to 20 sounds, all in the library.
    for (slot, list, status) in [
        (
            "alert.follow",
            serde_json::json!(ids),
            StatusCode::BAD_REQUEST,
        ),
        ("reward.r2", serde_json::json!([]), StatusCode::BAD_REQUEST),
        (
            "reward.r2",
            serde_json::json!(vec![ids[0].clone(); 21]),
            StatusCode::BAD_REQUEST,
        ),
        (
            "reward.r2",
            serde_json::json!([ids[0], "nope"]),
            StatusCode::NOT_FOUND,
        ),
        (
            "reward.r2",
            serde_json::json!([ids[0], "silent"]),
            StatusCode::NOT_FOUND,
        ),
    ] {
        assert_eq!(send(&app, several(slot, list)).await.0, status, "{slot}");
    }

    // Deleting one keeps the others; deleting all leaves the slot to its default.
    let delete = |id: &str| {
        Request::delete(format!("/api/admin/sounds/{id}"))
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(send(&app, delete(&ids[0])).await.0, StatusCode::NO_CONTENT);
    assert_eq!(
        service.slots()["reward.r1"],
        toolkit_core::settings::SlotValue::Many(ids[1..].to_vec())
    );
    send(&app, delete(&ids[1])).await;
    send(&app, delete(&ids[2])).await;
    assert!(!service.slots().contains_key("reward.r1"));
}

#[test]
fn a_settings_file_from_before_lists_still_reads() {
    let old: toolkit_core::settings::SoundSettings = serde_json::from_value(
        serde_json::json!({ "slots": { "reward.r1": "s1", "alert.raid": "silent" } }),
    )
    .unwrap();
    assert_eq!(
        old.slots["reward.r1"],
        toolkit_core::settings::SlotValue::One("s1".into())
    );
    let new: toolkit_core::settings::SoundSettings =
        serde_json::from_value(serde_json::json!({ "slots": { "reward.r1": ["s1", "s2"] } }))
            .unwrap();
    assert_eq!(new.slots["reward.r1"].ids(), ["s1", "s2"]);
}
