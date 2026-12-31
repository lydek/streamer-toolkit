use super::*;

#[tokio::test]
async fn invalid_client_id_is_rejected() {
    let req = get_req("/api/admin/twitch/client-id", "127.0.0.1:47810")
        .method(Method::PUT)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"client_id":"<script>"}"#))
        .unwrap();
    assert_eq!(status(req).await, StatusCode::BAD_REQUEST);
}

/// One secret slot that remembers deletes, for tests that need a stored Twitch token.
#[derive(Default)]
pub(super) struct MemSecrets(pub(super) std::sync::Mutex<Option<String>>);
impl SecretStore for MemSecrets {
    fn read(&self) -> Result<Option<String>, SecretStoreError> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn write(&self, v: &str) -> Result<(), SecretStoreError> {
        *self.0.lock().unwrap() = Some(v.into());
        Ok(())
    }
    fn delete(&self) -> Result<(), SecretStoreError> {
        *self.0.lock().unwrap() = None;
        Ok(())
    }
}

fn put_client_id(id: &str) -> Request {
    get_req("/api/admin/twitch/client-id", "127.0.0.1:47810")
        .method(Method::PUT)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(format!(r#"{{"client_id":"{id}"}}"#)))
        .unwrap()
}

#[tokio::test]
async fn saving_the_same_client_id_keeps_the_sign_in() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| {
        s.twitch_client_id = "abc".into();
        s.hotkey_paused_rewards = vec!["r1".into()];
    })
    .unwrap();
    let secrets = Arc::new(MemSecrets::default());
    *secrets.0.lock().unwrap() = Some(
        r#"{"client_id":"abc","access_token":"a","refresh_token":"r","user_id":"42","login":"streamer","scopes":[]}"#.into(),
    );
    let app = router(HostConfig {
        port: 47810,
        extra_origins: Vec::new(),
        admin_token: TOKEN.into(),
        data_dir: dir.clone(),
        twitch_secrets: secrets.clone(),
        twitch: TwitchEndpoints {
            // Knows any Client ID, so the new one below is accepted.
            oauth: fake_oauth(&[]).await.0,
            helix: "http://127.0.0.1:1".into(),
            eventsub: "ws://127.0.0.1:1".into(),
            irc: "ws://127.0.0.1:1".into(),
        },
        obs_secrets: Arc::new(NoSecrets),
        bot_secrets: Arc::new(NoSecrets),
        alert_timing: AlertTiming::default(),
        checkin_timing: CheckinTiming::default(),
        presentation_gap: PRESENTATION_GAP,
        db: db::memory(),
        app_version: "0.0.0-test".into(),
        latest_release_url: None,
        restart: Arc::new(|| {}),
        chat_window_click_through: Arc::new(|_| {}),
        hotkeys_changed: Arc::new(|| {}),
        console_default_port: 0,
    })
    .unwrap();

    let res = app.clone().oneshot(put_client_id("abc")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert!(
        secrets.0.lock().unwrap().is_some(),
        "unchanged ID keeps the token"
    );

    let res = app.clone().oneshot(put_client_id("xyz")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert!(secrets.0.lock().unwrap().is_none(), "a new ID signs out");
    let saved = settings::load(&dir);
    assert_eq!(saved.twitch_client_id, "xyz");
    assert!(
        saved.hotkey_paused_rewards.is_empty(),
        "the new app cannot resume rewards of the old one"
    );
}

#[tokio::test]
async fn a_client_id_twitch_does_not_know_or_cannot_check_is_not_saved() {
    use axum::{Json, routing::post};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| s.twitch_client_id = "abc".into()).unwrap();
    let code = |res: axum::response::Response| async {
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap_or_default()["code"].clone()
    };
    // Twitch answers an unknown client with 400.
    let oauth = Router::new().route(
        "/device",
        post(|| async {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"status":400,"message":"invalid client"})),
            )
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = test_config();
    config.data_dir = dir.clone();
    config.twitch.oauth = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, oauth).await.unwrap() });
    let res = host_app(config)
        .oneshot(put_client_id("mistyped"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(code(res).await, "twitch.unknown_client_id");
    assert_eq!(settings::load(&dir).twitch_client_id, "abc");

    // Twitch cannot be reached: said so, and not taken for an unknown ID.
    let mut config = test_config();
    config.data_dir = dir.clone();
    config.twitch.oauth = "http://127.0.0.1:1".into();
    let res = host_app(config)
        .oneshot(put_client_id("other"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(code(res).await, "twitch.unreachable");
    assert_eq!(settings::load(&dir).twitch_client_id, "abc");
}

#[tokio::test]
async fn obs_commands_need_a_connection_and_something_to_change() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    // Port 1 refuses at once, so a running OBS on this machine cannot answer.
    settings::update(&dir, |s| s.obs.port = 1).unwrap();
    let mut config = test_config();
    config.data_dir = dir.clone();
    let app = host_app(config);
    let put = |path: &'static str, body: &'static str| {
        get_req(path, "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap()
    };
    let code = |res: axum::response::Response| async move {
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"].clone()
    };

    let res = app
        .clone()
        .oneshot(put("/api/admin/obs/scene", r#"{"scene":"Live"}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    assert_eq!(code(res).await, "obs.not_connected");
    let res = app
        .clone()
        .oneshot(put(
            "/api/admin/obs/item",
            r#"{"scene":"Live","item":1,"enabled":false}"#,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    let res = app
        .clone()
        .oneshot(put("/api/admin/obs/item", r#"{"scene":"Live","item":1}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(code(res).await, "obs.nothing_to_change");
    // A size is checked before OBS is asked: each side 1-100000.
    for bad in [
        r#"{"scene":"Live","item":1,"size":{"width":0,"height":10}}"#,
        r#"{"scene":"Live","item":1,"size":{"width":10,"height":100001}}"#,
    ] {
        let res = app
            .clone()
            .oneshot(put("/api/admin/obs/item", bad))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(code(res).await, "obs.invalid_size");
    }
    for bad in [
        r#"{"scene":"Live","item":1,"transform":{"rotation":720}}"#,
        r#"{"scene":"Live","item":1,"transform":{"crop":{"top":100001,"right":0,"bottom":0,"left":0}}}"#,
    ] {
        let res = app
            .clone()
            .oneshot(put("/api/admin/obs/item", bad))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(code(res).await, "obs.invalid_transform");
    }
    // A position too far off (or not a number once read) is refused before OBS is asked.
    let res = app
        .clone()
        .oneshot(put(
            "/api/admin/obs/item",
            r#"{"scene":"Live","item":1,"placement":{"x":1e39,"y":0,"align":"top_left"}}"#,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(code(res).await, "obs.invalid_placement");
    let res = app
        .clone()
        .oneshot(put(
            "/api/admin/obs/input",
            r#"{"input":"Mic","volume_db":30}"#,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(code(res).await, "obs.invalid_volume");
    let res = app
        .clone()
        .oneshot(put("/api/admin/obs/input", r#"{"input":"Mic"}"#))
        .await
        .unwrap();
    assert_eq!(code(res).await, "obs.nothing_to_change");
}

#[tokio::test]
async fn obs_password_goes_to_the_secret_store_only() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let secrets = Arc::new(MemSecrets::default());
    let mut config = test_config();
    config.data_dir = dir.clone();
    config.obs_secrets = secrets.clone();
    let app = host_app(config);
    let put = |body: &'static str| {
        get_req("/api/admin/obs", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap()
    };

    let res = app
        .clone()
        .oneshot(put(
            r#"{"host":"obs-pc.local","port":4456,"password":"hunter2"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(secrets.0.lock().unwrap().as_deref(), Some("hunter2"));
    let saved = std::fs::read_to_string(settings::path(&dir)).unwrap();
    assert!(saved.contains("obs-pc.local"));
    assert!(!saved.contains("hunter2"), "{saved}");

    let res = app
        .clone()
        .oneshot(
            get_req("/api/admin/obs", "127.0.0.1:47810")
                .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
    let overview: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(overview["port"], 4456);
    assert_eq!(overview["password_set"], true);
    assert!(!String::from_utf8_lossy(&body).contains("hunter2"));

    // Without `password` the stored one stays; an empty one removes it.
    let res = app
        .clone()
        .oneshot(put(r#"{"host":"127.0.0.1","port":4455}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert!(secrets.0.lock().unwrap().is_some());
    let res = app
        .clone()
        .oneshot(put(r#"{"host":"127.0.0.1","port":4455,"password":""}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert!(secrets.0.lock().unwrap().is_none());

    let res = app
        .clone()
        .oneshot(put(r#"{"host":"ws://evil","port":4455}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let unauthorized = get_req("/api/admin/obs", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn ask_before_close_is_the_inverse_of_skip_close_hint() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| s.skip_close_hint = true).unwrap();
    let mut config = test_config();
    config.data_dir = dir.clone();
    let app = host_app(config);
    let get = || {
        get_req("/api/admin/general", "127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .body(Body::empty())
            .unwrap()
    };
    let read = |res: axum::response::Response| async {
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["ask_before_close"].clone()
    };

    assert_eq!(read(app.clone().oneshot(get()).await.unwrap()).await, false);
    let put = get_req("/api/admin/general", "127.0.0.1:47810")
        .method(Method::PUT)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"ask_before_close":true}"#))
        .unwrap();
    let res = app.clone().oneshot(put).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert!(!settings::load(&dir).skip_close_hint);
    assert_eq!(read(app.oneshot(get()).await.unwrap()).await, true);
}

/// Fake id.twitch.tv: the device code is approved at the first poll and the sign-in grants `granted`. The scopes
/// the device request asked for are kept in the returned cell.
async fn fake_oauth(granted: &'static [&'static str]) -> (String, Arc<std::sync::Mutex<String>>) {
    use axum::{Form, Json, routing::post};
    let asked = Arc::new(std::sync::Mutex::new(String::new()));
    let seen = asked.clone();
    let app = Router::new()
        .route(
            "/device",
            post(move |Form(form): Form<std::collections::HashMap<String, String>>| async move {
                *seen.lock().unwrap() = form.get("scopes").cloned().unwrap_or_default();
                Json(serde_json::json!({"device_code":"dev","user_code":"ABCD-EFGH",
                    "verification_uri":"https://www.twitch.tv/activate","expires_in":30,"interval":0}))
            }),
        )
        .route(
            "/token",
            post(|| async { Json(serde_json::json!({"access_token":"a","refresh_token":"r"})) }),
        )
        .route(
            "/validate",
            axum::routing::get(move || async move {
                let scopes: Vec<&str> = integrations::twitch::MVP_SCOPES.iter().chain(granted).copied().collect();
                Json(serde_json::json!({"user_id":"42","login":"me","scopes":scopes}))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, asked)
}

pub(super) fn login_req(body: &'static str) -> Request {
    get_req("/api/admin/twitch/login", "127.0.0.1:47810")
        .method(Method::POST)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap()
}

#[tokio::test]
async fn feature_scopes_are_kept_only_once_granted_and_unknown_ones_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let mut config = test_config();
    config.data_dir = dir.clone();
    let app = host_app(config);
    let code = |res: axum::response::Response| async {
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap_or_default()["code"].clone()
    };

    // Not a feature scope: refused before anything is saved or sent.
    let res = app
        .clone()
        .oneshot(login_req(r#"{"scopes":["channel:manage:everything"]}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(code(res).await, "twitch.unknown_scope");

    // A feature scope asked for but never granted (no Twitch here) is not kept.
    let res = app
        .clone()
        .oneshot(login_req(r#"{"scopes":["channel:manage:broadcast"]}"#))
        .await
        .unwrap();
    assert_ne!(code(res).await, "twitch.unknown_scope");
    assert!(settings::load(&dir).twitch_scopes.is_empty());

    // Signed out: no granted scopes in the overview.
    let overview = get_req("/api/admin/twitch", "127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let body = axum::body::to_bytes(app.oneshot(overview).await.unwrap().into_body(), 4096)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["scopes"],
        serde_json::json!([])
    );
}

#[tokio::test]
async fn a_finished_sign_in_keeps_the_feature_scopes_it_granted() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| s.twitch_client_id = "cid".into()).unwrap();
    let mut config = test_config();
    config.data_dir = dir.clone();
    // Twitch grants one of the two asked for.
    config.twitch.oauth = fake_oauth(&["channel:manage:broadcast"]).await.0;
    let app = host_app(config);
    let res = app
        .oneshot(login_req(
            r#"{"scopes":["channel:manage:broadcast","user:write:chat"]}"#,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while settings::load(&dir).twitch_scopes.is_empty() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "granted scopes were not kept"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(
        settings::load(&dir).twitch_scopes,
        ["channel:manage:broadcast"]
    );
}

#[tokio::test]
async fn a_sign_in_grants_exactly_the_picked_scopes_and_always_the_base_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| {
        s.twitch_client_id = "cid".into();
        s.twitch_scopes = vec!["channel:manage:broadcast".into(), "user:write:chat".into()];
    })
    .unwrap();
    let mut config = test_config();
    config.data_dir = dir.clone();
    let (oauth, asked) = fake_oauth(&["user:write:chat"]).await;
    config.twitch.oauth = oauth;
    let app = host_app(config);
    // Only the bot is picked, and no base scope is listed.
    let res = app
        .oneshot(login_req(r#"{"scopes":["user:write:chat"]}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let asked: Vec<String> = asked
        .lock()
        .unwrap()
        .split(' ')
        .map(str::to_owned)
        .collect();
    for base in integrations::twitch::MVP_SCOPES {
        assert!(asked.iter().any(|a| a == base), "{base} was not asked for");
    }
    assert!(asked.iter().any(|a| a == "user:write:chat"));
    assert!(!asked.iter().any(|a| a == "channel:manage:broadcast"));
    // The scope left out is dropped once the sign-in finishes.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while settings::load(&dir).twitch_scopes != ["user:write:chat"] {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the unpicked scope was not dropped"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_logout_during_a_sign_in_keeps_the_saved_scopes() {
    use axum::{Json, routing::post};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| {
        s.twitch_client_id = "cid".into();
        s.twitch_scopes = vec!["user:write:chat".into()];
    })
    .unwrap();
    // Twitch shows the code but the streamer never approves it.
    let oauth = Router::new()
        .route(
            "/device",
            post(|| async {
                Json(serde_json::json!({"device_code":"dev","user_code":"ABCD-EFGH",
                    "verification_uri":"https://www.twitch.tv/activate","expires_in":30,"interval":0}))
            }),
        )
        .route(
            "/token",
            post(|| async {
                (StatusCode::BAD_REQUEST, Json(serde_json::json!({"message":"authorization_pending"})))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = test_config();
    config.data_dir = dir.clone();
    config.twitch.oauth = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, oauth).await.unwrap() });
    let app = host_app(config);
    let res = app
        .clone()
        .oneshot(login_req(r#"{"scopes":["channel:manage:broadcast"]}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let logout = get_req("/api/admin/twitch/logout", "127.0.0.1:47810")
        .method(Method::POST)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap();
    assert!(app.oneshot(logout).await.unwrap().status().is_success());
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(settings::load(&dir).twitch_scopes, ["user:write:chat"]);
}

#[tokio::test]
async fn first_run_setup_is_done_once_finished() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let mut config = test_config();
    config.data_dir = dir.clone();
    let app = host_app(config);
    let get = || {
        get_req("/api/admin/first-run", "127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .body(Body::empty())
            .unwrap()
    };
    let done = |res: axum::response::Response| async {
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["done"].clone()
    };

    // A new data folder: the setup shows.
    assert_eq!(done(app.clone().oneshot(get()).await.unwrap()).await, false);
    let put = get_req("/api/admin/first-run", "127.0.0.1:47810")
        .method(Method::PUT)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"done":true}"#))
        .unwrap();
    assert_eq!(
        app.clone().oneshot(put).await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    assert!(settings::load(&dir).setup_done);
    assert_eq!(done(app.oneshot(get()).await.unwrap()).await, true);
}

#[tokio::test]
async fn broken_settings_are_reported_and_never_saved_over() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let broken = r#"{"skip_close_hint":tru"#;
    std::fs::write(settings::path(&dir), broken).unwrap();
    let mut config = test_config();
    config.data_dir = dir.clone();
    let app = host_app(config);
    let get = get_req("/api/admin/general", "127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let body = axum::body::to_bytes(app.clone().oneshot(get).await.unwrap().into_body(), 4096)
        .await
        .unwrap();
    let general: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(general["settings_unreadable"], true);

    let put = get_req("/api/admin/general", "127.0.0.1:47810")
        .method(Method::PUT)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"ask_before_close":false}"#))
        .unwrap();
    let res = app.oneshot(put).await.unwrap();
    assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        std::fs::read_to_string(settings::path(&dir)).unwrap(),
        broken
    );
}

#[tokio::test]
async fn module_switch_rejects_unknown_modules() {
    let req = get_req("/api/admin/modules/nope", "127.0.0.1:47810")
        .method(Method::PUT)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"enabled":false}"#))
        .unwrap();
    assert_eq!(status(req).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn home_tiles_persist_and_reject_bad_bodies() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/home-tiles", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/home-tiles", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let res = app_for(&dir)
        .oneshot(put(r#"["checkin","chat"]"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        get(app_for(&dir)).await,
        serde_json::json!(["checkin", "chat"]),
        "a flat order is kept as saved"
    );
    std::fs::remove_file(dir.join("settings.json")).unwrap();

    let app = app_for(&dir);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    let res = app.clone().oneshot(put("[]")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    // A new router on the same data folder stands in for a restart.
    assert_eq!(get(app_for(&dir)).await, serde_json::json!([]));

    let res = app
        .clone()
        .oneshot(put(r#"["chat","chat"]"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(get(app.clone()).await, serde_json::json!(["chat"]));

    let res = app.clone().oneshot(put("null")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    let saved = std::fs::read_to_string(settings::path(&dir)).unwrap();
    assert!(!saved.contains("home_tiles"), "{saved}");

    let too_many = serde_json::to_string(&vec!["a"; 51]).unwrap();
    for bad in [r#"["Chat"]"#, r#"[1]"#, "{}", "not json", too_many.as_str()] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["code"], "home.invalid_tiles", "{bad}");
    }
    assert_eq!(
        get(app.clone()).await,
        serde_json::Value::Null,
        "bad bodies change nothing"
    );

    // Each stage keeps its own order; `live` is the default and the list from before the stages.
    let stage = |method: Method, stage: &str, body: &str| {
        get_req(
            &format!("/api/admin/home-tiles?stage={stage}"),
            "127.0.0.1:47810",
        )
        .method(method)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
    };
    let read = |app: Router, name: &'static str| async move {
        let res = app.oneshot(stage(Method::GET, name, "")).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };
    let res = app
        .clone()
        .oneshot(stage(Method::PUT, "before", r#"["checklist","scene"]"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = app
        .clone()
        .oneshot(stage(Method::PUT, "after", "[]"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        read(app_for(&dir), "before").await,
        serde_json::json!(["checklist", "scene"])
    );
    assert_eq!(
        read(app_for(&dir), "after").await,
        serde_json::json!([]),
        "emptied, not never saved"
    );
    assert_eq!(
        read(app_for(&dir), "live").await,
        serde_json::Value::Null,
        "the other stages are untouched"
    );
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    let res = app
        .clone()
        .oneshot(stage(Method::PUT, "before", "null"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(read(app_for(&dir), "before").await, serde_json::Value::Null);
    for method in [Method::GET, Method::PUT] {
        let res = app
            .clone()
            .oneshot(stage(method, "soon", "[]"))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    }

    let unauthorized = get_req("/api/admin/home-tiles", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn text_size_persists_and_rejects_bad_bodies() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/text-size", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/text-size", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let app = app_for(&dir);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    let res = app.clone().oneshot(put("130")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    // A new router on the same data folder stands in for a restart.
    assert_eq!(get(app_for(&dir)).await, serde_json::json!(130));
    for bad in ["80", "160", "105", "\"130\"", "not json"] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(
        get(app.clone()).await,
        serde_json::json!(130),
        "bad bodies change nothing"
    );
    let unauthorized = get_req("/api/admin/text-size", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn tab_bar_persists_and_rejects_bad_bodies() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/tab-bar", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/tab-bar", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let app = app_for(&dir);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    let res = app
        .clone()
        .oneshot(put(r#"{"groups":["media","home","media"]}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    // A new router on the same data folder stands in for a restart.
    assert_eq!(
        get(app_for(&dir)).await,
        serde_json::json!({ "groups": ["media", "home"] })
    );
    let res = app.clone().oneshot(put(r#"{"groups":[]}"#)).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        get(app.clone()).await,
        serde_json::json!({ "groups": [] }),
        "an empty list pins nothing, unlike never edited"
    );

    let too_many = format!(
        r#"{{"groups":{}}}"#,
        serde_json::to_string(&vec!["a"; 21]).unwrap()
    );
    for bad in [
        r#"{"groups":["Home"]}"#,
        "{}",
        "not json",
        too_many.as_str(),
    ] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    let res = app.clone().oneshot(put("null")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    let saved = std::fs::read_to_string(settings::path(&dir)).unwrap();
    assert!(!saved.contains("tab_bar"), "{saved}");

    let unauthorized = get_req("/api/admin/tab-bar", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn services_persist_and_reject_bad_bodies() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/services", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/services", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let app = app_for(&dir);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    let saved = r#"{"unused":["twitch"],"parked":[{"service":"twitch","id":"chat"},{"service":"twitch","id":"checkin"}]}"#;
    let res = app.clone().oneshot(put(saved)).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    // A new router on the same data folder stands in for a restart.
    let expected = serde_json::json!({
        "unused": ["twitch"],
        "parked": [{ "service": "twitch", "id": "chat" }, { "service": "twitch", "id": "checkin" }]
    });
    assert_eq!(get(app_for(&dir)).await, expected);

    for bad in [
        r#"{"unused":["discord"],"parked":[]}"#,
        r#"{"unused":["obs","obs"],"parked":[]}"#,
        r#"{"unused":[],"parked":[{"service":"obs","id":"Bad ID"}]}"#,
        r#"{"unused":[]}"#,
        "not json",
    ] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(
        get(app.clone()).await,
        expected,
        "bad bodies change nothing"
    );
    let unauthorized = get_req("/api/admin/services", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn after_numbers_persists_and_rejects_bad_bodies() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/after-numbers", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/after-numbers", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let app = app_for(&dir);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    let saved = r#"{"mode":"mask","revealed":["stats.redemptions","counter"]}"#;
    let res = app.clone().oneshot(put(saved)).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    // A new router on the same data folder stands in for a restart.
    assert_eq!(
        get(app_for(&dir)).await,
        serde_json::json!({ "mode": "mask", "revealed": ["stats.redemptions", "counter"] })
    );

    let too_many = format!(
        r#"{{"mode":"mask","revealed":[{}]}}"#,
        (0..51)
            .map(|i| format!("\"t{i}\""))
            .collect::<Vec<_>>()
            .join(",")
    );
    for bad in [
        r#"{"mode":"blur","revealed":[]}"#,
        r#"{"mode":"mask","revealed":["Bad ID"]}"#,
        r#"{"mode":"mask","revealed":[""]}"#,
        r#"{"mode":"mask"}"#,
        too_many.as_str(),
        "not json",
    ] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(
        get(app.clone()).await,
        serde_json::json!({ "mode": "mask", "revealed": ["stats.redemptions", "counter"] }),
        "bad bodies change nothing"
    );
    let unauthorized = get_req("/api/admin/after-numbers", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn mixer_mic_persists_and_rejects_bad_names() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/mixer/mic", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/mixer/mic", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let app = app_for(&dir);
    assert_eq!(get(app.clone()).await, serde_json::json!({ "input": null }));
    let res = app
        .clone()
        .oneshot(put(r#"{"input":"Mic/Aux"}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    // A new router on the same data folder stands in for a restart.
    assert_eq!(
        get(app_for(&dir)).await,
        serde_json::json!({ "input": "Mic/Aux" })
    );

    let long = format!(r#"{{"input":"{}"}}"#, "m".repeat(257));
    for bad in [
        r#"{"input":""}"#,
        r#"{"input":"a\nb"}"#,
        long.as_str(),
        "nope",
    ] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(
        get(app.clone()).await,
        serde_json::json!({ "input": "Mic/Aux" }),
        "bad bodies change nothing"
    );
    let res = app.clone().oneshot(put(r#"{"input":null}"#)).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(get(app.clone()).await, serde_json::json!({ "input": null }));
    let unauthorized = get_req("/api/admin/mixer/mic", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn theme_persists_and_rejects_unknown_names() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/theme", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/theme", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let app = app_for(&dir);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    for name in [r#""system""#, r#""contrast-light""#, r#""studio-warm""#] {
        let res = app.clone().oneshot(put(name)).await.unwrap();
        assert_eq!(res.status(), StatusCode::NO_CONTENT, "{name}");
        // A new router on the same data folder stands in for a restart.
        assert_eq!(
            get(app_for(&dir)).await,
            serde_json::from_str::<serde_json::Value>(name).unwrap()
        );
    }
    for bad in [
        r#""neon""#,
        r#""lavender""#,
        r#""QuietLight""#,
        "1",
        "not json",
    ] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(
        get(app.clone()).await,
        serde_json::json!("studio-warm"),
        "bad bodies change nothing"
    );
    let unauthorized = get_req("/api/admin/theme", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn language_persists_and_rejects_unknown_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/language", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/language", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let app = app_for(&dir);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    for name in [r#""zh-CN""#, r#""en""#, r#""ja""#, r#""zh-TW""#] {
        let res = app.clone().oneshot(put(name)).await.unwrap();
        assert_eq!(res.status(), StatusCode::NO_CONTENT, "{name}");
        // A new router on the same data folder stands in for a restart.
        assert_eq!(
            get(app_for(&dir)).await,
            serde_json::from_str::<serde_json::Value>(name).unwrap()
        );
    }
    for bad in [r#""fr""#, r#""zh""#, r#""ZH-TW""#, "1", "not json"] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["code"], "language.invalid", "{bad}");
    }
    assert_eq!(
        get(app.clone()).await,
        serde_json::json!("zh-TW"),
        "bad bodies change nothing"
    );
    let unauthorized = get_req("/api/admin/language", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn chat_dock_persists_and_rejects_bad_bodies() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/chat-dock", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/chat-dock", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let app = app_for(&dir);
    assert_eq!(get(app.clone()).await, serde_json::Value::Null);
    let res = app
        .clone()
        .oneshot(put(r#"{"open":true,"width":360}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    // A new router on the same data folder stands in for a restart; a body without a side docks on the right.
    assert_eq!(
        get(app_for(&dir)).await,
        serde_json::json!({ "open": true, "width": 360, "side": "right" })
    );
    let res = app
        .clone()
        .oneshot(put(r#"{"open":true,"width":360,"side":"left"}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        get(app_for(&dir)).await,
        serde_json::json!({ "open": true, "width": 360, "side": "left" })
    );

    for width in [260, 640] {
        let body = format!(r#"{{"open":true,"width":{width},"side":"left"}}"#);
        let res = app.clone().oneshot(put(&body)).await.unwrap();
        assert_eq!(res.status(), StatusCode::NO_CONTENT, "{width}");
    }
    let res = app
        .clone()
        .oneshot(put(r#"{"open":true,"width":360,"side":"left"}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    for bad in [
        r#"{"open":true,"width":259}"#,
        r#"{"open":true,"width":641}"#,
        r#"{"open":true}"#,
        r#"{"open":true,"width":360,"side":"middle"}"#,
        "not json",
    ] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(
        get(app.clone()).await,
        serde_json::json!({ "open": true, "width": 360, "side": "left" }),
        "bad bodies change nothing"
    );
    let unauthorized = get_req("/api/admin/chat-dock", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn chat_window_look_persists_rejects_bad_values_and_keeps_where_the_window_is() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let bounds = toolkit_core::settings::WindowBounds {
        x: -1200,
        y: 40,
        width: 420,
        height: 600,
    };
    // The desktop app saved where the window was left.
    toolkit_core::settings::update(&dir, |s| s.chat_window.bounds = Some(bounds)).unwrap();
    let told = Arc::new(std::sync::Mutex::new(Vec::new()));
    let app_for = |dir: &PathBuf| {
        let mut config = test_config();
        config.data_dir = dir.clone();
        let told = told.clone();
        config.chat_window_click_through = Arc::new(move |on| told.lock().unwrap().push(on));
        host_app(config)
    };
    let put = |body: &str| {
        get_req("/api/admin/chat-window", "127.0.0.1:47810")
            .method(Method::PUT)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let get = |app: Router| async move {
        let res = app
            .oneshot(
                get_req("/api/admin/chat-window", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()
    };

    let app = app_for(&dir);
    assert_eq!(
        get(app.clone()).await,
        serde_json::json!({ "opacity": 70, "zoom": 100, "style": "obs", "show": { "time": true, "badges": true, "firstChat": true, "redemptions": true, "support": false }, "clickThrough": false })
    );
    let res = app
        .clone()
        .oneshot(put(
            r#"{"opacity":0,"zoom":130,"style":"bubble","show":{"time":false,"badges":false,"firstChat":true,"redemptions":false,"support":true},"clickThrough":true}"#,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    // A new router on the same data folder stands in for a restart.
    assert_eq!(
        get(app_for(&dir)).await,
        serde_json::json!({ "opacity": 0, "zoom": 130, "style": "bubble", "show": { "time": false, "badges": false, "firstChat": true, "redemptions": false, "support": true }, "clickThrough": true })
    );
    assert_eq!(
        *told.lock().unwrap(),
        [true],
        "the desktop app applies click-through"
    );
    assert_eq!(
        toolkit_core::settings::load(&dir).chat_window.bounds,
        Some(bounds),
        "changing the look leaves where the window is"
    );
    for bad in [
        r#"{"opacity":101,"zoom":100,"style":"obs","show":{"time":true,"firstChat":true,"redemptions":true,"support":true},"clickThrough":false}"#,
        r#"{"opacity":70,"zoom":105,"style":"obs","show":{"time":true,"firstChat":true,"redemptions":true,"support":true},"clickThrough":false}"#,
        r#"{"opacity":70,"zoom":300,"style":"obs","show":{"time":true,"firstChat":true,"redemptions":true,"support":true},"clickThrough":false}"#,
        r#"{"opacity":70,"zoom":100,"style":"huge","show":{"time":true,"firstChat":true,"redemptions":true,"support":true},"clickThrough":false}"#,
        r#"{"opacity":70}"#,
        r#"{"opacity":70,"zoom":100}"#,
        "nope",
    ] {
        let res = app.clone().oneshot(put(bad)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{bad}");
        let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["code"], "chat_window.invalid", "{bad}");
    }
    let unauthorized = get_req("/api/admin/chat-window", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.oneshot(unauthorized).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}
