//! Backup files (`.stbackup`, docs/architecture.md §6 資料夾): a zip of data (`settings.json` and a `VACUUM INTO`
//! snapshot of the database), media (`templates/`, `sounds/`, `music/`, `media/`, `checkin/`, `credits/` and `mic-avatar/`) or both, plus
//! `manifest.json` with what it holds and every file's size and SHA-256. A restore replaces only the kinds it holds.
//! Credentials live in the Windows Credential Manager, never in the data folder, so no backup holds them.
//! A restore uploads the file in parts (`upload`), is checked and staged by the admin API, then applied on the next
//! start before the database opens. Admin routes; the caller adds the token check.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use toolkit_core::paths;

use crate::{
    admin::{ErrorBody, error},
    db::{self, SqlitePool},
};

const FORMAT: &str = "streamer-toolkit-backup";
/// The newest format this version reads. A backup of both kinds is written as 1, which older versions read too; one
/// of a single kind is 2, which they refuse as newer rather than take for a whole backup.
const FORMAT_VERSION: u32 = 2;
const MANIFEST: &str = "manifest.json";
const SETTINGS: &str = paths::SETTINGS_FILE;
/// Data folder subfolders taken whole (the media). Never `logs/`, `cache/`, `WebView2/`, `backups/` or `instance-id`.
const FOLDERS: [&str; 7] = [
    paths::TEMPLATES,
    paths::SOUNDS,
    paths::MUSIC,
    paths::MEDIA,
    paths::CHECKIN,
    paths::CREDITS,
    paths::MIC_AVATAR,
];
/// What a restore accepts (unpacked size and files); an export beyond these is refused, so every backup restores.
const MAX_EXPANDED_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;
/// The largest backup file: the unpacked cap plus room for zip headers and data that does not compress.
const MAX_ARCHIVE_BYTES: u64 = MAX_EXPANDED_BYTES + 1024 * 1024 * 1024;
/// The longest path a backup may hold, in bytes.
const MAX_PATH_BYTES: usize = 1024;
/// A manifest listing `MAX_ENTRIES` files of the longest path, each with its size and SHA-256, pretty-printed.
const MAX_MANIFEST_BYTES: u64 = (MAX_ENTRIES * (MAX_PATH_BYTES + 256) + 64 * 1024) as u64;
/// A checked backup waiting for the restart, in the data folder; its `manifest.json` is written last, once complete.
const STAGING_DIR: &str = "restore-staging";
/// In `restore-staging/`, written before its manifest: the ID of this staging, which a confirmation must repeat so it
/// restores the backup the broadcaster saw, never one staged since.
const STAGING_ID: &str = ".staging-id";
/// Written when the broadcaster confirms, holding a new restore ID; the next start applies the staged backup.
const PENDING: &str = "restore-pending";
/// Written when `restore-pending` cannot be removed after its restore ended (applied or not): what is left of that
/// restore is only cleaned up, on every start until the marker is gone. Never put back, never applied again.
const DONE: &str = "restore-done";
/// The data a restore replaced, kept until the restore has finished so a failure can put it back.
const PREVIOUS_DIR: &str = "restore-previous";
/// In `restore-previous/` before anything moves: the ID of the restore it belongs to. Only that restore's
/// marker puts it back; one left over from an earlier restore never does.
const RESTORE_ID: &str = ".restore-id";
/// In `restore-previous/` once every current item is in it; from then on, items without a copy there came from
/// the backup. Holds the items that were moved (JSON), so a put back cut short can tell an original already back
/// in place from an item that came from the backup.
const MOVED: &str = ".moved";
/// In `restore-previous/` before anything moves: the kinds the restore replaces (JSON), so putting back touches only
/// those. Absent or damaged: unknown, so nothing is deleted that may not come from the backup.
const CONTENTS: &str = ".contents";

/// What a backup holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Content {
    /// `settings.json` and the database.
    Data,
    /// Sounds, templates, music, videos and GIFs, card images and animation packs.
    Media,
}

const BOTH: [Content; 2] = [Content::Data, Content::Media];

fn both() -> Vec<Content> {
    BOTH.to_vec()
}

impl Content {
    /// The data folder items of this kind a restore replaces. The database's WAL files go too: SQLite would apply a
    /// stale WAL to the restored file.
    fn items(self) -> &'static [&'static str] {
        match self {
            Self::Data => &[
                SETTINGS,
                db::DB_FILE,
                paths::DB_WAL_FILE,
                paths::DB_SHM_FILE,
            ],
            Self::Media => &FOLDERS,
        }
    }

    /// The kind a backup path (checked by [`allowed_path`]) belongs to: data files sit at the top.
    fn of(path: &str) -> Self {
        if path.contains('/') {
            Self::Media
        } else {
            Self::Data
        }
    }
}

