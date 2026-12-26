//! Admin routes for the OBS connection, scenes, items and inputs, and the remote console's part; the caller adds
//! the token check.

use std::sync::{Arc, PoisonError};

use axum::{
    Json, Router,
    extract::Query,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, put},
};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use toolkit_core::{
    settings::{self},
    streaming::{
        Canvas, InputMeter, ItemSize, ItemTransform, Monitor, Placement, StreamingError,
        StreamingSoftware, TransformChange,
    },
};
use utoipa::ToSchema;

use super::{
    ObsLink,
    events::ObsStatusPayload,
    overlay_sources::{add_overlay, overlay_sources, remove_extra_sources, remove_overlay},
};
use crate::admin::{ErrorBody, error};

/// The range `set_input_volume` takes, in dB.
pub(crate) const VOLUME_DB: std::ops::RangeInclusive<f32> = -100.0..=26.0;

/// The remote console's part (docs/design/pairing.md §7): putting a scene on air. The console listener adds its own
/// checks.
pub(crate) fn console_routes(link: Arc<ObsLink>) -> Router {
    Router::new()
        .route("/api/console/obs/scene", put(switch_scene))
        .with_state(link)
}

pub(crate) fn routes(link: Arc<ObsLink>) -> Router {
    Router::new()
        .route("/api/admin/obs", get(obs_overview).put(update_obs))
        .route("/api/admin/obs/scene", put(switch_scene))
        .route("/api/admin/obs/studio", put(set_studio))
        .route("/api/admin/obs/preview", put(set_preview_scene))
        .route(
            "/api/admin/obs/transition",
            axum::routing::post(transition_now),
        )
        .route("/api/admin/obs/item", put(update_item))
        .route("/api/admin/obs/placements", get(scene_placements))
        .route("/api/admin/obs/transform", get(item_transform))
        .route("/api/admin/obs/input", put(update_input))
        .route("/api/admin/obs/meters", get(input_meters))
        .route(
            "/api/admin/obs/sources",
            get(overlay_sources)
                .post(add_overlay)
                .delete(remove_overlay),
        )
        .route("/api/admin/obs/sources/extra", delete(remove_extra_sources))
        .with_state(link)
}

pub(crate) fn command_response(result: Result<(), StreamingError>) -> Response {
    match result.map_err(error_code) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err((status, code)) => error(status, code),
    }
}

