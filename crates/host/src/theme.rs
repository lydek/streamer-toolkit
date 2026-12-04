//! The admin UI's theme, kept in `settings.json`. Admin routes; the caller adds the token check.

use std::path::PathBuf;

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use toolkit_core::settings::{self, AdminTheme};

use crate::admin::{ErrorBody, error};

pub(crate) fn routes(data_dir: PathBuf) -> Router {
    Router::new()
        .route("/api/admin/theme", get(theme).put(set_theme))
        .with_state(data_dir)
}

/// The chosen theme; `null` when never changed (`lavender`).
#[utoipa::path(
    get,
    path = "/api/admin/theme",
    tag = "admin",
    responses((status = 200, body = Option<AdminTheme>))
)]
pub(crate) async fn theme(State(data_dir): State<PathBuf>) -> Json<Option<AdminTheme>> {
    Json(settings::load(&data_dir).theme)
}

/// Saves the theme.
#[utoipa::path(
    put,
    path = "/api/admin/theme",
    tag = "admin",
    request_body = AdminTheme,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn set_theme(
    State(data_dir): State<PathBuf>,
    body: Result<Json<AdminTheme>, JsonRejection>,
) -> Response {
    // An unknown name and a malformed body get the same error code instead of axum's plain-text rejection.
    let Ok(Json(theme)) = body else {
        return error(StatusCode::BAD_REQUEST, "theme.invalid");
    };
    if settings::update(&data_dir, |s| s.theme = Some(theme)).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    StatusCode::NO_CONTENT.into_response()
}
