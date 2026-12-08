//! Checking a backup file and staging it in `restore-staging/` for the next start.

use std::{
    collections::HashSet,
    fs,
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use zip::ZipArchive;

use super::{
    BOTH, BackupError, Content, FOLDERS, FORMAT, FORMAT_VERSION, FileEntry, MANIFEST,
    MAX_ARCHIVE_BYTES, MAX_ENTRIES, MAX_EXPANDED_BYTES, MAX_MANIFEST_BYTES, MAX_PATH_BYTES,
    Manifest, RestorePreview, SETTINGS, STAGING_DIR, export::hex, remove, stage_failed,
};
use crate::db::{self};

/// `settings.json`, `toolkit.db`, or a file under `templates/`, `sounds/`, `music/`, `media/` or `checkin/`, as plain
/// relative segments that are safe to create on Windows.
pub(super) fn allowed_path(path: &str) -> bool {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let segments: Vec<&str> = path.split('/').collect();
    let plain = |s: &&str| {
        let stem = s.split('.').next().unwrap_or_default();
        !s.is_empty()
            && s.len() <= 255
            && *s != "."
            && *s != ".."
            && !s.ends_with(['.', ' '])
            && !s.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
            && !s.chars().any(char::is_control)
            && !RESERVED.iter().any(|r| stem.eq_ignore_ascii_case(r))
    };
    path.len() <= MAX_PATH_BYTES
        && segments.iter().all(plain)
        && match segments.as_slice() {
            [single] => *single == SETTINGS || *single == db::DB_FILE,
            [folder, _, ..] => FOLDERS.contains(folder),
            [] => false,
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
pub(super) fn validate(path: &Path) -> Result<(Manifest, Archive), BackupError> {
    use BackupError::{DuplicateName, Invalid, NewerVersion, TooLarge};
    let file = fs::File::open(path).map_err(stage_failed)?;
    if file.metadata().map_err(stage_failed)?.len() > MAX_ARCHIVE_BYTES {
        return Err(TooLarge);
    }
    let mut zip = ZipArchive::new(BufReader::new(file)).map_err(|_| Invalid)?;
    if zip.len() > MAX_ENTRIES {
        return Err(TooLarge);
    }
    // The zip reader keeps only one of two entries with the very same name.
    if zip.has_duplicate_names() {
        return Err(DuplicateName);
    }
    let mut text = Vec::new();
    zip.by_name(MANIFEST)
        .map_err(|_| Invalid)?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut text)
        .map_err(|_| Invalid)?;
    if text.len() as u64 > MAX_MANIFEST_BYTES {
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
        expanded = expanded.saturating_add(file.size);
    }
    if expanded > MAX_EXPANDED_BYTES {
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
    let staging = data_dir.join(STAGING_DIR);
    let result = stage_into(&staging, file.to_owned()).await;
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

async fn stage_into(staging: &Path, file: PathBuf) -> Result<RestorePreview, BackupError> {
    let dir = staging.to_owned();
    let manifest = tokio::task::spawn_blocking(move || extract(&file, &dir))
        .await
        .map_err(stage_failed)??;
    // The database itself, not only the manifest's claim: every applied migration must be one this build knows.
    if manifest.contents.contains(&Content::Data) {
        match db::fit(&staging.join(db::DB_FILE))
            .await
            .map_err(|_| BackupError::Invalid)?
        {
            db::Fit::Known => {}
            db::Fit::Newer => return Err(BackupError::NewerVersion),
            db::Fit::Changed => return Err(BackupError::Invalid),
        }
    }
    // Last: only a complete staging has a manifest.
    let text = serde_json::to_vec_pretty(&manifest).map_err(stage_failed)?;
    fs::write(staging.join(MANIFEST), text).map_err(stage_failed)?;
    Ok(preview(&manifest))
}

pub(super) fn extract(file: &Path, staging: &Path) -> Result<Manifest, BackupError> {
    let (manifest, mut zip) = validate(file)?;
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
    }
    // Unreadable settings would silently fall back to defaults after the restart.
    if let Ok(text) = fs::read(staging.join(SETTINGS)) {
        serde_json::from_slice::<toolkit_core::settings::Settings>(&text)
            .map_err(|_| BackupError::Invalid)?;
    }
    Ok(manifest)
}

fn preview(m: &Manifest) -> RestorePreview {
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
        templates: under("templates")
            .filter_map(|rest| Some(rest.split_once('/')?.0))
            .collect::<HashSet<_>>()
            .len(),
        sounds: under("sounds").count(),
        music: under("music").count(),
        media: under("media").count(),
        contents: m.contents.clone(),
    }
}
