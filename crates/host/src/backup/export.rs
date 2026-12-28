//! Writing a backup file: the database snapshot, the settings and the media, with the manifest.

use std::{
    fs,
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{
    BackupError, Content, FOLDERS, FORMAT, FORMAT_VERSION, FileEntry, Limits, MANIFEST,
    MAX_ARCHIVE_BYTES, MAX_ENTRIES, MAX_MANIFEST_BYTES, Manifest, Records, SETTINGS, export_failed,
    room,
    validate::{allowed_path, image_cap},
};
use crate::db::{self, SqlitePool};
use toolkit_core::{
    paths,
    time::{self, Timestamp},
};

/// Starts the name of every file an export makes in `cache/`; one left by an export cut short goes on the next start.
pub(super) const TEMP_PREFIX: &str = "backup-";

/// A copy of the database in `cache/`, removed when it drops, and what it holds.
pub(super) struct Snapshot {
    file: tempfile::TempPath,
    schema_version: i64,
    records: Records,
}

/// The backup file of the kinds in `contents`, in `cache/` until it is dropped or persisted.
pub(super) async fn export_file(
    data_dir: &Path,
    app_version: &str,
    contents: &[Content],
    limits: Limits,
) -> Result<tempfile::NamedTempFile, BackupError> {
    room_for(data_dir, contents, limits).await?;
    let snapshot = match contents.contains(&Content::Data) {
        true => {
            // Its own connection: copying a large database takes seconds, and the running one is the only one the
            // rest of the app has.
            let reader = db::open_file(&data_dir.join(db::DB_FILE))
                .await
                .map_err(export_failed)?;
            let copy = snapshot(&reader, data_dir).await;
            reader.close().await;
            Some(copy?)
        }
        false => None,
    };
    pack(data_dir, app_version, contents, snapshot, limits).await
}

/// Refuses before anything is written: the snapshot of the data, then a backup file about as large as what it holds.
pub(super) async fn room_for(
    data_dir: &Path,
    contents: &[Content],
    limits: Limits,
) -> Result<(), BackupError> {
    let cache = data_dir.join(paths::CACHE);
    fs::create_dir_all(&cache).map_err(export_failed)?;
    let (dir, contents) = (data_dir.to_owned(), contents.to_vec());
    let needed = tokio::task::spawn_blocking(move || {
        let data = match contents.contains(&Content::Data) {
            true => data_size(&dir).saturating_mul(2),
            false => 0,
        };
        let media = match contents.contains(&Content::Media) {
            true => media_size(&dir)?,
            false => 0,
        };
        Ok::<_, BackupError>(data.saturating_add(media))
    })
    .await
    .map_err(export_failed)??;
    room(needed, (limits.free_space)(&cache))
}

pub(super) async fn snapshot(pool: &SqlitePool, data_dir: &Path) -> Result<Snapshot, BackupError> {
    let name = format!("{TEMP_PREFIX}{}.db", uuid::Uuid::now_v7());
    let file = tempfile::TempPath::try_from_path(data_dir.join(paths::CACHE).join(name))
        .map_err(export_failed)?;
    db::snapshot(pool, &file).await.map_err(export_failed)?;
    let (schema_version, records) = describe(&file).await.map_err(export_failed)?;
    Ok(Snapshot {
        file,
        schema_version,
        records,
    })
}

/// Packs `contents`, the data from `snapshot`.
pub(super) async fn pack(
    data_dir: &Path,
    app_version: &str,
    contents: &[Content],
    snapshot: Option<Snapshot>,
    limits: Limits,
) -> Result<tempfile::NamedTempFile, BackupError> {
    let (snapshot, schema_version, records) = match snapshot {
        Some(s) => (Some(s.file), s.schema_version, s.records),
        None => (
            None,
            0,
            Records {
                redemptions: 0,
                checkins: 0,
            },
        ),
    };
    let manifest = Manifest {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        contents: contents.to_vec(),
        app_version: app_version.into(),
        schema_version,
        created_at: time::secs(Timestamp::now()),
        records,
        files: Vec::new(),
    };
    let data_dir = data_dir.to_owned();
    // The snapshot goes along, so it is removed once packed even when the request is gone by then.
    tokio::task::spawn_blocking(move || {
        write_archive(&data_dir, snapshot.as_deref(), manifest, limits)
    })
    .await
    .map_err(export_failed)?
}

/// The bytes of a plain file, 0 for anything else.
fn plain_size(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => m.len(),
        _ => 0,
    }
}

