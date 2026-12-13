//! The bot account against the fake Twitch: its own sign-in and slot, apart from the broadcaster's.
use axum::http::Method;
use integrations::secrets::SecretStore;
use serde_json::{Value, json};

use super::{settings_routes::MemSecrets, *};

struct Rig {
    app: Router,
    dir: std::path::PathBuf,
    streamer: Arc<MemSecrets>,
    bot: Arc<MemSecrets>,
    fake: fakes::twitch::FakeTwitch,
    endpoints: TwitchEndpoints,
    _tmp: tempfile::TempDir,
}

fn app_on(
    dir: &std::path::Path,
    endpoints: &TwitchEndpoints,
    streamer: Arc<MemSecrets>,
    bot: Arc<MemSecrets>,
) -> Router {
    let mut config = test_config();
    config.data_dir = dir.to_path_buf();
    config.twitch_secrets = streamer;
    config.bot_secrets = bot;
    config.twitch = endpoints.clone();
    host_app(config)
}

async fn rig() -> Rig {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let fake = fakes::twitch::FakeTwitch::default();
    tokio::spawn(fake.clone().serve(listener));
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| s.twitch_client_id = "fake-client".into()).unwrap();
    let endpoints = TwitchEndpoints::fake(&addr).unwrap();
    let (streamer, bot) = (
        Arc::new(MemSecrets::default()),
        Arc::new(MemSecrets::default()),
    );
    let app = app_on(&dir, &endpoints, streamer.clone(), bot.clone());
    Rig {
        app,
        dir,
        streamer,
        bot,
        fake,
        endpoints,
        _tmp: tmp,
    }
}

