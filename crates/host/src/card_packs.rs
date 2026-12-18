//! Stamp card animation packs: a zip with `pack.json`, `index.html` and non-script assets (CSS, images, fonts,
//! sounds), unpacked into the template directory's `checkin/<id>/` and served read-only under `/templates/checkin/`
//! with the template rules (template CSP, `nosniff`). Packs carry no JavaScript; anything that could run is refused
//! with the file and place named. Admin routes; the caller adds the token check.

use std::{
    collections::HashSet,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path as UrlPath, Query, State, rejection::BytesRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{
    admin::{ErrorBody, error},
    file_checks::{Refusal, Refused, asset_ok, html_ok, plain_path},
    templates::{file_response, read_inside},
};

/// The largest zip accepted.
pub(crate) const MAX_ZIP_BYTES: usize = 10 * 1024 * 1024;
/// What one pack may unpack to, in files and bytes (a zip bomb stops here, whatever the zip claims).
const MAX_ENTRIES: usize = 200;
const MAX_UNPACKED_BYTES: u64 = 20 * 1024 * 1024;
const NAME_MAX: usize = 100;

fn packs_dir(data_dir: &Path) -> PathBuf {
    data_dir
        .join(toolkit_core::paths::TEMPLATES)
        .join(toolkit_core::paths::CHECKIN)
}

/// A pack folder name: a UUID the toolkit gave.
fn pack_id(s: &str) -> bool {
    s.len() == 36
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-')
}

#[derive(Debug, Deserialize)]
struct PackJson {
    name: String,
}

/// An installed pack. `name` is the pack's own text: show it as text.
#[derive(Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct CardPack {
    pub(crate) id: String,
    pub(crate) name: String,
}

/// Why a zip was refused. `code` is a `card_pack.*` reason, worded by the page; `detail` only names the file (and
/// the line and column in `index.html`), or is empty.
#[derive(Debug, Serialize, ToSchema, PartialEq, Eq)]
pub(crate) struct PackRefused {
    pub(crate) code: String,
    pub(crate) detail: String,
    /// The limit that was passed, for the reasons that have one: files for `card_pack.too_many_files`, MB for
    /// `card_pack.unpacked_too_large`, characters for `card_pack.name_length`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) max: Option<u64>,
}

impl PackRefused {
    fn over(mut self, max: u64) -> Self {
        self.max = Some(max);
        self
    }
}

fn refused(code: &str, detail: impl Into<String>) -> PackRefused {
    PackRefused {
        code: code.into(),
        detail: detail.into(),
        max: None,
    }
}

/// The shared file checks' refusal under the pack's error codes.
fn pack_refused(r: Refusal) -> PackRefused {
    let code = match r.kind {
        Refused::Script => "card_pack.script",
        Refused::Markup => "card_pack.markup",
        Refused::Type => "card_pack.type_not_allowed",
        Refused::Content => "card_pack.content_mismatch",
    };
    refused(code, r.detail)
}

/// A pack's files: path inside the pack and content.
type PackFiles = Vec<(String, Vec<u8>)>;

