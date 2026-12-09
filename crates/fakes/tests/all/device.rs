//! The device code's modes (`fake-services device …`): what the Host's device flow receives.

use std::{sync::Arc, time::Duration};

use fakes::{obs::FakeObs, twitch::FakeTwitch};
use integrations::{
    secrets::InMemory,
    tls,
    twitch::{
        MVP_SCOPES,
        auth::{AuthStatus, TwitchAuth},
    },
};
use serde_json::{Value, json};

use crate::twitch::{start, until};

/// One form POST to the fake, as the Host's device flow sends it: the status and the JSON body.
async fn post_form(base: &str, path: &str, form: &str) -> (u16, Value) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(base).await.unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {base}\r\nContent-Type: application/x-www-form-urlencoded\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{form}",
        form.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, serde_json::from_str(body).unwrap_or_default())
}

/// Asks for a device code and returns the form that polls its token.
async fn new_code(base: &str) -> String {
    let (_, device) = post_form(base, "/oauth2/device", "client_id=fake-client&scopes=").await;
    format!(
        "client_id=fake-client&device_code={}&grant_type=urn:ietf:params:oauth:grant-type:device_code",
        device["device_code"].as_str().unwrap()
    )
}

async fn poll_new_code(base: &str) -> (u16, Value) {
    let form = new_code(base).await;
    post_form(base, "/oauth2/token", &form).await
}

fn device_command(fake: &FakeTwitch, words: &[&str]) {
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    fakes::control::run_command(&FakeObs::new(None), fake, &words).unwrap();
}

#[tokio::test]
async fn the_next_device_code_can_be_pending_denied_or_expired() {
    let fake = FakeTwitch::default();
    let base = start(fake.clone()).await;

    device_command(&fake, &["device", "approve", "--after", "1s"]);
    let (status, body) = poll_new_code(&base).await;
    assert_eq!(
        (status, &body["message"]),
        (400, &json!("authorization_pending"))
    );
    assert_eq!(
        poll_new_code(&base).await.0,
        200,
        "the mode was for one code only"
    );

    for (mode, message) in [("deny", "access_denied"), ("expire", "expired_token")] {
        device_command(&fake, &["device", mode]);
        let (status, body) = poll_new_code(&base).await;
        assert_eq!((status, &body["message"]), (400, &json!(message)));
    }
    assert_eq!(
        poll_new_code(&base).await.0,
        200,
        "back to approval at once"
    );
}

#[tokio::test]
async fn a_delayed_device_code_is_approved_once_its_time_has_passed() {
    let fake = FakeTwitch::default();
    let base = start(fake.clone()).await;
    device_command(&fake, &["device", "approve", "--after", "1s"]);
    let form = new_code(&base).await;
    assert_eq!(post_form(&base, "/oauth2/token", &form).await.0, 400);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(post_form(&base, "/oauth2/token", &form).await.0, 200);
}

#[tokio::test]
async fn the_hosts_device_flow_waits_for_a_delayed_code_and_fails_on_a_denied_or_expired_one() {
    let fake = FakeTwitch::default();
    let base = start(fake.clone()).await;
    let new_auth = || {
        TwitchAuth::new(
            "fake-client".into(),
            &format!("http://{base}/oauth2"),
            tls::https_client(tls::client_config().unwrap()),
            Arc::new(InMemory::default()),
        )
    };

    device_command(&fake, &["device", "approve", "--after", "2s"]);
    let auth = new_auth();
    auth.start_login(MVP_SCOPES).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(
        matches!(auth.status(), AuthStatus::Pending { .. }),
        "still waiting after authorization_pending: {:?}",
        auth.status()
    );
    until("the sign-in", || {
        matches!(auth.status(), AuthStatus::SignedIn { .. })
    })
    .await;

    for mode in ["deny", "expire"] {
        device_command(&fake, &["device", mode]);
        let auth = new_auth();
        auth.start_login(MVP_SCOPES).await.unwrap();
        until(mode, || matches!(auth.status(), AuthStatus::Failed { .. })).await;
    }
}
