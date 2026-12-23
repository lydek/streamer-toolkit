//! Every error code the Rust side sends to a page has a zh-TW message.

use std::{collections::BTreeSet, fs, path::Path};

/// Codes that never reach a page as they are written.
const NOT_SHOWN: &[&str] = &[
    // Mapped to `backup.restore_failed` in the answer, or shown by a desktop dialog in its own words.
    "backup.marker_left",
    "backup.previous_kept",
    "backup.put_back_failed",
    "backup.restore_id_damaged",
    "backup.stage_failed",
    // Startup only, shown by a desktop dialog.
    "db.backup_failed",
    "db.duplicate_migration",
    "db.migration_failed",
    "db.open_failed",
    // Connection errors, only logged.
    "eventsub.closed",
    "eventsub.connect_failed",
    "eventsub.invalid_message",
    "eventsub.revoked",
    "eventsub.silent_too_long",
    "irc.capabilities_refused",
    "irc.closed",
    "irc.connect_failed",
    "irc.silent_too_long",
    // Internal errors.
    "redemption.invalid_transition",
    "singing_booth.refused",
    // Template check findings: no page words them.
    "template.file",
    "template.layer",
    "template.markup",
    "template.part",
    "template.script",
    "template.var",
    "template.vars",
    // The console page words these itself.
    "console.name_invalid",
    "console.pair_failed",
    // Command keys, an event type, a sound slot and file names, not errors.
    "channel.follow",
    "checkin.full",
    "clips.replay",
    "clips.so",
    "pack.json",
    "template.json",
];

/// Whether the text before a literal is one of the ways a code is handed to a caller (never `code = "…"`, which
/// is a log field).
fn emits(before: &str) -> bool {
    const BEFORE: &[&str] = &[
        "Err(",
        "ok_or(",
        "map_err(|_|",
        "Some(",
        "error(",
        "refused(",
        "fail(port,",
        // Either branch of an `if`.
        "{",
        "\"code\":",
        "code:",
        "=>",
        "#[error(",
    ];
    let before = before.trim_end();
    BEFORE.iter().any(|p| before.ends_with(p))
        || before.strip_suffix(',').is_some_and(|rest| {
            rest.rsplit(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':'))
                .next()
                .is_some_and(|last| last.starts_with("StatusCode::"))
        })
}

/// The codes `source` hands to a caller go to `found`; every literal shaped like a code, outside log fields, to
/// `spelled`.
fn codes_in(source: &str, found: &mut BTreeSet<String>, spelled: &mut BTreeSet<String>) {
    // Inline test modules end their file.
    let source = source.split("mod tests {").next().unwrap_or_default();
    for (at, _) in source.match_indices('"') {
        let rest = &source[at + 1..];
        let end = rest
            .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || "._".contains(c)))
            .unwrap_or(rest.len());
        let (code, after) = rest.split_at(end);
        let shaped = code
            .split_once('.')
            .is_some_and(|(ns, name)| !ns.is_empty() && !name.is_empty() && !name.contains('.'));
        // `:` is `#[error("some.code: {0}")]`.
        let before = &source[..at];
        if !shaped || !after.starts_with(['"', ':']) {
            continue;
        }
        if emits(before) {
            found.insert(code.to_owned());
        }
        if !before.trim_end().ends_with("code =") {
            spelled.insert(code.to_owned());
        }
    }
}

fn scan(dir: &Path, found: &mut BTreeSet<String>, spelled: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if !["tests", "target", "fakes", "examples"].contains(&name.as_str()) {
                scan(&path, found, spelled);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
            codes_in(&fs::read_to_string(&path).unwrap(), found, spelled);
        }
    }
}

#[test]
fn the_scan_sees_each_way_a_code_is_handed_out() {
    let source = r#"
        return Err("a.err");
        x.ok_or("a.ok_or")?;
        x.map_err(|_| "a.map_err")?;
        Status::error("a.status");
        error(StatusCode::NOT_FOUND, "a.http");
        error(
            StatusCode::NOT_FOUND,
            "a.wrapped",
        );
        reconnecting(Some("a.some"));
        self.fail(port, "a.fail");
        if x { "a.then" } else { "a.else" };
        Self::X => "a.arm",
        json!({ "code": "a.json" });
        #[error("a.derive: {0}")]
        tracing::error!(code = "a.log", "logged");
        const EVENT: &str = "a.event";
    "#;
    let (mut found, mut spelled) = (BTreeSet::new(), BTreeSet::new());
    codes_in(source, &mut found, &mut spelled);
    let names: Vec<&str> = found.iter().filter_map(|c| c.strip_prefix("a.")).collect();
    assert_eq!(
        names,
        [
            "arm", "derive", "else", "err", "fail", "http", "json", "map_err", "ok_or", "some",
            "status", "then", "wrapped"
        ]
    );
    assert!(spelled.contains("a.event") && !spelled.contains("a.log"));
}

#[test]
fn every_error_code_has_a_message() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (mut found, mut spelled) = (BTreeSet::new(), BTreeSet::new());
    scan(&root.join("crates"), &mut found, &mut spelled);
    scan(&root.join("apps/desktop/src"), &mut found, &mut spelled);
    assert!(found.len() > 200, "the scan found only {}", found.len());

    let text = fs::read_to_string(root.join("apps/web/src/locales/zh-TW/errors.json")).unwrap();
    let messages: serde_json::Value = serde_json::from_str(&text).unwrap();
    let worded = |code: &str| {
        let (ns, name) = code.split_once('.').unwrap();
        messages["errors"][ns][name].is_string()
    };
    let missing: Vec<&String> = found
        .iter()
        .filter(|code| !NOT_SHOWN.contains(&code.as_str()) && !worded(code))
        .collect();
    assert!(missing.is_empty(), "no zh-TW message for {missing:?}");
    // A worded code the scan cannot see is handed out in a way it does not know, and so would a new one.
    let unseen: Vec<&String> = spelled.difference(&found).filter(|c| worded(c)).collect();
    assert!(
        unseen.is_empty(),
        "add how these are handed out: {unseen:?}"
    );
}
