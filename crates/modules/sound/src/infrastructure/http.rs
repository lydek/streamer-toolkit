//! Admin API (behind the admin token, added by the host), the remote console's part and the read-only sound file
//! route.

use std::{collections::BTreeMap, sync::Arc};

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{
        DefaultBodyLimit, Path, Query, State,
        rejection::{BytesRejection, JsonRejection, QueryRejection},
    },
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use toolkit_core::settings::{SlotValue, SoundEntry};
use utoipa::{IntoParams, ToSchema};

use crate::{
    application::{self, SoundError, SoundService},
    domain::MAX_BYTES,
};

/// Same shape as the host's admin error body: a stable `<area>.<reason>` code.
#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    code: String,
}

fn error(status: StatusCode, code: &str) -> Response {
    (status, Json(ErrorBody { code: code.into() })).into_response()
}

fn sound_error(e: SoundError) -> Response {
    let status = match &e {
        SoundError::UnsupportedType | SoundError::Invalid | SoundError::UnknownSlot => {
            StatusCode::BAD_REQUEST
        }
        SoundError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        SoundError::NotFound => StatusCode::NOT_FOUND,
        SoundError::SaveFailed(io) => {
            tracing::error!(code = "sound.save_failed", error = %io, "sound library not saved");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    error(status, &e.to_string())
}

/// One imported sound. `label` is broadcaster text: render it as text. Its file is `GET /sounds/{id}`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Sound {
    pub id: String,
    pub label: String,
    /// 0–100 (%).
    pub volume: u8,
    /// Slots that play it; deleting it puts them back to their defaults.
    pub used_by: Vec<String>,
    /// How long it plays; `null` until the admin window has measured it (`PUT /api/admin/sounds/{id}/duration`).
    #[schema(required)]
    pub duration_ms: Option<u32>,
}

fn sound(e: SoundEntry, slots: &BTreeMap<String, SlotValue>) -> Sound {
    Sound {
        used_by: slots
            .iter()
            .filter(|(_, chosen)| chosen.contains(&e.id))
            .map(|(slot, _)| slot.clone())
            .collect(),
        id: e.id,
        label: e.label,
        volume: e.volume,
        duration_ms: e.duration_ms,
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SoundLibrary {
    pub sounds: Vec<Sound>,
    /// Chosen slots: `alert.<kind>`, `checkin`, `checkin.full` or `reward.<Twitch reward ID>` → a sound's ID or
    /// `silent`, or (reward slots) a list of IDs, one picked each time. A slot left out plays its default: the
    /// built-in sound for alerts, nothing otherwise.
    pub slots: BTreeMap<String, SlotValue>,
    /// The built-in sound's volume of each alert slot (`alert.<kind>`), 0–100 (%).
    pub built_in_volumes: BTreeMap<String, u8>,
    /// Master volume, 0–100 (%), applied on top of each sound's own.
    pub volume: u8,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SoundVolume {
    /// 0–100 (%).
    pub volume: u8,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SlotChoice {
    /// A sound's ID, `silent`, or `null` for the slot's default.
    #[schema(required)]
    pub sound: Option<String>,
    /// Reward slots: several sounds (1 to 20), one picked each time; takes the place of `sound` when given.
    #[serde(default)]
    pub sounds: Option<Vec<String>>,
    /// Alert slots: the built-in sound's volume for this event, 0–100 (%). Left out, it keeps the saved one.
    #[serde(default)]
    pub built_in_volume: Option<u8>,
}
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ImportQuery {
    /// The original file name: its extension must match the content; the rest becomes the label.
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SoundDuration {
    /// How long the sound plays, 1 ms to 6 hours.
    pub duration_ms: u32,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SoundUpdate {
    /// 1–100 characters after trimming.
    pub label: String,
    /// 0–100 (%).
    pub volume: u8,
}

/// The admin API.
pub fn routes(service: Arc<SoundService>) -> Router {
    Router::new()
        .route(
            "/api/admin/sounds",
            get(list_sounds)
                .post(import_sound)
                .layer(DefaultBodyLimit::max(MAX_BYTES)),
        )
        .route(
            "/api/admin/sounds/{id}",
            put(update_sound).delete(delete_sound),
        )
        .route("/api/admin/sounds/slots/{slot}", put(set_slot))
        .route("/api/admin/sounds/volume", put(set_volume))
        .route("/api/admin/sounds/stop", post(stop_test_sounds))
        .route("/api/admin/sounds/{id}/play", post(play_sound))
        .route("/api/admin/sounds/{id}/duration", put(set_duration))
        .with_state(service)
}

/// The remote console's part (docs/design/pairing.md §7): the sound list, playing one and stopping them. The console
/// listener adds its own checks.
pub fn console_routes(service: Arc<SoundService>) -> Router {
    Router::new()
        .route("/api/console/sounds", get(list_sounds))
        .route("/api/console/sounds/stop", post(stop_test_sounds))
        .route("/api/console/sounds/{id}/play", post(play_sound))
        .with_state(service)
}

/// The read-only sound file route for overlays and the admin UI's preview; it needs no token.
pub fn file_routes(service: Arc<SoundService>) -> Router {
    Router::new()
        .route("/sounds/{id}", get(sound_file))
        .with_state(service)
}

#[utoipa::path(
    get,
    path = "/api/admin/sounds",
    tag = "admin",
    responses((status = 200, body = SoundLibrary))
)]
pub(crate) async fn list_sounds(State(s): State<Arc<SoundService>>) -> Json<SoundLibrary> {
    let slots = s.slots();
    Json(SoundLibrary {
        sounds: s.list().into_iter().map(|e| sound(e, &slots)).collect(),
        slots,
        built_in_volumes: s.built_in_volumes(),
        volume: s.volume(),
    })
}

/// Plays a sound once on `/overlay/sound/` (`source=simulation`), to test it in OBS; nothing is recorded.
#[utoipa::path(
    post,
    path = "/api/admin/sounds/{id}/play",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`sound.not_found`", body = ErrorBody),
    )
)]
pub(crate) async fn play_sound(
    State(s): State<Arc<SoundService>>,
    Path(id): Path<String>,
) -> Response {
    match s.play_test(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => sound_error(e),
    }
}

/// Stops what 「在 OBS 播放」 sent: the test sound playing on `/overlay/sound/` and the waiting ones
/// (`sound.stopped`). Reward sounds play on.
#[utoipa::path(
    post,
    path = "/api/admin/sounds/stop",
    tag = "admin",
    responses((status = 204))
)]
pub(crate) async fn stop_test_sounds(State(s): State<Arc<SoundService>>) -> StatusCode {
    s.stop_tests();
    StatusCode::NO_CONTENT
}

