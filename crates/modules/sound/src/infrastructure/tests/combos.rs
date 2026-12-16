//! Combos through the admin API: what is stored, what is refused, and what a combo does to the sounds it plays.

use super::*;
use serde_json::{Value, json};

async fn call(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let (status, res) = send(app, req).await;
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// Imports a WAV and, with `ms`, records its length.
async fn file(app: &Router, name: &str, ms: Option<u32>) -> String {
    let id = json(send(app, upload(name, WAV)).await.1).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    if let Some(ms) = ms {
        let (status, _) = call(
            app,
            "PUT",
            &format!("/api/admin/sounds/{id}/duration"),
            Some(json!({ "duration_ms": ms })),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    id
}

fn play(id: &str, volume: u8, repeat: u8, gap_ms: u16) -> Value {
    json!({ "type": "sound", "sound_id": id, "volume": volume, "repeat": repeat, "gap_ms": gap_ms })
}

fn combo(steps: Vec<Value>) -> Value {
    json!({ "label": "Double", "volume": 80, "steps": steps })
}

async fn library(app: &Router) -> Value {
    call(app, "GET", "/api/admin/sounds", None).await.1
}

#[tokio::test]
async fn a_combo_is_created_listed_changed_and_deleted_and_survives_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let a = app(&dir);
    let clap = file(&a, "clap.wav", Some(1000)).await;
    let ding = file(&a, "ding.wav", None).await;

    let steps = vec![
        play(&clap, 100, 3, 200),
        json!({ "type": "wait", "ms": 500 }),
        play(&ding, 50, 1, 100),
    ];
    let (status, made) = call(
        &a,
        "POST",
        "/api/admin/sounds/combos",
        Some(json!({ "label": " Double ", "volume": 80, "steps": steps })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = made["id"].as_str().unwrap().to_owned();
    assert_eq!(uuid::Uuid::parse_str(&id).unwrap().get_version_num(), 7);
    assert_eq!(made["label"], "Double");
    assert_eq!(made["kind"], "combo");
    assert_eq!(made["volume"], 80);
    assert_eq!(made["steps"], json!(steps));
    // clap starts at 0, 200 and 400 (ends at 1400); ding starts at 400 + 500 and, not measured, counts 5 s.
    assert_eq!(made["duration_ms"], 5900);
    assert_eq!(made["used_by_combos"], json!([]));

    // Each member names the combo that plays it, apart from `used_by` (slot keys).
    let lib = library(&a).await;
    let member = lib["sounds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == clap)
        .unwrap()
        .clone();
    assert_eq!(member["kind"], "file");
    assert_eq!(member["steps"], json!([]));
    assert_eq!(member["used_by"], json!([]));
    assert_eq!(
        member["used_by_combos"],
        json!([{ "id": id, "label": "Double" }])
    );

    // The same data folder read again, as after a restart.
    let again = app(&dir);
    let kept = library(&again).await["sounds"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == id)
        .unwrap()
        .clone();
    assert_eq!(kept, made);

    // Renaming and the volume go through the usual route and keep the steps.
    let (status, renamed) = call(
        &a,
        "PUT",
        &format!("/api/admin/sounds/{id}"),
        Some(json!({ "label": "Twice", "volume": 60 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (renamed["label"].as_str(), renamed["volume"].as_u64()),
        (Some("Twice"), Some(60))
    );
    assert_eq!(renamed["steps"], json!(steps));

    // The steps change through the combo route, and a file cannot be edited as a combo.
    let (status, edited) = call(
        &a,
        "PUT",
        &format!("/api/admin/sounds/combos/{id}"),
        Some(combo(vec![play(&clap, 100, 1, 100)])),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (edited["label"].as_str(), edited["duration_ms"].as_u64()),
        (Some("Double"), Some(1000))
    );
    let (status, body) = call(
        &a,
        "PUT",
        &format!("/api/admin/sounds/combos/{clap}"),
        Some(combo(vec![play(&clap, 100, 1, 100)])),
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("sound.not_found"))
    );
    let (status, _) = call(
        &a,
        "PUT",
        "/api/admin/sounds/combos/nope",
        Some(combo(vec![play(&clap, 100, 1, 100)])),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Deleting a combo leaves its members alone.
    let (status, _) = call(&a, "DELETE", &format!("/api/admin/sounds/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(library(&a).await["sounds"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn the_limits_are_checked_by_the_api_with_their_own_codes() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path());
    let ding = file(&a, "ding.wav", Some(1000)).await;
    let long = file(&a, "long.wav", Some(60_000)).await;
    let too_long = file(&a, "too-long.wav", Some(60_001)).await;
    let other = combo(vec![play(&ding, 100, 1, 100)]);
    let (_, other) = call(&a, "POST", "/api/admin/sounds/combos", Some(other)).await;
    let other = other["id"].as_str().unwrap().to_owned();
    let wait = |ms: u32| json!({ "type": "wait", "ms": ms });

    let cases: Vec<(&str, Vec<Value>)> = vec![
        (
            "sound.combo_too_many_steps",
            vec![play(&ding, 100, 1, 100); 21],
        ),
        ("sound.combo_no_sound", vec![]),
        ("sound.combo_no_sound", vec![wait(500)]),
        // 6 steps × 20 repeats = 120 sound starts, within the step count and each repeat.
        (
            "sound.combo_too_many_points",
            vec![play(&ding, 100, 20, 0); 6],
        ),
        ("sound.combo_too_long", vec![play(&too_long, 100, 1, 0)]),
        // 5 s of gap × 19 + a 1 s sound is 96 s.
        ("sound.combo_too_long", vec![play(&ding, 100, 20, 5000)]),
        ("sound.combo_invalid_step", vec![play(&ding, 100, 0, 100)]),
        ("sound.combo_invalid_step", vec![play(&ding, 100, 21, 100)]),
        ("sound.combo_invalid_step", vec![play(&ding, 100, 2, 5001)]),
        ("sound.combo_invalid_step", vec![play(&ding, 101, 1, 100)]),
        (
            "sound.combo_invalid_step",
            vec![play(&ding, 100, 1, 100), wait(10_001)],
        ),
        ("sound.combo_nested", vec![play(&other, 100, 1, 100)]),
        ("sound.combo_unknown_sound", vec![play("nope", 100, 1, 100)]),
    ];
    for (code, steps) in cases {
        let (status, body) = call(&a, "POST", "/api/admin/sounds/combos", Some(combo(steps))).await;
        assert_eq!(
            (status, body["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some(code)),
            "{code}"
        );
    }
    for bad in [
        json!({ "label": " ", "volume": 80, "steps": [play(&ding, 100, 1, 100)] }),
        json!({ "label": "x", "volume": 101, "steps": [play(&ding, 100, 1, 100)] }),
        json!({ "label": "x", "volume": 80 }),
        json!({ "label": "x", "volume": 80, "steps": [{ "type": "loop" }] }),
    ] {
        let (status, body) = call(&a, "POST", "/api/admin/sounds/combos", Some(bad)).await;
        assert_eq!(
            (status, body["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some("sound.invalid"))
        );
    }
    // Nothing refused was kept.
    assert_eq!(library(&a).await["sounds"].as_array().unwrap().len(), 4);

    // The edges are allowed: 20 steps, 100 starts, exactly 60 s.
    for steps in [
        vec![play(&ding, 100, 1, 100); 20],
        vec![play(&ding, 100, 20, 0); 5],
        vec![play(&long, 100, 1, 0)],
    ] {
        let (status, _) = call(&a, "POST", "/api/admin/sounds/combos", Some(combo(steps))).await;
        assert_eq!(status, StatusCode::OK);
    }
}

#[tokio::test]
async fn a_sound_a_combo_plays_is_not_deleted_until_the_combo_stops_playing_it() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path());
    let clap = file(&a, "clap.wav", Some(1000)).await;
    let ding = file(&a, "ding.wav", Some(1000)).await;
    let (_, made) = call(
        &a,
        "POST",
        "/api/admin/sounds/combos",
        Some(combo(vec![
            play(&clap, 100, 1, 100),
            play(&ding, 100, 1, 100),
        ])),
    )
    .await;
    let id = made["id"].as_str().unwrap();

    let (status, body) = call(&a, "DELETE", &format!("/api/admin/sounds/{clap}"), None).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("sound.in_use_by_combo"))
    );
    assert!(
        library(&a).await["sounds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == clap),
        "kept"
    );

    let (status, _) = call(
        &a,
        "PUT",
        &format!("/api/admin/sounds/combos/{id}"),
        Some(combo(vec![play(&ding, 100, 1, 100)])),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = call(&a, "DELETE", &format!("/api/admin/sounds/{clap}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn a_combo_has_no_file_and_no_measured_length() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path());
    let ding = file(&a, "ding.wav", Some(1000)).await;
    let (_, made) = call(
        &a,
        "POST",
        "/api/admin/sounds/combos",
        Some(combo(vec![play(&ding, 100, 1, 100)])),
    )
    .await;
    let id = made["id"].as_str().unwrap();

    let (status, _) = send(
        &a,
        Request::get(format!("/sounds/{id}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = call(
        &a,
        "PUT",
        &format!("/api/admin/sounds/{id}/duration"),
        Some(json!({ "duration_ms": 1500 })),
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("sound.invalid"))
    );
    assert_eq!(
        library(&a).await["sounds"][1]["duration_ms"],
        1000,
        "still from the steps"
    );
}

#[tokio::test]
async fn a_later_measurement_does_not_invalidate_a_saved_combo_but_an_edit_checks_again() {
    let tmp = tempfile::tempdir().unwrap();
    let a = app(tmp.path());
    // Not measured: counts 5 s, so 12 starts 5 s apart (the last at 55 s) end at exactly 60 s.
    let slow = file(&a, "slow.wav", None).await;
    let body = combo(vec![play(&slow, 100, 12, 5000)]);
    let (status, made) = call(&a, "POST", "/api/admin/sounds/combos", Some(body.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(made["duration_ms"], 60_000);
    let id = made["id"].as_str().unwrap();

    // Measured at 10 s: the combo now lasts 65 s, and is still listed, played and renamed.
    let (status, _) = call(
        &a,
        "PUT",
        &format!("/api/admin/sounds/{slow}/duration"),
        Some(json!({ "duration_ms": 10_000 })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let kept = library(&a).await["sounds"][1].clone();
    assert_eq!(
        (kept["id"].as_str(), kept["duration_ms"].as_u64()),
        (Some(id), Some(65_000))
    );
    let (status, _) = call(
        &a,
        "PUT",
        &format!("/api/admin/sounds/{id}"),
        Some(json!({ "label": "Slow", "volume": 80 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Saving its steps again is an edit, and the limit applies.
    let (status, refused) = call(
        &a,
        "PUT",
        &format!("/api/admin/sounds/combos/{id}"),
        Some(body),
    )
    .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("sound.combo_too_long"))
    );
}

#[test]
fn a_settings_file_from_before_combos_still_reads_and_files_are_written_as_before() {
    let old: toolkit_core::settings::SoundSettings = serde_json::from_value(json!({
        "library": [{ "id": "a", "label": "Ding", "volume": 50, "format": "wav", "duration_ms": 900 }]
    }))
    .unwrap();
    let entry = &old.library[0];
    assert_eq!(entry.kind, toolkit_core::settings::SoundKind::File);
    assert!(entry.steps.is_empty());
    // A file's entry gains no `kind` or `steps`, so the file does not change just by being saved.
    assert_eq!(
        serde_json::to_value(entry).unwrap(),
        json!({ "id": "a", "label": "Ding", "volume": 50, "format": "wav", "duration_ms": 900 })
    );
    let combo: toolkit_core::settings::SoundEntry = serde_json::from_value(json!({
        "id": "c", "label": "Two", "volume": 100, "format": "", "kind": "combo",
        "steps": [{ "type": "sound", "sound_id": "a" }, { "type": "wait", "ms": 10 }]
    }))
    .unwrap();
    // A step with only its sound takes the defaults: full volume, once, 100 ms apart.
    assert_eq!(
        combo.steps[0],
        toolkit_core::settings::ComboStep::Sound {
            sound_id: "a".into(),
            volume: 100,
            repeat: 1,
            gap_ms: 100
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_deleted_while_a_combo_is_being_saved_is_not_saved_into_it() {
    use crate::application::SoundError;
    use toolkit_core::settings::{self, ComboStep};

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let a = app(&dir);
    let clap = file(&a, "clap.wav", Some(1000)).await;
    let ding = file(&a, "ding.wav", Some(1000)).await;
    let service = Arc::new(SoundService::new(
        dir.clone(),
        Arc::new(toolkit_core::modules::Modules::load(dir.clone())),
        Arc::new(EventBus::default()),
        toolkit_core::presentation::Presenter::start(std::time::Duration::ZERO, |_| true),
    ));
    let steps = |id: &str| {
        vec![ComboStep::Sound {
            sound_id: id.to_owned(),
            volume: 100,
            repeat: 1,
            gap_ms: 100,
        }]
    };
    let existing = service.create_combo("Keep", 100, steps(&ding)).unwrap();

    // Another writer holds the settings while it removes `clap`; the saves start meanwhile and must wait for it.
    let (held, holding) = std::sync::mpsc::channel();
    let remover = {
        let (dir, clap) = (dir.clone(), clap.clone());
        std::thread::spawn(move || {
            settings::update(&dir, |s| {
                held.send(()).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(300));
                s.sound.library.retain(|e| e.id != clap);
            })
            .unwrap();
        })
    };
    holding.recv().unwrap();
    let create = {
        let (service, steps) = (service.clone(), steps(&clap));
        std::thread::spawn(move || service.create_combo("New", 100, steps))
    };
    let update = {
        let (service, id, steps) = (service.clone(), existing.id.clone(), steps(&clap));
        std::thread::spawn(move || service.update_combo(&id, "Keep", 100, steps))
    };
    remover.join().unwrap();

    let refused = |r: Result<SoundEntry, SoundError>| {
        matches!(
            r,
            Err(SoundError::Combo(
                crate::domain::combo::ComboProblem::UnknownSound
            ))
        )
    };
    assert!(refused(create.join().unwrap()), "create sees it gone");
    assert!(refused(update.join().unwrap()), "update sees it gone");
    let kept = service.list();
    assert!(
        kept.iter().all(|e| e.steps.iter().all(|s| match s {
            ComboStep::Sound { sound_id, .. } => sound_id != &clap,
            ComboStep::Wait { .. } => true,
        })),
        "no combo plays a sound that is gone"
    );
}
