//! Applying a confirmed restore on start: backing up the current data, swapping the staged backup in, and putting the old data back on failure.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use super::{
    BackupError, CONTENTS, Content, Limits, MANIFEST, MOVED, Manifest, PENDING, PREVIOUS_DIR,
    RESTORE_ID, STAGING_DIR, both, export::export_file, items, remove, restore_failed, upload,
};
use crate::db;

/// A confirmed restore waits for the next start (`apply_pending` will back up the current data and swap it in).
pub fn restore_pending(data_dir: &Path) -> bool {
    data_dir.join(PENDING).exists()
}

/// Applies a restore confirmed in the admin UI. Call it on start, after the single-instance lock and before the
/// database opens (docs/architecture.md §6). Returns whether a restore was applied. On any failure the data from
/// before is back in place, except for [`BackupError::PutBack`].
pub async fn apply_pending(data_dir: &Path, app_version: &str) -> Result<bool, BackupError> {
    apply_pending_within(data_dir, app_version, Limits::REAL).await
}

pub(super) async fn apply_pending_within(
    data_dir: &Path,
    app_version: &str,
    limits: Limits,
) -> Result<bool, BackupError> {
    // A restore upload cancelled, cut off or left when the app ended never outlives the run it started in.
    upload::clean(data_dir);
    let pending = data_dir.join(PENDING);
    let staging = data_dir.join(STAGING_DIR);
    let previous = data_dir.join(PREVIOUS_DIR);
    let result = if !pending.exists() {
        Ok(false)
    } else {
        match fs::read_to_string(&pending) {
            Err(e) => Err(restore_failed(e)),
            // The app ended while confirming: nothing was swapped yet, and an empty ID would match a leftover
            // `restore-previous/` whose ID was already unlinked, putting stale data back.
            Ok(id) if id.is_empty() => Err(restore_failed(
                "the confirmed restore has no ID; upload and confirm it again",
            )),
            // The app ended in the middle of this restore.
            Ok(id) if previous.exists() && read_id(&previous) == id => {
                put_back(data_dir, &previous)
                    .map_err(|e| BackupError::PutBack(e.to_string()))
                    .and(Err(BackupError::Interrupted))
            }
            Ok(id) => apply(data_dir, &staging, &previous, &id, app_version, limits)
                .await
                .map(|()| true),
        }
    };
    if matches!(result, Err(BackupError::PutBack(_))) {
        // The marker and the replaced data stay: the next start tries again.
        return result;
    }
    // Unlinked first: if the marker then cannot be removed, the next start neither puts `restore-previous/`
    // back nor applies the staged backup again.
    for link in [previous.join(RESTORE_ID), staging.join(MANIFEST)] {
        if let Err(e) = remove(&link) {
            tracing::warn!(code = "backup.cleanup_failed", file = %link.display(), error = %e, "left behind");
        }
    }
    let marker = remove(&pending);
    for dir in [&previous, &staging] {
        if let Err(e) = remove(dir) {
            tracing::warn!(code = "backup.cleanup_failed", dir = %dir.display(), error = %e, "left behind");
        }
    }
    match (marker, result) {
        (Err(e), Ok(_)) => Err(BackupError::MarkerLeft(e.to_string())),
        (Err(e), Err(r)) => Err(BackupError::MarkerLeft(format!("{r}; {e}"))),
        (Ok(()), result) => result,
    }
}

/// The restore ID in `restore-previous/`; empty when there is none.
fn read_id(previous: &Path) -> String {
    fs::read_to_string(previous.join(RESTORE_ID)).unwrap_or_default()
}

async fn apply(
    data_dir: &Path,
    staging: &Path,
    previous: &Path,
    id: &str,
    app_version: &str,
    limits: Limits,
) -> Result<(), BackupError> {
    let Ok(text) = fs::read(staging.join(MANIFEST)) else {
        return Err(BackupError::NothingStaged);
    };
    let contents = serde_json::from_slice::<Manifest>(&text)
        .map_err(restore_failed)?
        .contents;
    // Left by an earlier restore that finished but could not clean up; what it holds was saved to `backups/`
    // before that restore. Never put back.
    remove(previous)
        .map_err(|e| restore_failed(format!("removing an old {PREVIOUS_DIR}/: {e}")))?;
    back_up_current(data_dir, app_version, &contents, limits).await?;
    let result = async {
        swap(data_dir, staging, previous, id, &contents).map_err(restore_failed)?;
        // The normal start path: pending migrations run, after their own backup.
        db::open(data_dir)
            .await
            .map_err(restore_failed)?
            .close()
            .await;
        Ok(())
    }
    .await;
    if let Err(e) = result {
        put_back(data_dir, previous).map_err(|p| BackupError::PutBack(format!("{e}; {p}")))?;
        return Err(e);
    }
    Ok(())
}

