//! The admin UI's language, kept in `settings.json`. Admin routes; the caller adds the token check.

use std::path::PathBuf;

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use toolkit_core::settings::{self, AdminLanguage};

use crate::admin::{ErrorBody, error};

pub(crate) fn routes(data_dir: PathBuf) -> Router {
    Router::new()
        .route("/api/admin/language", get(language).put(set_language))
        .with_state(data_dir)
}

/// The chosen language; `null` when never changed (`zh-TW`).
#[utoipa::path(
    get,
    path = "/api/admin/language",
    tag = "admin",
    responses((status = 200, body = Option<AdminLanguage>))
)]
pub(crate) async fn language(State(data_dir): State<PathBuf>) -> Json<Option<AdminLanguage>> {
    Json(settings::load(&data_dir).language)
}

/// Saves the language.
#[utoipa::path(
    put,
    path = "/api/admin/language",
    tag = "admin",
    request_body = AdminLanguage,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn set_language(
    State(data_dir): State<PathBuf>,
    body: Result<Json<AdminLanguage>, JsonRejection>,
) -> Response {
    // An unknown language and a malformed body get the same error code instead of axum's plain-text rejection.
    let Ok(Json(language)) = body else {
        return error(StatusCode::BAD_REQUEST, "language.invalid");
    };
    if settings::update(&data_dir, |s| s.language = Some(language)).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    StatusCode::NO_CONTENT.into_response()
}