pub(super) fn data_size(data_dir: &Path) -> u64 {
    let items = Content::Data.items().iter();
    items.map(|item| plain_size(&data_dir.join(item))).sum()
}

pub(super) fn media_size(data_dir: &Path) -> Result<u64, BackupError> {
    let mut files = Vec::new();
    for folder in FOLDERS {
        collect(&data_dir.join(folder), folder, &mut files)?;
    }
    Ok(files.iter().map(|(_, path)| plain_size(path)).sum())
}

/// The snapshot's schema version and record counts, read through the modules' public counts.
async fn describe(snapshot: &Path) -> Result<(i64, Records), sqlx::Error> {
    let pool = db::open_file(snapshot).await?;
    let result = async {
        let version = db::schema_version(&pool).await?;
        // An empty database has no module tables yet.
        let records = if version == 0 {
            Records {
                redemptions: 0,
                checkins: 0,
            }
        } else {
            Records {
                redemptions: redemption::record_count(&pool).await?,
                checkins: checkin::record_count(&pool).await?,
            }
        };
        Ok((version, records))
    }
    .await;
    pool.close().await;
    result
}

/// Writes the archive: the data when `snapshot` is given, the media when the manifest lists it.
fn write_archive(
    data_dir: &Path,
    snapshot: Option<&Path>,
    mut manifest: Manifest,
    limits: Limits,
) -> Result<tempfile::NamedTempFile, BackupError> {
    let mut files = Vec::new();
    if let Some(snapshot) = snapshot {
        let settings = data_dir.join(SETTINGS);
        // Not a link: it may point outside the data folder.
        if is_plain_file(&settings) {
            files.push((SETTINGS.to_owned(), settings));
        }
        files.push((db::DB_FILE.to_owned(), snapshot.to_owned()));
    }
    if manifest.contents.contains(&Content::Media) {
        for folder in FOLDERS {
            collect(&data_dir.join(folder), folder, &mut files)?;
        }
    }
    if files.len() >= limits.files {
        return Err(BackupError::TooLarge);
    }
    let mut total = 0u64;
    for (_, path) in &files {
        total = total.saturating_add(fs::metadata(path).map_err(export_failed)?.len());
    }
    if total > limits.bytes {
        return Err(BackupError::TooLarge);
    }
    let cache = data_dir.join(paths::CACHE);
    // The backup file is at most about as large as what it holds.
    room(total, (limits.free_space)(&cache))?;
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut file = tempfile::Builder::new()
        .prefix(TEMP_PREFIX)
        .tempfile_in(&cache)
        .map_err(export_failed)?;
    let mut output = LimitedWriter {
        file: file.as_file_mut(),
        remaining: MAX_ARCHIVE_BYTES,
        exceeded: false,
    };
    let result = (|| {
        let mut zip = ZipWriter::new_stream(&mut output);
        let mut chunk = [0; 32768];
        let mut expanded = 0;
        for (name, path) in files {
            let mut source = fs::File::open(path).map_err(export_failed)?;
            let len = source.metadata().map_err(export_failed)?.len();
            if len > limits.bytes - expanded {
                return Err(BackupError::TooLarge);
            }
            // Zip64 for a file of 4 GiB or more; one that grows past that while it is read fails the export.
            zip.start_file(
                name.as_str(),
                options.large_file(len >= u64::from(u32::MAX)),
            )
            .map_err(export_failed)?;
            let mut size = 0;
            let mut hash = Sha256::new();
            loop {
                let n = source.read(&mut chunk).map_err(export_failed)?;
                if n == 0 {
                    break;
                }
                expanded += n as u64;
                if expanded > limits.bytes {
                    return Err(BackupError::TooLarge);
                }
                size += n as u64;
                hash.update(&chunk[..n]);
                zip.write_all(&chunk[..n]).map_err(export_failed)?;
            }
            manifest.files.push(FileEntry {
                path: name,
                size,
                sha256: hex(&hash.finalize()),
            });
        }
        zip.start_file(MANIFEST, options).map_err(export_failed)?;
        let text = serde_json::to_vec_pretty(&manifest).map_err(export_failed)?;
        if text.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(BackupError::TooLarge);
        }
        zip.write_all(&text).map_err(export_failed)?;
        zip.finish().map_err(export_failed)?;
        Ok(())
    })();
    if output.exceeded {
        return Err(BackupError::TooLarge);
    }
    result?;
    file.rewind().map_err(export_failed)?;
    Ok(file)
}

