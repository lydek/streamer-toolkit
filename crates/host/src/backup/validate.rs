//! Checking a backup file and staging it in `restore-staging/` for the next start.

use std::{
    collections::HashSet,
    fs,
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use toolkit_core::{image::ImageFormat, paths};
use zip::ZipArchive;

use super::{
    BOTH, BackupError, Content, FOLDERS, FORMAT, FORMAT_VERSION, FileEntry, Limits, MANIFEST,
    MAX_PATH_BYTES, Manifest, RestorePreview, SETTINGS, STAGING_DIR, STAGING_ID, export::hex,
    remove, stage_failed,
};
use crate::{
    db::{self},
    file_name::safe_segment,
};

/// `settings.json`, `toolkit.db`, or a file under `templates/`, `sounds/`, `music/`, `media/` or `checkin/`, as plain
/// relative segments that are safe to create on Windows.
pub(super) fn allowed_path(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').collect();
    path.len() <= MAX_PATH_BYTES
        && segments.iter().all(|s| safe_segment(s))
        && match segments.as_slice() {
            [single] => *single == SETTINGS || *single == db::DB_FILE,
            [folder, _, ..] => FOLDERS.contains(folder),
            [] => false,
        }
}

/// The most a picture in `credits/` or `mic-avatar/` may hold: what an upload there accepts, since the app reads such
/// a file whole. Other files have no cap here (the backup's own limits apply).
pub(super) fn image_cap(path: &str) -> Option<u64> {
    let (folder, rest) = path.split_once('/')?;
    let name = rest.rsplit('/').next()?;
    ImageFormat::of_file(name)?;
    match folder {
        paths::CREDITS => Some(crate::credits::backgrounds::MAX_BYTES as u64),
        paths::MIC_AVATAR => Some(crate::mic_avatar::MAX_BYTES as u64),
        _ => None,
    }
}

/// Reads `entry` through SHA-256 into `out`, at most one byte more than the manifest says; the size and hash must
/// match it. The zip's own size fields are never trusted.
fn copy_checked(
    entry: impl Read,
    file: &FileEntry,
    out: &mut impl Write,
) -> Result<(), BackupError> {
    let mut entry = entry.take(file.size + 1);
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    let mut size = 0;
    loop {
        // Damaged data (deflate or CRC) fails here.
        let n = entry.read(&mut buf).map_err(|_| BackupError::Invalid)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(stage_failed)?;
    }
    if size != file.size || hex(&hasher.finalize()) != file.sha256 {
        return Err(BackupError::Invalid);
    }
    Ok(())
}

type Archive = ZipArchive<BufReader<fs::File>>;

/// Checks a backup file before anything is written: the limits, every path, each file's size and hash, and that this
/// version can read it. Entries are read in small pieces, so memory does not grow with the backup's size.
pub(super) fn validate(path: &Path, limits: Limits) -> Result<(Manifest, Archive), BackupError> {
    use BackupError::{DuplicateName, Invalid, NewerVersion, TooLarge};
    let file = fs::File::open(path).map_err(stage_failed)?;
    if file.metadata().map_err(stage_failed)?.len() > limits.archive_bytes {
        return Err(TooLarge);
    }
    let mut zip = ZipArchive::new(BufReader::new(file)).map_err(|_| Invalid)?;
    if zip.len() > limits.files {
        return Err(TooLarge);
    }
    // The zip reader keeps only one of two entries with the very same name.
    if zip.has_duplicate_names() {
        return Err(DuplicateName);
    }
    let mut text = Vec::new();
    zip.by_name(MANIFEST)
        .map_err(|_| Invalid)?
        .take(limits.manifest_bytes + 1)
        .read_to_end(&mut text)
        .map_err(|_| Invalid)?;
    if text.len() as u64 > limits.manifest_bytes {
        return Err(Invalid);
    }
    let manifest: Manifest = serde_json::from_slice(&text).map_err(|_| Invalid)?;
    if manifest.format != FORMAT || manifest.format_version == 0 {
        return Err(Invalid);
    }
    if manifest.format_version > FORMAT_VERSION || manifest.schema_version > db::latest_version() {
        return Err(NewerVersion);
    }
    // At least one kind, each once; format 1 is always both.
    let contents = &manifest.contents;
    let kinds = BOTH.iter().filter(|c| contents.contains(c)).count();
    if kinds == 0
        || kinds != contents.len()
        || (manifest.format_version == 1 && kinds != BOTH.len())
    {
        return Err(Invalid);
    }
    let mut paths = HashSet::new();
    let mut expanded = 0u64;
    for file in &manifest.files {
        if !allowed_path(&file.path) || !contents.contains(&Content::of(&file.path)) {
            return Err(Invalid);
        }
        // Windows file names ignore case: one of the two would overwrite the other.
        if !paths.insert(file.path.to_uppercase()) {
            return Err(DuplicateName);
        }
        if image_cap(&file.path).is_some_and(|cap| file.size > cap) {
            return Err(BackupError::ImageTooLarge);
        }
        expanded = expanded.saturating_add(file.size);
    }
    if expanded > limits.bytes {
        return Err(TooLarge);
    }
    // Exactly the listed files plus the manifest: nothing unlisted, nothing twice.
    let with_data = contents.contains(&Content::Data);
    let has_db = manifest.files.iter().any(|f| f.path == db::DB_FILE);
    if with_data != has_db || zip.len() != manifest.files.len() + 1 {
        return Err(Invalid);
    }
    for file in &manifest.files {
        let entry = zip.by_name(&file.path).map_err(|_| Invalid)?;
        copy_checked(entry, file, &mut io::sink())?;
    }
    Ok((manifest, zip))
}

/// Checks the backup file and writes it to `restore-staging/`, replacing anything staged before; on any failure
/// nothing stays staged. The data in use is never touched.
pub(super) async fn stage(data_dir: &Path, file: &Path) -> Result<RestorePreview, BackupError> {
    stage_within(data_dir, file, Limits::REAL).await
}

pub(super) async fn stage_within(
    data_dir: &Path,
    file: &Path,
    limits: Limits,
) -> Result<RestorePreview, BackupError> {
    let staging = data_dir.join(STAGING_DIR);
    let result = stage_into(&staging, file.to_owned(), limits).await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

async fn stage_into(
    staging: &Path,
    file: PathBuf,
    limits: Limits,
) -> Result<RestorePreview, BackupError> {
    let dir = staging.to_owned();
    let manifest = tokio::task::spawn_blocking(move || extract(&file, &dir, limits))
        .await
        .map_err(stage_failed)??;
    // The database itself, not only the manifest's claim: intact, and every applied migration one this build knows.
    if manifest.contents.contains(&Content::Data) {
        match db::fit(&staging.join(db::DB_FILE))
            .await
            .map_err(|_| BackupError::Invalid)?
        {
            db::Fit::Known => {}
            db::Fit::Newer => return Err(BackupError::NewerVersion),
            db::Fit::Changed | db::Fit::Damaged => return Err(BackupError::Invalid),
        }
    }
    let id = uuid::Uuid::now_v7().to_string();
    fs::write(staging.join(STAGING_ID), &id).map_err(stage_failed)?;
    // Last: only a complete staging has a manifest.
    let text = serde_json::to_vec_pretty(&manifest).map_err(stage_failed)?;
    fs::write(staging.join(MANIFEST), text).map_err(stage_failed)?;
    Ok(preview(&manifest, id))
}

pub(super) fn extract(
    file: &Path,
    staging: &Path,
    limits: Limits,
) -> Result<Manifest, BackupError> {
    let (manifest, mut zip) = validate(file, limits)?;
    remove(staging).map_err(stage_failed)?;
    // A media-only backup of a folder with no media holds no files, but its manifest still goes here.
    fs::create_dir_all(staging).map_err(stage_failed)?;
    for file in &manifest.files {
        // Checked by `allowed_path`: plain relative segments, so the target stays inside the staging folder.
        let target = staging.join(&file.path);
        fs::create_dir_all(target.parent().unwrap_or(staging)).map_err(stage_failed)?;
        let mut out = fs::File::create(&target).map_err(stage_failed)?;
        let entry = zip.by_name(&file.path).map_err(|_| BackupError::Invalid)?;
        copy_checked(entry, file, &mut out)?;
        // The restore deletes the originals right after moving these into place.
        out.sync_all().map_err(stage_failed)?;
    }
    // Unreadable settings would silently fall back to defaults after the restart.
    if let Ok(text) = fs::read(staging.join(SETTINGS)) {
        serde_json::from_slice::<toolkit_core::settings::Settings>(&text)
            .map_err(|_| BackupError::Invalid)?;
    }
    Ok(manifest)
}

fn preview(m: &Manifest, staging_id: String) -> RestorePreview {
    let under = |folder: &'static str| {
        m.files
            .iter()
            .filter_map(move |f| f.path.strip_prefix(folder)?.strip_prefix('/'))
    };
    RestorePreview {
        created_at: m.created_at.clone(),
        app_version: m.app_version.clone(),
        redemptions: m.records.redemptions,
        checkins: m.records.checkins,
        templates: under(paths::TEMPLATES)
            .filter_map(|rest| Some(rest.split_once('/')?.0))
            .collect::<HashSet<_>>()
            .len(),
        sounds: under("sounds").count(),
        music: under("music").count(),
        media: under("media").count(),
        contents: m.contents.clone(),
        staging_id,
    }
}
