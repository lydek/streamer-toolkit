//! `POST`/`DELETE /helix/raids`: one raid counts down at a time (90 s, as on Twitch), from the signed-in
//! broadcaster only. `GET /helix/streams/followed`: three followed channels are live.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

use super::{BROADCASTER_ID, FakeTwitch, id_for, now, rejected};

/// Followed channels that are live: `(login, display name, category, viewers)`.
const LIVE_FOLLOWED: &[(&str, &str, &str, u32)] = &[
    ("pianocat", "鋼琴貓", "Music", 32),
    ("nightowl_tw", "夜貓", "Just Chatting", 18),
    ("momo_0802", "momo_0802", "Art", 9),
];

const COUNTDOWN: Duration = Duration::from_secs(90);

pub(super) async fn start(
    State(fake): State<FakeTwitch>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if query.get("from_broadcaster_id").map(String::as_str) != Some(BROADCASTER_ID) {
        return rejected(
            StatusCode::UNAUTHORIZED,
            "The broadcaster must be the signed-in user.",
        );
    }
    if query.get("to_broadcaster_id").map(String::as_str) == Some(BROADCASTER_ID) {
        return rejected(
            StatusCode::BAD_REQUEST,
            "The broadcaster may not raid themselves.",
        );
    }
    let mut world = fake.0.world.lock().unwrap();
    if world.raid.is_some_and(|at| at.elapsed() < COUNTDOWN) {
        return rejected(StatusCode::CONFLICT, "The broadcaster is already raiding.");
    }
    world.raid = Some(Instant::now());
    Json(json!({"data": [{"created_at": now(), "is_mature": false}]})).into_response()
}

pub(super) async fn cancel(
    State(fake): State<FakeTwitch>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if query.get("broadcaster_id").map(String::as_str) != Some(BROADCASTER_ID) {
        return rejected(
            StatusCode::UNAUTHORIZED,
            "The broadcaster must be the signed-in user.",
        );
    }
    let pending = fake.0.world.lock().unwrap().raid.take();
    if pending.is_none_or(|at| at.elapsed() >= COUNTDOWN) {
        return rejected(
            StatusCode::NOT_FOUND,
            "The broadcaster has no pending raid.",
        );
    }
    StatusCode::NO_CONTENT.into_response()
}

/// `GET /helix/streams/followed`: the channels the broadcaster follows that are live, most viewers first.
pub(super) async fn followed(Query(query): Query<HashMap<String, String>>) -> Response {
    if query.get("user_id").map(String::as_str) != Some(BROADCASTER_ID) {
        return rejected(
            StatusCode::UNAUTHORIZED,
            "The user must be the signed-in user.",
        );
    }
    let started_at = now();
    let data: Vec<_> = LIVE_FOLLOWED
        .iter()
        .map(|(login, name, category, viewers)| {
            json!({"id": format!("live-{login}"), "user_id": id_for(login), "user_login": login, "user_name": name,
                   "game_id": "", "game_name": category, "type": "live", "title": "", "tags": [],
                   "viewer_count": viewers, "started_at": started_at, "language": "zh", "thumbnail_url": ""})
        })
        .collect();
    Json(json!({"data": data, "pagination": {}})).into_response()
}
