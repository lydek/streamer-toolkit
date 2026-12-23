use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    io::{Cursor, Read, Write},
    sync::atomic::{AtomicBool, Ordering},
};

use axum::{body::Body, http::Request};
use tower::ServiceExt;
use zip::{ZipWriter, write::SimpleFileOptions};

use super::{apply::*, export::*, validate::*, *};

/// Stages a backup given as bytes, through a file as an upload does.
async fn stage_bytes(dir: &Path, bytes: Vec<u8>) -> Result<RestorePreview, BackupError> {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), bytes).unwrap();
    stage(dir, file.path()).await
}

/// Confirms the restore the way the admin UI does, naming the staging it previewed.
async fn confirm(state: Arc<BackupState>, staging_id: &str) -> Response {
    confirm_restore(
        State(state),
        Json(ConfirmRestore {
            staging_id: staging_id.into(),
        }),
    )
    .await
}

#[test]
fn output_limit_rejects_writes_before_the_file_grows() {
    let mut file = tempfile::tempfile().unwrap();
    let mut limited = LimitedWriter {
        file: &mut file,
        remaining: 4,
        exceeded: false,
    };
    limited.write_all(b"1234").unwrap();
    assert!(limited.write_all(b"5").is_err());
    assert!(limited.exceeded);
    assert_eq!(file.metadata().unwrap().len(), 4);
}

#[test]
fn a_confirmed_restore_is_pending_until_applied() {
    let dir = temp_dir("pending");
    assert!(!restore_pending(&dir));
    fs::write(dir.join(PENDING), b"id").unwrap();
    assert!(restore_pending(&dir));
    fs::write(dir.join(DONE), b"").unwrap();
    assert!(!restore_pending(&dir), "only leftovers to remove");
}

/// A data folder that is deleted when dropped.
pub(super) struct TestDir(tempfile::TempDir);

impl std::ops::Deref for TestDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        self.0.path()
    }
}

impl AsRef<Path> for TestDir {
    fn as_ref(&self) -> &Path {
        self.0.path()
    }
}

pub(super) fn temp_dir(_name: &str) -> TestDir {
    TestDir(tempfile::tempdir().unwrap())
}

/// A data folder with something in every place a backup takes or must leave out.
pub(super) async fn sample_folder(name: &str) -> (TestDir, SqlitePool) {
    let dir = temp_dir(name);
    toolkit_core::settings::update(&dir, |s| {
        s.twitch_client_id = "clientid123".into();
        s.chat_template = "custom".into();
    })
    .unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("templates/chat/template.html", "<div data-chat-list></div>");
    write(
        "sounds/0190a1b2-0000-7000-8000-000000000001.mp3",
        "ID3 sound",
    );
    write(
        "music/0190a1b2-0000-7000-8000-000000000002.ogg",
        "OggS music",
    );
    write(
        "media/0190a1b2-0000-7000-8000-000000000003.gif",
        "GIF89a media",
    );
    write(
        "checkin/0190a1b2-0000-7000-8000-000000000004.png",
        "PNG card",
    );
    write(
        "credits/0190a1b2-0000-7000-8000-000000000005.jpg",
        "JPG background",
    );
    write(
        "mic-avatar/0190a1b2-0000-7000-8000-000000000006.gif",
        "GIF avatar",
    );
    write("logs/streamer-toolkit.2026-11-17.log", "log line");
    write("cache/thing", "cached");
    write("WebView2/Default/Cookies", "cookies");
    write("instance-id", "0123456789abcdef0123456789abcdef");
    write("paired-devices.json", r#"{"devices":[]}"#);
    write("backups/toolkit-old.db", "old backup");
    let pool = db::open(&dir).await.unwrap();
    for (id, name) in [("r1", "觀眾一"), ("r2", "viewer2")] {
        sqlx::query(
            "INSERT INTO redemption_records (id, twitch_redemption_id, user_id, user_login, user_name, \
             reward_id, reward_title, reward_cost, user_input, status, redeemed_at, updated_at) \
             VALUES (?, ?, 'u', 'login', ?, 'reward', 'title', 100, '', 'unfulfilled', \
             '2026-11-17T00:00:00Z', '2026-11-17T00:00:00Z')",
        )
        .bind(id)
        .bind(format!("twitch-{id}"))
        .bind(name)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO activity_events (id, twitch_message_id, kind, user_name, occurred_at)              VALUES ('a1', 'm1', 'follow', '觀眾一', '2026-11-17T00:00:00.000000Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    (dir, pool)
}

fn entries(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut file = zip.by_index(i).unwrap();
            let mut content = Vec::new();
            file.read_to_end(&mut content).unwrap();
            (file.name().unwrap().into_owned(), content)
        })
        .collect()
}

#[tokio::test]
async fn export_takes_settings_database_templates_sounds_music_media_and_card_images_only() {
    let (dir, pool) = sample_folder("export").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    let entries = entries(&bytes);
    let mut names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "checkin/0190a1b2-0000-7000-8000-000000000004.png",
            "credits/0190a1b2-0000-7000-8000-000000000005.jpg",
            MANIFEST,
            "media/0190a1b2-0000-7000-8000-000000000003.gif",
            "mic-avatar/0190a1b2-0000-7000-8000-000000000006.gif",
            "music/0190a1b2-0000-7000-8000-000000000002.ogg",
            SETTINGS,
            "sounds/0190a1b2-0000-7000-8000-000000000001.mp3",
            "templates/chat/template.html",
            db::DB_FILE,
        ]
    );

    let (_, text) = entries.iter().find(|(n, _)| n == MANIFEST).unwrap();
    let manifest: Manifest = serde_json::from_slice(text).unwrap();
    assert_eq!(
        (manifest.format.as_str(), manifest.format_version),
        (FORMAT, 1)
    );
    assert_eq!(manifest.app_version, "1.2.3");
    assert!(manifest.schema_version > 0);
    assert_eq!(
        (manifest.records.redemptions, manifest.records.checkins),
        (2, 0)
    );
    assert_eq!(manifest.files.len(), 9);
    for file in &manifest.files {
        let (_, content) = entries.iter().find(|(n, _)| *n == file.path).unwrap();
        assert_eq!(file.size, content.len() as u64);
        assert_eq!(file.sha256, sha256(content));
    }
    // The snapshot is a database of its own and leaves nothing behind in cache/.
    let cache: Vec<_> = std::fs::read_dir(dir.join("cache")).unwrap().collect();
    assert_eq!(cache.len(), 1, "only the sample file");
    pool.close().await;
}

#[tokio::test]
async fn export_holds_no_credentials() {
    let (dir, pool) = sample_folder("secrets").await;
    // A paired console device: its session hash stays out of backups (AGENTS.md).
    let device_hash = "feedface".repeat(8);
    fs::write(
        dir.join("paired-devices.json"),
        serde_json::json!({ "devices": [{
            "id": "d1", "name": "OBS", "createdAt": "2026-11-17T00:00:00Z",
            "lastUsedAt": "2026-11-17T00:00:00Z", "hash": device_hash,
        }] })
        .to_string(),
    )
    .unwrap();
    // What the Credential Manager holds for this folder (docs/architecture.md): never in the data folder.
    let secrets = [
        "access_token",
        "refresh_token",
        "0123456789abcdef0123456789abcdef",
        &device_hash,
    ];
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    for (name, content) in entries(&bytes) {
        let text = String::from_utf8_lossy(&content).to_lowercase();
        for secret in secrets {
            assert!(!text.contains(secret), "{name} contains {secret}");
        }
        assert!(!text.contains("password"), "{name} mentions a password");
    }
    pool.close().await;
}

#[tokio::test]
async fn the_exported_database_has_no_secret_like_columns() {
    // Columns reviewed and known to hold no secret; empty today.
    const ALLOWED: [&str; 0] = [];
    let (dir, pool) = sample_folder("secret-columns").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    pool.close().await;
    let (_, db) = entries(&bytes)
        .into_iter()
        .find(|(n, _)| n == db::DB_FILE)
        .unwrap();
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), db).unwrap();
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(file.path())
        .read_only(true);
    let mut conn = <sqlx::SqliteConnection as sqlx::Connection>::connect_with(&options)
        .await
        .unwrap();
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT m.name, p.name FROM sqlite_master m JOIN pragma_table_info(m.name) p WHERE m.type = 'table'",
    )
    .fetch_all(&mut conn)
    .await
    .unwrap();
    assert!(
        columns.len() > 50,
        "every table is listed: {}",
        columns.len()
    );
    let suspicious: Vec<String> = columns
        .iter()
        .filter(|(_, column)| {
            let column = column.to_lowercase();
            ["token", "secret", "password", "hash", "cookie"]
                .iter()
                .any(|word| column.contains(word))
        })
        .map(|(table, column)| format!("{table}.{column}"))
        .filter(|c| !ALLOWED.contains(&c.as_str()))
        .collect();
    assert!(suspicious.is_empty(), "secret-like columns: {suspicious:?}");
}

#[test]
fn only_plain_paths_in_known_places_are_allowed() {
    for ok in [
        "settings.json",
        "toolkit.db",
        "templates/chat/style.css",
        "sounds/a.mp3",
        "music/a.ogg",
        "media/a.gif",
        "checkin/a.png",
        "templates/chat/圖片/貓.png",
    ] {
        assert!(allowed_path(ok), "{ok}");
    }
    for bad in [
        "",
        "/settings.json",
        "C:/Windows/x",
        "../settings.json",
        "templates/../../x",
        "templates/./x",
        "templates//x",
        "templates",
        "sounds/",
        "music/",
        "media/",
        "templates\\x",
        "logs/a.log",
        "instance-id",
        "paired-devices.json",
        "settings.json/x",
        "templates/CON",
        "templates/nul.txt",
        "templates/x.",
        "templates/x ",
        "templates/a:b",
        "templates/a\u{0}b",
    ] {
        assert!(!allowed_path(bad), "{bad:?}");
    }
}

/// What a restore must bring back: settings, templates, sounds, music and media, and database rows.
#[derive(Debug, PartialEq)]
struct FolderState {
    settings: Vec<u8>,
    files: Vec<(String, Vec<u8>)>,
    rows: Vec<(String, String)>,
    activity: Vec<String>,
}

async fn state_of(dir: &Path) -> FolderState {
    let mut paths = Vec::new();
    for folder in FOLDERS {
        collect(&dir.join(folder), folder, &mut paths).unwrap();
    }
    let mut files: Vec<_> = paths
        .into_iter()
        .map(|(name, path)| (name, fs::read(path).unwrap()))
        .collect();
    files.sort();
    let pool = db::open_file(&dir.join(db::DB_FILE)).await.unwrap();
    let rows = sqlx::query_as("SELECT id, user_name FROM redemption_records ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    let activity = sqlx::query_scalar("SELECT twitch_message_id FROM activity_events ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    pool.close().await;
    FolderState {
        settings: fs::read(dir.join(SETTINGS)).unwrap_or_default(),
        files,
        rows,
        activity,
    }
}

fn leftovers(dir: &Path) -> Vec<&'static str> {
    [STAGING_DIR, PENDING, DONE, PREVIOUS_DIR]
        .into_iter()
        .filter(|l| dir.join(l).exists())
        .collect()
}

