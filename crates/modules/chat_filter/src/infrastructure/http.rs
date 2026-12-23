//! Admin API for the chat filter's rules, lists and record; the Host puts these routes behind the admin token.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use toolkit_core::{
    settings::ChatFilterSettings,
    time::{self, Timestamp},
};
use utoipa::{IntoParams, ToSchema};

use crate::{
    application::{Action, ChatFilter, SaveError, UndoError},
    domain::Invalid,
};

#[derive(Serialize, ToSchema)]
pub struct ChatFilterError {
    pub code: String,
}

#[utoipa::path(
    get,
    path = "/api/admin/chat-filter",
    tag = "admin",
    responses((status = 200, body = ChatFilterSettings))
)]
pub(crate) async fn chat_filter_settings(
    State(filter): State<Arc<ChatFilter>>,
) -> Json<ChatFilterSettings> {
    Json(filter.settings())
}

#[utoipa::path(
    put,
    path = "/api/admin/chat-filter",
    tag = "admin",
    request_body = ChatFilterSettings,
    responses(
        (status = 200, description = "The settings as kept: lists trimmed, addresses as domains", body = ChatFilterSettings),
        (status = 400, description = "`chat_filter.invalid_limit`, `chat_filter.invalid_term` (empty, only `*`, or over 100 characters) or `chat_filter.invalid_url`", body = ChatFilterError),
        (status = 500, description = "`settings.save_failed`", body = ChatFilterError),
    )
)]
pub(crate) async fn set_chat_filter_settings(
    State(filter): State<Arc<ChatFilter>>,
    Json(body): Json<ChatFilterSettings>,
) -> Response {
    let (status, code) = match filter.set_settings(body) {
        Ok(saved) => return Json(saved).into_response(),
        Err(SaveError::Invalid(Invalid::Limit)) => {
            (StatusCode::BAD_REQUEST, "chat_filter.invalid_limit")
        }
        Err(SaveError::Invalid(Invalid::Term)) => {
            (StatusCode::BAD_REQUEST, "chat_filter.invalid_term")
        }
        Err(SaveError::Invalid(Invalid::Url)) => {
            (StatusCode::BAD_REQUEST, "chat_filter.invalid_url")
        }
        Err(SaveError::Storage) => (StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed"),
    };
    (status, Json(ChatFilterError { code: code.into() })).into_response()
}

fn refused(status: StatusCode, code: &str) -> Response {
    (status, Json(ChatFilterError { code: code.into() })).into_response()
}

/// One thing the filter did.
#[derive(Serialize, ToSchema)]
pub struct ChatFilterActionView {
    pub id: String,
    /// UTC, RFC 3339.
    pub at: String,
    pub user_name: String,
    pub message: String,
    /// `terms`, `links`, `repeats`, `emotes`, `caps` or `chars`.
    pub rule: String,
    /// `delete`, `timeout` or `ban`.
    pub action: String,
    pub timeout_seconds: Option<u32>,
    pub failed: bool,
    pub undone: bool,
}

impl From<Action> for ChatFilterActionView {
    fn from(a: Action) -> Self {
        Self {
            id: a.id,
            at: time::millis(a.at),
            user_name: a.user_name,
            message: a.message,
            rule: a.rule,
            action: a.action,
            timeout_seconds: a.timeout_seconds,
            failed: a.failed,
            undone: a.undone,
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct ChatFilterActions {
    /// The latest 100, newest first.
    pub items: Vec<ChatFilterActionView>,
    /// How many succeeded from `since` on.
    pub today: u32,
    /// Actions that could not be recorded since the app started; no undo is offered for them.
    pub failed_writes: u64,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Since {
    /// RFC 3339: the start of the caller's day.
    pub since: String,
}

#[utoipa::path(
    get,
    path = "/api/admin/chat-filter/actions",
    tag = "admin",
    params(Since),
    responses(
        (status = 200, body = ChatFilterActions),
        (status = 400, description = "`chat_filter.invalid_since`", body = ChatFilterError),
        (status = 500, description = "`chat_filter.records_failed`", body = ChatFilterError),
    )
)]
pub(crate) async fn chat_filter_actions(
    State(filter): State<Arc<ChatFilter>>,
    Query(query): Query<Since>,
) -> Response {
    let Ok(since) = query.since.parse::<Timestamp>() else {
        return refused(StatusCode::BAD_REQUEST, "chat_filter.invalid_since");
    };
    match filter.actions(since).await {
        Ok((items, today)) => Json(ChatFilterActions {
            items: items.into_iter().map(Into::into).collect(),
            today,
            failed_writes: filter.failed_writes(),
        })
        .into_response(),
        Err(_) => refused(
            StatusCode::INTERNAL_SERVER_ERROR,
            "chat_filter.records_failed",
        ),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/chat-filter/actions/{id}/undo",
    tag = "admin",
    params(("id" = String, Path, description = "The action's ID")),
    responses(
        (status = 204, description = "Lifted, or nothing was in place any more"),
        (status = 400, description = "`chat_filter.not_undoable`: a delete or a failed action", body = ChatFilterError),
        (status = 403, description = "`twitch.scope_required`", body = ChatFilterError),
        (status = 404, description = "`chat_filter.action_not_found`", body = ChatFilterError),
        (status = 409, description = "`chat_filter.newer_action`: the viewer has another timeout or ban by now", body = ChatFilterError),
        (status = 429, description = "`twitch.rate_limited`", body = ChatFilterError),
        (status = 500, description = "`chat_filter.records_failed`", body = ChatFilterError),
        (status = 502, description = "`chat_filter.undo_failed`", body = ChatFilterError),
    )
)]
pub(crate) async fn undo_chat_filter_action(
    State(filter): State<Arc<ChatFilter>>,
    Path(id): Path<String>,
) -> Response {
    let (status, code) = match filter.undo(id).await {
        Ok(()) => return StatusCode::NO_CONTENT.into_response(),
        Err(UndoError::NotFound) => (StatusCode::NOT_FOUND, "chat_filter.action_not_found"),
        Err(UndoError::NotUndoable) => (StatusCode::BAD_REQUEST, "chat_filter.not_undoable"),
        Err(UndoError::Newer) => (StatusCode::CONFLICT, "chat_filter.newer_action"),
        Err(UndoError::NoScope) => (StatusCode::FORBIDDEN, "twitch.scope_required"),
        Err(UndoError::RateLimited) => (StatusCode::TOO_MANY_REQUESTS, "twitch.rate_limited"),
        Err(UndoError::Twitch) => (StatusCode::BAD_GATEWAY, "chat_filter.undo_failed"),
        Err(UndoError::Storage) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "chat_filter.records_failed",
        ),
    };
    refused(status, code)
}

pub fn routes(filter: Arc<ChatFilter>) -> Router {
    Router::new()
        .route(
            "/api/admin/chat-filter",
            get(chat_filter_settings).put(set_chat_filter_settings),
        )
        .route("/api/admin/chat-filter/actions", get(chat_filter_actions))
        .route(
            "/api/admin/chat-filter/actions/{id}/undo",
            post(undo_chat_filter_action),
        )
        .with_state(filter)
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(
    chat_filter_settings,
    set_chat_filter_settings,
    chat_filter_actions,
    undo_chat_filter_action
))]
struct ChatFilterApi;

/// This module's part of the Host's OpenAPI document.
pub fn openapi() -> utoipa::openapi::OpenApi {
    <ChatFilterApi as utoipa::OpenApi>::openapi()
}
