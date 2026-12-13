use std::sync::atomic::{AtomicUsize, Ordering};

use axum::{
    body::Body,
    http::{Method, StatusCode, header},
};
use serde_json::{Value, json};
use toolkit_core::settings;

use super::*;

async fn host_on(dir: &std::path::Path) -> (Router, Arc<Hotkeys>, Arc<AtomicUsize>) {
    let mut config = test_config();
    config.data_dir = dir.to_path_buf();
    config.db = db::open(dir).await.unwrap();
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

async fn create(app: &Router, name: &str) -> (StatusCode, Value) {
    let body = Some(json!({ "name": name }));
    call(app, Method::POST, "/api/admin/profiles", body).await
}

async fn switch(app: &Router, name: &str) -> (StatusCode, Value) {
    let body = Some(json!({ "name": name }));
    call(app, Method::POST, "/api/admin/profile-switch", body).await
}

fn names(list: &Value) -> Vec<(&str, bool)> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|p| (p["name"].as_str().unwrap(), p["active"].as_bool().unwrap()))
        .collect()
}

#[tokio::test]
async fn profiles_are_created_renamed_and_deleted_and_survive_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, _, _) = host_on(tmp.path()).await;
    let (_, list) = call(&app, Method::GET, "/api/admin/profiles", None).await;
    assert_eq!(names(&list), [("預設", true)]);

    let (status, list) = create(&app, "唱歌台").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&list), [("預設", true), ("唱歌台", false)]);
    let (status, body) = create(&app, "唱歌台").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "profiles.name_taken");
    let (status, body) = create(&app, "  ").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "profiles.invalid_name");

    let renamed = Some(json!({ "name": "歌台" }));
    let uri = "/api/admin/profiles/%E5%94%B1%E6%AD%8C%E5%8F%B0";
    let (status, list) = call(&app, Method::PUT, uri, renamed).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&list)[1], ("歌台", false));

    let (app, _, _) = host_on(tmp.path()).await;
    let (_, list) = call(&app, Method::GET, "/api/admin/profiles", None).await;
    assert_eq!(names(&list), [("預設", true), ("歌台", false)]);

    let active = "/api/admin/profiles/%E9%A0%90%E8%A8%AD";
    let (status, body) = call(&app, Method::DELETE, active, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "profiles.in_use");
    let other = "/api/admin/profiles/%E6%AD%8C%E5%8F%B0";
    let (status, list) = call(&app, Method::DELETE, other, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&list), [("預設", true)]);
}

#[tokio::test]
async fn a_name_with_url_characters_can_still_be_renamed_and_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, _, _) = host_on(tmp.path()).await;
    let (status, _) = create(&app, "a/b?#%").await;
    assert_eq!(status, StatusCode::OK);
    let renamed = Some(json!({ "name": "c/d" }));
    let uri = "/api/admin/profiles/a%2Fb%3F%23%25";
    let (status, list) = call(&app, Method::PUT, uri, renamed).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&list)[1], ("c/d", false));
    let (status, list) = call(&app, Method::DELETE, "/api/admin/profiles/c%2Fd", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(names(&list), [("預設", true)]);
}