async fn call(app: &Router, method: Method, uri: &str, body: &str) -> (StatusCode, Value) {
    let req = get_req(uri, "127.0.0.1:47810")
        .method(method)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn overview(app: &Router) -> Value {
    call(app, Method::GET, "/api/admin/twitch", "").await.1
}

async fn until(app: &Router, what: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let now = overview(app).await;
        if what(&now) {
            return now;
        }
        assert!(tokio::time::Instant::now() < deadline, "stuck at {now}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

async fn streamer_signs_in(app: &Router) {
    let req = super::settings_routes::login_req("{}");
    assert_eq!(
        app.clone().oneshot(req).await.unwrap().status(),
        StatusCode::OK
    );
    until(app, |o| o["status"]["state"] == "signed_in").await;
}

async fn post(app: &Router, action: &str) -> (StatusCode, Value) {
    let uri = format!("/api/admin/twitch/bot/{action}");
    call(app, Method::POST, &uri, "").await
}

fn marker(dir: &std::path::Path) -> Option<String> {
    settings::load(dir).bot_account.map(|b| b.login)
}

#[tokio::test]
async fn the_bot_signs_in_to_its_own_slot_needs_signing_in_again_and_signs_out() {
    let rig = rig().await;
    let (status, body) = post(&rig.app, "login").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "twitch.sign_in_required");

    streamer_signs_in(&rig.app).await;
    assert_eq!(overview(&rig.app).await.get("bot_account"), None);
    assert_eq!(post(&rig.app, "login").await.0, StatusCode::OK);
    let now = until(&rig.app, |o| o["bot_account"]["state"] == "signed_in").await;
    assert_eq!(now["bot_account"]["login"], fakes::twitch::BOT_LOGIN);
    assert_eq!(now["status"]["login"], fakes::twitch::BROADCASTER_LOGIN);
    // Only the bot's slot holds its token; settings.json only says who it is.
    let stored = |s: &MemSecrets| s.read().unwrap().unwrap_or_default();
    assert!(stored(&rig.bot).contains(fakes::twitch::BOT_LOGIN));
    assert!(!stored(&rig.streamer).contains(fakes::twitch::BOT_LOGIN));
    let file = std::fs::read_to_string(rig.dir.join("settings.json")).unwrap();
    assert!(
        !file.contains("access-") && !file.contains("refresh-"),
        "{file}"
    );
    for _ in 0..100 {
        if marker(&rig.dir).is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(marker(&rig.dir).as_deref(), Some(fakes::twitch::BOT_LOGIN));

    // The token gone (a restored backup, a revoked grant): 需重新登入, not 未設定.
    let gone = Arc::new(MemSecrets::default());
    let app = app_on(&rig.dir, &rig.endpoints, rig.streamer.clone(), gone);
    assert_eq!(overview(&app).await["bot_account"]["state"], "expired");

    // A new Client ID signs both out; who the bot was stays.
    let body = json!({ "client_id": "other" }).to_string();
    let uri = "/api/admin/twitch/client-id";
    assert_eq!(
        call(&rig.app, Method::PUT, uri, &body).await.0,
        StatusCode::NO_CONTENT
    );
    assert!(rig.bot.read().unwrap().is_none());
    assert_eq!(overview(&rig.app).await["bot_account"]["state"], "expired");

    assert_eq!(post(&rig.app, "logout").await.0, StatusCode::NO_CONTENT);
    assert_eq!(overview(&rig.app).await.get("bot_account"), None);
    assert_eq!(marker(&rig.dir), None);
}

#[tokio::test]
async fn the_broadcasters_own_account_is_refused_and_not_stored() {
    let rig = rig().await;
    streamer_signs_in(&rig.app).await;
    rig.fake.approve_bot_as_streamer();
    assert_eq!(post(&rig.app, "login").await.0, StatusCode::OK);
    let now = until(&rig.app, |o| o["bot_account"]["state"] == "signed_out").await;
    assert_eq!(now["bot_account"]["error"], "twitch.bot_same_account");
    assert!(rig.bot.read().unwrap().is_none());
    assert_eq!(marker(&rig.dir), None);
    // The broadcaster stays signed in.
    assert_eq!(now["status"]["state"], "signed_in");
}

#[tokio::test]
async fn cancel_drops_the_code_and_signing_the_streamer_out_leaves_the_bot() {
    let rig = rig().await;
    streamer_signs_in(&rig.app).await;
    assert_eq!(post(&rig.app, "login").await.0, StatusCode::OK);
    assert_eq!(overview(&rig.app).await["bot_account"]["state"], "pending");
    assert_eq!(post(&rig.app, "cancel").await.0, StatusCode::NO_CONTENT);
    assert_eq!(overview(&rig.app).await.get("bot_account"), None);

    post(&rig.app, "login").await;
    until(&rig.app, |o| o["bot_account"]["state"] == "signed_in").await;
    let uri = "/api/admin/twitch/logout";
    call(&rig.app, Method::POST, uri, "").await;
    let now = overview(&rig.app).await;
    assert_eq!(now["status"]["state"], "signed_out");
    assert_eq!(now["bot_account"]["state"], "signed_in");
}

#[tokio::test]
async fn a_rejected_bot_token_is_found_at_startup() {
    let rig = rig().await;
    let stale = json!({
        "client_id": "fake-client", "access_token": "gone", "refresh_token": "old",
        "user_id": fakes::twitch::BOT_ID, "login": fakes::twitch::BOT_LOGIN,
        "scopes": ["user:write:chat"],
    });
    let slot = Arc::new(MemSecrets(std::sync::Mutex::new(Some(stale.to_string()))));
    let _app = app_on(&rig.dir, &rig.endpoints, rig.streamer.clone(), slot.clone());
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
    while slot.read().unwrap().is_some_and(|t| t.contains("\"gone\"")) {
        assert!(tokio::time::Instant::now() < deadline, "never checked");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_slow_token_check_does_not_hold_up_who_the_bot_is() {
    let rig = rig().await;
    let slow = fakes::metrics::Fault {
        status: None,
        close: false,
        delay: std::time::Duration::from_secs(60),
        until: std::time::Instant::now() + std::time::Duration::from_secs(60),
    };
    let recorder = rig.fake.recorder();
    recorder.set_fault("GET /oauth2/validate", slow);
    let stale = json!({
        "client_id": "fake-client", "access_token": "gone", "refresh_token": "old",
        "user_id": "1999", "login": "old_bot", "scopes": ["user:write:chat"],
    });
    let slot = Arc::new(MemSecrets(std::sync::Mutex::new(Some(stale.to_string()))));
    let app = app_on(&rig.dir, &rig.endpoints, rig.streamer.clone(), slot);
    // Long enough for the startup check to reach Twitch and sit there.
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    recorder.clear_faults();

    streamer_signs_in(&app).await;
    assert_eq!(post(&app, "logout").await.0, StatusCode::NO_CONTENT);
    assert_eq!(post(&app, "login").await.0, StatusCode::OK);
    until(&app, |o| o["bot_account"]["state"] == "signed_in").await;
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while marker(&rig.dir).as_deref() != Some(fakes::twitch::BOT_LOGIN) {
        assert!(tokio::time::Instant::now() < deadline, "still the old bot");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn the_streamer_signing_in_as_the_saved_bot_account_signs_the_bot_out() {
    // The bot's slot holds the token of the account the streamer signs in as later: the fake hands its
    // broadcaster to every such sign-in, so another data folder's sign-in gives that token.
    let donor = rig().await;
    streamer_signs_in(&donor.app).await;
    let token = donor.streamer.read().unwrap().unwrap();

    let tmp = tempfile::tempdir().unwrap();
    settings::update(tmp.path(), |s| s.twitch_client_id = "fake-client".into()).unwrap();
    let bot = Arc::new(MemSecrets::default());
    bot.write(&token).unwrap();
    let streamer = Arc::new(MemSecrets::default());
    let app = app_on(tmp.path(), &donor.endpoints, streamer, bot.clone());
    until(&app, |o| o["bot_account"]["state"] == "signed_in").await;

    streamer_signs_in(&app).await;
    until(&app, |o| o.get("bot_account").is_none()).await;
    assert!(bot.read().unwrap().is_none());
    assert_eq!(marker(tmp.path()), None);
}
