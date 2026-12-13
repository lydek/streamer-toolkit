//! Admin API for the chat filter's rules and lists; the Host puts these routes behind the admin token.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use toolkit_core::settings::ChatFilterSettings;
use utoipa::ToSchema;

use crate::{
    application::{ChatFilter, SaveError},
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

pub fn routes(filter: Arc<ChatFilter>) -> Router {
    Router::new()
        .route(
            "/api/admin/chat-filter",
            get(chat_filter_settings).put(set_chat_filter_settings),
        )
        .with_state(filter)
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(chat_filter_settings, set_chat_filter_settings))]
struct ChatFilterApi;

/// This module's part of the Host's OpenAPI document.
pub fn openapi() -> utoipa::openapi::OpenApi {
    <ChatFilterApi as utoipa::OpenApi>::openapi()
}