#[tokio::test]
async fn switching_applies_the_modules_tiles_and_shortcuts_at_once_and_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, hotkeys, told) = host_on(tmp.path()).await;
    let scene = json!({ "id": "", "combo": "Ctrl+Alt+Digit1", "action": { "kind": "scene", "scene": "Live" } });
    let body = Some(json!({ "enabled": true, "bindings": [scene] }));
    call(&app, Method::PUT, "/api/admin/hotkeys", body).await;
    create(&app, "other").await;
    switch(&app, "other").await;
    // What is changed now belongs to "other".
    let off = Some(json!({ "enabled": false }));
    call(&app, Method::PUT, "/api/admin/modules/counter", off).await;
    let none = Some(json!({ "enabled": true, "bindings": [] }));
    call(&app, Method::PUT, "/api/admin/hotkeys", none).await;
    let tiles = Some(json!([]));
    call(&app, Method::PUT, "/api/admin/home-tiles", tiles).await;
    assert!(hotkeys.wanted().is_empty());

    let before = told.load(Ordering::Relaxed);
    let (status, done) = switch(&app, "預設").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(done["previous"], "other");
    assert_eq!(done["held"], json!([]));
    assert_eq!(told.load(Ordering::Relaxed), before + 1);
    assert_eq!(hotkeys.wanted(), ["Ctrl+Alt+Digit1"]);
    let s = settings::load(tmp.path());
    assert!(!s.disabled_modules.contains(&"counter".to_owned()));
    assert_eq!(s.home_tiles, None);
    assert_eq!(
        done["profiles"][1]["disabled_modules"],
        json!(s_off(&s, "counter"))
    );
    assert_eq!(done["profiles"][1]["home_tiles"], json!([]));

    switch(&app, "other").await;
    let s = settings::load(tmp.path());
    assert!(s.disabled_modules.contains(&"counter".to_owned()));
    assert_eq!(s.home_tiles, Some(Vec::new()));
    assert!(hotkeys.wanted().is_empty());

    let (status, body) = switch(&app, "nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "profiles.not_found");
}

/// The disabled list of a profile that differs from `s` only by `module` being off.
fn s_off(s: &settings::Settings, module: &str) -> Vec<String> {
    let mut list = s.disabled_modules.clone();
    list.push(module.to_owned());
    list.sort();
    list
}

#[tokio::test]
async fn a_switch_to_a_profile_with_a_feature_off_drops_its_shortcuts() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, hotkeys, _) = host_on(tmp.path()).await;
    let scene = json!({ "id": "", "combo": "Ctrl+Alt+Digit1", "action": { "kind": "scene", "scene": "Live" } });
    let body = Some(json!({ "enabled": true, "bindings": [scene] }));
    call(&app, Method::PUT, "/api/admin/hotkeys", body).await;
    create(&app, "other").await;
    switch(&app, "other").await;
    let off = Some(json!({ "enabled": false }));
    call(&app, Method::PUT, "/api/admin/modules/scene", off).await;
    switch(&app, "預設").await;
    assert_eq!(hotkeys.wanted(), ["Ctrl+Alt+Digit1"]);

    assert_eq!(switch(&app, "other").await.0, StatusCode::OK);
    assert!(hotkeys.wanted().is_empty());
}

#[tokio::test]
async fn a_switch_that_turns_clips_off_keeps_the_mode_hold() {
    let tmp = tempfile::tempdir().unwrap();
    settings::update(tmp.path(), |s| s.clips.held = true).unwrap();
    let (app, _, _) = host_on(tmp.path()).await;
    create(&app, "no clips").await;
    switch(&app, "no clips").await;
    let off = Some(json!({ "enabled": false }));
    call(&app, Method::PUT, "/api/admin/modules/clips", off).await;
    switch(&app, "預設").await;
    switch(&app, "no clips").await;
    // The player takes its commands on its own task.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    switch(&app, "預設").await;
    assert!(settings::load(tmp.path()).clips.held);
}

#[tokio::test]
async fn unlock_keys_another_profile_uses_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, _, _) = host_on(tmp.path()).await;
    let scene = json!({ "id": "", "combo": "Ctrl+Alt+Digit1", "action": { "kind": "scene", "scene": "Live" } });
    let body = Some(json!({ "enabled": true, "bindings": [scene] }));
    call(&app, Method::PUT, "/api/admin/hotkeys", body).await;
    create(&app, "other").await;
    switch(&app, "other").await;
    let body = json!({ "enabled": true, "bindings": [], "unlock": "Ctrl+Alt+Digit1" });
    let (status, body) = call(&app, Method::PUT, "/api/admin/hotkeys", Some(body)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body,
        json!({ "code": "hotkeys.used_by_profile", "profile": "預設" })
    );
}

#[tokio::test]
async fn profile_routes_need_the_admin_token() {
    let tmp = tempfile::tempdir().unwrap();
    let (app, _, _) = host_on(tmp.path()).await;
    let req = get_req("/api/admin/profiles", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}
