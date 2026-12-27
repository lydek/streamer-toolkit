use super::*;
use axum::{extract::ws::WebSocketUpgrade, http::Method, routing::get};

pub(super) async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let req = get_req(uri, "127.0.0.1:47810")
        .method(method)
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

/// The commands the fake VTuber Plus got, in order.
pub(super) type Got = Arc<std::sync::Mutex<Vec<String>>>;

/// A VTuber Plus stand-in on this machine: accepts `/vtplus`, keeps the socket open without a word, as it does, and
/// notes each command.
pub(super) async fn fake_vtuber_plus() -> (String, Got) {
    let got: Got = Arc::default();
    let noted = got.clone();
    let app = Router::new().route(
        "/vtplus",
        get(move |ws: WebSocketUpgrade| async move {
            ws.on_upgrade(move |mut socket| async move {
                while let Some(Ok(message)) = socket.recv().await {
                    if let Ok(text) = message.into_text() {
                        noted.lock().unwrap().push(text.to_string());
                    }
                }
            })
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (address, got)
}

/// Waits until the status says `connected`, for at most 10 s.
pub(super) async fn wait_for(app: &Router, connected: bool) -> serde_json::Value {
    for _ in 0..100 {
        let (_, status) = call(app, Method::GET, "/api/admin/vtuber-plus", None).await;
        if status["connected"] == connected {
            return status;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("never connected = {connected}");
}

#[tokio::test]
async fn connects_only_to_this_machine_and_only_while_the_avatar_feature_is_on() {
    let app = app();
    let (status, body) = call(&app, Method::GET, "/api/admin/vtuber-plus", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        serde_json::json!({ "address": "localhost:4430", "connected": false, "expression": "neutral" })
    );

    // Not on this machine: refused, and the address stays.
    for bad in [
        "192.168.1.2:4430",
        "example.com:4430",
        "localhost",
        "localhost:+4430",
    ] {
        let (status, body) = call(
            &app,
            Method::PUT,
            "/api/admin/vtuber-plus",
            Some(serde_json::json!({ "address": bad })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(body["code"], "vtuber_plus.invalid_address");
    }
    let (vtuber_plus, got) = fake_vtuber_plus().await;
    let (status, saved) = call(
        &app,
        Method::PUT,
        "/api/admin/vtuber-plus",
        Some(serde_json::json!({ "address": format!(" {vtuber_plus} ") })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["address"], vtuber_plus.as_str());

    // The feature starts off: no connection until it is turned on, and none once it is off again.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let (_, now) = call(&app, Method::GET, "/api/admin/vtuber-plus", None).await;
    assert_eq!(now["connected"], false);
    let on = serde_json::json!({ "enabled": true });
    let (status, _) = call(&app, Method::PUT, "/api/admin/modules/avatar", Some(on)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    wait_for(&app, true).await;

    // A face goes out as VTuber Plus spells it and becomes the current one; an unknown one is refused.
    let joy = serde_json::json!({ "expression": "joy" });
    let (status, now) = call(
        &app,
        Method::PUT,
        "/api/admin/vtuber-plus/expression",
        Some(joy),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(now["expression"], "joy");
    let odd = serde_json::json!({ "expression": "Joy" });
    let (status, body) = call(
        &app,
        Method::PUT,
        "/api/admin/vtuber-plus/expression",
        Some(odd),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "vtuber_plus.invalid_expression");
    for _ in 0..100 {
        if !got.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(*got.lock().unwrap(), ["VTP_Expression:Joy"]);

    let off = serde_json::json!({ "enabled": false });
    call(&app, Method::PUT, "/api/admin/modules/avatar", Some(off)).await;
    let now = wait_for(&app, false).await;
    // Not connected: the face is back to the avatar's own, and none can be sent.
    assert_eq!(now["expression"], "neutral");
    let joy = serde_json::json!({ "expression": "joy" });
    let (status, body) = call(
        &app,
        Method::PUT,
        "/api/admin/vtuber-plus/expression",
        Some(joy),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "vtuber_plus.not_connected");
}

/// Polls the status until `check` holds, for at most 10 s.
async fn until(app: &Router, check: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
    for _ in 0..100 {
        let (_, status) = call(app, Method::GET, "/api/admin/vtuber-plus", None).await;
        if check(&status) {
            return status;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("the status never matched");
}

#[tokio::test]
async fn interactions_run_through_vtuber_plus_show_as_running_and_stop_when_it_goes_away() {
    let app = app();
    let (vtuber_plus, got) = fake_vtuber_plus().await;
    let address = serde_json::json!({ "address": vtuber_plus });
    call(&app, Method::PUT, "/api/admin/vtuber-plus", Some(address)).await;
    let rain = serde_json::json!([
        { "kind": "expression", "face": "sorrow" },
        { "kind": "throw", "item": -1, "amount": { "mode": "for_seconds", "seconds": 30, "per_second": 1 }, "damage": 0 },
    ]);
    // Not connected: refused, nothing queued.
    let test = serde_json::json!({ "steps": rain });
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/admin/avatar/interactions/test",
        Some(test.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "avatar.not_connected");

    let on = serde_json::json!({ "enabled": true });
    call(&app, Method::PUT, "/api/admin/modules/avatar", Some(on)).await;
    wait_for(&app, true).await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/admin/avatar/interactions/test",
        Some(test.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // An unsaved test runs as `draft`, and its face becomes the current one.
    let now = until(&app, |s| {
        s["running"] == "draft" && s["expression"] == "sorrow"
    })
    .await;
    assert_eq!(now["connected"], true);
    let stop = serde_json::json!({ "key": "draft" });
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/admin/avatar/interactions/stop",
        Some(stop),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    until(&app, |s| s.get("running").is_none()).await;
    assert_eq!(
        got.lock().unwrap()[..2],
        ["VTP_Expression:Sorrow", "VTP_Throw:1:-1:0:0"]
    );

    // VTuber Plus goes away mid-run: the run stops and the queue is cleared.
    call(
        &app,
        Method::POST,
        "/api/admin/avatar/interactions/test",
        Some(test.clone()),
    )
    .await;
    call(
        &app,
        Method::POST,
        "/api/admin/avatar/interactions/test",
        Some(test),
    )
    .await;
    until(&app, |s| s["running"] == "draft").await;
    let off = serde_json::json!({ "enabled": false });
    call(&app, Method::PUT, "/api/admin/modules/avatar", Some(off)).await;
    until(&app, |s| {
        s["connected"] == false && s.get("running").is_none()
    })
    .await;
}

/// Waits until the fake VTuber Plus got `n` commands, for at most 10 s, and gives them.
async fn got_n(got: &Got, n: usize) -> Vec<String> {
    for _ in 0..100 {
        if got.lock().unwrap().len() >= n {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    got.lock().unwrap().clone()
}

#[tokio::test]
async fn simulated_alerts_and_check_ins_start_the_interactions_bound_to_them() {
    let mut config = test_config();
    config.db = db::memory_migrated().await;
    let app = host_app(config);
    let (vtuber_plus, got) = fake_vtuber_plus().await;
    let address = serde_json::json!({ "address": vtuber_plus });
    call(&app, Method::PUT, "/api/admin/vtuber-plus", Some(address)).await;
    let on = serde_json::json!({ "enabled": true });
    call(&app, Method::PUT, "/api/admin/modules/avatar", Some(on)).await;
    wait_for(&app, true).await;
    for (name, action, triggers) in [
        (
            "轉圈",
            "spin",
            serde_json::json!([{ "kind": "follow" }, { "kind": "subscribe" }]),
        ),
        ("敲頭", "bonk", serde_json::json!([{ "kind": "checkin" }])),
    ] {
        let saved = serde_json::json!({
            "name": name,
            "steps": [{ "kind": "action", "action": action }],
            "triggers": triggers,
        });
        let (status, _) = call(
            &app,
            Method::POST,
            "/api/admin/avatar/interactions",
            Some(saved),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }
    let follow = serde_json::json!({ "kind": "follow" });
    call(
        &app,
        Method::POST,
        "/api/admin/simulate/alert",
        Some(follow),
    )
    .await;
    assert_eq!(got_n(&got, 1).await, ["VTP_Spin"]);
    // Five gifted subs: Twitch's sub per recipient starts nothing, so the gift starts it once.
    let gift = serde_json::json!({ "kind": "gift", "amount": 5 });
    call(&app, Method::POST, "/api/admin/simulate/alert", Some(gift)).await;
    assert_eq!(got_n(&got, 2).await, ["VTP_Spin", "VTP_Spin"]);
    let checkin = serde_json::json!({ "userName": "", "stamps": 1 });
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/admin/simulate/checkin",
        Some(checkin),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(got_n(&got, 3).await, ["VTP_Spin", "VTP_Spin", "VTP_Bonk"]);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(got.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn the_install_folder_must_hold_vtuber_plus_data_and_an_empty_one_clears_it() {
    let app = app();
    let install = tempfile::tempdir().unwrap();
    let folder = install.path().display().to_string();
    let put = async |dir: &str| {
        let body = serde_json::json!({ "install_dir": dir });
        call(
            &app,
            Method::PUT,
            "/api/admin/vtuber-plus/install-dir",
            Some(body),
        )
        .await
    };
    let (status, body) = put(&folder).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "vtuber_plus.invalid_folder");
    std::fs::create_dir(install.path().join("VTuber Plus_Data")).unwrap();
    let (status, saved) = put(&folder).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["install_dir"], folder.as_str());
    let (_, now) = call(&app, Method::GET, "/api/admin/vtuber-plus", None).await;
    assert_eq!(now["install_dir"], folder.as_str());
    let (status, cleared) = put(" ").await;
    assert_eq!(status, StatusCode::OK);
    assert!(cleared.get("install_dir").is_none());
}
