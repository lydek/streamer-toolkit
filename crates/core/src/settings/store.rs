//! Reading and writing `settings.json`.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use super::Settings;
use crate::time::Timestamp;

pub fn path(config_dir: &Path) -> PathBuf {
    config_dir.join(crate::paths::SETTINGS_FILE)
}

/// Missing settings mean defaults. A file that cannot be read or parsed also falls back to defaults so startup is
/// never blocked; [`update`] then refuses to write, so the file is never overwritten.
pub fn load(config_dir: &Path) -> Settings {
    read(config_dir).unwrap_or_default()
}

/// Like [`load`], but a file that exists and cannot be read or parsed is an error (`InvalidData` when it does
/// not parse). Each broken version is first copied next to it, see [`back_up`].
pub fn read(config_dir: &Path) -> io::Result<Settings> {
    let path = path(config_dir);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(e) => {
            back_up(&path);
            return Err(e);
        }
    };
    serde_json::from_str(&text).map_err(|e| {
        back_up(&path);
        io::Error::new(io::ErrorKind::InvalidData, e)
    })
}

/// Copies a broken settings file to `settings.json.<UTC time>.bak`; returns whether a copy was made. Each broken
/// version is copied once (the admin UI polls settings), and never over an earlier copy.
pub(super) fn back_up(path: &Path) -> bool {
    let current = match fs::read(path) {
        Ok(current) => current,
        Err(e) => {
            tracing::error!(code = "settings.unreadable", error = %e, "could not keep a copy");
            return false;
        }
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let kept = fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.starts_with("settings.json.")
            && name.ends_with(".bak")
            && fs::read(e.path()).is_ok_and(|b| b == current)
    });
    if kept {
        return false;
    }
    let stamp = Timestamp::now().strftime("%Y%m%dT%H%M%S%3fZ");
    let backup = path.with_extension(format!("json.{stamp}.bak"));
    match write_synced(&backup, &current) {
        Ok(()) => {
            tracing::warn!(code = "settings.unreadable", backup = %backup.display(), "kept a copy");
            true
        }
        Err(e) => {
            tracing::error!(code = "settings.unreadable", error = %e, "could not keep a copy");
            false
        }
    }
}

/// Writes and flushes to disk before returning.
fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

pub fn save(config_dir: &Path, settings: &Settings) -> io::Result<()> {
    fs::create_dir_all(config_dir)?;
    let path = path(config_dir);
    // Written to disk before the rename, so a crash or power cut never leaves a half-written or empty file.
    let tmp = path.with_extension("json.tmp");
    write_synced(&tmp, &serde_json::to_vec_pretty(settings)?)?;
    fs::rename(tmp, path)
}

/// Reads, applies `change`, and saves in one step. Serialized so two callers never lose each other's change. A
/// settings file that cannot be read or parsed is an error and stays as it is.
pub fn update(config_dir: &Path, change: impl FnOnce(&mut Settings)) -> io::Result<Settings> {
    static WRITER: Mutex<()> = Mutex::new(());
    // The lock guards no data, only the order of writers: a panic inside `change` must not stop later saves.
    let _writer = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    let mut settings = read(config_dir)?;
    change(&mut settings);
    save(config_dir, &settings)?;
    Ok(settings)
}