fn backup_state(
    dir: &Path,
    pool: SqlitePool,
    restarted: Arc<AtomicBool>,
    free_space: fn(&Path) -> Option<u64>,
) -> BackupState {
    BackupState {
        db: pool,
        data_dir: dir.to_owned(),
        app_version: "1.2.3".into(),
        restart: Arc::new(move || restarted.store(true, Ordering::SeqCst)),
        lock: Default::default(),
        upload: Default::default(),
        free_space,
    }
}

fn test_state(dir: &Path, pool: SqlitePool, restarted: Arc<AtomicBool>) -> Arc<BackupState> {
    Arc::new(backup_state(dir, pool, restarted, |_| None))
}

fn repack(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in entries {
        zip.start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The backup with its manifest changed as JSON.
fn with_manifest(bytes: &[u8], edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let mut entries = entries(bytes);
    let (_, text) = entries.iter_mut().find(|(n, _)| n == MANIFEST).unwrap();
    let mut manifest: serde_json::Value = serde_json::from_slice(text).unwrap();
    edit(&mut manifest);
    *text = serde_json::to_vec(&manifest).unwrap();
    repack(&entries)
}

/// The backup with one file renamed and replaced, its manifest entry matching: only other checks can catch it.
fn with_file(bytes: &[u8], path: &str, new_path: &str, content: &[u8]) -> Vec<u8> {
    let mut entries = entries(bytes);
    let entry = entries.iter_mut().find(|(n, _)| n == path).unwrap();
    *entry = (new_path.to_owned(), content.to_vec());
    let renamed = repack(&entries);
    with_manifest(&renamed, |m| {
        let files = m["files"].as_array_mut().unwrap();
        let file = files.iter_mut().find(|f| f["path"] == path).unwrap();
        file["path"] = new_path.into();
        file["size"] = content.len().into();
        file["sha256"] = sha256(content).into();
    })
}

#[tokio::test]
async fn export_then_restore_brings_back_the_same_settings_and_rows() {
    let (dir, pool) = sample_folder("round-trip").await;
    let exported = export(&pool, &dir, "1.2.3").await.unwrap();
    let before = state_of(&dir).await;
    // Everything changes after the export.
    toolkit_core::settings::update(&dir, |s| s.twitch_client_id = "changed".into()).unwrap();
    sqlx::query("DELETE FROM redemption_records WHERE id = 'r1'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM activity_events")
        .execute(&pool)
        .await
        .unwrap();
    fs::remove_dir_all(dir.join("templates")).unwrap();
    fs::write(dir.join("sounds/new.mp3"), "new").unwrap();
    fs::remove_dir_all(dir.join("music")).unwrap();
    fs::remove_dir_all(dir.join("media")).unwrap();
    fs::remove_dir_all(dir.join("checkin")).unwrap();
    let changed = state_of(&dir).await;
    assert_ne!(changed, before);

    let preview = stage_bytes(&dir, exported).await.unwrap();
    assert_eq!(preview.app_version, "1.2.3");
    assert_eq!(
        (
            preview.redemptions,
            preview.checkins,
            preview.templates,
            preview.sounds,
            preview.music,
            preview.media
        ),
        (2, 0, 1, 1, 1, 1)
    );
    assert_eq!(
        state_of(&dir).await,
        changed,
        "staging changes nothing in use"
    );
    let restarted = Arc::new(AtomicBool::new(false));
    let state = test_state(&dir, pool.clone(), restarted.clone());
    assert_eq!(
        confirm(state, &preview.staging_id).await.status(),
        StatusCode::ACCEPTED
    );
    // The restart follows the answer after a short delay: wait for it, up to a deadline.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !restarted.load(Ordering::SeqCst) && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(restarted.load(Ordering::SeqCst), "the app restarts");
    assert_eq!(
        state_of(&dir).await,
        changed,
        "nothing changes before the restart"
    );
    pool.close().await;

    // The next start.
    assert!(apply_pending(&dir, "1.2.4").await.unwrap());
    assert_eq!(state_of(&dir).await, before);
    assert_eq!(
        fs::read_to_string(dir.join("instance-id")).unwrap(),
        "0123456789abcdef0123456789abcdef",
        "credentials stay keyed by this folder"
    );
    assert!(dir.join("logs/streamer-toolkit.2026-11-17.log").exists());
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
    assert!(!apply_pending(&dir, "1.2.4").await.unwrap(), "applied once");

    // The data from before the restore was backed up to backups/, and restores too.
    let [saved] = fs::read_dir(dir.join(db::BACKUP_DIR))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("before-restore-"))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert!(saved.to_string_lossy().ends_with(".stbackup"));
    stage_bytes(&dir, fs::read(saved).unwrap()).await.unwrap();
    fs::write(dir.join(PENDING), "confirmed").unwrap();
    assert!(apply_pending(&dir, "1.2.4").await.unwrap());
    assert_eq!(state_of(&dir).await, changed);
}

#[tokio::test]
async fn damaged_or_foreign_files_are_refused_and_nothing_changes() {
    let (dir, pool) = sample_folder("refused").await;
    let good = export(&pool, &dir, "1.2.3").await.unwrap();
    let data_only = export_of(&pool, &dir, "1.2.3", &[Content::Data])
        .await
        .unwrap();
    let before = state_of(&dir).await;
    let template = "templates/chat/template.html";
    let mut entries = entries(&good);
    let tampered = {
        let mut e = entries.clone();
        e.iter_mut().find(|(n, _)| n == template).unwrap().1 = b"<b>changed</b>".to_vec();
        repack(&e)
    };
    // The same size and a valid CRC: only the hash can tell.
    let same_size = {
        let mut e = entries.clone();
        let body = &mut e.iter_mut().find(|(n, _)| n == template).unwrap().1;
        let changed = b"<div data-chat-lisT></div>".to_vec();
        assert_eq!(changed.len(), body.len());
        *body = changed;
        repack(&e)
    };
    // Database files listed with their own size and hash, so the archive checks pass.
    let db_file = &entries.iter().find(|(n, _)| n == db::DB_FILE).unwrap().1;
    let page = usize::from(u16::from_be_bytes([db_file[16], db_file[17]]));
    let damaged_db = {
        // A table the migration check never reads, so only the integrity check can find it.
        let file = tempfile::NamedTempFile::new().unwrap();
        fs::write(file.path(), db_file).unwrap();
        let staged = db::open_file(file.path()).await.unwrap();
        let root: i64 = sqlx::query_scalar(
            "SELECT rootpage FROM sqlite_master WHERE name = 'redemption_records'",
        )
        .fetch_one(&staged)
        .await
        .unwrap();
        staged.close().await;
        let mut db = db_file.clone();
        let at = (usize::try_from(root).unwrap() - 1) * page;
        db[at..at + 8].fill(0xff);
        with_file(&good, db::DB_FILE, db::DB_FILE, &db)
    };
    let truncated_db = with_file(
        &good,
        db::DB_FILE,
        db::DB_FILE,
        &db_file[..db_file.len() - page],
    );
    let unlisted = {
        let mut e = entries.clone();
        e.push(("sounds/unlisted.mp3".into(), b"x".to_vec()));
        repack(&e)
    };
    let no_manifest = repack(&entries[..entries.len() - 1]);
    // A second template listed in the manifest too, differing only in case.
    let other_case = {
        let mut e = entries.clone();
        let content = b"<b>x</b>".to_vec();
        e.push(("templates/chat/Template.html".into(), content.clone()));
        with_manifest(&repack(&e), |m| {
            m["files"].as_array_mut().unwrap().push(serde_json::json!({
                "path": "templates/chat/Template.html",
                "size": content.len(),
                "sha256": sha256(&content),
            }))
        })
    };
    // The very same name twice: `ZipWriter` refuses to write it, so rename one afterwards.
    let same_name = {
        let mut e = entries.clone();
        e.push(("templates/chat/template.htmX".into(), b"x".to_vec()));
        let mut zip = repack(&e);
        while let Some(at) = zip.windows(13).position(|w| w == b"template.htmX") {
            zip[at..at + 13].copy_from_slice(b"template.html");
        }
        zip
    };
    entries.extend((0..MAX_ENTRIES).map(|i| (format!("sounds/{i}.mp3"), Vec::new())));
    let too_many = repack(&entries);
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("not a zip", b"not a backup".to_vec(), "backup.invalid"),
        ("tampered", tampered, "backup.invalid"),
        ("tampered, same size", same_size, "backup.invalid"),
        (
            "longer than listed",
            // The manifest lists only the start of the file, its size and hash matching.
            with_manifest(&good, |m| {
                let files = m["files"].as_array_mut().unwrap();
                let file = files.iter_mut().find(|f| f["path"] == template).unwrap();
                file["size"] = 5.into();
                file["sha256"] = sha256(b"<div ").into();
            }),
            "backup.invalid",
        ),
        (
            "a byte longer than listed",
            // The hash matches the whole file: only the size comparison can tell.
            with_manifest(&good, |m| {
                let files = m["files"].as_array_mut().unwrap();
                let file = files.iter_mut().find(|f| f["path"] == template).unwrap();
                file["size"] = (file["size"].as_u64().unwrap() - 1).into();
            }),
            "backup.invalid",
        ),
        ("damaged database pages", damaged_db, "backup.invalid"),
        ("truncated database", truncated_db, "backup.invalid"),
        ("unlisted file", unlisted, "backup.invalid"),
        ("no manifest", no_manifest, "backup.invalid"),
        (
            "names differing in case",
            other_case,
            "backup.duplicate_name",
        ),
        ("the same name twice", same_name, "backup.duplicate_name"),
        ("too many files", too_many, "backup.too_large"),
        (
            "zip slip",
            with_file(&good, template, "templates/../../evil.html", b"x"),
            "backup.invalid",
        ),
        (
            "absolute path",
            with_file(&good, template, "C:/evil.html", b"x"),
            "backup.invalid",
        ),
        (
            "not a data folder file",
            with_file(&good, template, "instance-id", b"x"),
            "backup.invalid",
        ),
        (
            "unreadable settings",
            with_file(&good, SETTINGS, SETTINGS, br#"{"port":"x"}"#),
            "backup.invalid",
        ),
        (
            "another format",
            with_manifest(&good, |m| m["format"] = "zip".into()),
            "backup.invalid",
        ),
        (
            "expands too far",
            with_manifest(&good, |m| m["files"][0]["size"] = (21u64 << 30).into()),
            "backup.too_large",
        ),
        (
            "newer format",
            with_manifest(&good, |m| m["format_version"] = 3.into()),
            "backup.newer_version",
        ),
        (
            "format 1 with one kind",
            with_manifest(&good, |m| m["contents"] = serde_json::json!(["data"])),
            "backup.invalid",
        ),
        (
            // Valid in every other way: only its data, listed as format 1.
            "format 1 with one kind, holding only it",
            with_manifest(&data_only, |m| m["format_version"] = 1.into()),
            "backup.invalid",
        ),
        (
            "a kind listed twice",
            with_manifest(&good, |m| {
                m["format_version"] = 2.into();
                m["contents"] = serde_json::json!(["data", "media", "data"]);
            }),
            "backup.invalid",
        ),
        (
            "no kinds",
            with_manifest(&good, |m| {
                m["format_version"] = 2.into();
                m["contents"] = serde_json::json!([]);
            }),
            "backup.invalid",
        ),
        (
            "data only, holding media",
            with_manifest(&good, |m| {
                m["format_version"] = 2.into();
                m["contents"] = serde_json::json!(["data"]);
            }),
            "backup.invalid",
        ),
        (
            "media only, holding the database",
            with_manifest(&good, |m| {
                m["format_version"] = 2.into();
                m["contents"] = serde_json::json!(["media"]);
            }),
            "backup.invalid",
        ),
        (
            "newer schema",
            with_manifest(&good, |m| {
                m["schema_version"] = (db::latest_version() + 1).into()
            }),
            "backup.newer_version",
        ),
    ];
    for (label, bytes, code) in cases {
        let e = stage_bytes(&dir, bytes)
            .await
            .err()
            .unwrap_or_else(|| panic!("{label} accepted"));
        assert_eq!(e.to_string(), code, "{label}");
        assert!(leftovers(&dir).is_empty(), "{label}: {:?}", leftovers(&dir));
        assert_eq!(state_of(&dir).await, before, "{label}");
    }
    // Nothing staged: there is nothing to confirm.
    let state = test_state(&dir, pool.clone(), Arc::default());
    assert_eq!(confirm(state, "x").await.status(), StatusCode::CONFLICT);
    pool.close().await;
}

#[tokio::test]
async fn confirming_a_backup_staged_since_the_preview_restores_nothing() {
    let (dir, pool) = sample_folder("staging-changed").await;
    let a = export(&pool, &dir, "1.2.3").await.unwrap();
    let b = export_of(&pool, &dir, "1.2.3", &[Content::Media])
        .await
        .unwrap();
    let previewed = stage_bytes(&dir, a).await.unwrap();
    // Another tab uploads and checks a second backup.
    let other = stage_bytes(&dir, b).await.unwrap();
    assert_ne!(previewed.staging_id, other.staging_id);
    let restarted = Arc::new(AtomicBool::new(false));
    let state = test_state(&dir, pool.clone(), restarted.clone());
    let response = confirm(state.clone(), &previewed.staging_id).await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"],
        "backup.staging_changed"
    );
    assert!(!dir.join(PENDING).exists(), "nothing is confirmed");
    assert!(!restarted.load(Ordering::SeqCst));
    // The one now staged still confirms.
    assert_eq!(
        confirm(state, &other.staging_id).await.status(),
        StatusCode::ACCEPTED
    );
    pool.close().await;
}

