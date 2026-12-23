//! The shoutout admin API (behind the admin token, added by the host).

use std::{future::Future, path::PathBuf, sync::Arc};

use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use toolkit_core::{
    bus::{Event, EventBus},
    commands::CommandTable,
    events::Source,
};
use utoipa::{OpenApi, ToSchema};

use super::{ErrorBody, clip_error, db::SqliteShoutouts, error};
use crate::application::{
    ClipsService,
    shoutouts::{Shoutout, ShoutoutError, ShoutoutService, ShoutoutTwitch},
};

pub type Shoutouts = ShoutoutService<SqliteShoutouts>;

const CHANGED: &str = "clips.shoutouts";
const CHANGED_VERSION: u32 = 1;

/// The shoutout service on the shared database; `session` gives the stream session now. Each kept shoutout publishes
/// `clips.shoutouts` on `bus`; the chat commands whose names `commands` already gives another command stay off.
pub fn start_shoutouts<F>(
    pool: SqlitePool,
    twitch: Arc<dyn ShoutoutTwitch>,
    clips: Arc<ClipsService>,
    session: impl Fn() -> F + Send + Sync + 'static,
    data_dir: PathBuf,
    bus: Arc<EventBus>,
    commands: &CommandTable,
) -> Arc<Shoutouts>
where
    F: Future<Output = Option<String>> + Send + 'static,
{
    let changed = move || {
        bus.publish(Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: CHANGED,
            version: CHANGED_VERSION,
            occurred_at: toolkit_core::time::millis(toolkit_core::time::Timestamp::now()),
            source: Source::System,
            payload: serde_json::json!({}),
        });
    };
    Arc::new(
        ShoutoutService::new(
            SqliteShoutouts::new(pool),
            twitch,
            clips,
            Box::new(move || Box::pin(session())),
            data_dir,
            Box::new(changed),
        )
        .without_clashing_commands(commands),
    )
}

/// A `clips.shoutouts` event exactly as `/ws/admin` sends it whenever a shoutout is kept, so the SO page reads this
/// stream's list again. Admin only: overlay sockets never get it, and snapshots do not keep it.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShoutoutsChangedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ShoutoutsChangedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: ShoutoutsChangedPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum ShoutoutsChangedType {
    #[serde(rename = "clips.shoutouts")]
    ClipsShoutouts,
}

/// Nothing: the page reads the list from `GET /api/admin/shoutouts`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ShoutoutsChangedPayload {}

fn shoutout_error(e: ShoutoutError) -> Response {
    let code = e.to_string();
    let status = match e {
        ShoutoutError::Clip(c) => return clip_error(c),
        ShoutoutError::InvalidChannel | ShoutoutError::InvalidSettings => StatusCode::BAD_REQUEST,
        ShoutoutError::ChannelNotFound | ShoutoutError::NotFound => StatusCode::NOT_FOUND,
        ShoutoutError::NoClip => StatusCode::CONFLICT,
        ShoutoutError::SaveFailed(io) => {
            tracing::error!(code = "settings.save_failed", error = %io, "shoutout settings not saved");
            StatusCode::INTERNAL_SERVER_ERROR
        }
        ShoutoutError::Storage(err) => {
            tracing::error!(code = "shoutout.storage_failed", error = %err, "shoutout storage failed");
            StatusCode::INTERNAL_SERVER_ERROR
        }
        ShoutoutError::Twitch { status, .. } => {
            StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY)
        }
    };
    error(status, &code)
}

/// A clip a shoutout queued. `title` is Twitch text: render it as text.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShoutoutClipInfo {
    pub id: String,
    pub title: String,
    pub duration_ms: u64,
}

/// A shoutout of this stream. `channelName` is Twitch text: render it as text.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShoutoutInfo {
    pub id: String,
    /// RFC 3339 with milliseconds.
    pub at: String,
    pub channel_login: String,
    pub channel_name: String,
    /// `null` when the channel had no clip that fits, or it could not be queued.
    #[schema(required)]
    pub clip: Option<ShoutoutClipInfo>,
    /// `null` when the Twitch shoutout went out; else why not: `twitch.scope_required` (no
    /// `moderator:manage:shoutouts`), `shoutout.cooldown`, `shoutout.self` (your own channel), `shoutout.refused` (the
    /// channel is not live) or another `twitch.*` code.
    #[schema(required)]
    pub shoutout_error: Option<String>,
    /// Sent by itself for a raid.
    pub raid: bool,
}

