//! What `e2e_host` does with `E2E_SIGNED_OUT=1`: the fake Twitch is reachable but no token is stored, so the
//! device-code sign-in can be walked from the start.
use super::{settings_routes::MemSecrets, *};

fn admin_get(uri: &str) -> Request {
    get_req(uri, "127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap()
}

async fn twitch_state(app: &Router) -> String {
    let res = app
        .clone()
        .oneshot(admin_get("/api/admin/twitch"))
        .await
        .unwrap();
    let body = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    json["status"]["state"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_host_without_a_stored_token_signs_in_through_the_fake_twitch() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(fakes::twitch::FakeTwitch::default().serve(listener));
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| s.twitch_client_id = "fake-client".into()).unwrap();
    let mut config = test_config();
    config.data_dir = dir;
    config.twitch_secrets = Arc::new(MemSecrets::default());
    config.twitch = TwitchEndpoints::fake(&addr).unwrap();
    let app = host_app(config);

    assert_eq!(twitch_state(&app).await, "signed_out");
    let res = app
        .clone()
        .oneshot(super::settings_routes::login_req("{}"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(15);
    while twitch_state(&app).await != "signed_in" {
        assert!(tokio::time::Instant::now() < deadline, "never signed in");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}
