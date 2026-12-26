//! Deleting a message, timing out and banning from the chat log, against a fake Helix.
use super::*;
use axum::{
    Json,
    extract::RawQuery,
    routing::{delete, post},
};
use std::sync::Mutex;

struct SignedIn(Vec<&'static str>);
impl SecretStore for SignedIn {
    fn read(&self) -> Result<Option<String>, SecretStoreError> {
        Ok(Some(
            serde_json::json!({
                "client_id": "cid", "access_token": "a", "refresh_token": "r",
                "user_id": "42", "login": "me", "scopes": self.0,
            })
            .to_string(),
        ))
    }
    fn write(&self, _: &str) -> Result<(), SecretStoreError> {
        Ok(())
    }
    fn delete(&self) -> Result<(), SecretStoreError> {
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Fake {
    /// What arrived: the query of a deletion, the query and body of a ban.
    asked: Arc<Mutex<Vec<String>>>,
    /// The status Twitch refuses with; 0 takes everything.
    refuse: Arc<Mutex<u16>>,
}

impl Fake {
    fn take(&self, asked: String) -> Option<StatusCode> {
        self.asked.lock().unwrap().push(asked);
        StatusCode::from_u16(*self.refuse.lock().unwrap()).ok()
    }

    async fn host(&self, scopes: &[&'static str]) -> Router {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let helix = format!("http://{}", listener.local_addr().unwrap());
        let (deletes, bans) = (self.clone(), self.clone());
        let fake = Router::new()
            .route(
                "/moderation/chat",
                delete(move |RawQuery(query): RawQuery| async move {
                    deletes
                        .take(query.unwrap_or_default())
                        .unwrap_or(StatusCode::NO_CONTENT)
                }),
            )
            .route(
                "/moderation/bans",
                post(
                    move |RawQuery(query): RawQuery, Json(body): Json<serde_json::Value>| async move {
                        match bans.take(format!("{} {body}", query.unwrap_or_default())) {
                            Some(refused) => refused.into_response(),
                            None => Json(serde_json::json!({ "data": [{}] })).into_response(),
                        }
                    },
                ),
            );
        tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
        let mut config = test_config();
        config.db = crate::db::memory_migrated().await;
        toolkit_core::settings::update(&config.data_dir, |s| s.twitch_client_id = "cid".into())
            .unwrap();
        config.twitch_secrets = Arc::new(SignedIn(scopes.to_vec()));
        config.twitch.helix = helix;
        host_app(config)
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

/// Sends the request; its status and error code (empty when it worked).
async fn send(app: &Router, method: Method, path: &str, body: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "127.0.0.1:47810")
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    (status, body["code"].as_str().unwrap_or_default().to_owned())
}

const DELETE: &str = "moderator:manage:chat_messages";
const BAN: &str = "moderator:manage:banned_users";
const MESSAGE: &str = "/api/admin/chat/messages/m-1";
const BANS: &str = "/api/admin/chat/bans";

#[tokio::test]
async fn a_message_is_deleted_and_a_viewer_timed_out_or_banned_on_twitch() {
    let fake = Fake::default();
    let app = fake.host(&[DELETE, BAN]).await;
    let done = (StatusCode::NO_CONTENT, String::new());
    assert_eq!(send(&app, Method::DELETE, MESSAGE, "").await, done);
    for body in [r#"{"user_id":"7","seconds":600}"#, r#"{"user_id":"7"}"#] {
        assert_eq!(send(&app, Method::POST, BANS, body).await, done);
    }
    let who = "broadcaster_id=42&moderator_id=42";
    assert_eq!(
        fake.asked(),
        [
            format!("{who}&message_id=m-1"),
            format!(r#"{who} {{"data":{{"duration":600,"user_id":"7"}}}}"#),
            format!(r#"{who} {{"data":{{"user_id":"7"}}}}"#),
        ]
    );
}

#[tokio::test]
async fn what_twitch_refuses_is_told_apart() {
    let fake = Fake::default();
    let app = fake.host(&[DELETE, BAN]).await;
    let ban = r#"{"user_id":"7"}"#;
    for (twitch, deleting, banning) in [
        (
            400,
            (StatusCode::BAD_REQUEST, "chat.delete_refused"),
            (StatusCode::BAD_REQUEST, "chat.ban_refused"),
        ),
        (
            404,
            (StatusCode::NOT_FOUND, "chat.delete_not_found"),
            (StatusCode::BAD_GATEWAY, "chat.moderation_refused"),
        ),
        (
            409,
            (StatusCode::BAD_GATEWAY, "chat.moderation_refused"),
            (StatusCode::CONFLICT, "chat.ban_busy"),
        ),
        (
            429,
            (StatusCode::TOO_MANY_REQUESTS, "twitch.rate_limited"),
            (StatusCode::TOO_MANY_REQUESTS, "twitch.rate_limited"),
        ),
    ] {
        *fake.refuse.lock().unwrap() = twitch;
        let (status, code) = send(&app, Method::DELETE, MESSAGE, "").await;
        assert_eq!((status, code.as_str()), deleting, "{twitch}");
        let (status, code) = send(&app, Method::POST, BANS, ban).await;
        assert_eq!((status, code.as_str()), banning, "{twitch}");
    }
}

#[tokio::test]
async fn a_bad_id_or_length_and_a_missing_permission_send_nothing() {
    let fake = Fake::default();
    let app = fake.host(&[DELETE]).await;
    let invalid = (StatusCode::BAD_REQUEST, "chat.moderation_invalid".into());
    let path = "/api/admin/chat/messages/m%201%26x";
    assert_eq!(send(&app, Method::DELETE, path, "").await, invalid);
    for body in [
        r#"{"user_id":""}"#,
        r#"{"user_id":"7&x"}"#,
        r#"{"user_id":"7","seconds":0}"#,
        r#"{"user_id":"7","seconds":1209601}"#,
    ] {
        assert_eq!(
            send(&app, Method::POST, BANS, body).await,
            invalid,
            "{body}"
        );
    }
    // Twitch's own name for the length, which would otherwise ban for good.
    let body = r#"{"user_id":"7","duration":600}"#;
    let (status, _) = send(&app, Method::POST, BANS, body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // Each permission is its own: one held says nothing about the other.
    let missing = (StatusCode::FORBIDDEN, "twitch.scope_required".into());
    let ban = r#"{"user_id":"7"}"#;
    assert_eq!(send(&app, Method::POST, BANS, ban).await, missing);
    let app = fake.host(&[BAN]).await;
    assert_eq!(send(&app, Method::DELETE, MESSAGE, "").await, missing);
    assert!(fake.asked().is_empty());
}