/// Chooses what a slot plays.
#[utoipa::path(
    put,
    path = "/api/admin/sounds/slots/{slot}",
    tag = "admin",
    params(("slot" = String, Path, description = "`alert.<kind>`, `checkin`, `checkin.full` or `reward.<Twitch reward ID>`")),
    request_body = SlotChoice,
    responses(
        (status = 204),
        (status = 400, description = "`sound.unknown_slot`, or `sound.invalid` (several sounds for a slot that is not a reward's, or not 1 to 20 of them; a built-in volume for a slot that is not an alert's, or over 100)", body = ErrorBody),
        (status = 404, description = "`sound.not_found`: no such sound", body = ErrorBody),
        (status = 500, description = "`sound.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_slot(
    State(s): State<Arc<SoundService>>,
    Path(slot): Path<String>,
    body: Result<Json<SlotChoice>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "sound.invalid");
    };
    let choice = match (b.sounds, b.sound) {
        (Some(ids), _) => application::SlotChoice::Several(ids),
        (None, Some(id)) => application::SlotChoice::One(id),
        (None, None) => application::SlotChoice::Default,
    };
    match s.set_slot_and_volume(&slot, choice, b.built_in_volume) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => sound_error(e),
    }
}

/// Copies an MP3, WAV or OGG file (at most 10 MB) into the library at 100% volume. The body is the file itself.
#[utoipa::path(
    post,
    path = "/api/admin/sounds",
    tag = "admin",
    params(ImportQuery),
    request_body(content = String, content_type = "application/octet-stream", description = "The sound file"),
    responses(
        (status = 200, body = Sound),
        (status = 400, description = "`sound.unsupported_type`: not an MP3, WAV or OGG file (by extension and content)", body = ErrorBody),
        (status = 413, description = "`sound.too_large`: larger than 10 MB", body = ErrorBody),
        (status = 500, description = "`sound.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn import_sound(
    State(s): State<Arc<SoundService>>,
    query: Result<Query<ImportQuery>, QueryRejection>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let Ok(Query(q)) = query else {
        return error(StatusCode::BAD_REQUEST, "sound.unsupported_type");
    };
    let bytes = match body {
        Ok(b) => b,
        Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return sound_error(SoundError::TooLarge);
        }
        Err(_) => return error(StatusCode::BAD_REQUEST, "sound.unsupported_type"),
    };
    match s.import(&q.name, &bytes) {
        Ok(entry) => Json(sound(entry, &BTreeMap::new())).into_response(),
        Err(e) => sound_error(e),
    }
}

