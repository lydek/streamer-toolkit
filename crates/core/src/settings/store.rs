//! Reading and writing `settings.json`.

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use super::Settings;
use crate::time::Timestamp;

pub fn path(config_dir: &Path) -> PathBuf {
    config_dir.join(crate::paths::SETTINGS_FILE)
}

/// How often, and how many times, the first read is tried while another program holds the file.
const READ_RETRY: Duration = Duration::from_millis(100);
const READ_TRIES: u32 = 10;

/// What this process knows of one folder's settings file.
#[derive(Default)]
struct Known {
    /// The file as last read or written, for while it cannot be read.
    last: Option<String>,
    /// [`load`] handed out defaults for a file that exists. Whoever keeps them would save them over what the file
    /// holds, so nothing is saved until a restart, or until [`update`] finds no file and the defaults are true.
    defaults_given: bool,
}

static KNOWN: Mutex<BTreeMap<PathBuf, Known>> = Mutex::new(BTreeMap::new());

fn known<T>(config_dir: &Path, f: impl FnOnce(&mut Known) -> T) -> T {
    let mut all = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    match all.get_mut(config_dir) {
        Some(known) => f(known),
        None => f(all.entry(config_dir.to_owned()).or_default()),
    }
}

/// Missing settings mean defaults. A file that cannot be read or parsed gives what it last held, so nobody saves
/// defaults over it. At the start there is nothing it last held: after waiting up to a second for a program that
/// holds the file, defaults are used so startup is never blocked, and [`update`] refuses to write from then on.
pub fn load(config_dir: &Path) -> Settings {
    let mut tries = 1;
    loop {
        let error = match read(config_dir) {
            Ok(settings) => return settings,
            Err(e) => e,
        };
        let (last, given) = known(config_dir, |k| (k.last.clone(), k.defaults_given));
        if let Some(settings) = last.and_then(|text| serde_json::from_str(&text).ok()) {
            return settings;
        }
        // A file that does not parse stays that way.
        if given || error.kind() == io::ErrorKind::InvalidData || tries == READ_TRIES {
            known(config_dir, |k| k.defaults_given = true);
            return Settings::default();
        }
        tries += 1;
        std::thread::sleep(READ_RETRY);
    }
}

/// Like [`load`], but a file that exists and cannot be read or parsed is an error (`InvalidData` when it does
/// not parse). Each broken version is first copied next to it, see [`back_up`].
pub fn read(config_dir: &Path) -> io::Result<Settings> {
    let path = path(config_dir);
    // Read under the lock [`save`] writes under, so a slow reader never puts an older text back as the last one.
    known(config_dir, |known| {
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                known.last = None;
                return Ok(Settings::default());
            }
            Err(e) => {
                back_up(&path);
                return Err(e);
            }
        };
        let settings = serde_json::from_str(&text).map_err(|e| {
            back_up(&path);
            io::Error::new(io::ErrorKind::InvalidData, e)
        })?;
        known.last = Some(text);
        Ok(settings)
    })
}

/// Whether [`update`] refuses to write now: the file cannot be read, or could not be at the start.
pub fn unsaved(config_dir: &Path) -> bool {
    read(config_dir).is_err() || defaults_over_a_file(config_dir)
}

/// Defaults were handed out, and there is a file they would be saved over.
fn defaults_over_a_file(config_dir: &Path) -> bool {
    known(config_dir, |k| k.defaults_given) && !is_gone(&path(config_dir))
}

fn is_gone(path: &Path) -> bool {
    matches!(path.try_exists(), Ok(false))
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

/// Only for [`update`], which first makes sure that no unread file is written over.
fn save(config_dir: &Path, settings: &Settings) -> io::Result<()> {
    fs::create_dir_all(config_dir)?;
    let path = path(config_dir);
    // Written to disk before the rename, so a crash or power cut never leaves a half-written or empty file.
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(settings)?;
    write_synced(&tmp, text.as_bytes())?;
    known(config_dir, |known| {
        fs::rename(tmp, path)?;
        known.last = Some(text);
        Ok(())
    })
}

/// Reads, applies `change`, and saves in one step. Serialized so two callers never lose each other's change. A
/// settings file that cannot be read or parsed is an error and stays as it is, also once it can be read again when
/// [`load`] gave out defaults for it.
pub fn update(config_dir: &Path, change: impl FnOnce(&mut Settings)) -> io::Result<Settings> {
    static WRITER: Mutex<()> = Mutex::new(());
    // The lock guards no data, only the order of writers: a panic inside `change` must not stop later saves.
    let _writer = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    let mut settings = read(config_dir)?;
    if defaults_over_a_file(config_dir) {
        return Err(io::Error::other(
            "settings.json could not be read at the start; restart to save again",
        ));
    }
    change(&mut settings);
    save(config_dir, &settings)?;
    // Only once saved: a file put back before that still holds more than the defaults.
    known(config_dir, |k| k.defaults_given = false);
    Ok(settings)
}