#[tokio::test]
async fn nothing_replaces_the_staged_backup_once_a_restore_is_confirmed() {
    let (dir, pool) = sample_folder("pending-then-upload").await;
    let a = export(&pool, &dir, "1.2.3").await.unwrap();
    let b = export_of(&pool, &dir, "1.2.3", &[Content::Media])
        .await
        .unwrap();
    let previewed = stage_bytes(&dir, a).await.unwrap();
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    let confirmed = serde_json::json!({ "staging_id": previewed.staging_id }).to_string();
    // Left by an earlier restore.
    fs::write(dir.join(DONE), "").unwrap();
    let (status, _) = send(
        &app,
        "POST",
        "/api/admin/backup/restore",
        Body::from(confirmed),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert!(
        !dir.join(DONE).exists(),
        "it would pass this restore off as finished"
    );
    let staged_id = fs::read_to_string(dir.join(STAGING_DIR).join(STAGING_ID)).unwrap();

    // Another upload finishes while the app waits to restart.
    let (_, started) = send(
        &app,
        "POST",
        "/api/admin/backup/restore/upload",
        Body::from(format!(r#"{{"size":{}}}"#, b.len())),
    )
    .await;
    let id = started["id"].as_str().unwrap().to_owned();
    send(
        &app,
        "PUT",
        &format!("/api/admin/backup/restore/upload/{id}?offset=0"),
        Body::from(b),
    )
    .await;
    let (status, body) = send(
        &app,
        "POST",
        &format!("/api/admin/backup/restore/upload/{id}/check"),
        Body::empty(),
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("backup.restore_pending"))
    );
    assert_eq!(
        fs::read_to_string(dir.join(STAGING_DIR).join(STAGING_ID)).unwrap(),
        staged_id,
        "the confirmed backup stays staged"
    );
    assert_eq!(uploads(&dir), 0);
    pool.close().await;
}

#[tokio::test]
async fn a_restored_picture_above_the_upload_cap_is_refused_before_anything_is_staged() {
    let background_cap = crate::credits::backgrounds::MAX_BYTES;
    let avatar_cap = crate::mic_avatar::MAX_BYTES;
    for (path, cap) in [
        (
            "credits/0190a1b2-0000-7000-8000-0000000000f1.png",
            background_cap,
        ),
        (
            "mic-avatar/0190a1b2-0000-7000-8000-0000000000f2.gif",
            avatar_cap,
        ),
    ] {
        let (dir, pool) = sample_folder("big-picture").await;
        let target = dir.join(path);
        // Exactly the cap restores.
        fs::write(&target, vec![0; cap]).unwrap();
        let exact = export(&pool, &dir, "1.2.3").await.unwrap();
        fs::write(&target, vec![0; cap + 1]).unwrap();
        let big = export(&pool, &dir, "1.2.3").await.unwrap();
        pool.close().await;

        stage_bytes(&dir, exact).await.unwrap();
        let e = stage_bytes(&dir, big).await.unwrap_err();
        assert!(matches!(e, BackupError::ImageTooLarge), "{path}: {e}");
        assert!(
            !dir.join(STAGING_DIR).exists(),
            "{path}: nothing stays staged"
        );
    }
}

#[tokio::test]
async fn a_manual_export_refuses_a_picture_a_restore_would_refuse_but_the_restore_backup_does_not()
{
    let (dir, pool) = sample_folder("export-big-picture").await;
    let cap = crate::credits::backgrounds::MAX_BYTES;
    fs::write(
        dir.join("credits/0190a1b2-0000-7000-8000-0000000000f1.png"),
        vec![0; cap + 1],
    )
    .unwrap();
    let before = cache_files(&dir);
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    for uri in ["/api/admin/backup", "/api/admin/backup?contents=media"] {
        let (status, body) = send(&app, "GET", uri, Body::empty()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        assert_eq!(body["code"], "backup.image_too_large", "{uri}");
    }
    assert_eq!(cache_files(&dir), before, "no backup file is left");
    // Data only holds no pictures.
    let (status, _) = send(
        &app,
        "GET",
        "/api/admin/backup?contents=data",
        Body::empty(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // What a restore saves first still goes through.
    export(&pool, &dir, "1.2.3").await.unwrap();
    pool.close().await;
}

#[tokio::test]
async fn a_database_from_a_newer_version_is_refused_even_if_the_manifest_hides_it() {
    let (dir, pool) = sample_folder("newer").await;
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
         VALUES (?, 'future', 1, x'00', 0)",
    )
    .bind(db::latest_version() + 1)
    .execute(&pool)
    .await
    .unwrap();
    let newer = export(&pool, &dir, "9.0.0").await.unwrap();
    let before = state_of(&dir).await;
    let e = stage_bytes(&dir, newer.clone()).await.unwrap_err();
    assert_eq!(e.to_string(), "backup.newer_version");
    let hidden = with_manifest(&newer, |m| m["schema_version"] = 1.into());
    let e = stage_bytes(&dir, hidden).await.unwrap_err();
    assert_eq!(e.to_string(), "backup.newer_version");
    assert!(leftovers(&dir).is_empty());
    assert_eq!(state_of(&dir).await, before);
    pool.close().await;
}

// An open file keeps Windows from moving its folder, which makes the swap fail half-way.
#[cfg(windows)]
#[tokio::test]
async fn a_restore_that_fails_half_way_puts_the_data_back() {
    let (dir, pool) = sample_folder("half-way").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    sqlx::query("DELETE FROM redemption_records")
        .execute(&pool)
        .await
        .unwrap();
    fs::write(dir.join("templates/chat/template.html"), "changed").unwrap();
    stage_bytes(&dir, bytes).await.unwrap();
    fs::write(dir.join(PENDING), "confirmed").unwrap();
    pool.close().await;
    let before = state_of(&dir).await;

    let held = fs::File::open(dir.join("sounds/0190a1b2-0000-7000-8000-000000000001.mp3")).unwrap();
    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    drop(held);
    assert!(matches!(e, BackupError::Restore(_)), "{e}");
    assert_eq!(state_of(&dir).await, before);
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

#[tokio::test]
async fn a_restore_cut_short_is_undone_on_the_next_start() {
    let dir = temp_dir("interrupted");
    // As a swap leaves the folder when the app ends after moving everything out and part of the backup in.
    let previous = dir.join(PREVIOUS_DIR);
    let id = "0190a1b2-0000-7000-8000-0000000000aa";
    fs::create_dir_all(previous.join("templates")).unwrap();
    fs::write(previous.join(CONTENTS), serde_json::to_vec(&BOTH).unwrap()).unwrap();
    fs::write(previous.join(RESTORE_ID), id).unwrap();
    fs::write(previous.join(SETTINGS), "old settings").unwrap();
    fs::write(previous.join(db::DB_FILE), "old db").unwrap();
    fs::write(previous.join("templates/old.css"), "old").unwrap();
    let moved = serde_json::to_vec(&[SETTINGS, db::DB_FILE, "templates"]).unwrap();
    fs::write(previous.join(MOVED), moved).unwrap();
    fs::write(dir.join(db::DB_FILE), "restored db").unwrap();
    fs::create_dir_all(dir.join("sounds")).unwrap();
    fs::write(dir.join("sounds/restored.mp3"), "restored").unwrap();
    fs::create_dir_all(dir.join(STAGING_DIR)).unwrap();
    fs::write(dir.join(PENDING), id).unwrap();

    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    assert!(matches!(e, BackupError::Interrupted), "{e}");
    assert_eq!(
        fs::read_to_string(dir.join(SETTINGS)).unwrap(),
        "old settings"
    );
    assert_eq!(fs::read_to_string(dir.join(db::DB_FILE)).unwrap(), "old db");
    assert!(dir.join("templates/old.css").exists());
    assert!(!dir.join("sounds").exists(), "came from the backup");
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

#[tokio::test]
async fn a_restore_previous_left_by_an_earlier_restore_is_never_put_back() {
    let (dir, pool) = sample_folder("stale-previous").await;
    let exported = export(&pool, &dir, "1.2.3").await.unwrap();
    let before = state_of(&dir).await;
    toolkit_core::settings::update(&dir, |s| s.twitch_client_id = "changed".into()).unwrap();
    let changed = state_of(&dir).await;
    // An earlier restore finished but could not remove its folder.
    let previous = dir.join(PREVIOUS_DIR);
    fs::create_dir_all(&previous).unwrap();
    fs::write(
        previous.join(RESTORE_ID),
        "0190a1b2-0000-7000-8000-0000000000aa",
    )
    .unwrap();
    fs::write(previous.join(MOVED), "").unwrap();
    fs::write(previous.join(SETTINGS), "stale settings").unwrap();
    let preview = stage_bytes(&dir, exported).await.unwrap();
    let state = test_state(&dir, pool.clone(), Arc::default());
    assert_eq!(
        confirm(state, &preview.staging_id).await.status(),
        StatusCode::ACCEPTED
    );
    pool.close().await;

    assert!(apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(
        state_of(&dir).await,
        before,
        "the confirmed backup, never the leftover"
    );
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
    // The data in use until then was backed up first.
    let [saved] = fs::read_dir(dir.join(db::BACKUP_DIR))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("before-restore-"))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    stage_bytes(&dir, fs::read(saved).unwrap()).await.unwrap();
    fs::write(dir.join(PENDING), "again").unwrap();
    assert!(apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(state_of(&dir).await, changed);
}

#[tokio::test]
async fn an_empty_restore_marker_neither_puts_a_leftover_back_nor_applies() {
    let (dir, pool) = sample_folder("empty-marker").await;
    let exported = export(&pool, &dir, "1.2.3").await.unwrap();
    toolkit_core::settings::update(&dir, |s| s.twitch_client_id = "changed".into()).unwrap();
    let current = state_of(&dir).await;
    // An earlier restore unlinked its ID but could not remove its folder; then the app ended while writing the next
    // restore's marker.
    let previous = dir.join(PREVIOUS_DIR);
    fs::create_dir_all(&previous).unwrap();
    fs::write(previous.join(MOVED), "").unwrap();
    fs::write(previous.join(SETTINGS), "stale settings").unwrap();
    stage_bytes(&dir, exported).await.unwrap();
    fs::write(dir.join(PENDING), "").unwrap();
    pool.close().await;

    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    assert!(matches!(e, BackupError::Restore(_)), "{e}");
    assert_eq!(
        state_of(&dir).await,
        current,
        "neither the leftover nor the staged backup"
    );
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

#[tokio::test]
async fn a_restored_database_whose_migration_fails_is_put_back_in_full() {
    let (dir, pool) = sample_folder("failing-migration").await;
    pool.close().await;
    let before = state_of(&dir).await;
    let staging = dir.join(STAGING_DIR);
    fs::create_dir_all(&staging).unwrap();
    let staged = SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new()
            .filename(staging.join(db::DB_FILE))
            .create_if_missing(true),
    )
    .await
    .unwrap();
    redemption::MIGRATOR.run(&staged).await.unwrap();
    // A later migration creates this table, so it fails.
    sqlx::query("CREATE TABLE checkin_viewers (id TEXT)")
        .execute(&staged)
        .await
        .unwrap();
    staged.close().await;
    fs::write(staging.join(MANIFEST), "{}").unwrap();
    fs::write(dir.join(PENDING), "r1").unwrap();

    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    assert!(matches!(e, BackupError::Restore(_)), "{e}");
    assert_eq!(state_of(&dir).await, before);
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

// A file held without delete sharing cannot be removed on Windows.
#[cfg(windows)]
#[tokio::test]
async fn a_marker_that_cannot_be_removed_is_reported_and_never_undoes_the_restore() {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    let (dir, pool) = sample_folder("marker-left").await;
    let exported = export(&pool, &dir, "1.2.3").await.unwrap();
    let before = state_of(&dir).await;
    toolkit_core::settings::update(&dir, |s| s.twitch_client_id = "changed".into()).unwrap();
    stage_bytes(&dir, exported).await.unwrap();
    fs::write(dir.join(PENDING), "r1").unwrap();
    pool.close().await;

    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(dir.join(PENDING))
        .unwrap();
    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    drop(held);
    assert!(matches!(e, BackupError::MarkerLeft(_)), "{e}");
    assert_eq!(state_of(&dir).await, before, "the restore went through");
    // The next start puts nothing back and applies nothing again.
    assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(state_of(&dir).await, before);
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

// Held without delete sharing, as another program does; reading still works.
#[cfg(windows)]
fn hold_files(files: &[PathBuf]) -> Vec<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    let open = |file| {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(file)
            .unwrap()
    };
    files.iter().map(open).collect()
}

// The app runs between the two starts: the second one must not undo the restore, or apply its emptied staging.
#[cfg(windows)]
#[tokio::test]
async fn what_is_stored_after_a_restore_whose_manifest_and_marker_cannot_be_removed_stays() {
    for contents in [vec![Content::Media], vec![Content::Data, Content::Media]] {
        let (dir, pool) = sample_folder("manifest-left").await;
        let bytes = export_of(&pool, &dir, "1.2.3", &contents).await.unwrap();
        change_everything(&dir, &pool).await;
        pool.close().await;
        stage_bytes(&dir, bytes).await.unwrap();
        fs::write(dir.join(PENDING), "r1").unwrap();
        let holding = hold_files(&[dir.join(PENDING), dir.join(STAGING_DIR).join(MANIFEST)]);
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        assert!(matches!(e, BackupError::MarkerLeft(_)), "{e}");
        assert!(dir.join("music").is_dir(), "the restore went through");
        toolkit_core::settings::update(&dir, |s| s.twitch_client_id = "later".into()).unwrap();
        fs::write(dir.join("sounds/later.mp3"), "later").unwrap();
        let later = state_of(&dir).await;

        // Still held: the same again.
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        assert!(matches!(e, BackupError::MarkerLeft(_)), "{e}");
        assert_eq!(state_of(&dir).await, later, "{contents:?}");
        drop(holding);
        assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
        assert_eq!(state_of(&dir).await, later, "{contents:?}");
        assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
    }
}

// Its restore ID could not be removed either, which without the note reads as a restore cut short.
#[tokio::test]
async fn the_leftovers_of_a_finished_restore_are_never_put_back() {
    let (dir, pool) = sample_folder("id-left").await;
    pool.close().await;
    let before = state_of(&dir).await;
    let previous = dir.join(PREVIOUS_DIR);
    swap(
        &dir,
        &dir.join(STAGING_DIR),
        &previous,
        "r1",
        &[Content::Media],
    )
    .unwrap();
    fs::rename(previous.join("sounds"), dir.join("sounds")).unwrap();
    let after = state_of(&dir).await;
    assert_ne!(after, before);
    fs::write(dir.join(PENDING), "r1").unwrap();
    fs::write(dir.join(DONE), "").unwrap();
    assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(state_of(&dir).await, after);
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

// Not one item moved, so there is nothing to put back: the staging, half removed, must not go in later.
#[cfg(windows)]
#[tokio::test]
async fn a_restore_that_failed_is_not_applied_later_when_its_files_cannot_be_removed() {
    let (dir, pool) = sample_folder("failed-files-left").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    change_everything(&dir, &pool).await;
    pool.close().await;
    stage_bytes(&dir, bytes).await.unwrap();
    fs::write(dir.join(PENDING), "r1").unwrap();
    let changed = state_of(&dir).await;
    let holding = hold_files(&[dir.join(PENDING), dir.join(STAGING_DIR).join(MANIFEST)]);
    let too_small = Limits {
        files: 0,
        ..Limits::REAL
    };
    let e = apply_pending_within(&dir, "1.2.3", too_small)
        .await
        .unwrap_err();
    assert!(matches!(e, BackupError::MarkerLeft(_)), "{e}");
    drop(holding);
    assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(state_of(&dir).await, changed);
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

// Its originals may be the only ones: they are kept in `backups/`, as without the note.
#[tokio::test]
async fn cleaning_up_after_a_finished_restore_keeps_the_originals_of_another() {
    let (dir, pool) = sample_folder("done-and-other").await;
    pool.close().await;
    let before = state_of(&dir).await;
    fs::write(dir.join(PENDING), "r2").unwrap();
    fs::write(dir.join(DONE), "").unwrap();
    fs::create_dir_all(dir.join(PREVIOUS_DIR)).unwrap();
    fs::write(dir.join(PREVIOUS_DIR).join(RESTORE_ID), "r1").unwrap();
    fs::write(dir.join(PREVIOUS_DIR).join(db::DB_FILE), "original").unwrap();
    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    let BackupError::Kept(kept) = e else {
        panic!("{e}");
    };
    assert_eq!(kept.parent(), Some(dir.join(db::BACKUP_DIR).as_path()));
    assert_eq!(fs::read(kept.join(db::DB_FILE)).unwrap(), b"original");
    assert_eq!(state_of(&dir).await, before);
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
    // Said once.
    assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
}

// Its folder is said only this once; the marker again on the next start.
#[cfg(windows)]
#[tokio::test]
async fn the_kept_originals_are_named_also_when_the_marker_cannot_be_removed() {
    // The note that the restore finished may be held as well.
    for held in [&[PENDING][..], &[PENDING, DONE]] {
        let (dir, pool) = sample_folder("kept-and-marker-left").await;
        pool.close().await;
        fs::write(dir.join(PENDING), "r2").unwrap();
        fs::write(dir.join(DONE), "").unwrap();
        fs::create_dir_all(dir.join(PREVIOUS_DIR)).unwrap();
        fs::write(dir.join(PREVIOUS_DIR).join(RESTORE_ID), "r1").unwrap();
        fs::write(dir.join(PREVIOUS_DIR).join(db::DB_FILE), "original").unwrap();
        let files: Vec<PathBuf> = held.iter().map(|f| dir.join(f)).collect();
        let holding = hold_files(&files);
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        let BackupError::Kept(kept) = e else {
            panic!("{held:?}: {e}");
        };
        assert_eq!(fs::read(kept.join(db::DB_FILE)).unwrap(), b"original");
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        assert!(matches!(e, BackupError::MarkerLeft(_)), "{held:?}: {e}");
        drop(holding);
        assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
        assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
    }
}

#[tokio::test]
async fn the_originals_of_another_restore_are_named_where_they_are_until_they_can_be_moved() {
    let (dir, pool) = sample_folder("done-and-other-stuck").await;
    pool.close().await;
    let previous = dir.join(PREVIOUS_DIR);
    fs::write(dir.join(PENDING), "r2").unwrap();
    fs::write(dir.join(DONE), "").unwrap();
    fs::create_dir_all(&previous).unwrap();
    fs::write(previous.join(RESTORE_ID), "r1").unwrap();
    fs::write(previous.join(db::DB_FILE), "original").unwrap();
    let backups = dir.join(db::BACKUP_DIR);
    let _ = fs::remove_dir_all(&backups);
    fs::write(&backups, "in the way").unwrap();
    for _ in 0..2 {
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        assert!(
            matches!(&e, BackupError::Kept(at) if *at == previous),
            "{e}"
        );
        assert_eq!(fs::read(previous.join(db::DB_FILE)).unwrap(), b"original");
        // The admin UI can stage a backup again.
        assert!(!dir.join(PENDING).exists() && !dir.join(DONE).exists());
    }
    fs::remove_file(&backups).unwrap();
    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    assert!(
        matches!(&e, BackupError::Kept(at) if at.parent() == Some(&backups)),
        "{e}"
    );
    assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

#[tokio::test]
async fn a_staged_backup_never_confirmed_is_dropped_on_start() {
    let (dir, pool) = sample_folder("unconfirmed").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    stage_bytes(&dir, bytes).await.unwrap();
    pool.close().await;
    let before = state_of(&dir).await;
    assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(state_of(&dir).await, before);
    assert!(leftovers(&dir).is_empty());
}

/// Sends one request to the backup routes; returns the status and the JSON body (`null` when empty).
async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Body,
) -> (StatusCode, serde_json::Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header("content-type", "application/json")
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

fn uploads(dir: &Path) -> usize {
    fs::read_dir(dir.join("cache"))
        .map(|d| {
            d.flatten()
                .filter(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .starts_with("restore-upload-")
                })
                .count()
        })
        .unwrap_or(0)
}

#[tokio::test]
async fn a_backup_uploaded_in_parts_is_checked_from_the_file_and_leaves_no_upload_behind() {
    let (dir, pool) = sample_folder("upload").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    let before = state_of(&dir).await;
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| {
        Some(u64::MAX)
    }));
    let size = bytes.len();
    let (status, started) = send(
        &app,
        "POST",
        "/api/admin/backup/restore/upload",
        Body::from(format!(r#"{{"size":{size}}}"#)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = started["id"].as_str().unwrap().to_owned();
    let part_uri = |offset: usize| format!("/api/admin/backup/restore/upload/{id}?offset={offset}");
    let check_uri = format!("/api/admin/backup/restore/upload/{id}/check");

    let half = size / 2;
    let (status, progress) = send(
        &app,
        "PUT",
        &part_uri(0),
        Body::from(bytes[..half].to_vec()),
    )
    .await;
    assert_eq!(
        (status, progress["received"].as_u64()),
        (StatusCode::OK, Some(half as u64))
    );
    // Not all of it yet: nothing is checked.
    let (status, body) = send(&app, "POST", &check_uri, Body::empty()).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("backup.upload_offset"))
    );
    // A part sent twice is refused, and says where the upload stands.
    let (status, body) = send(
        &app,
        "PUT",
        &part_uri(0),
        Body::from(bytes[..half].to_vec()),
    )
    .await;
    assert_eq!(
        (status, body["received"].as_u64()),
        (StatusCode::CONFLICT, Some(half as u64))
    );
    // Nothing past the size given at the start.
    let mut over = bytes[half..].to_vec();
    over.push(0);
    let (status, _) = send(&app, "PUT", &part_uri(half), Body::from(over)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = send(
        &app,
        "PUT",
        &part_uri(half),
        Body::from(bytes[half..].to_vec()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, preview) = send(&app, "POST", &check_uri, Body::empty()).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["redemptions"], 2);
    assert!(dir.join(STAGING_DIR).join(MANIFEST).is_file(), "staged");
    assert_eq!(uploads(&dir), 0, "the uploaded file is gone once checked");
    assert_eq!(state_of(&dir).await, before, "nothing in use changes");
    // Checked once: the upload is over.
    let (status, _) = send(&app, "POST", &check_uri, Body::empty()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    pool.close().await;
}

#[tokio::test]
async fn a_damaged_upload_is_refused_and_removed() {
    let (dir, pool) = sample_folder("upload-damaged").await;
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    let junk = b"not a backup".to_vec();
    let (_, started) = send(
        &app,
        "POST",
        "/api/admin/backup/restore/upload",
        Body::from(format!(r#"{{"size":{}}}"#, junk.len())),
    )
    .await;
    let id = started["id"].as_str().unwrap().to_owned();
    send(
        &app,
        "PUT",
        &format!("/api/admin/backup/restore/upload/{id}?offset=0"),
        Body::from(junk),
    )
    .await;
    let (status, body) = send(
        &app,
        "POST",
        &format!("/api/admin/backup/restore/upload/{id}/check"),
        Body::empty(),
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("backup.invalid"))
    );
    assert_eq!(uploads(&dir), 0);
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
    pool.close().await;
}

#[tokio::test]
async fn a_cancelled_replaced_or_cut_off_upload_leaves_nothing() {
    let (dir, pool) = sample_folder("upload-cancel").await;
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    let start = || {
        send(
            &app,
            "POST",
            "/api/admin/backup/restore/upload",
            Body::from(r#"{"size":10}"#),
        )
    };
    let (_, first) = start().await;
    let first = first["id"].as_str().unwrap().to_owned();
    send(
        &app,
        "PUT",
        &format!("/api/admin/backup/restore/upload/{first}?offset=0"),
        Body::from(vec![1; 4]),
    )
    .await;
    assert_eq!(uploads(&dir), 1);
    // Starting another drops the first.
    let (_, second) = start().await;
    let second = second["id"].as_str().unwrap().to_owned();
    assert_eq!(uploads(&dir), 1);
    let (status, body) = send(
        &app,
        "PUT",
        &format!("/api/admin/backup/restore/upload/{first}?offset=4"),
        Body::from(vec![1; 4]),
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("backup.upload_gone"))
    );
    // Cancelled.
    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/admin/backup/restore/upload/{second}"),
        Body::empty(),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(uploads(&dir), 0);
    // The app ended mid-way: the next start removes it.
    start().await;
    assert_eq!(uploads(&dir), 1);
    pool.close().await;
    assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(uploads(&dir), 0);
}

#[tokio::test]
async fn an_upload_without_room_or_above_the_cap_is_refused_before_anything_is_written() {
    let (dir, pool) = sample_folder("upload-room").await;
    // 1,000 bytes free: a 600-byte backup needs 1,200 (the upload, then its unpacked copy).
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| {
        Some(1000)
    }));
    let (status, body) = send(
        &app,
        "POST",
        "/api/admin/backup/restore/upload",
        Body::from(r#"{"size":600}"#),
    )
    .await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(
        body,
        serde_json::json!({ "code": "backup.no_space", "needed": 1200 })
    );
    assert_eq!(uploads(&dir), 0);
    let (status, _) = send(
        &app,
        "POST",
        "/api/admin/backup/restore/upload",
        Body::from(r#"{"size":400}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let too_big = format!(r#"{{"size":{}}}"#, MAX_ARCHIVE_BYTES + 1);
    let (status, body) = send(
        &app,
        "POST",
        "/api/admin/backup/restore/upload",
        Body::from(too_big),
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::PAYLOAD_TOO_LARGE, Some("backup.too_large"))
    );
    pool.close().await;
}

#[tokio::test]
async fn each_restore_cap_takes_a_backup_at_it_and_refuses_one_past_it() {
    let (dir, pool) = sample_folder("restore-caps").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    pool.close().await;
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), &bytes).unwrap();
    let all = entries(&bytes);
    let manifest: Manifest =
        serde_json::from_slice(&all.iter().find(|(n, _)| n == MANIFEST).unwrap().1).unwrap();
    let archive = bytes.len() as u64;
    let files = all.len();
    let expanded: u64 = manifest.files.iter().map(|f| f.size).sum();
    let manifest_bytes = all.iter().find(|(n, _)| n == MANIFEST).unwrap().1.len() as u64;
    let real = Limits::REAL;
    // Each cap set to exactly what this backup has, then to one less.
    let cases = [
        (
            "archive size",
            Limits {
                archive_bytes: archive,
                ..real
            },
            Limits {
                archive_bytes: archive - 1,
                ..real
            },
            "backup.too_large",
        ),
        (
            "entries",
            Limits { files, ..real },
            Limits {
                files: files - 1,
                ..real
            },
            "backup.too_large",
        ),
        (
            "unpacked size",
            Limits {
                bytes: expanded,
                ..real
            },
            Limits {
                bytes: expanded - 1,
                ..real
            },
            "backup.too_large",
        ),
        (
            "manifest size",
            Limits {
                manifest_bytes,
                ..real
            },
            Limits {
                manifest_bytes: manifest_bytes - 1,
                ..real
            },
            "backup.invalid",
        ),
    ];
    for (label, at, past, code) in cases {
        stage_within(&dir, file.path(), at)
            .await
            .unwrap_or_else(|e| panic!("{label} at the cap: {e}"));
        let e = stage_within(&dir, file.path(), past).await.unwrap_err();
        assert_eq!(e.to_string(), code, "{label}");
        assert!(leftovers(&dir).is_empty(), "{label}: {:?}", leftovers(&dir));
    }
    // One byte past the cap that is only a trailing space: refused for its size, not because it no longer parses.
    let padded = {
        let mut e = all.clone();
        e.iter_mut()
            .find(|(n, _)| n == MANIFEST)
            .unwrap()
            .1
            .push(b' ');
        repack(&e)
    };
    fs::write(file.path(), padded).unwrap();
    let limits = Limits {
        manifest_bytes,
        ..real
    };
    let e = stage_within(&dir, file.path(), limits).await.unwrap_err();
    assert_eq!(e.to_string(), "backup.invalid");
}

#[tokio::test]
async fn upload_sizes_and_parts_are_held_to_their_limits() {
    let (dir, pool) = sample_folder("upload-limits").await;
    // Free space unknown, so only the size cap can refuse a start.
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    let start = |size: u64| {
        let app = app.clone();
        async move {
            let body = Body::from(format!(r#"{{"size":{size}}}"#));
            send(&app, "POST", "/api/admin/backup/restore/upload", body).await
        }
    };
    let code = |(status, body): (StatusCode, serde_json::Value)| {
        (status, body["code"].as_str().map(str::to_owned))
    };
    assert_eq!(
        code(start(0).await),
        (StatusCode::BAD_REQUEST, Some("backup.invalid".into()))
    );
    assert_eq!(
        code(start(MAX_ARCHIVE_BYTES + 1).await),
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            Some("backup.too_large".into())
        )
    );
    let (status, _) = start(MAX_ARCHIVE_BYTES).await;
    assert_eq!(status, StatusCode::OK);

    // Room for one part at the cap and one above it, so only the part limit can refuse.
    let (_, body) = start(4 * upload::PART_MAX_BYTES as u64).await;
    let id = body["id"].as_str().unwrap().to_owned();
    let part = |offset: usize, len: usize| {
        let app = app.clone();
        let uri = format!("/api/admin/backup/restore/upload/{id}?offset={offset}");
        async move { send(&app, "PUT", &uri, Body::from(vec![0u8; len])).await }
    };
    let max = upload::PART_MAX_BYTES;
    assert_eq!(
        part(0, 0).await,
        (StatusCode::OK, serde_json::json!({ "received": 0 })),
        "an empty part is accepted and adds nothing"
    );
    assert_eq!(
        part(0, max).await,
        (StatusCode::OK, serde_json::json!({ "received": max }))
    );
    assert_eq!(
        code(part(max, max + 1).await),
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            Some("backup.too_large".into())
        )
    );
    // A body cut off on the way is not too large, only unreadable.
    let cut = Body::from_stream(futures_util::stream::once(async {
        Err::<axum::body::Bytes, _>(std::io::Error::other("cut off"))
    }));
    let uri = format!("/api/admin/backup/restore/upload/{id}?offset={max}");
    assert_eq!(
        code(send(&app, "PUT", &uri, cut).await),
        (StatusCode::BAD_REQUEST, Some("backup.invalid".into()))
    );
    pool.close().await;
}

#[test]
fn room_needs_the_bytes_free_and_lets_an_unknown_amount_through() {
    assert!(room(10, Some(10)).is_ok());
    assert!(matches!(room(11, Some(10)), Err(BackupError::NoSpace(11))));
    assert!(room(u64::MAX, None).is_ok());
}

/// The names in `cache/`, where an export writes its snapshot and its file until they are dropped.
fn cache_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir.join("cache"))
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[tokio::test]
async fn an_export_above_the_caps_or_without_room_is_refused_and_leaves_nothing() {
    let (dir, pool) = sample_folder("export-limits").await;
    // The manifest is one more entry than the files it lists.
    let files = manifest_of(&export(&pool, &dir, "1.2.3").await.unwrap())
        .files
        .len();
    let before = cache_files(&dir);
    let cases = [
        (
            "as many files as the cap",
            Limits {
                files,
                ..Limits::REAL
            },
            "backup.too_large",
        ),
        (
            "more bytes than the cap",
            Limits {
                bytes: 1,
                ..Limits::REAL
            },
            "backup.too_large",
        ),
        (
            "no room",
            Limits {
                free_space: |_| Some(0),
                ..Limits::REAL
            },
            "backup.no_space",
        ),
    ];
    for (label, limits, code) in cases {
        let e = export_file(&pool, &dir, "1.2.3", &BOTH, limits)
            .await
            .unwrap_err();
        assert!(e.to_string().starts_with(code), "{label}: {e}");
        assert_eq!(cache_files(&dir), before, "{label}");
    }
    let one_more = Limits {
        files: files + 1,
        ..Limits::REAL
    };
    drop(
        export_file(&pool, &dir, "1.2.3", &BOTH, one_more)
            .await
            .unwrap(),
    );

    // The admin API reads the disk the state names: 507 with the bytes needed.
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| {
        Some(0)
    }));
    let (status, body) = send(&app, "GET", "/api/admin/backup", Body::empty()).await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(body["code"], "backup.no_space");
    assert!(body["needed"].as_u64().unwrap() > 0, "{body}");
    assert_eq!(cache_files(&dir), before);
    pool.close().await;
}

#[tokio::test]
async fn a_restore_without_room_or_above_the_caps_for_the_current_data_changes_nothing() {
    let (dir, pool) = sample_folder("restore-limits").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    change_everything(&dir, &pool).await;
    pool.close().await;
    let before = state_of(&dir).await;
    let saved = || {
        fs::read_dir(dir.join(db::BACKUP_DIR))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("before-restore-"))
            .count()
    };
    let cases = [
        (
            "no room",
            Limits {
                free_space: |_| Some(0),
                ..Limits::REAL
            },
            "backup.no_space",
        ),
        (
            "too many files",
            Limits {
                files: 1,
                ..Limits::REAL
            },
            "backup.too_large",
        ),
    ];
    for (label, limits, code) in cases {
        stage_bytes(&dir, bytes.clone()).await.unwrap();
        fs::write(dir.join(PENDING), b"id").unwrap();
        let e = apply_pending_within(&dir, "1.2.4", limits)
            .await
            .unwrap_err();
        assert!(e.to_string().starts_with(code), "{label}: {e}");
        assert_eq!(state_of(&dir).await, before, "{label}");
        assert!(leftovers(&dir).is_empty(), "{label}: {:?}", leftovers(&dir));
        assert_eq!(saved(), 0, "{label}");
    }
}

/// Counts the bytes each thread holds, so a test can see how far one call on its thread makes that grow.
struct PerThread;

thread_local! {
    static HELD: Cell<usize> = const { Cell::new(0) };
    static PEAK: Cell<usize> = const { Cell::new(0) };
}

fn hold(change: isize) {
    // Not reachable while the thread ends; freeing memory another thread took never goes below zero.
    let _ = HELD.try_with(|held| {
        let now = held.get().saturating_add_signed(change);
        held.set(now);
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(now)));
    });
}

// SAFETY: every call goes to `System` unchanged; only thread-local counters (no allocation) are added.
unsafe impl GlobalAlloc for PerThread {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            hold(layout.size() as isize);
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            hold(layout.size() as isize);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        hold(-(layout.size() as isize));
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            hold(new_size as isize - layout.size() as isize);
        }
        new
    }
}

#[global_allocator]
static ALLOCATOR: PerThread = PerThread;

#[tokio::test]
async fn unpacking_a_32_mib_file_holds_a_small_fixed_amount_of_memory() {
    const BIG: usize = 32 << 20;
    let (dir, pool) = sample_folder("memory").await;
    fs::write(dir.join("media/big.webm"), vec![7u8; BIG]).unwrap();
    let bytes = export_of(&pool, &dir, "1.2.3", &[Content::Media])
        .await
        .unwrap();
    pool.close().await;
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), &bytes).unwrap();
    drop(bytes);
    let staging = dir.join(STAGING_DIR);

    // `extract` runs on this thread: what it holds at most, over what was held before.
    let start = HELD.with(Cell::get);
    PEAK.with(|peak| peak.set(start));
    extract(file.path(), &staging, Limits::REAL).unwrap();
    let grew = PEAK.with(Cell::get) - start;
    assert_eq!(
        fs::metadata(staging.join("media/big.webm")).unwrap().len(),
        BIG as u64
    );
    assert!(grew < 4 << 20, "{grew} bytes held while unpacking {BIG}");
}