/// Checks the whole zip and returns its files and the pack's name; nothing is written.
pub(crate) fn read_pack(zip: &[u8]) -> Result<(String, PackFiles), PackRefused> {
    let mut archive =
        ZipArchive::new(Cursor::new(zip)).map_err(|_| refused("card_pack.not_zip", ""))?;
    if archive.len() > MAX_ENTRIES {
        return Err(refused("card_pack.too_many_files", "").over(MAX_ENTRIES as u64));
    }
    // The zip reader keeps only one of two entries with the very same name.
    if archive.has_duplicate_names() {
        return Err(refused("card_pack.same_name", ""));
    }
    let mut names = HashSet::new();
    let mut files = Vec::new();
    let mut total = 0u64;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|_| refused("card_pack.unreadable_zip", ""))?;
        let Ok(name) = entry.name().map(|n| n.into_owned()) else {
            return Err(refused("card_pack.name_not_unicode", ""));
        };
        if entry.is_dir() {
            continue;
        }
        if !plain_path(&name) {
            return Err(refused("card_pack.bad_path", name));
        }
        // Windows file names ignore case: a later entry would overwrite an earlier, checked one.
        if !names.insert(name.to_uppercase()) {
            return Err(refused("card_pack.duplicate", name));
        }
        // Read at most what is left of the budget, plus one byte to notice going over.
        let left = MAX_UNPACKED_BYTES - total;
        let mut bytes = Vec::new();
        (&mut entry)
            .take(left + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| refused("card_pack.unreadable_file", name.as_str()))?;
        total += bytes.len() as u64;
        if total > MAX_UNPACKED_BYTES {
            return Err(refused("card_pack.unpacked_too_large", "")
                .over(MAX_UNPACKED_BYTES / (1024 * 1024)));
        }
        // Any case, so `Index.html` before `index.html` is reported as the duplicate it is.
        match name.to_ascii_lowercase().as_str() {
            "pack.json" | "index.html" => {}
            _ => asset_ok(&name, &bytes).map_err(pack_refused)?,
        }
        files.push((name, bytes));
    }
    let file = |n: &str| files.iter().find(|(name, _)| name == n).map(|(_, b)| b);
    let html = file("index.html").ok_or_else(|| refused("card_pack.missing_file", "index.html"))?;
    let html =
        std::str::from_utf8(html).map_err(|_| refused("card_pack.not_utf8", "index.html"))?;
    html_ok("index.html", html).map_err(pack_refused)?;
    let pack: PackJson = file("pack.json")
        .ok_or_else(|| refused("card_pack.missing_file", "pack.json"))
        .and_then(|b| serde_json::from_slice(b).map_err(|_| refused("card_pack.no_name", "")))?;
    let name = pack.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(refused("card_pack.name_length", "").over(NAME_MAX as u64));
    }
    Ok((name, files))
}

const SAMPLE_HTML: &str = include_str!("card_packs/sample/index.html");
const SAMPLE_CSS: &str = include_str!("card_packs/sample/style.css");
const SAMPLE_JOURNAL_CSS: &str = include_str!("card_packs/sample/journal.css");

/// A built-in style rebuilt as a pack, to upload as it is or after changes.
fn sample_zip(journal: bool) -> zip::result::ZipResult<Vec<u8>> {
    let (name, extra) = if journal {
        ("範例：手帳", SAMPLE_JOURNAL_CSS)
    } else {
        ("範例：簡約", "")
    };
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (file, text) in [
        ("pack.json", serde_json::json!({ "name": name }).to_string()),
        ("index.html", SAMPLE_HTML.to_owned()),
        ("style.css", format!("{SAMPLE_CSS}{extra}")),
    ] {
        out.start_file(file, options)?;
        out.write_all(text.as_bytes())?;
    }
    Ok(out.finish()?.into_inner())
}

/// Unpacks a checked pack into a new folder; written aside first and renamed into place, so a failure leaves
/// nothing half-written.
fn install(data_dir: &Path, files: &[(String, Vec<u8>)]) -> std::io::Result<String> {
    let id = uuid::Uuid::now_v7().to_string();
    let packs = packs_dir(data_dir);
    let staging = packs.join(format!(".{id}"));
    let write = || -> std::io::Result<()> {
        for (name, bytes) in files {
            let path = staging.join(name);
            std::fs::create_dir_all(path.parent().expect("inside staging"))?;
            std::fs::write(path, bytes)?;
        }
        std::fs::rename(&staging, packs.join(&id))
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    Ok(id)
}

/// Installed packs, by name.
pub(crate) fn list(data_dir: &Path) -> Vec<CardPack> {
    let Ok(entries) = std::fs::read_dir(packs_dir(data_dir)) else {
        return Vec::new();
    };
    let mut packs: Vec<CardPack> = entries
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            if !pack_id(&id) {
                return None;
            }
            let json = std::fs::read(e.path().join("pack.json")).ok()?;
            let pack: PackJson = serde_json::from_slice(&json).ok()?;
            Some(CardPack {
                id,
                name: pack.name,
            })
        })
        .collect();
    packs.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    packs
}

pub(crate) fn routes(data_dir: PathBuf) -> Router {
    Router::new()
        .route(
            "/api/admin/checkin/packs",
            get(list_packs)
                .post(upload_pack)
                .layer(DefaultBodyLimit::max(MAX_ZIP_BYTES)),
        )
        .route("/api/admin/checkin/packs/sample", get(sample_pack))
        .route("/api/admin/checkin/packs/{id}", delete(delete_pack))
        .with_state(data_dir)
}

/// The read-only pack files: `GET /templates/checkin/{id}/{*path}`; the template headers come from
/// `templates::headers`.
pub(crate) fn file_routes(data_dir: PathBuf) -> Router {
    Router::new()
        .route("/templates/checkin/{id}/{*path}", get(serve))
        .with_state(data_dir)
}