impl From<Shoutout> for ShoutoutInfo {
    fn from(s: Shoutout) -> Self {
        Self {
            id: s.id,
            at: s.at,
            channel_login: s.channel.login,
            channel_name: s.channel.display_name,
            clip: s.clip.map(|c| ShoutoutClipInfo {
                id: c.id,
                title: c.title,
                duration_ms: c.duration_ms,
            }),
            shoutout_error: s.shoutout_error,
            raid: s.raid,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ShoutoutInput {
    /// A Twitch login (`name`, `@name`) or channel URL (`twitch.tv/name`).
    pub channel: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SentShoutout {
    pub shoutout: ShoutoutInfo,
    /// Why no clip was queued when looking it up or queueing it failed (`clip.*` or `twitch.*`), else `null`.
    #[schema(required)]
    pub clip_error: Option<String>,
    /// It was sent, but the history could not keep it.
    pub not_recorded: bool,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShoutoutSettings {
    /// The longest clip a shoutout queues, 5–60 seconds.
    pub max_clip_secs: u32,
    /// How many days back the clip may be from, 1–365.
    pub clip_days: u32,
    /// A raid from Twitch gets a shoutout and its clip by itself (simulated raids never do).
    pub auto_on_raid: bool,
}

pub fn shoutout_routes(service: Arc<Shoutouts>) -> Router {
    Router::new()
        .route(
            "/api/admin/shoutouts",
            get(list_shoutouts).post(send_shoutout),
        )
        .route("/api/admin/shoutouts/{id}/replay", post(replay_shoutout))
        .route(
            "/api/admin/shoutouts/settings",
            get(shoutout_settings).put(set_shoutout_settings),
        )
        .with_state(service)
}

/// This stream's shoutouts (the live one, or the last one until the next starts), newest first.
#[utoipa::path(
    get,
    path = "/api/admin/shoutouts",
    tag = "admin",
    responses(
        (status = 200, body = Vec<ShoutoutInfo>),
        (status = 500, description = "`shoutout.storage_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn list_shoutouts(State(s): State<Arc<Shoutouts>>) -> Response {
    match s.list().await {
        Ok(list) => {
            Json(list.into_iter().map(ShoutoutInfo::from).collect::<Vec<_>>()).into_response()
        }
        Err(e) => shoutout_error(e),
    }
}

/// Sends a Twitch shoutout and queues the channel's most viewed clip of the last `clipDays` days no longer than
/// `maxClipSecs`. A refused shoutout is in `shoutoutError`; the clip plays all the same.
#[utoipa::path(
    post,
    path = "/api/admin/shoutouts",
    tag = "admin",
    request_body = ShoutoutInput,
    responses(
        (status = 200, body = SentShoutout),
        (status = 400, description = "`shoutout.invalid_channel`, or a `twitch.*` sign-in code", body = ErrorBody),
        (status = 404, description = "`shoutout.channel_not_found`", body = ErrorBody),
        (status = 409, description = "`twitch.client_id_required` or `twitch.sign_in_required`", body = ErrorBody),
        (status = 500, description = "`shoutout.storage_failed` or `twitch.storage_failed`", body = ErrorBody),
        (status = 502, description = "`twitch.request_refused`, `twitch.rate_limited` or `twitch.unreachable`", body = ErrorBody),
    )
)]
pub(crate) async fn send_shoutout(
    State(s): State<Arc<Shoutouts>>,
    body: Result<Json<ShoutoutInput>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return shoutout_error(ShoutoutError::InvalidChannel);
    };
    match s.send(&b.channel).await {
        Ok(sent) => Json(SentShoutout {
            shoutout: sent.shoutout.into(),
            clip_error: sent.clip_error,
            not_recorded: !sent.recorded,
        })
        .into_response(),
        Err(e) => shoutout_error(e),
    }
}

/// Queues the shoutout's clip again; no shoutout is sent.
#[utoipa::path(
    post,
    path = "/api/admin/shoutouts/{id}/replay",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`shoutout.not_found`, or `clip.not_found` (Twitch no longer has the clip)", body = ErrorBody),
        (status = 409, description = "`shoutout.no_clip`, `clip.queue_full` or `clip.content_labels`", body = ErrorBody),
        (status = 502, description = "a `twitch.*` code", body = ErrorBody),
    )
)]
pub(crate) async fn replay_shoutout(
    State(s): State<Arc<Shoutouts>>,
    Path(id): Path<String>,
) -> Response {
    match s.replay(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => shoutout_error(e),
    }
}

#[utoipa::path(
    get,
    path = "/api/admin/shoutouts/settings",
    tag = "admin",
    responses((status = 200, body = ShoutoutSettings))
)]
pub(crate) async fn shoutout_settings(State(s): State<Arc<Shoutouts>>) -> Json<ShoutoutSettings> {
    let (max_clip_secs, clip_days) = s.settings();
    Json(ShoutoutSettings {
        max_clip_secs,
        clip_days,
        auto_on_raid: s.auto_on_raid(),
    })
}

#[utoipa::path(
    put,
    path = "/api/admin/shoutouts/settings",
    tag = "admin",
    request_body = ShoutoutSettings,
    responses(
        (status = 204),
        (status = 400, description = "`shoutout.invalid_settings`: out of range, or a field is missing", body = ErrorBody),
        (status = 500, description = "`settings.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_shoutout_settings(
    State(s): State<Arc<Shoutouts>>,
    body: Result<Json<ShoutoutSettings>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return shoutout_error(ShoutoutError::InvalidSettings);
    };
    match s.set_settings(b.max_clip_secs, b.clip_days, b.auto_on_raid) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => shoutout_error(e),
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        list_shoutouts,
        send_shoutout,
        replay_shoutout,
        shoutout_settings,
        set_shoutout_settings
    ),
    components(schemas(ShoutoutsChangedEvent))
)]
pub(super) struct ShoutoutsApi;