/// The `before-restore-*.stbackup` a restore saved.
fn saved_before_restore(dir: &Path) -> PathBuf {
    let [saved] = fs::read_dir(dir.join(db::BACKUP_DIR))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().contains("before-restore-"))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    saved
}

fn manifest_of(bytes: &[u8]) -> Manifest {
    let entries = entries(bytes);
    let (_, text) = entries.iter().find(|(n, _)| n == MANIFEST).unwrap();
    serde_json::from_slice(text).unwrap()
}

/// Changes the settings, a database row and the media, so a restore of either kind shows.
async fn change_everything(dir: &Path, pool: &SqlitePool) {
    toolkit_core::settings::update(dir, |s| s.twitch_client_id = "changed".into()).unwrap();
    sqlx::query("DELETE FROM redemption_records WHERE id = 'r1'")
        .execute(pool)
        .await
        .unwrap();
    fs::write(dir.join("sounds/new.mp3"), "new").unwrap();
    fs::remove_dir_all(dir.join("music")).unwrap();
}

async fn restore_bytes(dir: &Path, bytes: Vec<u8>) -> RestorePreview {
    let preview = stage_bytes(dir, bytes).await.unwrap();
    fs::write(dir.join(PENDING), b"id").unwrap();
    assert!(apply_pending(dir, "1.2.4").await.unwrap());
    preview
}

