//! 聊天過濾 through the whole Host: saving rules, and messages that break one being deleted or timed out on a
//! fake Helix, with the record and lifting the timeout.
use super::*;
use axum::{
    Json,
    extract::RawQuery,
    routing::{delete, get, post},
};
use std::{sync::Mutex, time::Duration};
use toolkit_core::events::{ChatBadge, ChatMessage, Fragment};
use toolkit_core::modules;

struct SignedIn;
impl SecretStore for SignedIn {
    fn read(&self) -> Result<Option<String>, SecretStoreError> {
        Ok(Some(
            serde_json::json!({
                "client_id": "cid", "access_token": "a", "refresh_token": "r",
                "user_id": "42", "login": "me",
                "scopes": ["moderator:manage:chat_messages", "moderator:manage:banned_users"]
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
    config.db = crate::db::memory_migrated().await;
    // Viewer 9 is in a ticked group, with the viewer features switched off.
    sqlx::query(
        "INSERT INTO viewers (twitch_user_id, login, display_name, first_seen_at, last_seen_at) \
         VALUES ('9', 'friend', 'Friend', '2026-12-01T00:00:00.000000Z', '2026-12-01T00:00:00.000000Z')",
    )
    .execute(&config.db)
    .await
    .unwrap();
    let friends = viewers::create_group(&config.db, "老朋友", "#ff0000")
        .await
        .unwrap();
    assert!(
        viewers::set_member(&config.db, &friends.id, "9", true)
            .await
            .unwrap()
    );
    let dir = config.data_dir.clone();
    let modules = toolkit_core::modules::Modules::load(dir.clone());
    modules.set_enabled(modules::CHAT_FILTER, true).unwrap();
    modules.set_enabled(modules::CHAT, false).unwrap();
    modules.set_enabled(modules::VIEWERS, false).unwrap();
    toolkit_core::settings::update(&dir, |s| {
        s.twitch_client_id = "cid".into();
        s.chat_filter.links.enabled = true;
        s.chat_filter.exempt.groups = vec![friends.id.clone()];
        s.bot_account = Some(toolkit_core::settings::BotAccount {
            login: "my_bot".into(),
            user_id: "2000".into(),
        });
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
    let mut friend = message("friend", "abc.com");
    friend.user_id = "9".into();
    deliver(friend);
    let mut bot = message("bot", "abc.com");
    bot.user_id = "2000".into();
    deliver(bot);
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

#[tokio::test]
async fn a_timeout_is_recorded_and_lifted_from_the_record() {
    let calls: Arc<Mutex<Vec<String>>> = Default::default();
    let saw = |what: &'static str| {
        let calls = calls.clone();
        move |query: String| calls.lock().unwrap().push(format!("{what} {query}"))
    };
    let (placed, listed, lifted) = (saw("POST"), saw("GET"), saw("DELETE"));
    const CREATED: &str = "2026-12-13T10:00:00Z";
    const ENDS: &str = "2026-12-13T10:01:00Z";
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let helix = format!("http://{}", listener.local_addr().unwrap());
    let fake = Router::new()
        .route(
            "/moderation/bans",
            post(
                move |RawQuery(query): RawQuery, Json(body): Json<serde_json::Value>| {
                    placed(format!("{} {body}", query.unwrap_or_default()));
                    async {
                        Json(serde_json::json!({ "data": [{ "created_at": CREATED, "end_time": ENDS }] }))
                    }
                },
            )
            .merge(delete(move |RawQuery(query): RawQuery| {
                lifted(query.unwrap_or_default());
                async { StatusCode::NO_CONTENT }
            })),
        )
        .route(
            "/moderation/banned",
            get(move |RawQuery(query): RawQuery| {
                listed(query.unwrap_or_default());
                async {
                    Json(serde_json::json!({ "data": [{ "created_at": CREATED, "expires_at": ENDS }] }))
                }
            }),
        );
    tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });

    let mut config = test_config();
    let dir = config.data_dir.clone();
    let modules = toolkit_core::modules::Modules::load(dir.clone());
    modules.set_enabled(modules::CHAT_FILTER, true).unwrap();
    toolkit_core::settings::update(&dir, |s| {
        s.twitch_client_id = "cid".into();
        s.chat_filter.repeats.enabled = true;
        s.chat_filter.repeats.times = 2;
    })
    .unwrap();
    config.twitch_secrets = Arc::new(SignedIn);
    config.twitch.helix = helix;
    config.db = crate::db::memory_migrated().await;
    let composed = crate::compose::compose(config).unwrap();
    let deliver = composed.admin.chat_delivery();
    let app = crate::router::router(composed);
    let send = async |method: Method, uri: &str| {
        let req = get_req(uri, "127.0.0.1:47810")
            .method(method)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
        (status, body)
    };
    let list = "/api/admin/chat-filter/actions?since=2000-01-01T00:00:00Z";

    deliver(message("a", "hello"));
    deliver(message("b", "hello"));
    let mut record = serde_json::Value::Null;
    for _ in 0..500 {
        record = send(Method::GET, list).await.1;
        if record["today"] == 1 && !record["items"][0].is_null() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let row = &record["items"][0];
    assert_eq!(
        (
            &row["action"],
            &row["rule"],
            &row["timeout_seconds"],
            &row["failed"]
        ),
        (
            &"timeout".into(),
            &"repeats".into(),
            &60.into(),
            &false.into()
        ),
        "{record}"
    );
    let undo = format!(
        "/api/admin/chat-filter/actions/{}/undo",
        row["id"].as_str().unwrap()
    );
    assert_eq!(send(Method::POST, &undo).await.0, StatusCode::NO_CONTENT);
    assert_eq!(send(Method::GET, list).await.1["items"][0]["undone"], true);
    assert_eq!(
        *calls.lock().unwrap(),
        [
            r#"POST broadcaster_id=42&moderator_id=42 {"data":{"duration":60,"user_id":"7"}}"#,
            "GET broadcaster_id=42&user_id=7",
            "DELETE broadcaster_id=42&moderator_id=42&user_id=7",
        ]
    );
}