pub(super) struct LimitedWriter<'a> {
    pub(super) file: &'a mut fs::File,
    pub(super) remaining: u64,
    pub(super) exceeded: bool,
}

impl Write for LimitedWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            self.exceeded = true;
            return Err(io::Error::other("backup size limit reached"));
        }
        let written = self.file.write(bytes)?;
        self.remaining -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
pub(super) async fn export(data_dir: &Path, app_version: &str) -> Result<Vec<u8>, BackupError> {
    export_of(data_dir, app_version, &super::BOTH).await
}

#[cfg(test)]
pub(super) async fn export_of(
    data_dir: &Path,
    app_version: &str,
    contents: &[Content],
) -> Result<Vec<u8>, BackupError> {
    let mut bytes = Vec::new();
    export_file(data_dir, app_version, contents, Limits::REAL)
        .await?
        .read_to_end(&mut bytes)
        .map_err(export_failed)?;
    Ok(bytes)
}

/// Whether `path` is a regular file itself, not a symbolic link (or junction) to one.
pub(super) fn is_plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// A manual export refuses settings a restore would refuse; the backup made before a restore does not, so a restore
/// can still replace settings that no longer read.
pub(super) fn check_settings(data_dir: &Path) -> Result<(), BackupError> {
    let path = data_dir.join(SETTINGS);
    if !is_plain_file(&path) {
        return Ok(());
    }
    let text = fs::read(&path).map_err(export_failed)?;
    serde_json::from_slice::<toolkit_core::settings::Settings>(&text)
        .map_err(|e| export_failed(format!("{SETTINGS} cannot be read: {e}")))?;
    Ok(())
}

/// A manual export refuses a picture a restore would refuse (see [`image_cap`]); the backup made before a restore
/// does not, so a restore can still replace data that holds one.
pub(super) fn check_images(data_dir: &Path) -> Result<(), BackupError> {
    let mut files = Vec::new();
    for folder in [paths::CREDITS, paths::MIC_AVATAR] {
        collect(&data_dir.join(folder), folder, &mut files)?;
    }
    for (name, path) in files {
        if let Some(cap) = image_cap(&name)
            && fs::metadata(path).map_err(export_failed)?.len() > cap
        {
            return Err(BackupError::ImageTooLarge);
        }
    }
    Ok(())
}

/// Every regular file under `dir`, named `<prefix>/<relative path>`. Symbolic links and junctions are skipped, `dir`
/// itself too: they may point outside the data folder.
pub(super) fn collect(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), BackupError> {
    if dir.is_symlink() {
        return Ok(());
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(export_failed(e)),
    };
    for entry in entries {
        let entry = entry.map_err(export_failed)?;
        // Does not follow links.
        let kind = entry.file_type().map_err(export_failed)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|n| export_failed(format!("file name is not Unicode: {n:?}")))?;
        let path = format!("{prefix}/{name}");
        if kind.is_dir() {
            collect(&entry.path(), &path, out)?;
        } else if kind.is_file() {
            // A name a restore would refuse would make a backup that never restores.
            if !allowed_path(&path) {
                return Err(export_failed(format!("unsupported file name: {path}")));
            }
            if out.len() >= MAX_ENTRIES - 1 {
                return Err(BackupError::TooLarge);
            }
            out.push((path, entry.path()));
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