/// Saves the current data of the kinds about to be replaced as a `.stbackup` in `backups/`, so the admin UI can
/// restore it again.
async fn back_up_current(
    data_dir: &Path,
    app_version: &str,
    contents: &[Content],
    limits: Limits,
) -> Result<PathBuf, BackupError> {
    let db_file = data_dir.join(db::DB_FILE);
    if !db_file.exists() {
        // An empty file is an empty database.
        fs::write(&db_file, b"").map_err(restore_failed)?;
    }
    let pool = db::open_file(&db_file).await.map_err(restore_failed)?;
    let archive = export_file(&pool, data_dir, app_version, contents, limits).await;
    pool.close().await;
    let archive = archive.map_err(|e| match e {
        // Same limits as an export; the restore stops before anything moves.
        BackupError::TooLarge | BackupError::NoSpace(_) => e,
        e => restore_failed(format!("backing up the current data: {e}")),
    })?;
    let dir = data_dir.join(db::BACKUP_DIR);
    fs::create_dir_all(&dir).map_err(restore_failed)?;
    let path = dir.join(format!("before-restore-{}.stbackup", db::stamp()));
    // `cache/` and `backups/` are both in the data folder: a rename, not a second copy.
    archive.persist(&path).map_err(restore_failed)?;
    tracing::info!(backup = %path.display(), "current data backed up before restoring");
    Ok(path)
}

/// Moves the current items of the kinds in `contents` into `restore-previous/`, then the staged ones into place;
/// renames only, all inside the data folder. Items of other kinds are never touched.
pub(super) fn swap(
    data_dir: &Path,
    staging: &Path,
    previous: &Path,
    id: &str,
    contents: &[Content],
) -> io::Result<()> {
    fs::create_dir_all(previous)?;
    fs::write(previous.join(CONTENTS), serde_json::to_vec(contents)?)?;
    fs::write(previous.join(RESTORE_ID), id)?;
    let mut moved = Vec::new();
    for item in items(contents) {
        let current = data_dir.join(item);
        if fs::symlink_metadata(&current).is_ok() {
            fs::rename(&current, previous.join(item))?;
            moved.push(item);
        }
    }
    // Whole or absent: a cut-short write must never leave a marker a retry misreads.
    let temp = previous.join(".moved.tmp");
    let mut file = fs::File::create(&temp)?;
    file.write_all(&serde_json::to_vec(&moved)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, previous.join(MOVED))?;
    for item in items(contents) {
        let staged = staging.join(item);
        if staged.exists() {
            fs::rename(&staged, data_dir.join(item))?;
        }
    }
    Ok(())
}

/// Undoes [`swap`], also one cut short or itself cut short: what came from the backup goes, the replaced items come
/// back. Only the kinds that restore replaced.
pub(super) fn put_back(data_dir: &Path, previous: &Path) -> io::Result<()> {
    let moved = fs::read(previous.join(MOVED));
    let all_moved = moved.is_ok();
    // The items that had an original. An item of them without a copy in `restore-previous/` was already put back by
    // an earlier try, so it is the original and stays. A marker that does not parse cannot say which items those
    // are: nothing without a copy is deleted then. Only a genuinely empty marker (written by an older version)
    // counts every item as replaced.
    let unreadable = moved.as_ref().is_ok_and(|text| !text.is_empty());
    let had_original = moved
        .ok()
        .and_then(|text| serde_json::from_slice::<Vec<String>>(&text).ok());
    let contents = fs::read(previous.join(CONTENTS))
        .ok()
        .and_then(|text| serde_json::from_slice::<Vec<Content>>(&text).ok())
        .unwrap_or_else(both);
    for item in items(&contents) {
        let (current, kept) = (data_dir.join(item), previous.join(item));
        let has_kept = fs::symlink_metadata(&kept).is_ok();
        // Before every item was moved, one without a copy is still the original.
        let put_back_already = !has_kept
            && match &had_original {
                Some(had) => had.iter().any(|h| h == item),
                None => unreadable,
            };
        if (has_kept || all_moved) && !put_back_already {
            remove(&current)?;
        }
        if has_kept {
            fs::rename(&kept, &current)?;
        }
    }
    Ok(())
}