/// Every item the kinds in `contents` replace.
fn items(contents: &[Content]) -> impl Iterator<Item = &'static str> + '_ {
    contents.iter().flat_map(|c| c.items().iter().copied())
}

pub(crate) struct BackupState {
    pub db: SqlitePool,
    pub data_dir: PathBuf,
    pub app_version: String,
    /// Restarts the app so the next start applies a confirmed restore.
    pub restart: Arc<dyn Fn() + Send + Sync>,
    /// One staging or confirmation at a time.
    pub lock: tokio::sync::Mutex<()>,
    /// The restore upload in progress; one at a time.
    pub upload: tokio::sync::Mutex<Option<upload::Upload>>,
    /// Free bytes on the disk holding a folder ([`free_space`]; tests pass their own).
    pub free_space: fn(&Path) -> Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    format: String,
    format_version: u32,
    /// Absent in backups made before kinds existed (format 1): both.
    #[serde(default = "both")]
    contents: Vec<Content>,
    app_version: String,
    /// The newest migration applied to the database; 0 for an empty one.
    schema_version: i64,
    /// RFC 3339, UTC.
    created_at: String,
    records: Records,
    files: Vec<FileEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Records {
    redemptions: i64,
    checkins: i64,
}

#[derive(Debug, Serialize, Deserialize)]
struct FileEntry {
    path: String,
    size: u64,
    sha256: String,
}

/// What a backup holds, shown before the broadcaster confirms a restore.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub(crate) struct RestorePreview {
    /// When the backup was made (RFC 3339, UTC).
    pub created_at: String,
    /// The version of the app that made it.
    pub app_version: String,
    pub redemptions: i64,
    pub checkins: i64,
    /// Template folders, e.g. `templates/chat/`.
    pub templates: usize,
    pub sounds: usize,
    pub music: usize,
    pub media: usize,
    /// The kinds it holds: a restore replaces only these.
    pub contents: Vec<Content>,
    /// Identifies this staged backup; confirming the restore sends it back.
    pub staging_id: String,
}

/// What confirms a restore.
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub(crate) struct ConfirmRestore {
    /// The `staging_id` of the preview the broadcaster looked at.
    staging_id: String,
}

/// How large the data and the media in this folder are now, in bytes.
#[derive(Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub(crate) struct BackupSizes {
    pub data: u64,
    pub media: u64,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ExportQuery {
    /// Only this kind; both when absent.
    contents: Option<Content>,
}

#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    #[error("backup.too_large")]
    TooLarge,
    /// The disk has less free space than this many bytes, which the export or restore needs.
    #[error("backup.no_space: {0} bytes needed")]
    NoSpace(u64),
    #[error("backup.export_failed: {0}")]
    Export(String),
    /// Damaged, tampered with, or not a backup at all.
    #[error("backup.invalid")]
    Invalid,
    /// Two files with the same name, ignoring case.
    #[error("backup.duplicate_name")]
    DuplicateName,
    /// A picture in `credits/` or `mic-avatar/` larger than an upload there accepts; those are read whole.
    #[error("backup.image_too_large")]
    ImageTooLarge,
    /// Made by a newer version of the app.
    #[error("backup.newer_version")]
    NewerVersion,
    #[error("backup.stage_failed: {0}")]
    Stage(String),
    #[error("backup.nothing_staged")]
    NothingStaged,
    /// A restore is confirmed and waits for the restart: nothing may replace the staged backup meanwhile.
    #[error("backup.restore_pending")]
    RestorePending,
    /// Another backup was staged since the preview that is being confirmed.
    #[error("backup.staging_changed")]
    StagingChanged,
    /// The restore failed; the data from before it is back in place.
    #[error("backup.restore_failed: {0}")]
    Restore(String),
    /// A restore was cut short (the app ended mid-way); the data from before it is back in place.
    #[error("backup.restore_interrupted")]
    Interrupted,
    /// The restore failed and the data from before it could not all be put back, or whether it has to be cannot be
    /// told: it stays in `restore-previous/` and the next start tries again.
    #[error("backup.put_back_failed: {0}")]
    PutBack(String),
    /// As [`Self::PutBack`], but a restore ID is damaged, which trying again does not mend: the broadcaster removes
    /// `restore-pending` by hand, and [`Self::Kept`] follows.
    #[error("backup.restore_id_damaged: {0}")]
    IdDamaged(String),
    /// No restore was waiting, or only the leftovers of an ended one, but `restore-previous/` still had the restore ID
    /// of another: it may hold the only originals of one cut short, so it was moved to this folder instead of deleted.
    #[error("backup.previous_kept: {}", .0.display())]
    Kept(PathBuf),
    /// `restore-pending` could not be removed after the restore ended (applied or not). `restore-done` stands beside
    /// it, so the next start never puts data back or applies the restore again because of it.
    #[error("backup.marker_left: {0}")]
    MarkerLeft(String),
}

