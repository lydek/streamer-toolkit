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