/// Renames a sound or changes its volume.
#[utoipa::path(
    put,
    path = "/api/admin/sounds/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = SoundUpdate,
    responses(
        (status = 200, body = Sound),
        (status = 400, description = "`sound.invalid`: an empty label or a volume over 100", body = ErrorBody),
        (status = 404, description = "`sound.not_found`", body = ErrorBody),
        (status = 500, description = "`sound.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn update_sound(
    State(s): State<Arc<SoundService>>,
    Path(id): Path<String>,
    body: Result<Json<SoundUpdate>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "sound.invalid");
    };
    match s.update(&id, &b.label, b.volume) {
        Ok(entry) => Json(sound(entry, &s.slots())).into_response(),
        Err(e) => sound_error(e),
    }
}

/// Records how long a sound plays; the admin window measures each sound after import, and older ones once.
#[utoipa::path(
    put,
    path = "/api/admin/sounds/{id}/duration",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = SoundDuration,
    responses(
        (status = 204),
        (status = 400, description = "`sound.invalid`: not between 1 ms and 6 hours", body = ErrorBody),
        (status = 404, description = "`sound.not_found`", body = ErrorBody),
        (status = 500, description = "`sound.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_duration(
    State(s): State<Arc<SoundService>>,
    Path(id): Path<String>,
    body: Result<Json<SoundDuration>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "sound.invalid");
    };
    match s.set_duration(&id, b.duration_ms) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => sound_error(e),
    }
}

/// Sets the master volume that reward, alert and check-in sounds play at, on top of each sound's own.
#[utoipa::path(
    put,
    path = "/api/admin/sounds/volume",
    tag = "admin",
    request_body = SoundVolume,
    responses(
        (status = 204),
        (status = 400, description = "`sound.invalid`: not between 0 and 100", body = ErrorBody),
        (status = 500, description = "`sound.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_volume(
    State(s): State<Arc<SoundService>>,
    body: Result<Json<SoundVolume>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "sound.invalid");
    };
    match s.set_volume(b.volume) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => sound_error(e),
    }
}

/// Deletes a sound and its file.
#[utoipa::path(
    delete,
    path = "/api/admin/sounds/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`sound.not_found`", body = ErrorBody),
        (status = 500, description = "`sound.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn delete_sound(
    State(s): State<Arc<SoundService>>,
    Path(id): Path<String>,
) -> Response {
    match s.delete(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => sound_error(e),
    }
}

/// A library sound's file with the Content-Type of its format, never sniffed.
async fn sound_file(State(s): State<Arc<SoundService>>, Path(id): Path<String>) -> Response {
    let Some((path, format)) = s.file(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut res = Response::new(Body::from(bytes));
    let headers = res.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.content_type()),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}
