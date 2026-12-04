//! Admin API: 最近事件 (the latest alerts and what became of each) replaying one, and how long each kind shows.
//! The caller adds the token check.

use std::{collections::BTreeMap, sync::Arc};

use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use sound::SoundService;
use toolkit_core::{events::Source, presentation::Outcome};
use utoipa::ToSchema;

use super::{AlertPayload, alert_payload};
use crate::application::{AlertError, AlertsService};

#[derive(Clone)]
pub(crate) struct Http {
    service: Arc<AlertsService>,
    sounds: Arc<SoundService>,
}

pub fn routes(service: Arc<AlertsService>, sounds: Arc<SoundService>) -> Router {
    Router::new()
        .route("/api/admin/alerts/recent", get(recent))
        .route("/api/admin/alerts/recent/{id}/replay", post(replay))
        .route("/api/admin/alerts/seconds", get(seconds))
        .route("/api/admin/alerts/seconds/{kind}", put(set_seconds))
        .with_state(Http { service, sounds })
}

#[derive(Serialize, Deserialize, ToSchema)]
pub(crate) struct ErrorBody {
    code: String,
}

/// One alert in 最近事件.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RecentAlertBody {
    pub id: String,
    pub occurred_at: String,
    pub source: Source,
    /// What became of it; `null` while it waits or plays.
    #[schema(required)]
    pub outcome: Option<Outcome>,
    /// As the overlay gets it now (the sound follows the current settings).
    pub payload: AlertPayload,
}

/// The latest alerts this launch, newest first (at most 50), with what became of each.
#[utoipa::path(
    get,
    path = "/api/admin/alerts/recent",
    tag = "admin",
    responses((status = 200, body = Vec<RecentAlertBody>))
)]
pub(crate) async fn recent(State(h): State<Http>) -> Json<Vec<RecentAlertBody>> {
    Json(
        h.service
            .recent()
            .into_iter()
            .map(|r| RecentAlertBody {
                id: r.alert.id.clone(),
                occurred_at: r.alert.occurred_at.clone(),
                source: r.source,
                outcome: r.outcome,
                payload: {
                    let sound = h.sounds.alert(r.alert.kind.name());
                    alert_payload(r.alert, r.length, sound)
                },
            })
            .collect(),
    )
}

/// Queues an alert from 最近事件 again with the current template and sounds; nothing is recorded again.
#[utoipa::path(
    post,
    path = "/api/admin/alerts/recent/{id}/replay",
    tag = "admin",
    params(("id" = String, Path, description = "The alert's ID from 最近事件")),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub(crate) async fn replay(State(h): State<Http>, Path(id): Path<String>) -> Response {
    if h.service.replay(&id) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorBody {
                code: "alerts.not_found".into(),
            }),
        )
            .into_response()
    }
}

/// How long one alert kind shows.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertSeconds {
    /// 3, 5, 6, 9, 12, 15 or 20; `null`: as long as the sound (a silent kind, or a sound of unknown length, then
    /// shows for the default).
    #[schema(required)]
    pub seconds: Option<u8>,
    /// What it shows for until one is chosen: 6, or 9 for resubs and cheers.
    pub default_seconds: u8,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertSecondsUpdate {
    /// 3, 5, 6, 9, 12, 15 or 20; `null`: as long as the sound.
    // Naming a deserializer makes a missing field an error instead of `null`.
    #[serde(deserialize_with = "Option::deserialize")]
    #[schema(required)]
    pub seconds: Option<u8>,
}

/// How long each alert kind shows (`follow`, `subscribe`, `resubscribe`, `gift`, `cheer`, `raid`).
#[utoipa::path(
    get,
    path = "/api/admin/alerts/seconds",
    tag = "admin",
    responses((status = 200, body = BTreeMap<String, AlertSeconds>))
)]
pub(crate) async fn seconds(State(h): State<Http>) -> Json<BTreeMap<String, AlertSeconds>> {
    Json(
        h.service
            .seconds()
            .into_iter()
            .map(|(kind, s)| {
                let body = AlertSeconds {
                    seconds: s.seconds,
                    default_seconds: s.default_seconds,
                };
                (kind, body)
            })
            .collect(),
    )
}

/// Sets how long alerts of one kind show.
#[utoipa::path(
    put,
    path = "/api/admin/alerts/seconds/{kind}",
    tag = "admin",
    params(("kind" = String, Path, description = "An alert kind, e.g. `follow`")),
    request_body = AlertSecondsUpdate,
    responses(
        (status = 204),
        (status = 400, description = "`alerts.invalid`: no such kind, or seconds that are not offered", body = ErrorBody),
        (status = 500, description = "`alerts.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_seconds(
    State(h): State<Http>,
    Path(kind): Path<String>,
    body: Result<Json<AlertSecondsUpdate>, JsonRejection>,
) -> Response {
    let result = match body {
        Ok(Json(b)) => h.service.set_seconds(&kind, b.seconds),
        Err(_) => Err(AlertError::Invalid),
    };
    let Err(e) = result else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let status = match &e {
        AlertError::Invalid => StatusCode::BAD_REQUEST,
        AlertError::SaveFailed(io) => {
            tracing::error!(code = "alerts.save_failed", error = %io, "alert display time not saved");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    let code = e.to_string();
    (status, Json(ErrorBody { code })).into_response()
}