impl BackupError {
    fn response(&self) -> Response {
        if let Self::NoSpace(needed) = self {
            return (
                StatusCode::INSUFFICIENT_STORAGE,
                Json(serde_json::json!({ "code": "backup.no_space", "needed": needed })),
            )
                .into_response();
        }
        let (status, code) = match self {
            Self::NoSpace(_) => unreachable!("answered above"),
            Self::TooLarge => (StatusCode::PAYLOAD_TOO_LARGE, "backup.too_large"),
            Self::Invalid => (StatusCode::BAD_REQUEST, "backup.invalid"),
            Self::ImageTooLarge => (StatusCode::BAD_REQUEST, "backup.image_too_large"),
            Self::DuplicateName => (StatusCode::BAD_REQUEST, "backup.duplicate_name"),
            Self::NewerVersion => (StatusCode::BAD_REQUEST, "backup.newer_version"),
            Self::NothingStaged => (StatusCode::CONFLICT, "backup.nothing_staged"),
            Self::StagingChanged => (StatusCode::CONFLICT, "backup.staging_changed"),
            Self::RestorePending => (StatusCode::CONFLICT, "backup.restore_pending"),
            Self::Export(_) => (StatusCode::INTERNAL_SERVER_ERROR, "backup.export_failed"),
            Self::Stage(_)
            | Self::Restore(_)
            | Self::Interrupted
            | Self::PutBack(_)
            | Self::IdDamaged(_)
            | Self::Kept(_)
            | Self::MarkerLeft(_) => (StatusCode::INTERNAL_SERVER_ERROR, "backup.restore_failed"),
        };
        if status.is_server_error() {
            tracing::error!(code, error = %self, "backup or restore failed");
        }
        error(status, code)
    }
}

fn export_failed(e: impl std::fmt::Display) -> BackupError {
    BackupError::Export(e.to_string())
}

fn stage_failed(e: impl std::fmt::Display) -> BackupError {
    BackupError::Stage(e.to_string())
}

fn restore_failed(e: impl std::fmt::Display) -> BackupError {
    BackupError::Restore(e.to_string())
}

pub(crate) fn routes(state: BackupState) -> Router {
    Router::new()
        .route("/api/admin/backup", get(export_backup))
        .route("/api/admin/backup/sizes", get(sizes))
        .route("/api/admin/backup/restore/upload", post(upload::start))
        .route(
            "/api/admin/backup/restore/upload/{id}",
            put(upload::part)
                .layer(DefaultBodyLimit::max(upload::PART_MAX_BYTES))
                .delete(upload::cancel),
        )
        .route(
            "/api/admin/backup/restore/upload/{id}/check",
            post(upload::check),
        )
        .route("/api/admin/backup/restore", post(confirm_restore))
        .with_state(Arc::new(state))
}

/// Free bytes on the disk holding `dir`; `None` when unknown.
#[cfg(windows)]
pub(crate) fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0u64;
    // SAFETY: `wide` is NUL-terminated and outlives the call; the two other outputs are optional.
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(not(windows))]
pub(crate) fn free_space(_dir: &Path) -> Option<u64> {
    None
}

/// What a backup this app writes may hold (an export, or the backup of the current data a restore saves first; the
/// same caps a restore accepts), what a restore reads, and how free disk space is read. Tests pass smaller caps and
/// their own disk.
#[derive(Clone, Copy)]
struct Limits {
    files: usize,
    bytes: u64,
    /// The largest backup file a restore reads.
    archive_bytes: u64,
    /// The largest `manifest.json` a restore reads.
    manifest_bytes: u64,
    free_space: fn(&Path) -> Option<u64>,
}

impl Limits {
    const REAL: Self = Self {
        files: MAX_ENTRIES,
        bytes: MAX_EXPANDED_BYTES,
        archive_bytes: MAX_ARCHIVE_BYTES,
        manifest_bytes: MAX_MANIFEST_BYTES,
        free_space,
    };
}

/// Refuses before anything is written when the disk has less than `needed` free. An unknown amount is not refused:
/// a write that then runs out still fails cleanly.
fn room(needed: u64, free: Option<u64>) -> Result<(), BackupError> {
    match free {
        Some(free) if free < needed => Err(BackupError::NoSpace(needed)),
        _ => Ok(()),
    }
}

