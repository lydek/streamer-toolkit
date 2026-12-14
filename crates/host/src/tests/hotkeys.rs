use std::sync::atomic::{AtomicUsize, Ordering};

use axum::{
    body::Body,
    http::{Method, StatusCode, header},
};
use serde_json::{Value, json};
use toolkit_core::settings;

use super::*;

/// A Host on `dir` with the handle the desktop app gets, counting how often it is told to register again.
fn host_on(dir: &std::path::Path) -> (Router, Arc<Hotkeys>, Arc<AtomicUsize>) {
    let mut config = test_config();
    config.data_dir = dir.to_path_buf();
    let told = Arc::new(AtomicUsize::new(0));
    let count = told.clone();
    config.hotkeys_changed = Arc::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
    });
    let (router, _, hotkeys) = router_with_handles(config).unwrap();
    (router, hotkeys, told)
}

async fn call(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let req = get_req(uri, "127.0.0.1:47810")
        .method(method)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn put(app: &Router, enabled: bool, bindings: Value) -> (StatusCode, Value) {
    let body = json!({ "enabled": enabled, "bindings": bindings });
    call(app, Method::PUT, "/api/admin/hotkeys", Some(body)).await
}

async fn read(app: &Router) -> Value {
    call(app, Method::GET, "/api/admin/hotkeys", None).await.1
}

fn scene(id: &str, combo: &str, name: &str) -> Value {
    json!({ "id": id, "combo": combo, "action": { "kind": "scene", "scene": name } })
}

#[tokio::test]
async fn bindings_are_kept_and_the_master_switch_releases_them_all() {
    let tmp = tempfile::tempdir().unwrap();
    // A settings.json from before shortcuts existed: the switch is on, the list empty.
    std::fs::write(tmp.path().join("settings.json"), r#"{"port":47800}"#).unwrap();
    let (app, hotkeys, told) = host_on(tmp.path());
    let unlock = json!({ "combo": "Ctrl+Shift+KeyL", "taken": false });
    let empty = json!({ "enabled": true, "bindings": [], "unlock": unlock });
    assert_eq!(read(&app).await, empty);

    let (status, saved) = put(&app, true, json!([scene("", "Ctrl+Alt+Digit1", "Live")])).await;
    assert_eq!(status, StatusCode::OK);
    let id = saved["bindings"][0]["id"].as_str().unwrap().to_owned();
    assert!(!id.is_empty());
    assert_eq!(told.load(Ordering::Relaxed), 1);
    assert_eq!(hotkeys.wanted(), ["Ctrl+Alt+Digit1"]);

    hotkeys.report_taken(vec!["Ctrl+Alt+Digit1".into()]);
    assert_eq!(read(&app).await["bindings"][0]["taken"], true);

    // Off: nothing is registered, the list stays.
    let (_, off) = put(&app, false, json!([scene(&id, "Ctrl+Alt+Digit1", "Live")])).await;
    assert_eq!(off["enabled"], false);
    assert_eq!(off["bindings"][0]["taken"], false);
    assert!(hotkeys.wanted().is_empty());

    // Kept across a restart.
    let (again, ..) = host_on(tmp.path());
    let kept = read(&again).await;
    assert_eq!(kept["enabled"], false);
    assert_eq!(kept["bindings"][0]["id"], id.as_str());
}

#[tokio::test]
async fn a_scene_shortcut_runs_only_with_its_feature_on_and_says_why_it_failed() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, hotkeys, _) = host_on(tmp.path());
    let (_, saved) = put(&app, true, json!([scene("", "F13", "Live")])).await;
    let id = saved["bindings"][0]["id"].as_str().unwrap().to_owned();

    // OBS is not connected in tests.
    hotkeys.press("F13").await;
    assert_eq!(
        read(&app).await["bindings"][0]["failed"],
        "obs.not_connected"
    );

    // A changed binding forgets the old failure.
    let (_, changed) = put(&app, true, json!([scene(&id, "F14", "Live")])).await;
    assert_eq!(changed["bindings"][0]["failed"], Value::Null);
    // The old combination does nothing now.
    hotkeys.press("F13").await;
    assert_eq!(read(&app).await["bindings"][0]["failed"], Value::Null);

    // Switched off: the press does nothing, and the kept row can still be saved, but no new one added.
    let off = json!({ "enabled": false });
    let uri = "/api/admin/modules/scene";
    assert!(call(&app, Method::PUT, uri, Some(off)).await.0.is_success());
    hotkeys.press("F14").await;
    assert_eq!(read(&app).await["bindings"][0]["failed"], Value::Null);
    let (status, _) = put(&app, true, json!([scene(&id, "F15", "Live")])).await;
    assert_eq!(status, StatusCode::OK);
    let (status, error) = put(
        &app,
        true,
        json!([scene(&id, "F15", "Live"), scene("", "F16", "Live")]),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "hotkeys.feature_off");
}

