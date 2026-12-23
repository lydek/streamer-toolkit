//! Applying a confirmed restore on start: backing up the current data, swapping the staged backup in, and putting the old data back on failure.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::{
    BackupError, CONTENTS, Content, DONE, Limits, MANIFEST, MOVED, Manifest, PENDING, PREVIOUS_DIR,
    RESTORE_ID, STAGING_DIR, both,
    export::{Snapshot, is_plain_file, pack, room_for, snapshot},
    items, remove, restore_failed, upload, write_whole,
};
use crate::{db, paths};

/// A confirmed restore waits for the next start (`apply_pending` will back up the current data and swap it in).
/// One that ended but whose marker could not be removed does not: only its leftovers go.
pub fn restore_pending(data_dir: &Path) -> bool {
    data_dir.join(PENDING).exists() && !data_dir.join(DONE).exists()
}

/// Applies a restore confirmed in the admin UI. Call it on start, after the single-instance lock and before the
/// database opens (docs/architecture.md §6). Returns whether a restore was applied. On any failure the data from
/// before is back in place, except after [`BackupError::PutBack`] and [`BackupError::IdDamaged`], where it stays in
/// `restore-previous/`, and [`BackupError::MarkerLeft`], where the restore may have gone through.
/// [`BackupError::Kept`] is no failed restore: it names where the originals of an older one went.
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
    let done = data_dir.join(DONE);
    // A `restore-previous/` that could not be moved to `backups/`: it stays, and the next start tries again.
    let mut stuck = false;
    let result = match read_id(&pending) {
        Ok(None) => keep_unfinished(data_dir, &previous)
            .map_or(Ok(false), |kept| Err(BackupError::Kept(kept))),
        // That restore ended, and the app has run since: only its leftovers go. A `restore-previous/` of another one
        // may hold the only originals.
        marker if is_there(&done).map_err(|e| BackupError::PutBack(e.to_string()))? => {
            let own = matches!((&marker, read_id(&previous.join(RESTORE_ID))), (Ok(id), Ok(left)) if *id == left);
            let kept = if own {
                None
            } else {
                keep_unfinished(data_dir, &previous)
            };
            kept.map_or(Ok(false), |kept| Err(BackupError::Kept(kept)))
        }
        marker => {
            // While either ID cannot be read, `restore-previous/` may hold the only originals of a restore cut
            // short: everything stays, and the next start tries again.
            let keep = |e: io::Error| match e.kind() {
                io::ErrorKind::InvalidData => BackupError::IdDamaged(e.to_string()),
                _ => BackupError::PutBack(e.to_string()),
            };
            let unfinished = read_id(&previous.join(RESTORE_ID)).map_err(keep)?;
            // The originals of another restore cut short, whose marker was removed by hand, go to `backups/`.
            stuck = unfinished.is_some()
                && matches!(&marker, Ok(id) if *id != unfinished)
                && keep_unfinished(data_dir, &previous).as_ref() == Some(&previous);
            match marker {
                Err(e) if unfinished.is_some() => return Err(keep(e)),
                // Nothing was swapped yet.
                Err(e) => Err(restore_failed(e)),
                // The app ended in the middle of this restore.
                Ok(id) if id == unfinished => put_back(data_dir, &previous)
                    .map_err(|e| BackupError::PutBack(e.to_string()))
                    .and(Err(BackupError::Interrupted)),
                Ok(_) if stuck => Err(restore_failed(format!(
                    "{PREVIOUS_DIR}/ of an earlier restore could not be moved to backups/"
                ))),
                Ok(id) => {
                    let id = id.unwrap_or_default();
                    apply(data_dir, &staging, &previous, &id, app_version, limits)
                        .await
                        .map(|()| true)
                }
            }
        }
    };
    // The marker and the replaced data stay: the next start tries again.
    if matches!(result, Err(BackupError::PutBack(_))) {
        return result;
    }
    // Only that folder stays: a marker left as well would refuse every backup chosen in the admin UI.
    stuck |= matches!(&result, Err(BackupError::Kept(kept)) if *kept == previous);
    // The manifest goes before the ID: with the manifest there and the ID gone, the next start would apply a staging
    // whose items were already moved out, and lose them. Cut short between the two, it undoes this restore instead.
    let unlink = |link: PathBuf| {
        remove(&link)
            .inspect_err(|e| tracing::warn!(code = "backup.cleanup_failed", file = %link.display(), error = %e, "left behind"))
            .is_ok()
    };
    let unstaged = unlink(staging.join(MANIFEST));
    if unstaged && !stuck {
        unlink(previous.join(RESTORE_ID));
    }
    let marker = remove(&pending);
    // The app runs on from here, and what it stores must outlive the next start, which would put `restore-previous/`
    // back or apply the staging again if any of the above could not be removed. Without the note it must not run.
    // One already there does: another program may hold it too, and what was moved above must still be said.
    if marker.is_err() && !matches!(is_there(&done), Ok(true)) {
        write_whole(&done, b"").map_err(|e| BackupError::PutBack(e.to_string()))?;
    }
    for dir in [&previous, &staging] {
        if stuck && *dir == previous {
            continue;
        }
        if let Err(e) = remove(dir) {
            tracing::warn!(code = "backup.cleanup_failed", dir = %dir.display(), error = %e, "left behind");
        }
    }
    if marker.is_ok() {
        unlink(done);
    }
    match (marker, result) {
        // Said only once, while the marker is said again on every start.
        (Err(e), Err(kept @ BackupError::Kept(_))) => {
            tracing::warn!(code = "backup.marker_left", error = %e, "restore marker left behind");
            Err(kept)
        }
        (Err(e), Ok(_)) => Err(BackupError::MarkerLeft(e.to_string())),
        (Err(e), Err(r)) => Err(BackupError::MarkerLeft(format!("{r}; {e}"))),
        (Ok(()), result) => result,
    }
}