#[utoipa::path(
    get,
    path = "/api/admin/checkin/packs",
    tag = "admin",
    responses((status = 200, body = Vec<CardPack>))
)]
pub(crate) async fn list_packs(State(data_dir): State<PathBuf>) -> Json<Vec<CardPack>> {
    Json(list(&data_dir))
}

#[derive(Debug, Deserialize)]
pub(crate) struct SampleQuery {
    preset: Option<String>,
}

/// The sample animation pack: the `journal` built-in style as a pack zip, or else the simple one.
#[utoipa::path(
    get,
    path = "/api/admin/checkin/packs/sample",
    tag = "admin",
    params(("preset" = Option<String>, Query, description = "`journal`, or the simple style")),
    responses(
        (status = 200, description = "The pack's zip file", content_type = "application/zip", body = String),
        (status = 500, description = "`card_pack.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn sample_pack(Query(query): Query<SampleQuery>) -> Response {
    match sample_zip(query.preset.as_deref() == Some("journal")) {
        Ok(zip) => ([(header::CONTENT_TYPE, "application/zip")], zip).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "sample card pack not built");
            error(StatusCode::INTERNAL_SERVER_ERROR, "card_pack.save_failed")
        }
    }
}

/// Installs an animation pack: a zip (at most 10 MB) with `pack.json` (`{"name": …}`), `index.html` and CSS,
/// images, fonts or sounds. The body is the zip itself.
#[utoipa::path(
    post,
    path = "/api/admin/checkin/packs",
    tag = "admin",
    request_body(content = String, content_type = "application/zip", description = "The pack's zip file"),
    responses(
        (status = 200, body = CardPack),
        (status = 400, description = "A `card_pack.*` reason, with the file (and place) in `detail`", body = PackRefused),
        (status = 413, description = "`card_pack.too_large`, `card_pack.too_many_files` or `card_pack.unpacked_too_large`", body = PackRefused),
        (status = 500, description = "`card_pack.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn upload_pack(
    State(data_dir): State<PathBuf>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let zip = match body {
        Ok(b) => b,
        Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            let r = refused("card_pack.too_large", "");
            return (StatusCode::PAYLOAD_TOO_LARGE, Json(r)).into_response();
        }
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(refused("card_pack.no_file", "")),
            )
                .into_response();
        }
    };
    let result = tokio::task::spawn_blocking(move || {
        let (name, files) = read_pack(&zip).map_err(Ok)?;
        let id = install(&data_dir, &files).map_err(Err)?;
        Ok::<_, Result<PackRefused, std::io::Error>>(CardPack { id, name })
    })
    .await;
    match result {
        Ok(Ok(pack)) => Json(pack).into_response(),
        Ok(Err(Ok(r))) => {
            let too_large = [
                "card_pack.too_large",
                "card_pack.too_many_files",
                "card_pack.unpacked_too_large",
            ];
            let status = if too_large.contains(&r.code.as_str()) {
                StatusCode::PAYLOAD_TOO_LARGE
            } else {
                StatusCode::BAD_REQUEST
            };
            (status, Json(r)).into_response()
        }
        Ok(Err(Err(e))) => {
            tracing::error!(error = %e, "card pack not installed");
            error(StatusCode::INTERNAL_SERVER_ERROR, "card_pack.save_failed")
        }
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "card_pack.save_failed"),
    }
}

/// Removes a pack; a card style that used it falls back to the simple style.
#[utoipa::path(
    delete,
    path = "/api/admin/checkin/packs/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`card_pack.not_found`", body = ErrorBody),
        (status = 500, description = "`card_pack.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn delete_pack(
    State(data_dir): State<PathBuf>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    let dir = packs_dir(&data_dir).join(&id);
    if !pack_id(&id) || !dir.is_dir() {
        return error(StatusCode::NOT_FOUND, "card_pack.not_found");
    }
    match std::fs::remove_dir_all(dir) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "card pack not removed");
            error(StatusCode::INTERNAL_SERVER_ERROR, "card_pack.save_failed")
        }
    }
}

async fn serve(
    State(data_dir): State<PathBuf>,
    UrlPath((id, path)): UrlPath<(String, String)>,
) -> Response {
    if !pack_id(&id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let base = packs_dir(&data_dir).join(id);
    tokio::task::spawn_blocking(move || file_response(&path, |p| read_inside(&base, p)))
        .await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
mod tests;