#[tokio::test]
async fn a_list_with_a_bad_repeated_or_reserved_combination_is_refused_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, ..) = host_on(tmp.path());
    for (bindings, status, code) in [
        (
            json!([scene("", "KeyA", "Live")]),
            StatusCode::BAD_REQUEST,
            "hotkeys.invalid",
        ),
        (
            json!([scene("", "F13", "")]),
            StatusCode::BAD_REQUEST,
            "hotkeys.invalid",
        ),
        (
            json!([scene("", "F13", "Live"), scene("", "F13", "Break")]),
            StatusCode::CONFLICT,
            "hotkeys.duplicate",
        ),
        (
            json!([scene("", "Ctrl+Shift+KeyL", "Live")]),
            StatusCode::CONFLICT,
            "hotkeys.reserved",
        ),
    ] {
        let (got, error) = put(&app, true, bindings.clone()).await;
        assert_eq!(
            (got, error["code"].as_str()),
            (status, Some(code)),
            "{bindings}"
        );
    }
    assert!(settings::load(tmp.path()).hotkeys.is_empty());
}

#[tokio::test]
async fn the_unlock_keys_can_be_changed_and_stay_apart_from_the_shortcuts() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, hotkeys, told) = host_on(tmp.path());
    assert_eq!(read(&app).await["unlock"]["combo"], "Ctrl+Shift+KeyL");
    assert_eq!(hotkeys.unlock_combo(), "Ctrl+Shift+KeyL");
    put(&app, true, json!([scene("", "F13", "Live")])).await;
    let id = read(&app).await["bindings"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kept = json!([scene(&id, "F13", "Live")]);
    let change = |unlock: &str| {
        let body = json!({ "enabled": true, "bindings": kept, "unlock": unlock });
        call(&app, Method::PUT, "/api/admin/hotkeys", Some(body))
    };

    // Taken by a binding, or no real combination: refused.
    assert_eq!(change("F13").await.1["code"], "hotkeys.reserved");
    assert_eq!(change("KeyL").await.1["code"], "hotkeys.invalid");

    assert_eq!(change("Alt+F4").await.1["code"], "hotkeys.system_reserved");

    let before = told.load(Ordering::Relaxed);
    let (status, saved) = change("Ctrl+Alt+KeyU").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["unlock"]["combo"], "Ctrl+Alt+KeyU");
    assert_eq!(told.load(Ordering::Relaxed), before + 1);
    // Its old keys are free now, the new ones are not.
    let (status, _) = put(&app, true, json!([scene(&id, "Ctrl+Shift+KeyL", "Live")])).await;
    assert_eq!(status, StatusCode::OK);
    let (_, error) = put(&app, true, json!([scene(&id, "Ctrl+Alt+KeyU", "Live")])).await;
    assert_eq!(error["code"], "hotkeys.reserved");

    hotkeys.report_unlock_taken(true);
    assert_eq!(read(&app).await["unlock"]["taken"], true);

    // Kept across a restart, and not part of the master switch.
    put(&app, false, json!([])).await;
    let (_, again, _) = host_on(tmp.path());
    assert_eq!(again.unlock_combo(), "Ctrl+Alt+KeyU");
}

#[tokio::test]
async fn what_a_save_leaves_out_is_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, _, _) = host_on(tmp.path());
    put(&app, false, json!([scene("", "F13", "Live")])).await;
    let before = read(&app).await;
    let body = Some(json!({ "unlock": "Ctrl+Alt+KeyU" }));
    let (status, saved) = call(&app, Method::PUT, "/api/admin/hotkeys", body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["bindings"], before["bindings"]);
    assert_eq!(saved["enabled"], false);
    assert_eq!(saved["unlock"]["combo"], "Ctrl+Alt+KeyU");
    let (_, saved) = call(
        &app,
        Method::PUT,
        "/api/admin/hotkeys",
        Some(json!({ "enabled": true })),
    )
    .await;
    assert_eq!(saved["bindings"], before["bindings"]);
    assert_eq!(saved["unlock"]["combo"], "Ctrl+Alt+KeyU");
    // The unlock keys still may not take a binding's keys.
    let body = Some(json!({ "unlock": "F13" }));
    let (status, saved) = call(&app, Method::PUT, "/api/admin/hotkeys", body).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(saved["code"], "hotkeys.reserved");
}