/// Moves a `restore-previous/` with a restore ID to `backups/`, and says where. A restore that finished removed the ID
/// first, so this one was most likely cut short and its marker removed by hand; `None` when there is nothing to keep.
fn keep_unfinished(data_dir: &Path, previous: &Path) -> Option<PathBuf> {
    if matches!(read_id(&previous.join(RESTORE_ID)), Ok(None)) {
        return None;
    }
    let dir = data_dir.join(db::BACKUP_DIR);
    let target = dir.join(format!("{PREVIOUS_DIR}-{}", db::stamp()));
    match fs::create_dir_all(&dir).and_then(|()| fs::rename(previous, &target)) {
        Ok(()) => {
            tracing::warn!(code = "backup.previous_kept", path = %target.display(), "restore-previous of an earlier restore moved to backups");
            Some(target)
        }
        Err(e) => {
            tracing::warn!(code = "backup.previous_not_kept", error = %e, "restore-previous stays where it is");
            Some(previous.to_owned())
        }
    }
}

/// Whether something is at `path` (a broken link counts). Only "not found" is a no: anything else that keeps it from
/// being read is an error, never taken as gone.
fn is_there(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// The restore ID in `file`; `None` when there is no such file. An empty one is damaged, never an ID.
fn read_id(file: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(file) {
        Ok(id) if id.is_empty() => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} has no ID", file.display()),
        )),
        Ok(id) => Ok(Some(id)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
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
    // Gone since it was checked: the swap would leave an empty database in its place.
    if contents.contains(&Content::Data)
        && !is_there(&staging.join(db::DB_FILE)).map_err(restore_failed)?
    {
        return Err(BackupError::NothingStaged);
    }
    // Without an ID (one with it was moved to `backups/`): left by an earlier restore that finished but could not
    // clean up; what it holds was saved to `backups/`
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
/// restore it again. A database too damaged to copy through SQLite is kept as its raw files instead: it must not stop
/// a good backup from being restored.
async fn back_up_current(
    data_dir: &Path,
    app_version: &str,
    contents: &[Content],
    limits: Limits,
) -> Result<(), BackupError> {
    // Same limits as an export; the restore stops before anything moves.
    let failed = |e| match e {
        BackupError::TooLarge | BackupError::NoSpace(_) => e,
        e => restore_failed(format!("backing up the current data: {e}")),
    };
    room_for(data_dir, contents, limits).await.map_err(failed)?;
    let dir = data_dir.join(db::BACKUP_DIR);
    fs::create_dir_all(&dir).map_err(restore_failed)?;
    let name = format!("before-restore-{}", db::stamp());
    let mut contents = contents.to_vec();
    let mut copy = None;
    if contents.contains(&Content::Data) {
        match snapshot_current(data_dir).await {
            Ok(snapshot) => copy = Some(snapshot),
            Err(e) => {
                let raw = dir.join(&name);
                copy_data(data_dir, &raw).map_err(|c| {
                    // Half a copy would pass for a backup.
                    let _ = remove(&raw);
                    restore_failed(format!("backing up the current data: {e}; {c}"))
                })?;
                tracing::warn!(error = %e, backup = %raw.display(), "current database damaged; its files are kept as they are");
                contents.retain(|c| *c != Content::Data);
            }
        }
    }
    if contents.is_empty() {
        return Ok(());
    }
    let archive = pack(data_dir, app_version, &contents, copy, limits)
        .await
        .map_err(failed)?;
    // The originals go once the restore is done, so this has to outlive a power cut.
    archive.as_file().sync_all().map_err(restore_failed)?;
    let path = dir.join(format!("{name}.stbackup"));
    // `cache/` and `backups/` are both in the data folder: a rename, not a second copy.
    archive.persist(&path).map_err(restore_failed)?;
    tracing::info!(backup = %path.display(), "current data backed up before restoring");
    Ok(())
}

async fn snapshot_current(data_dir: &Path) -> Result<Snapshot, BackupError> {
    let db_file = data_dir.join(db::DB_FILE);
    if !is_there(&db_file).map_err(restore_failed)? {
        // An empty file is an empty database.
        fs::write(&db_file, b"").map_err(restore_failed)?;
    }
    let pool = db::open_file(&db_file).await.map_err(restore_failed)?;
    let copy = snapshot(&pool, data_dir).await;
    pool.close().await;
    copy
}

/// Copies the settings and the database's files into `target` as they are, to the disk.
fn copy_data(data_dir: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir_all(target)?;
    for item in Content::Data.items() {
        let current = data_dir.join(item);
        if is_there(&current)? && is_plain_file(&current) {
            let mut from = fs::File::open(current)?;
            let mut to = fs::File::create(target.join(item))?;
            io::copy(&mut from, &mut to)?;
            to.sync_all()?;
        }
    }
    Ok(())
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
    write_whole(&previous.join(CONTENTS), &serde_json::to_vec(contents)?)?;
    write_whole(&previous.join(RESTORE_ID), id.as_bytes())?;
    let mut moved = Vec::new();
    for item in items(contents) {
        let current = data_dir.join(item);
        if is_there(&current)? {
            fs::rename(&current, previous.join(item))?;
            moved.push(item);
        }
    }
    write_whole(&previous.join(MOVED), &serde_json::to_vec(&moved)?)?;
    for item in items(contents) {
        let staged = staging.join(item);
        if is_there(&staged)? {
            fs::rename(&staged, data_dir.join(item))?;
        }
    }
    Ok(())
}

/// Undoes [`swap`], also one cut short or itself cut short: what came from the backup goes, the replaced items come
/// back. Only the kinds that restore replaced. Notes that cannot be read stop it before anything changes; damaged ones
/// never delete an item that may be an original.
pub(super) fn put_back(data_dir: &Path, previous: &Path) -> io::Result<()> {
    let note = |name: &str| match fs::read(previous.join(name)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    };
    let (moved, contents) = (note(MOVED)?, note(CONTENTS)?);
    let all_moved = moved.is_some();
    // The items that had an original. An item of them without a copy in `restore-previous/` was already put back by
    // an earlier try, so it is the original and stays. A marker that does not parse cannot say which items those
    // are: nothing without a copy is deleted then.
    let had_original = moved.and_then(|text| serde_json::from_slice::<Vec<String>>(&text).ok());
    // Written before anything moves, so one that is gone says as little as a damaged one.
    let contents = contents.and_then(|text| serde_json::from_slice::<Vec<Content>>(&text).ok());
    let kinds_known = contents.is_some();
    // The database is put back before its log, so while its copy is still here a log without one is the restored
    // database's: SQLite would apply it to the original.
    let restored_log = all_moved && is_there(&previous.join(db::DB_FILE))?;
    for item in items(&contents.unwrap_or_else(both)) {
        let (current, kept) = (data_dir.join(item), previous.join(item));
        let has_kept = is_there(&kept)?;
        let is_log = [paths::DB_WAL_FILE, paths::DB_SHM_FILE].contains(&item);
        // Before every item was moved, one without a copy is still the original.
        let may_be_original = !(has_kept || restored_log && is_log)
            && match &had_original {
                Some(had) => !kinds_known || had.iter().any(|h| h == item),
                None => true,
            };
        if (has_kept || all_moved) && !may_be_original {
            remove(&current)?;
        }
        if has_kept {
            fs::rename(&kept, &current)?;
        }
    }
    Ok(())
}
