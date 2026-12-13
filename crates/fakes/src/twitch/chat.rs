//! `POST /helix/chat/messages`: the app sends chat as the broadcaster; Twitch posts it and sends it back through
//! EventSub like any other message. `GET`/`PUT`/`DELETE /helix/chat/pins`: the pinned message.

use super::*;
use crate::events::{self, Params};
use axum::http::HeaderMap;
use std::collections::HashMap;

/// Twitch's limit on a chat message.
const MESSAGE_MAX_CHARS: usize = 500;

pub(super) async fn send(
    State(fake): State<FakeTwitch>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let token = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "));
    let (by_bot, refusal) = {
        let w = fake.0.world.lock().unwrap();
        let by_bot = token.is_some_and(|t| w.bot.contains(t));
        (by_bot, w.bot_refusal.clone())
    };
    let (sender, login) = if by_bot {
        (BOT_ID, BOT_LOGIN)
    } else {
        (BROADCASTER_ID, BROADCASTER_LOGIN)
    };
    if body["broadcaster_id"] != BROADCASTER_ID || body["sender_id"] != sender {
        return rejected(
            StatusCode::FORBIDDEN,
            "The sender must be the signed-in account.",
        );
    }
    let text = body["message"].as_str().unwrap_or_default();
    if text.trim().is_empty() || text.chars().count() > MESSAGE_MAX_CHARS {
        return rejected(
            StatusCode::BAD_REQUEST,
            "The message must be 1 to 500 characters.",
        );
    }
    if by_bot && let Some((code, message)) = refusal {
        return Json(json!({"data": [{"message_id": "", "is_sent": false,
                                     "drop_reason": {"code": code, "message": message}}]}))
        .into_response();
    }
    let id = fake.id("fake-message");
    let said = Params {
        user: login.into(),
        message: text.into(),
        ..Params::default()
    };
    let mut event = events::event("channel.chat.message", &said, &id).expect("chat event");
    if by_bot {
        // The bot's login is not one of the made-up viewers', so its ID is set here.
        event["chatter_user_id"] = json!(BOT_ID);
    } else {
        event["badges"] = json!([{"set_id": "broadcaster", "id": "1", "info": ""}]);
    }
    fake.notify("channel.chat.message", event, Some(&id));
    Json(json!({"data": [{"message_id": id, "is_sent": true, "drop_reason": null}]}))
        .into_response()
}

/// How many chat messages can still be pinned.
const REMEMBERED: usize = 200;

/// A chat message: ID, sender's display name, text.
#[derive(Clone)]
pub(super) struct Line {
    id: String,
    user_name: String,
    text: String,
}

pub(super) fn remember(world: &mut World, kind: &str, event: &Value) {
    if kind == "stream.offline" {
        world.pinned = None;
    }
    if kind != "channel.chat.message" {
        return;
    }
    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    if world.chat.len() == REMEMBERED {
        world.chat.pop_front();
    }
    world.chat.push_back(Line {
        id: text(&event["message_id"]),
        user_name: text(&event["chatter_user_name"]),
        text: text(&event["message"]["text"]),
    });
}

/// `POST /helix/moderation/bans`: a ban, or a timeout when a duration is given; it replaces one already there.
pub(super) async fn ban(
    State(fake): State<FakeTwitch>,
    Query(query): Query<HashMap<String, String>>,
    Json(body): Json<Value>,
) -> Response {
    if let Some(refused) = broadcaster_only(&query) {
        return refused;
    }
    let data = &body["data"];
    let Some(user) = data["user_id"].as_str() else {
        return rejected(StatusCode::BAD_REQUEST, "data.user_id is required.");
    };
    let created = contests::now_secs();
    // Listed with an empty end for a ban, answered with `null`, as Twitch does.
    let end = data["duration"].as_u64().map(|s| rfc3339(created + s));
    let mut world = fake.0.world.lock().unwrap();
    world.bans.insert(
        user.into(),
        json!({
            "user_id": user,
            "created_at": rfc3339(created),
            "expires_at": end.clone().unwrap_or_default(),
        }),
    );
    Json(json!({ "data": [{
        "broadcaster_id": BROADCASTER_ID,
        "moderator_id": BROADCASTER_ID,
        "user_id": user,
        "created_at": rfc3339(created),
        "end_time": end,
    }] }))
    .into_response()
}