#[tokio::test]
async fn a_data_only_restore_keeps_the_media_and_backs_up_only_the_data() {
    let (dir, pool) = sample_folder("data-only").await;
    let bytes = export_of(&pool, &dir, "1.2.3", &[Content::Data])
        .await
        .unwrap();
    let mut names: Vec<_> = entries(&bytes).into_iter().map(|(n, _)| n).collect();
    names.sort();
    assert_eq!(names, [MANIFEST, SETTINGS, db::DB_FILE]);
    let manifest = manifest_of(&bytes);
    // Older versions read format 1 only: they refuse this one as newer instead of taking it for a whole backup.
    assert_eq!(
        (manifest.format_version, manifest.contents.as_slice()),
        (2, &[Content::Data][..])
    );
    let before = state_of(&dir).await;
    change_everything(&dir, &pool).await;
    let changed = state_of(&dir).await;
    pool.close().await;

    let preview = restore_bytes(&dir, bytes).await;
    assert_eq!(preview.contents, [Content::Data]);
    let after = state_of(&dir).await;
    assert_eq!(
        (&after.settings, &after.rows),
        (&before.settings, &before.rows),
        "the data is back"
    );
    assert_eq!(after.files, changed.files, "the media is untouched");
    let saved = manifest_of(&fs::read(saved_before_restore(&dir)).unwrap());
    assert_eq!(saved.contents, [Content::Data]);
    assert!(
        saved.files.iter().all(|f| !f.path.contains('/')),
        "only the data was backed up"
    );
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

#[tokio::test]
async fn a_media_only_restore_keeps_the_data_and_backs_up_only_the_media() {
    let (dir, pool) = sample_folder("media-only").await;
    let bytes = export_of(&pool, &dir, "1.2.3", &[Content::Media])
        .await
        .unwrap();
    assert!(
        entries(&bytes)
            .iter()
            .all(|(n, _)| n == MANIFEST || n.contains('/'))
    );
    assert_eq!(manifest_of(&bytes).format_version, 2);
    let before = state_of(&dir).await;
    change_everything(&dir, &pool).await;
    let changed = state_of(&dir).await;
    pool.close().await;

    let preview = restore_bytes(&dir, bytes).await;
    assert_eq!(
        (preview.contents.as_slice(), preview.redemptions),
        (&[Content::Media][..], 0)
    );
    let after = state_of(&dir).await;
    assert_eq!(after.files, before.files, "the media is back");
    assert_eq!(
        (&after.settings, &after.rows),
        (&changed.settings, &changed.rows),
        "the data is untouched"
    );
    let saved = manifest_of(&fs::read(saved_before_restore(&dir)).unwrap());
    assert_eq!(saved.contents, [Content::Media]);
    assert!(
        saved.files.iter().all(|f| f.path.contains('/')),
        "only the media was backed up"
    );
}

#[tokio::test]
async fn a_backup_from_before_kinds_restores_as_both() {
    let (dir, pool) = sample_folder("format-1").await;
    let whole = export(&pool, &dir, "1.2.3").await.unwrap();
    assert_eq!(
        manifest_of(&whole).format_version,
        1,
        "a whole backup stays readable by older versions"
    );
    let old = with_manifest(&whole, |m| {
        m.as_object_mut().unwrap().remove("contents");
    });
    let preview = stage_bytes(&dir, old).await.unwrap();
    assert_eq!(preview.contents, BOTH);
    pool.close().await;
}

#[tokio::test]
async fn putting_back_a_media_restore_never_touches_the_data() {
    let (dir, pool) = sample_folder("put-back-media").await;
    pool.close().await;
    let before = state_of(&dir).await;
    let (staging, previous) = (dir.join(STAGING_DIR), dir.join(PREVIOUS_DIR));
    fs::create_dir_all(&staging).unwrap();
    swap(&dir, &staging, &previous, "id", &[Content::Media]).unwrap();
    assert!(
        dir.join(SETTINGS).exists() && dir.join(db::DB_FILE).exists(),
        "the data stays in place"
    );
    assert!(!dir.join("sounds").exists());
    put_back(&dir, &previous).unwrap();
    assert_eq!(state_of(&dir).await, before);
}

#[tokio::test]
async fn putting_back_again_after_a_cut_short_try_keeps_what_is_back() {
    let (dir, pool) = sample_folder("put-back-twice").await;
    pool.close().await;
    let before = state_of(&dir).await;
    let (staging, previous) = (dir.join(STAGING_DIR), dir.join(PREVIOUS_DIR));
    fs::create_dir_all(&staging).unwrap();
    fs::write(staging.join(SETTINGS), "restored settings").unwrap();
    swap(&dir, &staging, &previous, "id", &BOTH).unwrap();
    // A first try that put the settings back and then failed.
    fs::remove_file(dir.join(SETTINGS)).unwrap();
    fs::rename(previous.join(SETTINGS), dir.join(SETTINGS)).unwrap();
    put_back(&dir, &previous).unwrap();
    assert_eq!(state_of(&dir).await, before);
}

/// Makes `link` a junction (Windows) or symbolic link pointing at the folder `target`.
fn link_dir(target: &Path, link: &Path) {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[tokio::test]
async fn a_manual_export_refuses_unreadable_settings_but_the_restore_backup_does_not() {
    let (dir, pool) = sample_folder("broken-settings").await;
    fs::write(dir.join(SETTINGS), "{ not json").unwrap();
    let before = cache_files(&dir);
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    let (status, body) = send(&app, "GET", "/api/admin/backup", Body::empty()).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["code"], "backup.export_failed");
    assert_eq!(cache_files(&dir), before, "no backup file is left");
    // Media only holds no settings.
    let (status, _) = send(
        &app,
        "GET",
        "/api/admin/backup?contents=media",
        Body::empty(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // What a restore saves first still goes through, so the restore can replace the broken settings.
    let saved = export(&pool, &dir, "1.2.3").await.unwrap();
    assert!(entries(&saved).iter().any(|(n, _)| n == SETTINGS));
    pool.close().await;
}

#[tokio::test]
async fn a_linked_media_folder_is_neither_packed_nor_counted() {
    let (dir, pool) = sample_folder("linked-root").await;
    let outside = temp_dir("outside");
    fs::write(outside.join("secret.mp3"), "outside").unwrap();
    fs::remove_dir_all(dir.join("sounds")).unwrap();
    link_dir(&outside, &dir.join("sounds"));
    let packed = export(&pool, &dir, "1.2.3").await.unwrap();
    assert!(
        entries(&packed)
            .iter()
            .all(|(n, _)| !n.starts_with("sounds/")),
        "the link is skipped"
    );
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    let (_, sizes) = send(&app, "GET", "/api/admin/backup/sizes", Body::empty()).await;
    let media: u64 = [
        "templates",
        "music",
        "media",
        "checkin",
        "credits",
        "mic-avatar",
    ]
    .iter()
    .flat_map(|f| walk(&dir.join(f)))
    .sum();
    assert_eq!(sizes["media"].as_u64(), Some(media));
    pool.close().await;
}

#[tokio::test]
async fn a_linked_settings_file_is_neither_packed_nor_counted() {
    let (dir, pool) = sample_folder("linked-settings").await;
    let outside = temp_dir("outside-settings");
    let target = outside.join("settings.json");
    // Big enough that counting it through the link would show.
    fs::write(&target, vec![b' '; 2 * 1024 * 1024]).unwrap();
    fs::remove_file(dir.join(SETTINGS)).unwrap();
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(&target, dir.join(SETTINGS));
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&target, dir.join(SETTINGS));
    if linked.is_err() {
        // Windows allows a file link only with the privilege (or Developer Mode).
        return;
    }
    let packed = export(&pool, &dir, "1.2.3").await.unwrap();
    assert!(entries(&packed).iter().all(|(n, _)| n != SETTINGS));
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    let (_, sizes) = send(&app, "GET", "/api/admin/backup/sizes", Body::empty()).await;
    // The link counts like a missing file: the same folder without it has the same data size (the database's own
    // files, the WAL included, are counted either way).
    fs::remove_file(dir.join(SETTINGS)).unwrap();
    let (_, without) = send(&app, "GET", "/api/admin/backup/sizes", Body::empty()).await;
    assert_eq!(sizes["data"], without["data"]);
    pool.close().await;
}

#[tokio::test]
async fn putting_back_with_an_unreadable_moved_marker_deletes_nothing_it_cannot_vouch_for() {
    let (dir, pool) = sample_folder("put-back-truncated").await;
    pool.close().await;
    let before = state_of(&dir).await;
    let (staging, previous) = (dir.join(STAGING_DIR), dir.join(PREVIOUS_DIR));
    fs::create_dir_all(&staging).unwrap();
    fs::write(staging.join(SETTINGS), "restored settings").unwrap();
    swap(&dir, &staging, &previous, "id", &BOTH).unwrap();
    // The marker was cut short (or to nothing), and a first try had already put the settings back.
    let first_try = |marker| {
        fs::write(previous.join(MOVED), marker).unwrap();
        fs::remove_file(dir.join(SETTINGS)).unwrap();
        fs::rename(previous.join(SETTINGS), dir.join(SETTINGS)).unwrap();
        put_back(&dir, &previous).unwrap();
    };
    first_try(r#"["settings.js"#);
    let kept = "the original settings stay, the rest comes back";
    assert_eq!(state_of(&dir).await, before, "{kept}");

    remove(&previous).unwrap();
    fs::write(staging.join(SETTINGS), "restored settings").unwrap();
    swap(&dir, &staging, &previous, "id", &BOTH).unwrap();
    first_try("");
    assert_eq!(state_of(&dir).await, before, "{kept}");
}

#[tokio::test]
async fn a_staged_database_gone_before_the_restart_leaves_the_current_one() {
    let (dir, pool) = sample_folder("staged-gone").await;
    let exported = export(&pool, &dir, "1.2.3").await.unwrap();
    pool.close().await;
    let before = state_of(&dir).await;
    stage_bytes(&dir, exported).await.unwrap();
    fs::write(dir.join(PENDING), "confirmed").unwrap();
    fs::remove_file(dir.join(STAGING_DIR).join(db::DB_FILE)).unwrap();
    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    assert!(matches!(e, BackupError::NothingStaged), "{e}");
    assert_eq!(state_of(&dir).await, before);
}

/// A folder as a swap leaves it when the app ends in the middle: everything replaced is in `restore-previous/` and the
/// staged settings are in place.
async fn cut_short(name: &str) -> (TestDir, String) {
    let (dir, pool) = sample_folder(name).await;
    pool.close().await;
    let id = "0190a1b2-0000-7000-8000-0000000000aa";
    let (staging, previous) = (dir.join(STAGING_DIR), dir.join(PREVIOUS_DIR));
    fs::create_dir_all(&staging).unwrap();
    fs::write(staging.join(SETTINGS), "restored settings").unwrap();
    swap(&dir, &staging, &previous, id, &BOTH).unwrap();
    fs::write(dir.join(PENDING), id).unwrap();
    (dir, id.to_owned())
}

#[tokio::test]
async fn an_unreadable_restore_marker_keeps_the_originals_of_a_cut_short_restore() {
    // Not text, or cut to nothing: neither says which restore was under way.
    for damaged in [&b"\xff\xfe"[..], b""] {
        let (dir, id) = cut_short("unreadable-marker").await;
        fs::write(dir.join(PENDING), damaged).unwrap();
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        assert!(matches!(e, BackupError::IdDamaged(_)), "{e}");
        assert!(dir.join(PREVIOUS_DIR).join(db::DB_FILE).exists());
        // Readable again: the next start puts everything back.
        fs::write(dir.join(PENDING), id).unwrap();
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        assert!(matches!(e, BackupError::Interrupted), "{e}");
        assert!(dir.join(db::DB_FILE).exists());
        assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
    }
}

#[tokio::test]
async fn an_unreadable_restore_id_keeps_the_originals_of_a_cut_short_restore() {
    for damaged in [&b"\xff\xfe"[..], b""] {
        let (dir, id) = cut_short("unreadable-id").await;
        let previous = dir.join(PREVIOUS_DIR);
        fs::write(previous.join(RESTORE_ID), damaged).unwrap();
        // Still staged, as after a swap cut short: applying it again would delete the originals.
        fs::write(dir.join(STAGING_DIR).join(MANIFEST), "{}").unwrap();
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        assert!(matches!(e, BackupError::IdDamaged(_)), "{e}");
        assert!(previous.join(db::DB_FILE).exists());
        fs::write(previous.join(RESTORE_ID), id).unwrap();
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        assert!(matches!(e, BackupError::Interrupted), "{e}");
        assert!(dir.join(db::DB_FILE).exists());
    }
}

#[tokio::test]
async fn putting_back_with_damaged_kinds_never_deletes_what_the_restore_did_not_replace() {
    let (dir, pool) = sample_folder("damaged-kinds").await;
    // No log of its own, so the one below can only be the restored database's.
    sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    let before = state_of(&dir).await;
    for log in [paths::DB_WAL_FILE, paths::DB_SHM_FILE] {
        remove(&dir.join(log)).unwrap();
    }
    let (staging, previous) = (dir.join(STAGING_DIR), dir.join(PREVIOUS_DIR));
    fs::create_dir_all(&staging).unwrap();
    fs::write(staging.join(SETTINGS), "restored settings").unwrap();
    // The settings and the database only: the media was neither moved nor backed up.
    swap(&dir, &staging, &previous, "id", &[Content::Data]).unwrap();
    fs::write(previous.join(CONTENTS), r#"["da"#).unwrap();
    // The restored database's log must not be applied to the original one.
    fs::write(dir.join(paths::DB_WAL_FILE), "restored log").unwrap();
    put_back(&dir, &previous).unwrap();
    assert!(!dir.join(paths::DB_WAL_FILE).exists());
    assert_eq!(state_of(&dir).await, before, "the media stays");
}

#[tokio::test]
async fn putting_media_back_without_its_kinds_leaves_the_database_and_settings() {
    let (dir, pool) = sample_folder("lost-kinds").await;
    pool.close().await;
    let before = state_of(&dir).await;
    let (staging, previous) = (dir.join(STAGING_DIR), dir.join(PREVIOUS_DIR));
    fs::create_dir_all(&staging).unwrap();
    // The media only: the settings and the database were neither moved nor backed up.
    swap(&dir, &staging, &previous, "id", &[Content::Media]).unwrap();
    fs::remove_file(previous.join(CONTENTS)).unwrap();
    put_back(&dir, &previous).unwrap();
    assert_eq!(state_of(&dir).await, before);
}

// A file opened without read sharing cannot be read on Windows, as while an antivirus scans it.
#[cfg(windows)]
#[tokio::test]
async fn putting_back_stops_when_its_notes_cannot_be_read() {
    use std::os::windows::fs::OpenOptionsExt;
    let (dir, _) = cut_short("held-notes").await;
    let previous = dir.join(PREVIOUS_DIR);
    for note in [CONTENTS, MOVED, RESTORE_ID] {
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(previous.join(note))
            .unwrap();
        let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
        drop(held);
        assert!(matches!(e, BackupError::PutBack(_)), "{note}: {e}");
        assert!(previous.join(db::DB_FILE).exists(), "{note}");
    }
    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    assert!(matches!(e, BackupError::Interrupted), "{e}");
    assert!(dir.join(db::DB_FILE).exists());
}

#[tokio::test]
async fn sizes_count_the_data_and_the_media_apart() {
    let (dir, pool) = sample_folder("sizes").await;
    let app = routes(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    let (status, sizes) = send(&app, "GET", "/api/admin/backup/sizes", Body::empty()).await;
    assert_eq!(status, StatusCode::OK);
    let media: u64 = [
        "templates",
        "sounds",
        "music",
        "media",
        "checkin",
        "credits",
        "mic-avatar",
    ]
    .iter()
    .flat_map(|f| walk(&dir.join(f)))
    .sum();
    assert_eq!(sizes["media"].as_u64(), Some(media));
    assert!(sizes["data"].as_u64().unwrap() > fs::metadata(dir.join(SETTINGS)).unwrap().len());
    pool.close().await;
}

/// Sizes of every file under `dir`.
fn walk(dir: &Path) -> Vec<u64> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        if entry.file_type().unwrap().is_dir() {
            out.extend(walk(&entry.path()));
        } else {
            out.push(entry.metadata().unwrap().len());
        }
    }
    out
}

#[tokio::test]
async fn a_media_only_backup_of_no_media_still_restores() {
    let (dir, pool) = sample_folder("no-media").await;
    for folder in [
        "templates",
        "sounds",
        "music",
        "media",
        "checkin",
        "credits",
        "mic-avatar",
    ] {
        let _ = fs::remove_dir_all(dir.join(folder));
    }
    let bytes = export_of(&pool, &dir, "1.2.3", &[Content::Media])
        .await
        .unwrap();
    assert_eq!(entries(&bytes).len(), 1, "only the manifest");
    pool.close().await;
    let preview = restore_bytes(&dir, bytes).await;
    assert_eq!(preview.contents, [Content::Media]);
    assert!(
        dir.join(SETTINGS).exists() && dir.join(db::DB_FILE).exists(),
        "the data stays"
    );
}

#[test]
fn the_manifest_cap_fits_every_file_the_entry_cap_allows() {
    // The longest path allowed: segments of at most 255 bytes.
    let mut path = String::from("media");
    while path.len() < MAX_PATH_BYTES {
        let n = (MAX_PATH_BYTES - path.len() - 1).min(255);
        path += &format!("/{}", "a".repeat(n));
    }
    assert!(allowed_path(&path) && path.len() == MAX_PATH_BYTES);
    let manifest = |n: usize| Manifest {
        format: FORMAT.into(),
        format_version: FORMAT_VERSION,
        contents: BOTH.to_vec(),
        app_version: "999.999.999".into(),
        schema_version: i64::MAX,
        created_at: "2026-11-22T00:00:00Z".into(),
        records: Records {
            redemptions: i64::MAX,
            checkins: i64::MAX,
        },
        files: (0..n)
            .map(|_| FileEntry {
                path: path.clone(),
                size: u64::MAX,
                sha256: "f".repeat(64),
            })
            .collect(),
    };
    let size = |n| serde_json::to_vec_pretty(&manifest(n)).unwrap().len() as u64;
    let (one, two) = (size(1), size(2));
    let largest = one + (two - one) * (MAX_ENTRIES as u64 - 1);
    assert!(
        largest <= MAX_MANIFEST_BYTES,
        "{largest} > {MAX_MANIFEST_BYTES}"
    );
}

/// Writes a 4 GiB file (zeros, so the backup stays small) and checks it back; slow, so run it by hand.
#[tokio::test]
#[ignore = "writes 4 GiB to disk"]
async fn a_file_of_4_gib_or_more_backs_up_and_checks_out() {
    let (dir, pool) = sample_folder("zip64").await;
    let big = fs::File::create(dir.join("media/big.webm")).unwrap();
    big.set_len(u64::from(u32::MAX) + 1).unwrap();
    drop(big);
    let bytes = export_of(&pool, &dir, "1.2.3", &[Content::Media])
        .await
        .unwrap();
    pool.close().await;
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), bytes).unwrap();
    let (manifest, _) = validate(file.path(), Limits::REAL).unwrap();
    let big = manifest
        .files
        .iter()
        .find(|f| f.path == "media/big.webm")
        .unwrap();
    assert_eq!(big.size, u64::from(u32::MAX) + 1);
}

#[tokio::test]
async fn a_template_folder_survives_a_backup_round_trip() {
    use crate::template_store::{Kind, load, tests::write_good};
    let (dir, pool) = sample_folder("template-round-trip").await;
    let folder = dir.join("templates/chat/0190a1b2-0000-7000-8000-0000000000aa");
    write_good(&folder);
    // A subfolder, to be sure folders inside a template come back too.
    fs::create_dir_all(folder.join("img")).unwrap();
    fs::write(
        folder.join("img/more.png"),
        crate::template_store::tests::PNG,
    )
    .unwrap();
    let before = state_of(&dir).await;
    let checked = load(&folder, Kind::Chat);
    assert!(checked.issues.is_empty(), "{:?}", checked.issues);
    let values = checked.template.unwrap().values;

    let exported = export(&pool, &dir, "1.2.3").await.unwrap();
    fs::remove_dir_all(dir.join("templates")).unwrap();
    assert_ne!(state_of(&dir).await, before);
    let preview = stage_bytes(&dir, exported).await.unwrap();
    assert_eq!(preview.templates, 1, "the chat folder");
    fs::write(dir.join(PENDING), "confirmed").unwrap();
    pool.close().await;
    assert!(apply_pending(&dir, "1.2.4").await.unwrap());

    assert_eq!(state_of(&dir).await, before);
    for file in [
        "template.json",
        "vars.json",
        "template.html",
        "style.css",
        "logo.png",
        "my.woff2",
        "img/more.png",
    ] {
        assert!(folder.join(file).is_file(), "{file}");
    }
    let restored = load(&folder, Kind::Chat);
    assert!(restored.issues.is_empty(), "{:?}", restored.issues);
    assert_eq!(restored.template.unwrap().values, values);
}

/// The modules take these folder names from `paths`; one missing here would drop its media from backups.
#[test]
fn every_module_data_folder_is_backed_up() {
    for folder in [
        paths::SOUNDS,
        paths::MUSIC,
        paths::MEDIA,
        paths::CHECKIN,
        paths::TEMPLATES,
        paths::CREDITS,
        paths::MIC_AVATAR,
    ] {
        assert!(FOLDERS.contains(&folder), "{folder}");
    }
}

#[tokio::test]
async fn removing_a_damaged_restore_marker_keeps_the_originals_in_backups() {
    let (dir, _) = cut_short("damaged-marker-removed").await;
    fs::remove_file(dir.join(PENDING)).unwrap();
    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    let BackupError::Kept(kept) = e else {
        panic!("{e}");
    };
    assert_eq!(kept.parent(), Some(dir.join(db::BACKUP_DIR).as_path()));
    assert!(kept.join(db::DB_FILE).exists() && kept.join("sounds").is_dir());
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
    // Said once.
    assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
}

#[tokio::test]
async fn a_new_restore_never_deletes_the_originals_of_one_cut_short() {
    let (dir, pool) = sample_folder("kept-before-a-new-restore").await;
    let exported = export(&pool, &dir, "1.2.3").await.unwrap();
    pool.close().await;
    let previous = dir.join(PREVIOUS_DIR);
    fs::create_dir_all(&previous).unwrap();
    fs::write(previous.join(RESTORE_ID), "another").unwrap();
    fs::write(previous.join(SETTINGS), "the only original").unwrap();
    let kept = || {
        fs::read_dir(dir.join(db::BACKUP_DIR))
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().path())
            .find(|p| p.join(SETTINGS).is_file())
    };

    // `backups/` cannot be used: the new restore is given up, and the originals stay where they are.
    let backups = dir.join(db::BACKUP_DIR);
    let _ = fs::remove_dir_all(&backups);
    fs::write(&backups, "in the way").unwrap();
    stage_bytes(&dir, exported.clone()).await.unwrap();
    fs::write(dir.join(PENDING), "new").unwrap();
    let e = apply_pending(&dir, "1.2.3").await.unwrap_err();
    assert!(matches!(e, BackupError::Restore(_)), "{e}");
    assert!(previous.join(SETTINGS).exists() && previous.join(RESTORE_ID).exists());
    assert!(!dir.join(PENDING).exists() && !dir.join(STAGING_DIR).exists());

    fs::remove_file(&backups).unwrap();
    stage_bytes(&dir, exported).await.unwrap();
    fs::write(dir.join(PENDING), "newer").unwrap();
    assert!(apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(
        fs::read_to_string(kept().expect("moved").join(SETTINGS)).unwrap(),
        "the only original"
    );
    assert!(leftovers(&dir).is_empty(), "{:?}", leftovers(&dir));
}

/// Overwrites the database's pages after the first, as a bad disk would.
fn damage_database(dir: &Path) -> Vec<u8> {
    let file = dir.join(db::DB_FILE);
    let mut bytes = fs::read(&file).unwrap();
    bytes[4096..].fill(0xAA);
    fs::write(file, &bytes).unwrap();
    bytes
}

#[tokio::test]
async fn a_damaged_database_does_not_stop_a_good_backup_from_being_restored() {
    let (dir, pool) = sample_folder("damaged-current").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    pool.close().await;
    let good = state_of(&dir).await;
    let damaged = damage_database(&dir);
    fs::write(dir.join("templates/chat/template.html"), "changed").unwrap();
    stage_bytes(&dir, bytes).await.unwrap();
    fs::write(dir.join(PENDING), "confirmed").unwrap();

    assert!(apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(state_of(&dir).await, good);
    let saved: Vec<PathBuf> = fs::read_dir(dir.join(db::BACKUP_DIR))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    let raw = saved.iter().find(|p| p.is_dir());
    let raw = raw.expect("the damaged files are kept");
    assert_eq!(fs::read(raw.join(db::DB_FILE)).unwrap(), damaged);
    assert!(raw.join(SETTINGS).exists());
    // The media still goes into a backup file of its own.
    let file = saved.iter().find(|p| p.is_file()).unwrap();
    let media = manifest_of(&fs::read(file).unwrap());
    assert_eq!(media.contents, [Content::Media]);
}

#[tokio::test]
async fn an_export_without_room_is_refused_before_the_snapshot() {
    let (dir, pool) = sample_folder("room-first").await;
    pool.close().await;
    damage_database(&dir);
    let pool = db::open_file(&dir.join(db::DB_FILE)).await.unwrap();
    let limits = Limits {
        free_space: |_| Some(0),
        ..Limits::REAL
    };
    // The snapshot of this database would fail.
    let e = export_file(&pool, &dir, "1.2.3", &BOTH, limits)
        .await
        .unwrap_err();
    assert!(matches!(e, BackupError::NoSpace(_)), "{e}");
    pool.close().await;
}

#[tokio::test]
async fn an_export_cut_short_leaves_nothing_after_the_next_start() {
    let dir = temp_dir("export-leftovers");
    let cache = dir.join("cache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("backup-0190a1b2.db"), "snapshot").unwrap();
    fs::write(cache.join("backup-Ab12Cd"), "half a backup").unwrap();
    fs::write(cache.join("other"), "kept").unwrap();
    assert!(!apply_pending(&dir, "1.2.3").await.unwrap());
    assert_eq!(cache_files(&dir), ["other"]);
}

#[tokio::test]
async fn a_check_whose_request_is_gone_still_runs_to_its_end() {
    let (dir, pool) = sample_folder("check-dropped").await;
    let bytes = export(&pool, &dir, "1.2.3").await.unwrap();
    let state = Arc::new(backup_state(&dir, pool.clone(), Arc::default(), |_| None));
    let upload = upload::start(
        State(state.clone()),
        Json(serde_json::from_value(serde_json::json!({ "size": bytes.len() })).unwrap()),
    )
    .await;
    let upload = axum::body::to_bytes(upload.into_body(), 4096)
        .await
        .unwrap();
    let id = serde_json::from_slice::<serde_json::Value>(&upload).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let sent = upload::part(
        State(state.clone()),
        axum::extract::Path(id.clone()),
        Query(serde_json::from_str(r#"{"offset":0}"#).unwrap()),
        Ok(bytes.into()),
    )
    .await;
    assert_eq!(sent.status(), StatusCode::OK);

    // Held here, the check has taken the upload and waits when its request goes away.
    let busy = state.lock.lock().await;
    let request = tokio::spawn(upload::check(State(state.clone()), axum::extract::Path(id)));
    while state.upload.lock().await.is_some() {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    tokio::time::sleep(Duration::from_millis(20)).await;
    request.abort();
    assert!(request.await.unwrap_err().is_cancelled());
    drop(busy);
    tokio::time::timeout(Duration::from_secs(10), async {
        while uploads(&dir) > 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the uploaded file is removed");
    assert!(dir.join(STAGING_DIR).join(MANIFEST).is_file());
    pool.close().await;
}
