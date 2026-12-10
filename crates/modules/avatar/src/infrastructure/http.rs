//! Admin API (behind the admin token, added by the host).

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{post, put},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::Interactions;
use crate::{
    application::{AvatarError, DRAFT},
    domain::{Interaction, Step, Trigger},
};

/// Same shape as the host's admin error body: a stable `<area>.<reason>` code.
#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    code: String,
}

/// A queue key's length at most: an interaction's ID is a UUID; it is published in `avatar.status`.
const MAX_KEY: usize = 64;

fn error(status: StatusCode, code: &str) -> Response {
    (status, Json(ErrorBody { code: code.into() })).into_response()
}

fn avatar_error(e: AvatarError) -> Response {
    let code = e.to_string();
    match e {
        AvatarError::Invalid => error(StatusCode::BAD_REQUEST, &code),
        AvatarError::NotFound => error(StatusCode::NOT_FOUND, &code),
        AvatarError::NotConnected => error(StatusCode::CONFLICT, &code),
        AvatarError::QueueFull => error(StatusCode::SERVICE_UNAVAILABLE, &code),
        AvatarError::Storage(e) => {
            tracing::error!(code = "avatar.storage_failed", error = %e.0, "interaction not stored");
            error(StatusCode::INTERNAL_SERVER_ERROR, "avatar.storage_failed")
        }
    }
}

/// An interaction. `name` is broadcaster text: render it as text.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct InteractionBody {
    pub id: String,
    pub name: String,
    pub steps: Vec<Step>,
    pub triggers: Vec<Trigger>,
}

impl From<Interaction> for InteractionBody {
    fn from(i: Interaction) -> Self {
        Self {
            id: i.id,
            name: i.name,
            steps: i.steps,
            triggers: i.triggers,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct InteractionInput {
    /// 1–40 characters after trimming; names may repeat.
    pub name: String,
    /// 1–5, sent in order.
    pub steps: Vec<Step>,
    /// What starts it by itself: each at most once, one reward at most; with `health_zero`, no step may do damage
    /// above 0. None when left out.
    #[serde(default)]
    pub triggers: Vec<Trigger>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct InteractionTest {
    /// The steps as they are in the dialog now, checked like a save.
    pub steps: Vec<Step>,
    /// The saved interaction they belong to; none for one not saved yet.
    #[serde(default)]
    pub id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct InteractionStop {
    /// `running` from `avatar.status`: an interaction's ID, or `draft` for a test of one not saved yet.
    pub key: String,
}

pub fn routes(service: Arc<Interactions>) -> Router {
    Router::new()
        .route(
            "/api/admin/avatar/interactions",
            axum::routing::get(list_interactions).post(create_interaction),
        )
        .route(
            "/api/admin/avatar/interactions/test",
            post(test_interaction),
        )
        .route(
            "/api/admin/avatar/interactions/stop",
            post(stop_interaction),
        )
        .route(
            "/api/admin/avatar/interactions/{id}",
            put(update_interaction).delete(delete_interaction),
        )
        .with_state(service)
}

#[utoipa::path(
    get,
    path = "/api/admin/avatar/interactions",
    tag = "admin",
    responses(
        (status = 200, body = Vec<InteractionBody>, description = "Oldest first"),
        (status = 500, description = "`avatar.storage_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn list_interactions(State(s): State<Arc<Interactions>>) -> Response {
    match s.list().await {
        Ok(all) => Json(
            all.into_iter()
                .map(InteractionBody::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => avatar_error(e),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/avatar/interactions",
    tag = "admin",
    request_body = InteractionInput,
    responses(
        (status = 200, body = InteractionBody),
        (status = 400, description = "`avatar.invalid`: an empty or too long name, a step out of its limits, or triggers that break their rules", body = ErrorBody),
        (status = 500, description = "`avatar.storage_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn create_interaction(
    State(s): State<Arc<Interactions>>,
    input: Result<Json<InteractionInput>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = input else {
        return error(StatusCode::BAD_REQUEST, "avatar.invalid");
    };
    match s.create(&input.name, input.steps, input.triggers).await {
        Ok(i) => Json(InteractionBody::from(i)).into_response(),
        Err(e) => avatar_error(e),
    }
}

#[utoipa::path(
    put,
    path = "/api/admin/avatar/interactions/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = InteractionInput,
    responses(
        (status = 200, body = InteractionBody),
        (status = 400, description = "`avatar.invalid`", body = ErrorBody),
        (status = 404, description = "`avatar.not_found`", body = ErrorBody),
        (status = 500, description = "`avatar.storage_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn update_interaction(
    State(s): State<Arc<Interactions>>,
    Path(id): Path<String>,
    input: Result<Json<InteractionInput>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = input else {
        return error(StatusCode::BAD_REQUEST, "avatar.invalid");
    };
    match s
        .update(&id, &input.name, input.steps, input.triggers)
        .await
    {
        Ok(i) => Json(InteractionBody::from(i)).into_response(),
        Err(e) => avatar_error(e),
    }
}

/// Deletes an interaction; a run of it already queued still plays.
#[utoipa::path(
    delete,
    path = "/api/admin/avatar/interactions/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`avatar.not_found`", body = ErrorBody),
        (status = 500, description = "`avatar.storage_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn delete_interaction(
    State(s): State<Arc<Interactions>>,
    Path(id): Path<String>,
) -> Response {
    match s.delete(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => avatar_error(e),
    }
}

/// Queues the steps; they start once the interactions before them end (`running` in `avatar.status` says when).
#[utoipa::path(
    post,
    path = "/api/admin/avatar/interactions/test",
    tag = "admin",
    request_body = InteractionTest,
    responses(
        (status = 204),
        (status = 400, description = "`avatar.invalid`", body = ErrorBody),
        (status = 409, description = "`avatar.not_connected`: VTuber Plus is not connected; nothing is queued", body = ErrorBody),
        (status = 503, description = "`avatar.queue_full`: 20 are already waiting", body = ErrorBody),
    )
)]
pub(crate) async fn test_interaction(
    State(s): State<Arc<Interactions>>,
    input: Result<Json<InteractionTest>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = input else {
        return error(StatusCode::BAD_REQUEST, "avatar.invalid");
    };
    let key = input.id.as_deref().unwrap_or(DRAFT);
    if key.chars().count() > MAX_KEY {
        return error(StatusCode::BAD_REQUEST, "avatar.invalid");
    }
    match s.test(key, &input.steps) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => avatar_error(e),
    }
}

/// Stops the running interaction with this key and drops the same one waiting.
#[utoipa::path(
    post,
    path = "/api/admin/avatar/interactions/stop",
    tag = "admin",
    request_body = InteractionStop,
    responses(
        (status = 204),
        (status = 400, description = "`avatar.invalid`", body = ErrorBody),
    )
)]
pub(crate) async fn stop_interaction(
    State(s): State<Arc<Interactions>>,
    input: Result<Json<InteractionStop>, JsonRejection>,
) -> Response {
    let Ok(Json(input)) = input else {
        return error(StatusCode::BAD_REQUEST, "avatar.invalid");
    };
    if input.key.chars().count() > MAX_KEY {
        return error(StatusCode::BAD_REQUEST, "avatar.invalid");
    }
    s.stop(&input.key);
    StatusCode::NO_CONTENT.into_response()
}