#[tokio::test]
async fn the_shortcuts_need_the_admin_token() {
    let req = get_req("/api/admin/hotkeys", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(status(req).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn an_action_does_what_its_page_does_and_says_why_a_deleted_target_failed() {
    let tmp = tempfile::tempdir().unwrap();
    let modules = toolkit_core::modules::Modules::load(tmp.path().to_path_buf());
    for module in toolkit_core::modules::ALL {
        modules.set_enabled(module, true).unwrap();
    }
    let mut config = test_config();
    config.db = crate::db::open(tmp.path()).await.unwrap();
    config.data_dir = tmp.path().to_path_buf();
    let (app, _, hotkeys) = router_with_handles(config).unwrap();
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/admin/counters",
        Some(
            json!({ "name": "deaths", "command": "", "allowed": "everyone", "per_stream": false }),
        ),
    )
    .await;
    assert!(status.is_success(), "{status}");
    let counters = || async { call(&app, Method::GET, "/api/admin/counters", None).await.1 };
    let id = counters().await[0]["id"].clone();
    let bind = |combo: &str, action: Value| json!({ "id": "", "combo": combo, "action": action });
    let (status, body) = put(
        &app,
        true,
        json!([
            bind("F13", json!({ "kind": "counterUp", "counter": id })),
            bind("F14", json!({ "kind": "counterDown", "counter": id })),
            bind("F15", json!({ "kind": "counterUp", "counter": "gone" })),
            bind("F16", json!({ "kind": "soundPlay", "sound": "gone" })),
            bind("F17", json!({ "kind": "mode", "mode": "gone" })),
            bind("F18", json!({ "kind": "soundStop" })),
            bind("F19", json!({ "kind": "bgmToggle" })),
            bind("F20", json!({ "kind": "bgmNext" })),
            // Nothing was paused and nobody is signed in: still nothing to resume.
            bind("F21", json!({ "kind": "rewardsResume" })),
            bind("F22", json!({ "kind": "rewardsPause" })),
        ]),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for combo in ["F13", "F13", "F14"] {
        hotkeys.press(combo).await;
    }
    assert_eq!(counters().await[0]["value"], 1);
    for n in 15..=22 {
        hotkeys.press(&format!("F{n}")).await;
    }
    let read = read(&app).await;
    let failed: Vec<&Value> = read["bindings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| &b["failed"])
        .collect();
    assert_eq!(
        json!(failed),
        json!([
            null,
            null,
            "counter.not_found",
            "sound.not_found",
            "modes.not_found",
            null,
            "music.no_playlist",
            null,
            null,
            "twitch.sign_in_required"
        ])
    );
}

#[tokio::test]
async fn windows_own_keys_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, hotkeys, _) = host_on(tmp.path());
    for combo in ["Alt+F4", "Ctrl+Alt+Delete"] {
        let (status, error) = put(&app, true, json!([scene("", combo, "Live")])).await;
        assert_eq!(status, StatusCode::CONFLICT, "{combo}");
        assert_eq!(error["code"], "hotkeys.system_reserved", "{combo}");
    }
    assert!(hotkeys.wanted().is_empty());
}

#[tokio::test]
async fn the_keys_of_a_switched_off_feature_are_not_registered() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, hotkeys, told) = host_on(tmp.path());
    let bound = json!([scene("", "Ctrl+Alt+Digit1", "Live")]);
    assert_eq!(put(&app, true, bound).await.0, StatusCode::OK);
    for (enabled, wanted) in [(false, &[][..]), (true, &["Ctrl+Alt+Digit1"][..])] {
        let before = told.load(Ordering::Relaxed);
        let body = Some(json!({ "enabled": enabled }));
        let (status, _) = call(&app, Method::PUT, "/api/admin/modules/scene", body).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(told.load(Ordering::Relaxed), before + 1);
        assert_eq!(hotkeys.wanted(), wanted);
    }
}
