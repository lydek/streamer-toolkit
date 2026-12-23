//! 感謝名單的背景圖: PNG, JPG, GIF or WebP pictures imported into the data folder's `credits/` under a UUID name;
//! each play picks one at random. The overlay reads them from `GET /media/credits/{name}` (read-only, no token).

use std::path::{Path, PathBuf};

use axum::{
    Json,
    body::{Body, Bytes},
    extract::{
        Path as UrlPath, Query, State, rejection::BytesRejection, rejection::QueryRejection,
    },
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use toolkit_core::image::ImageFormat;
use utoipa::{IntoParams, ToSchema};

use super::CreditsState;
use crate::{
    admin::{ErrorBody, error},
    file_name::write_new,
};

/// The largest background accepted.
pub(crate) const MAX_BYTES: usize = 10 * 1024 * 1024;

fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join(toolkit_core::paths::CREDITS)
}

fn url(name: &str) -> String {
    format!("/media/credits/{name}")
}

/// A stored background.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct CreditsBackground {
    name: String,
    /// Where the overlay and the page read it.
    url: String,
}

/// The stored backgrounds, oldest first (UUID v7 names sort by import time).
pub(crate) fn list(data_dir: &Path) -> Vec<CreditsBackground> {
    let Ok(entries) = std::fs::read_dir(dir(data_dir)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| ImageFormat::of_file(n).is_some())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| CreditsBackground {
            url: url(&name),
            name,
        })
        .collect()
}

/// One stored background at random, as the overlay reads it; `None` when there is none (a plain color then).
pub(crate) fn pick(data_dir: &Path) -> Option<String> {
    let all = list(data_dir);
    if all.is_empty() {
        return None;
    }
    // Without the OS's random numbers the first one plays; a background is not worth failing the play for.
    let n = getrandom::u32().unwrap_or(0);
    Some(all[n as usize % all.len()].url.clone())
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct BackgroundQuery {
    /// The original file name: its extension must match the content.
    name: String,
}

/// The stored backgrounds, oldest first.
#[utoipa::path(
    get,
    path = "/api/admin/credits/backgrounds",
    tag = "admin",
    responses((status = 200, body = Vec<CreditsBackground>))
)]
pub(crate) async fn list_backgrounds(
    State(s): State<CreditsState>,
) -> Json<Vec<CreditsBackground>> {
    Json(list(&s.data_dir))
}

/// Copies a PNG, JPG, GIF or WebP picture (at most 10 MB, no SVG) in as a background. The body is the file itself.
#[utoipa::path(
    post,
    path = "/api/admin/credits/backgrounds",
    tag = "admin",
    params(BackgroundQuery),
    request_body(content = String, content_type = "application/octet-stream", description = "The image file"),
    responses(
        (status = 200, body = CreditsBackground),
        (status = 400, description = "`credits.unsupported_image`: not a PNG, JPG, GIF or WebP file (by extension and content)", body = ErrorBody),
        (status = 413, description = "`credits.image_too_large`: larger than 10 MB", body = ErrorBody),
        (status = 500, description = "`credits.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn import_background(
    State(s): State<CreditsState>,
    query: Result<Query<BackgroundQuery>, QueryRejection>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let Ok(Query(q)) = query else {
        return error(StatusCode::BAD_REQUEST, "credits.unsupported_image");
    };
    let bytes = match body {
        Ok(b) => b,
        Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return error(StatusCode::PAYLOAD_TOO_LARGE, "credits.image_too_large");
        }
        Err(_) => return error(StatusCode::BAD_REQUEST, "credits.unsupported_image"),
    };
    let Some(format) = ImageFormat::detect(&q.name, &bytes) else {
        return error(StatusCode::BAD_REQUEST, "credits.unsupported_image");
    };
    let name = format!("{}.{}", uuid::Uuid::now_v7(), format.extension());
    let folder = dir(&s.data_dir);
    let saved = async {
        tokio::fs::create_dir_all(&folder).await?;
        write_new(folder.join(&name), bytes).await
    };
    match saved.await {
        Ok(()) => Json(CreditsBackground {
            url: url(&name),
            name,
        })
        .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "credits background not saved");
            error(StatusCode::INTERNAL_SERVER_ERROR, "credits.save_failed")
        }
    }
}

/// Removes a background.
#[utoipa::path(
    delete,
    path = "/api/admin/credits/backgrounds/{name}",
    tag = "admin",
    params(("name" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`credits.background_not_found`", body = ErrorBody),
        (status = 500, description = "`credits.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn delete_background(
    State(s): State<CreditsState>,
    UrlPath(name): UrlPath<String>,
) -> Response {
    let path = dir(&s.data_dir).join(&name);
    if ImageFormat::of_file(&name).is_none() || !path.is_file() {
        return error(StatusCode::NOT_FOUND, "credits.background_not_found");
    }
    match tokio::fs::remove_file(path).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "credits background not removed");
            error(StatusCode::INTERNAL_SERVER_ERROR, "credits.save_failed")
        }
    }
}

/// A background with the Content-Type of its format, never sniffed.
pub(crate) async fn background_file(
    State(data_dir): State<PathBuf>,
    UrlPath(name): UrlPath<String>,
) -> Response {
    let Some(format) = ImageFormat::of_file(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(bytes) = tokio::fs::read(dir(&data_dir).join(&name)).await else {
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
    res
}
