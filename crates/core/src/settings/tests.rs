use std::{fs, io, path::Path};

use super::{store::back_up, *};

#[test]
fn partial_json_keeps_defaults() {
    let s: Settings = serde_json::from_str(r#"{"port":5000}"#).unwrap();
    assert_eq!(s.port, 5000);
    assert_eq!(s.twitch_client_id, "");
    assert_eq!(s.obs, ObsSettings::default());
    assert_eq!((s.obs.host.as_str(), s.obs.port), ("127.0.0.1", 4455));
}

#[test]
fn an_unknown_language_leaves_the_other_settings_and_saves_alone() {
    for bad in [r#""fr""#, "123", "{}", "null"] {
        let dir = temp_dir();
        let json = format!(r#"{{"port":5000,"language":{bad}}}"#);
        std::fs::write(path(dir.path()), json).unwrap();
        let read = load(dir.path());
        assert_eq!((read.port, read.language), (5000, None), "{bad}");

        update(dir.path(), |s| s.language = Some(AdminLanguage::Japanese)).unwrap();
        let saved: Settings =
            serde_json::from_slice(&std::fs::read(path(dir.path())).unwrap()).unwrap();
        assert_eq!(
            (saved.port, saved.language),
            (5000, Some(AdminLanguage::Japanese)),
            "{bad}"
        );
    }
}

fn temp_dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn backups(dir: &Path) -> Vec<String> {
    let mut kept: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "bak"))
        .map(|p| fs::read_to_string(p).unwrap())
        .collect();
    kept.sort();
    kept
}

#[test]
fn broken_file_is_backed_up_before_defaults_are_used() {
    let tmp = temp_dir();
    let dir = tmp.path().to_path_buf();
    let broken = r#"{"port":"not a number","twitch_client_id":"abc"}"#;
    fs::write(path(&dir), broken).unwrap();
    assert_eq!(load(&dir), Settings::default());
    assert_eq!(backups(&dir), [broken]);
    assert!(
        !back_up(&path(&dir)),
        "same broken file is not copied again"
    );
    fs::write(path(&dir), "{").unwrap();
    assert!(back_up(&path(&dir)), "a different broken file is copied");
    assert_eq!(backups(&dir), ["{", broken], "never over an earlier copy");
}

#[test]
fn a_broken_file_is_never_overwritten_by_a_save() {
    let tmp = temp_dir();
    let dir = tmp.path().to_path_buf();
    let broken = r#"{"port":5000,"twitch_client_id":"abc""#;
    fs::write(path(&dir), broken).unwrap();
    let e = update(&dir, |s| s.skip_close_hint = true).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::InvalidData);
    assert!(read(&dir).is_err());
    assert_eq!(
        fs::read_to_string(path(&dir)).unwrap(),
        broken,
        "byte for byte"
    );
    assert_eq!(backups(&dir), [broken]);
}

#[test]
fn home_tiles_tell_never_arranged_from_emptied() {
    let never = serde_json::to_string(&Settings::default()).unwrap();
    assert!(!never.contains("home_tiles"), "None writes nothing");
    let emptied = Settings {
        home_tiles: Some(Vec::new()),
        ..Settings::default()
    };
    let text = serde_json::to_string(&emptied).unwrap();
    assert!(text.contains(r#""home_tiles":[]"#), "{text}");
    assert_eq!(
        serde_json::from_str::<Settings>(&text).unwrap().home_tiles,
        Some(Vec::new())
    );
    assert_eq!(
        serde_json::from_str::<Settings>(&never).unwrap().home_tiles,
        None
    );
}

#[test]
fn update_round_trips() {
    let tmp = temp_dir();
    let dir = tmp.path().to_path_buf();
    let saved = update(&dir, |s| s.twitch_client_id = "abc".into()).unwrap();
    assert_eq!(load(&dir), saved);
}

#[test]
fn a_panic_inside_update_saves_nothing_and_later_updates_still_save() {
    let tmp = temp_dir();
    let dir = tmp.path().to_path_buf();
    update(&dir, |s| s.port = 5000).unwrap();
    let panicked = std::panic::catch_unwind(|| {
        update(&dir, |s| {
            s.port = 1;
            panic!("a bug inside the change");
        })
    });
    assert!(panicked.is_err());
    assert_eq!(load(&dir).port, 5000, "the file stays as it was");
    update(&dir, |s| s.port = 6000).unwrap();
    assert_eq!(load(&dir).port, 6000);
}

#[test]
fn a_file_unreadable_at_the_start_is_not_saved_over_once_it_can_be_read() {
    let tmp = temp_dir();
    let dir = tmp.path().to_path_buf();
    let good = r#"{"port":5000}"#;
    fs::write(path(&dir), "{").unwrap();
    assert_eq!(load(&dir), Settings::default());
    fs::write(path(&dir), good).unwrap();
    assert!(unsaved(&dir));
    update(&dir, |s| s.bot.timers.clear()).unwrap_err();
    assert_eq!(fs::read_to_string(path(&dir)).unwrap(), good);
    // A file taken away for a moment, as an editor or a restored copy does, is not saved over either.
    fs::remove_file(path(&dir)).unwrap();
    assert_eq!(load(&dir), Settings::default());
    fs::write(path(&dir), good).unwrap();
    update(&dir, |s| s.bot.timers.clear()).unwrap_err();
    assert_eq!(fs::read_to_string(path(&dir)).unwrap(), good);
    // Nor after a save that failed while it was away: a folder in the way of the temporary file.
    fs::remove_file(path(&dir)).unwrap();
    let blocked = path(&dir).with_extension("json.tmp");
    fs::create_dir(&blocked).unwrap();
    update(&dir, |s| s.bot.timers.clear()).unwrap_err();
    fs::remove_dir(&blocked).unwrap();
    fs::write(path(&dir), good).unwrap();
    assert!(unsaved(&dir));
    update(&dir, |s| s.bot.timers.clear()).unwrap_err();
    assert_eq!(fs::read_to_string(path(&dir)).unwrap(), good);
    // Without a file the defaults are what it holds.
    fs::remove_file(path(&dir)).unwrap();
    assert!(!unsaved(&dir));
    update(&dir, |s| s.port = 6000).unwrap();
    assert_eq!(load(&dir).port, 6000);
}

#[test]
fn a_file_unreadable_later_gives_what_it_last_held() {
    let tmp = temp_dir();
    let dir = tmp.path().to_path_buf();
    update(&dir, |s| s.port = 5000).unwrap();
    fs::write(path(&dir), "{").unwrap();
    assert_eq!(load(&dir).port, 5000);
    assert!(unsaved(&dir));
    fs::write(path(&dir), r#"{"port":6000}"#).unwrap();
    assert!(!unsaved(&dir), "no defaults were given out");
    assert_eq!(
        update(&dir, |s| s.skip_close_hint = true).unwrap().port,
        6000
    );
}

#[cfg(windows)]
#[test]
fn the_first_read_waits_for_a_program_that_holds_the_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let tmp = temp_dir();
    let dir = tmp.path().to_path_buf();
    fs::write(path(&dir), r#"{"port":5000}"#).unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path(&dir))
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        drop(held);
    });
    assert_eq!(load(&dir).port, 5000);
    release.join().unwrap();
    assert!(!unsaved(&dir));
}