/// `GET /helix/moderation/banned?user_id=`.
pub(super) async fn banned(
    State(fake): State<FakeTwitch>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let world = fake.0.world.lock().unwrap();
    let entry = query.get("user_id").and_then(|id| world.bans.get(id));
    Json(json!({ "data": entry.into_iter().collect::<Vec<_>>() })).into_response()
}

/// `DELETE /helix/moderation/bans?user_id=`: 400 when the user is not banned.
pub(super) async fn unban(
    State(fake): State<FakeTwitch>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refused) = broadcaster_only(&query) {
        return refused;
    }
    let user = query.get("user_id").cloned().unwrap_or_default();
    match fake.0.world.lock().unwrap().bans.remove(&user) {
        Some(_) => StatusCode::NO_CONTENT.into_response(),
        None => rejected(StatusCode::BAD_REQUEST, "The user is not banned."),
    }
}

fn broadcaster_only(query: &HashMap<String, String>) -> Option<Response> {
    let is_broadcaster = |name| query.get(name).map(String::as_str) == Some(BROADCASTER_ID);
    (!is_broadcaster("broadcaster_id") || !is_broadcaster("moderator_id")).then(|| {
        rejected(
            StatusCode::FORBIDDEN,
            "The moderator must be the signed-in broadcaster.",
        )
    })
}

pub(super) async fn pinned(
    State(fake): State<FakeTwitch>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refused) = broadcaster_only(&query) {
        return refused;
    }
    let data: Vec<Value> = fake
        .0
        .world
        .lock()
        .unwrap()
        .pinned
        .iter()
        .map(|p| {
            json!({"message_id": p.id, "broadcaster_id": BROADCASTER_ID, "sender_user_name": p.user_name,
                   "message": {"text": p.text, "fragments": []}, "ends_at": null})
        })
        .collect();
    Json(json!({ "data": data })).into_response()
}

/// A message already pinned is replaced; the same one again is a conflict.
pub(super) async fn pin(
    State(fake): State<FakeTwitch>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refused) = broadcaster_only(&query) {
        return refused;
    }
    let id = query.get("message_id").cloned().unwrap_or_default();
    let mut world = fake.0.world.lock().unwrap();
    if world.pinned.as_ref().is_some_and(|p| p.id == id) {
        return rejected(StatusCode::CONFLICT, "The message is already pinned.");
    }
    let Some(line) = world.chat.iter().find(|l| l.id == id).cloned() else {
        return rejected(StatusCode::NOT_FOUND, "The message was not found.");
    };
    world.pinned = Some(line);
    StatusCode::NO_CONTENT.into_response()
}

pub(super) async fn unpin(
    State(fake): State<FakeTwitch>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refused) = broadcaster_only(&query) {
        return refused;
    }
    let id = query.get("message_id").cloned().unwrap_or_default();
    let mut world = fake.0.world.lock().unwrap();
    if world.pinned.as_ref().is_none_or(|p| p.id != id) {
        return rejected(StatusCode::NOT_FOUND, "The message is not pinned.");
    }
    world.pinned = None;
    StatusCode::NO_CONTENT.into_response()
}

/// `DELETE /helix/moderation/chat?message_id=`: the message leaves the chat.
pub(super) async fn delete(
    State(fake): State<FakeTwitch>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refused) = broadcaster_only(&query) {
        return refused;
    }
    let id = query.get("message_id").cloned().unwrap_or_default();
    let mut world = fake.0.world.lock().unwrap();
    let before = world.chat.len();
    world.chat.retain(|l| l.id != id);
    if world.chat.len() == before {
        return rejected(StatusCode::NOT_FOUND, "The message was not found.");
    }
    StatusCode::NO_CONTENT.into_response()
}