/// A `.stbackup` file of this data folder: its data (settings and the database), its media (custom templates, sounds,
/// music, videos and GIFs, card images) or both. Live use goes on while it is made; database writes wait only for the
/// snapshot.
#[utoipa::path(
    get,
    path = "/api/admin/backup",
    tag = "admin",
    params(ExportQuery),
    responses(
        (status = 200, description = "The backup file", content_type = "application/octet-stream", body = String),
        (status = 400, description = "`backup.image_too_large`: a picture larger than an upload accepts, which a restore would refuse", body = ErrorBody),
        (status = 413, description = "`backup.too_large`: more than a restore accepts (20 GB unpacked, 100,000 files)", body = ErrorBody),
        (status = 500, description = "`backup.export_failed`", body = ErrorBody),
        (status = 507, description = "`backup.no_space`, with `needed` (bytes): not enough free disk space", body = ErrorBody),
    )
)]
pub(crate) async fn export_backup(
    State(s): State<Arc<BackupState>>,
    Query(q): Query<ExportQuery>,
) -> Response {
    let contents = q.contents.map_or_else(both, |c| vec![c]);
    if contents.contains(&Content::Data)
        && let Err(e) = check_settings(&s.data_dir)
    {
        return e.response();
    }
    if contents.contains(&Content::Media)
        && let Err(e) = check_images(&s.data_dir)
    {
        return e.response();
    }
    let limits = Limits {
        free_space: s.free_space,
        ..Limits::REAL
    };
    match export_file(&s.db, &s.data_dir, &s.app_version, &contents, limits).await {
        // The file's name goes now; the open handle streams it and the file is gone once closed.
        Ok(file) => (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            axum::body::Body::from_stream(tokio_util::io::ReaderStream::new(
                tokio::fs::File::from_std(file.into_file()),
            )),
        )
            .into_response(),
        Err(e) => e.response(),
    }
}

/// How large the data and the media are now, for choosing what to back up.
#[utoipa::path(
    get,
    path = "/api/admin/backup/sizes",
    tag = "admin",
    responses(
        (status = 200, body = BackupSizes),
        (status = 500, description = "`backup.export_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn sizes(State(s): State<Arc<BackupState>>) -> Response {
    let data_dir = s.data_dir.clone();
    let result = tokio::task::spawn_blocking(move || {
        Ok::<_, BackupError>(BackupSizes {
            data: data_size(&data_dir),
            media: media_size(&data_dir)?,
        })
    })
    .await;
    match result {
        Ok(Ok(sizes)) => Json(sizes).into_response(),
        Ok(Err(e)) => e.response(),
        Err(e) => export_failed(e).response(),
    }
}

/// Restores the staged backup: the app restarts, backs up the current data of the kinds it holds to `backups/`,
/// then puts the backup in place before the database opens.
#[utoipa::path(
    post,
    path = "/api/admin/backup/restore",
    tag = "admin",
    request_body = ConfirmRestore,
    responses(
        (status = 202, description = "The app restarts to restore"),
        (status = 409, description = "`backup.nothing_staged`; `backup.staging_changed`: another backup was staged since this preview", body = ErrorBody),
        (status = 500, description = "`backup.restore_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn confirm_restore(
    State(s): State<Arc<BackupState>>,
    Json(body): Json<ConfirmRestore>,
) -> Response {
    let _one_at_a_time = s.lock.lock().await;
    let staging = s.data_dir.join(STAGING_DIR);
    if !staging.join(MANIFEST).is_file() {
        return BackupError::NothingStaged.response();
    }
    // An empty or missing ID never matches.
    let staged = fs::read_to_string(staging.join(STAGING_ID)).unwrap_or_default();
    if staged.is_empty() || staged != body.staging_id {
        return BackupError::StagingChanged.response();
    }
    let id = uuid::Uuid::now_v7().to_string();
    // One left by an earlier restore would pass this one off as finished.
    if let Err(e) = remove(&s.data_dir.join(DONE)) {
        return restore_failed(e).response();
    }
    if let Err(e) = write_whole(&s.data_dir.join(PENDING), id.as_bytes()) {
        return restore_failed(e).response();
    }
    let restart = s.restart.clone();
    tokio::spawn(async move {
        // Lets the response reach the admin window first.
        tokio::time::sleep(Duration::from_millis(500)).await;
        restart();
    });
    StatusCode::ACCEPTED.into_response()
}

/// Writes a file whole or not at all, and to the disk before anything relies on it: a restore cut short by a power cut
/// reads these on the next start.
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = path.with_extension("tmp");
    let mut file = fs::File::create(&temp)?;
    io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)
}

/// Removes a file or a folder; a missing one is fine.
fn remove(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

mod apply;
mod export;
pub(crate) mod upload;
mod validate;

#[cfg(test)]
mod tests;

use export::{check_images, check_settings, data_size, export_file, media_size};
use validate::stage;

pub use apply::{apply_pending, restore_pending};
