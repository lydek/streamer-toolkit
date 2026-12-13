//! 聊天過濾 through the whole Host: saving rules, and a message that breaks one being deleted on a fake Helix.
use super::*;
use axum::{extract::RawQuery, routing::delete};
use std::{sync::Mutex, time::Duration};
use toolkit_core::events::{ChatBadge, ChatMessage, Fragment};
use toolkit_core::modules;

struct SignedIn;
impl SecretStore for SignedIn {
    fn read(&self) -> Result<Option<String>, SecretStoreError> {
        Ok(Some(
            serde_json::json!({
                "client_id": "cid", "access_token": "a", "refresh_token": "r",
                "user_id": "42", "login": "me", "scopes": ["moderator:manage:chat_messages"]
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

fn message(id: &str, text: &str) -> ChatMessage {
    ChatMessage {
        id: id.into(),
        broadcaster_id: "42".into(),
        user_id: "7".into(),
        user_login: "viewer".into(),
        user_name: "Viewer".into(),
        color: None,
        text: text.into(),
        fragments: vec![Fragment::Text(text.into())],
        badges: Vec::new(),
        highlighted: false,
        bits: 0,
        reply: None,
        twitch_badges: Vec::new(),
        shared_from: None,
        sent_at: "2026-12-13T10:00:00Z".into(),
    }
}

#[tokio::test]
async fn a_message_that_breaks_a_rule_is_deleted_on_twitch_even_with_chat_off() {
    let deleted: Arc<Mutex<Vec<String>>> = Default::default();
    let seen = deleted.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let helix = format!("http://{}", listener.local_addr().unwrap());
    let fake = Router::new().route(
        "/moderation/chat",
        delete(move |RawQuery(query): RawQuery| {
            seen.lock().unwrap().push(query.unwrap_or_default());
            async { StatusCode::NO_CONTENT }
        }),
    );
    tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });

    let mut config = test_config();
    let dir = config.data_dir.clone();
    let modules = toolkit_core::modules::Modules::load(dir.clone());
    modules.set_enabled(modules::CHAT_FILTER, true).unwrap();
    modules.set_enabled(modules::CHAT, false).unwrap();
    toolkit_core::settings::update(&dir, |s| {
        s.twitch_client_id = "cid".into();
        s.chat_filter.links.enabled = true;
    })
    .unwrap();
    config.twitch_secrets = Arc::new(SignedIn);
    config.twitch.helix = helix;
    let composed = crate::compose::compose(config).unwrap();
    let deliver = composed.admin.chat_delivery();

    deliver(message("clean", "hello"));
    let mut vip = message("vip", "abc.com");
    vip.badges = vec![ChatBadge::Vip];
    deliver(vip);
    let mut shared = message("shared", "abc.com");
    shared.shared_from = Some(toolkit_core::events::SharedChannel {
        user_id: "99".into(),
        login: "other".into(),
        name: "Other".into(),
    });
    deliver(shared);
    deliver(message("link", "abc.com"));
    for _ in 0..500 {
        if !deleted.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        *deleted.lock().unwrap(),
        ["broadcaster_id=42&moderator_id=42&message_id=link"]
    );
}

#[tokio::test]
async fn rules_are_saved_tidied_and_refused_below_their_minimum() {
    let app = app();
    let send = async |method: Method, body: Option<serde_json::Value>| {
        let mut req = get_req("/api/admin/chat-filter", "127.0.0.1:47810")
            .method(method)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
        if body.is_some() {
            req = req.header(header::CONTENT_TYPE, "application/json");
        }
        let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
        let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = res.status();
        let bytes = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
        (status, body)
    };
    let (status, mut settings) = send(Method::GET, None).await;
    assert_eq!(status, StatusCode::OK);
    for rule in ["terms", "links", "repeats", "emotes", "caps", "chars"] {
        assert_eq!(settings[rule]["enabled"], false, "{rule}");
    }
    settings["repeats"]["times"] = 1.into();
    let (status, body) = send(Method::PUT, Some(settings.clone())).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("chat_filter.invalid_limit"))
    );
    settings["repeats"]["times"] = 2.into();
    settings["allowed_urls"] = serde_json::json!(["https://www.youtube.com/x"]);
    let (status, body) = send(Method::PUT, Some(settings)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["allowed_urls"], serde_json::json!(["youtube.com"]));
    assert_eq!(send(Method::GET, None).await.1["repeats"]["times"], 2);
}