/// The status and code of a command OBS did not run.
pub(crate) fn error_code(e: StreamingError) -> (StatusCode, &'static str) {
    match e {
        StreamingError::NotConnected => (StatusCode::CONFLICT, "obs.not_connected"),
        StreamingError::NotFound => (StatusCode::NOT_FOUND, "obs.not_found"),
        StreamingError::Failed => (StatusCode::BAD_GATEWAY, "obs.request_failed"),
    }
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct SceneBody {
    scene: String,
}

/// Puts a scene on air; `obs.state` shows the switch once OBS has made it.
#[utoipa::path(
    put,
    path = "/api/admin/obs/scene",
    tag = "admin",
    request_body = SceneBody,
    responses(
        (status = 204),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn switch_scene(
    State(link): State<Arc<ObsLink>>,
    Json(body): Json<SceneBody>,
) -> Response {
    command_response(link.switch_scene(&body.scene).await)
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct StudioBody {
    enabled: bool,
}

/// Turns OBS's studio mode on or off; `obs.state` follows once OBS has done it, also when it is changed in OBS.
#[utoipa::path(
    put,
    path = "/api/admin/obs/studio",
    tag = "admin",
    request_body = StudioBody,
    responses(
        (status = 204),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn set_studio(
    State(link): State<Arc<ObsLink>>,
    Json(body): Json<StudioBody>,
) -> Response {
    command_response(link.set_studio_mode(body.enabled).await)
}

/// Puts a scene in the preview while studio mode is on; `obs.state`'s `preview` shows it.
#[utoipa::path(
    put,
    path = "/api/admin/obs/preview",
    tag = "admin",
    request_body = SceneBody,
    responses(
        (status = 204),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn set_preview_scene(
    State(link): State<Arc<ObsLink>>,
    Json(body): Json<SceneBody>,
) -> Response {
    command_response(link.set_preview(&body.scene).await)
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct TransitionBody {
    /// One of `obs.state`'s `transitions`; absent keeps the one in use.
    #[serde(default)]
    transition: Option<String>,
}

/// Puts the preview on air (studio mode), with the transition given or the one in use.
#[utoipa::path(
    post,
    path = "/api/admin/obs/transition",
    tag = "admin",
    request_body = TransitionBody,
    responses(
        (status = 204),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn transition_now(
    State(link): State<Arc<ObsLink>>,
    Json(body): Json<TransitionBody>,
) -> Response {
    command_response(link.transition(body.transition.as_deref()).await)
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct ItemBody {
    scene: String,
    /// The item's `id` in `obs.state`.
    item: i64,
    /// Shows or hides the item; absent leaves it.
    #[serde(default)]
    enabled: Option<bool>,
    /// Locks or unlocks the item; absent leaves it.
    #[serde(default)]
    locked: Option<bool>,
    /// Moves the item to this place in the scene, counted front to back as `obs.state` lists items (0 is the
    /// front); absent leaves it.
    #[serde(default)]
    position: Option<u32>,
    /// Puts the item at this canvas position and alignment; absent leaves it. Scale, rotation and crop stay.
    #[serde(default)]
    placement: Option<Placement>,
    /// Scales the item to this size in canvas pixels, each side 1-100000; absent leaves it. Position stays.
    #[serde(default)]
    size: Option<ItemSize>,
    /// Turns, flips, crops or fits the item (only the parts given; rotation -360-360°, crop 0-100000 px a side);
    /// absent leaves it. Position and size stay.
    #[serde(default)]
    transform: Option<TransformChange>,
}

/// Shows, hides, locks, unlocks or moves a scene item; `obs.state` shows the change once OBS has made it.
#[utoipa::path(
    put,
    path = "/api/admin/obs/item",
    tag = "admin",
    request_body = ItemBody,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn update_item(
    State(link): State<Arc<ObsLink>>,
    Json(body): Json<ItemBody>,
) -> Response {
    if body.enabled.is_none()
        && body.locked.is_none()
        && body.position.is_none()
        && body.placement.is_none()
        && body.size.is_none()
        && body.transform.is_none()
    {
        return error(StatusCode::BAD_REQUEST, "obs.nothing_to_change");
    }
    let valid = |side: f32| side.is_finite() && (1.0..=100_000.0).contains(&side);
    let near = |n: f32| n.is_finite() && (-100_000.0..=100_000.0).contains(&n);
    if body.placement.is_some_and(|p| !(near(p.x) && near(p.y))) {
        return error(StatusCode::BAD_REQUEST, "obs.invalid_placement");
    }
    if let Some(size) = body.size
        && !(valid(size.width) && valid(size.height))
    {
        return error(StatusCode::BAD_REQUEST, "obs.invalid_size");
    }
    if let Some(change) = body.transform {
        let turn_ok = change
            .rotation
            .is_none_or(|r| r.is_finite() && (-360.0..=360.0).contains(&r));
        let crop_ok = change.crop.is_none_or(|c| {
            [c.top, c.right, c.bottom, c.left]
                .iter()
                .all(|&n| n <= 100_000)
        });
        if !turn_ok || !crop_ok {
            return error(StatusCode::BAD_REQUEST, "obs.invalid_transform");
        }
    }
    if let Some(enabled) = body.enabled
        && let Err(e) = link.set_item_enabled(&body.scene, body.item, enabled).await
    {
        return command_response(Err(e));
    }
    if let Some(locked) = body.locked
        && let Err(e) = link.set_item_locked(&body.scene, body.item, locked).await
    {
        return command_response(Err(e));
    }
    if let Some(placement) = body.placement
        && let Err(e) = link.set_placement(&body.scene, body.item, placement).await
    {
        return command_response(Err(e));
    }
    if let Some(size) = body.size
        && let Err(e) = link.set_item_size(&body.scene, body.item, size).await
    {
        return command_response(Err(e));
    }
    if let Some(change) = body.transform
        && let Err(e) = link
            .set_item_transform(&body.scene, body.item, change)
            .await
    {
        return command_response(Err(e));
    }
    if let Some(position) = body.position {
        return command_response(
            link.set_item_position(&body.scene, body.item, position)
                .await,
        );
    }
    command_response(Ok(()))
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct PlacementsQuery {
    scene: String,
}

/// The inputs' latest audio levels (OBS's volume meters), for the mixer to poll while it shows; empty while OBS is
/// not connected.
#[utoipa::path(
    get,
    path = "/api/admin/obs/meters",
    tag = "admin",
    responses((status = 200, body = [InputMeter]))
)]
pub(crate) async fn input_meters(State(link): State<Arc<ObsLink>>) -> Json<Vec<InputMeter>> {
    Json(link.input_meters())
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct InputBody {
    /// An input of `obs.state`'s `inputs`.
    input: String,
    /// The fader in dB, -100 to 26; absent leaves it.
    #[serde(default)]
    volume_db: Option<f32>,
    #[serde(default)]
    muted: Option<bool>,
    #[serde(default)]
    monitor: Option<Monitor>,
}

/// Changes an input's fader, mute or monitoring (they belong to the input, in every scene); `obs.state` shows the
/// change once OBS has made it.
#[utoipa::path(
    put,
    path = "/api/admin/obs/input",
    tag = "admin",
    request_body = InputBody,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn update_input(
    State(link): State<Arc<ObsLink>>,
    Json(body): Json<InputBody>,
) -> Response {
    if body.volume_db.is_none() && body.muted.is_none() && body.monitor.is_none() {
        return error(StatusCode::BAD_REQUEST, "obs.nothing_to_change");
    }
    if body
        .volume_db
        .is_some_and(|db| !db.is_finite() || !VOLUME_DB.contains(&db))
    {
        return error(StatusCode::BAD_REQUEST, "obs.invalid_volume");
    }
    if let Some(db) = body.volume_db
        && let Err(e) = link.set_input_volume(&body.input, db).await
    {
        return command_response(Err(e));
    }
    if let Some(muted) = body.muted
        && let Err(e) = link.set_input_mute(&body.input, muted).await
    {
        return command_response(Err(e));
    }
    if let Some(monitor) = body.monitor {
        return command_response(link.set_input_monitor(&body.input, monitor).await);
    }
    command_response(Ok(()))
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ItemQuery {
    scene: String,
    item: i64,
}

/// How an item is turned, flipped, cropped and fitted (asked when its 變形 tab opens).
#[utoipa::path(
    get,
    path = "/api/admin/obs/transform",
    tag = "admin",
    params(ItemQuery),
    responses(
        (status = 200, body = ItemTransform),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn item_transform(
    State(link): State<Arc<ObsLink>>,
    Query(query): Query<ItemQuery>,
) -> Response {
    match link.item_transform(&query.scene, query.item).await {
        Ok(t) => Json(t).into_response(),
        Err(e) => command_response(Err(e)),
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ScenePlacements {
    canvas: Canvas,
    items: Vec<ItemPlacement>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ItemPlacement {
    /// The item's `id` in `obs.state`.
    item: i64,
    #[serde(flatten)]
    placement: Placement,
    #[serde(flatten)]
    size: ItemSize,
}

/// The canvas size and where each item of a scene sits (asked when the scene page shows the scene).
#[utoipa::path(
    get,
    path = "/api/admin/obs/placements",
    tag = "admin",
    params(PlacementsQuery),
    responses(
        (status = 200, body = ScenePlacements),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn scene_placements(
    State(link): State<Arc<ObsLink>>,
    Query(query): Query<PlacementsQuery>,
) -> Response {
    match link.placements(&query.scene).await {
        Ok((canvas, items)) => Json(ScenePlacements {
            canvas,
            items: items
                .into_iter()
                .map(|(item, placement, size)| ItemPlacement {
                    item,
                    placement,
                    size,
                })
                .collect(),
        })
        .into_response(),
        Err(e) => command_response(Err(e)),
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ObsOverview {
    host: String,
    port: u16,
    /// Whether a password is stored; the password itself is never returned.
    password_set: bool,
    status: ObsStatusPayload,
}

#[utoipa::path(
    get,
    path = "/api/admin/obs",
    tag = "admin",
    responses(
        (status = 200, body = ObsOverview),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn obs_overview(State(link): State<Arc<ObsLink>>) -> Response {
    let Ok(password) = link.secrets.read().map(|p| p.map(SecretString::from)) else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "obs.secret_store_failed");
    };
    let saved = settings::load(&link.data_dir).obs;
    let status = (*link.status.borrow()).into();
    Json(ObsOverview {
        host: saved.host,
        port: saved.port,
        password_set: password.is_some(),
        status,
    })
    .into_response()
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct ObsSettingsBody {
    /// Host name or IPv4 address.
    host: String,
    /// 1-65535.
    port: u16,
    /// Absent keeps the stored password; empty removes it (OBS with authentication off).
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    password: Option<SecretString>,
}

/// Host names and IPv4 addresses only, so the value is safe inside `ws://<host>:<port>`.
pub(super) fn valid_host(host: &str) -> bool {
    (1..=253).contains(&host.len())
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// Saves the address (and the password, when given) and reconnects with them.
#[utoipa::path(
    put,
    path = "/api/admin/obs",
    tag = "admin",
    request_body = ObsSettingsBody,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn update_obs(
    State(link): State<Arc<ObsLink>>,
    Json(body): Json<ObsSettingsBody>,
) -> Response {
    let host = body.host.trim().to_owned();
    if !valid_host(&host) || body.port == 0 {
        return error(StatusCode::BAD_REQUEST, "obs.invalid_address");
    }
    let _saving = link.saving.lock().unwrap_or_else(PoisonError::into_inner);
    if settings::update(&link.data_dir, |s| {
        s.obs.host = host;
        s.obs.port = body.port;
    })
    .is_err()
    {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    // After the settings, so a failed save never leaves a new password silently in use.
    let password_saved =
        body.password
            .as_ref()
            .is_none_or(|password| match password.expose_secret() {
                "" => link.secrets.delete().is_ok(),
                value => link.secrets.write(value).is_ok(),
            });
    // The saved address applies either way; the response says whether the password did.
    link.restart();
    if !password_saved {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "obs.secret_store_failed");
    }
    StatusCode::NO_CONTENT.into_response()
}
