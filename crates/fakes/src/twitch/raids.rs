//! `POST`/`DELETE /helix/raids`: one raid counts down at a time (90 s, as on Twitch), from the signed-in
//! broadcaster only.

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

use super::{BROADCASTER_ID, FakeTwitch, now, rejected};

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
