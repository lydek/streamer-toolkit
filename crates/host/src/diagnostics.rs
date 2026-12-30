//! 問題排解: connection checks, the recent log lines and a diagnostic report. The report is meant to be shared, so it
//! holds no token, password, webhook URL, chat, or viewer name or ID: log lines go in as time, level, place
//! in the program and error code only. Admin routes; the caller adds the token check.

use std::{
    collections::VecDeque,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use axum::{
    Json, Router,
    extract::{Query, State},
    routing::get,
};
use integrations::twitch::{
    auth::{AuthStatus, TwitchAuth},
    eventsub::missing_subscriptions,
    helix::Helix,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{RwLock, watch};
use toolkit_core::{modules::Modules, streaming::StreamingState};
use utoipa::{IntoParams, ToSchema};

use crate::overlay::{OverlayConnections, OverlayCounts};
use integrations::tls::HttpsClient;
use toolkit_core::time::{self, Timestamp};

/// How many log lines the page and the report show at most.
const LOG_LINES: usize = 200;

#[derive(Clone)]
pub(crate) struct DiagnosticsState {
    pub(crate) data_dir: PathBuf,
    pub(crate) app_version: String,
    pub(crate) http: HttpsClient,
    pub(crate) helix: String,
    pub(crate) twitch: Arc<RwLock<TwitchAuth>>,
    pub(crate) eventsub_up: Arc<dyn Fn() -> bool + Send + Sync>,
    pub(crate) obs: watch::Receiver<StreamingState>,
    pub(crate) modules: Arc<Modules>,
    /// The port the app listens on, which every overlay URL has.
    pub(crate) port: u16,
    pub(crate) overlays: Arc<OverlayConnections>,
}

/// What the connection checks found just now.
#[derive(Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct Connections {
    pub(crate) twitch_signed_in: bool,
    /// Round trip of one Helix call; `null` when signed out or it failed.
    pub(crate) twitch_latency_ms: Option<u64>,
    pub(crate) eventsub_connected: bool,
    /// Subscriptions Twitch holds for this app and account; `null` when it could not be read.
    pub(crate) eventsub_subscriptions: Option<u64>,
    /// Notifications asked for that Twitch did not give this channel, by EventSub type; empty while not connected.
    pub(crate) eventsub_missing: Vec<String>,
    pub(crate) obs_connected: bool,
}

/// One log line. `message` stays on this page; the report never carries it.
#[derive(Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct LogLine {
    /// RFC 3339, as written.
    pub(crate) at: String,
    /// `ERROR`, `WARN`, `INFO`, `DEBUG` or `TRACE`.
    pub(crate) level: String,
    /// The part of the program that wrote it: its Rust module path. Many lines have no code, and the report leaves
    /// out the message.
    pub(crate) target: String,
    /// The line of that module's file, so a line without a code can still be found.
    pub(crate) line: Option<u64>,
    /// The error code (`<area>.<reason>`) when the line has one.
    pub(crate) code: Option<String>,
    pub(crate) message: String,
    /// Where in the program a crash (`desktop.panic`) happened: source file, line and column.
    pub(crate) location: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct LogQuery {
    /// The least severe level to list: `error`, `warn` or `info` (default `info`).
    level: Option<String>,
}

/// A log line in the report: no message text, so no names, IDs or secrets. A crash's `location` names only source code.
#[derive(Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct ReportLine {
    pub(crate) at: String,
    pub(crate) level: String,
    pub(crate) target: String,
    pub(crate) line: Option<u64>,
    pub(crate) code: Option<String>,
    pub(crate) location: Option<String>,
}

impl From<LogLine> for ReportLine {
    fn from(l: LogLine) -> Self {
        Self {
            at: l.at,
            level: l.level,
            target: l.target,
            line: l.line,
            code: l.code.as_deref().and_then(code_alone).map(str::to_owned),
            location: l.location,
        }
    }
}

/// The error code at the start of what a line has as its `code`: many write the whole error there, such as
/// `songs.storage_failed: …` with the database's own words. Text without a code says nothing.
fn code_alone(code: &str) -> Option<&str> {
    let code = code.split(':').next()?;
    let plain = |b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.');
    (code.contains('.') && code.bytes().all(plain)).then_some(code)
}

/// The diagnostic report (匯出診斷報告).
#[derive(Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct DiagnosticReport {
    pub(crate) app_version: String,
    /// RFC 3339, UTC.
    pub(crate) generated_at: String,
    /// The port the app listens on now; an overlay added to OBS under another one stays blank.
    pub(crate) port: u16,
    pub(crate) connections: Connections,
    /// The OBS sources each overlay has open.
    pub(crate) overlays: OverlayCounts,
    /// Modules turned off.
    pub(crate) disabled_modules: Vec<String>,
    /// Newest first.
    pub(crate) log: Vec<ReportLine>,
}

pub(crate) fn routes(state: DiagnosticsState) -> Router {
    Router::new()
        .route("/api/admin/diagnostics/connections", get(connections))
        .route("/api/admin/diagnostics/logs", get(logs))
        .route("/api/admin/diagnostics/report", get(report))
        .with_state(state)
}

fn rank(level: &str) -> u8 {
    match level {
        "ERROR" => 0,
        "WARN" => 1,
        "INFO" => 2,
        "DEBUG" => 3,
        _ => 4,
    }
}

/// A crash's location without the folders of the computer that built the program, which can have a person's name in
/// them. The toolkit's own files are relative already; a library keeps its path in the registry, anything else only
/// its file name.
fn without_folders(location: &str) -> &str {
    let absolute = location.starts_with(['/', '\\']) || location.as_bytes().get(1) == Some(&b':');
    if !absolute {
        return location;
    }
    match location.rsplit_once(r"\registry\src\") {
        Some((_, library)) => library,
        None => location.rsplit(['/', '\\']).next().unwrap_or_default(),
    }
}

/// The newest `limit` lines at or above `level`, newest first, from the newest log files in `dir`.
pub(crate) fn recent_lines(dir: &Path, level: &str, limit: usize) -> Vec<LogLine> {
    let most = rank(&level.to_ascii_uppercase());
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|e| {
            e.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "log"))
                .collect()
        })
        .unwrap_or_default();
    // Daily files are named by date, so name order is time order.
    files.sort();
    let mut out = Vec::new();
    for file in files.iter().rev() {
        let Ok(f) = std::fs::File::open(file) else {
            continue;
        };
        // Split as bytes: a line cut inside a character (the computer lost power) is skipped alone, not all after it.
        // Only the newest are kept as they are read: a day's log can be large.
        let wanted = limit - out.len();
        let mut lines = VecDeque::new();
        BufReader::new(f)
            .split(b'\n')
            .map_while(Result::ok)
            .filter_map(|l| {
                let v: serde_json::Value = serde_json::from_slice(&l).ok()?;
                let level = v["level"].as_str()?.to_owned();
                let code = v["fields"]["code"].as_str();
                (rank(&level) <= most).then(|| LogLine {
                    at: v["timestamp"].as_str().unwrap_or_default().to_owned(),
                    level,
                    target: v["target"].as_str().unwrap_or_default().to_owned(),
                    line: v["line_number"].as_u64(),
                    location: v["fields"]["location"]
                        .as_str()
                        .filter(|_| code.is_some_and(|c| c == "desktop.panic"))
                        .map(|l| without_folders(l).to_owned()),
                    code: code.map(str::to_owned),
                    message: v["fields"]["message"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                })
            })
            .for_each(|line| {
                lines.push_back(line);
                if lines.len() > wanted {
                    lines.pop_front();
                }
            });
        out.extend(lines.into_iter().rev());
        if out.len() >= limit {
            break;
        }
    }
    out
}

async fn check(s: &DiagnosticsState) -> Connections {
    let auth = s.twitch.read().await.clone();
    let signed_in = matches!(auth.status(), AuthStatus::SignedIn { .. });
    let up = (s.eventsub_up)();
    let (latency, subscriptions, missing) = if signed_in {
        let granted = auth.token().map(|t| t.scopes).unwrap_or_default();
        let helix = Helix::new(&s.helix, auth, s.http.clone());
        let start = Instant::now();
        match helix
            .get_json("/eventsub/subscriptions?status=enabled")
            .await
        {
            Ok(body) => (
                Some(u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)),
                body["total"].as_u64(),
                body["data"]
                    .as_array()
                    .filter(|_| up)
                    .map(|rows| {
                        let made: Vec<_> = rows.iter().filter_map(|r| r["type"].as_str()).collect();
                        missing_subscriptions(&granted, &made)
                    })
                    .unwrap_or_default(),
            ),
            Err(_) => (None, None, Vec::new()),
        }
    } else {
        (None, None, Vec::new())
    };
    Connections {
        twitch_signed_in: signed_in,
        twitch_latency_ms: latency,
        eventsub_connected: up,
        eventsub_subscriptions: subscriptions,
        eventsub_missing: missing.into_iter().map(str::to_owned).collect(),
        // A connected OBS always has a scene.
        obs_connected: !s.obs.borrow().scenes.is_empty(),
    }
}

/// Checks the connections now (one Helix call when signed in).
#[utoipa::path(
    get,
    path = "/api/admin/diagnostics/connections",
    tag = "admin",
    responses((status = 200, body = Connections))
)]
pub(crate) async fn connections(State(s): State<DiagnosticsState>) -> Json<Connections> {
    Json(check(&s).await)
}

/// The latest 200 log lines at or above a level, newest first.
#[utoipa::path(
    get,
    path = "/api/admin/diagnostics/logs",
    tag = "admin",
    params(LogQuery),
    responses((status = 200, body = Vec<LogLine>))
)]
pub(crate) async fn logs(
    State(s): State<DiagnosticsState>,
    Query(q): Query<LogQuery>,
) -> Json<Vec<LogLine>> {
    let dir = s.data_dir.join(toolkit_core::paths::LOGS);
    let level = q.level.unwrap_or_else(|| "info".into());
    let lines = tokio::task::spawn_blocking(move || recent_lines(&dir, &level, LOG_LINES))
        .await
        .unwrap_or_default();
    Json(lines)
}

/// A report to share when asking for help: versions, connections, modules turned off and the latest warnings and
/// errors as time, level, place in the program and code only, and where a crash happened.
#[utoipa::path(
    get,
    path = "/api/admin/diagnostics/report",
    tag = "admin",
    responses((status = 200, body = DiagnosticReport))
)]
pub(crate) async fn report(State(s): State<DiagnosticsState>) -> Json<DiagnosticReport> {
    let connections = check(&s).await;
    let dir = s.data_dir.join(toolkit_core::paths::LOGS);
    let lines = tokio::task::spawn_blocking(move || recent_lines(&dir, "warn", LOG_LINES))
        .await
        .unwrap_or_default();
    Json(DiagnosticReport {
        app_version: s.app_version.clone(),
        generated_at: time::secs(Timestamp::now()),
        port: s.port,
        connections,
        overlays: s.overlays.counts(),
        disabled_modules: s
            .modules
            .list()
            .into_iter()
            .filter(|m| !m.enabled)
            .map(|m| m.id.to_owned())
            .collect(),
        log: lines.into_iter().map(ReportLine::from).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_lines_are_read_newest_first_by_level_and_the_report_drops_messages() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let line = |at: &str, level: &str, code: Option<&str>, message: &str| {
            let mut fields = serde_json::json!({ "message": message });
            if let Some(c) = code {
                fields["code"] = c.into();
            }
            let target = "integrations::twitch::eventsub";
            serde_json::json!({ "timestamp": at, "level": level, "fields": fields, "target": target, "line_number": 7 })
                .to_string()
        };
        std::fs::write(
            dir.join("streamer-toolkit.2026-11-21.log"),
            [
                line(
                    "2026-11-21T10:00:00Z",
                    "ERROR",
                    Some("chat.storage_failed"),
                    "viewer 小魚 (12345) token=abc",
                ),
                line("2026-11-21T10:00:01Z", "INFO", None, "started"),
            ]
            .join("\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("streamer-toolkit.2026-11-22.log"),
            [
                line(
                    "2026-11-22T09:00:00Z",
                    "WARN",
                    Some("obs.unreachable"),
                    "obs",
                ),
                "not json".into(),
            ]
            .join("\n"),
        )
        .unwrap();

        let warn = recent_lines(&dir, "warn", 10);
        assert_eq!(
            warn.iter().map(|l| l.at.as_str()).collect::<Vec<_>>(),
            ["2026-11-22T09:00:00Z", "2026-11-21T10:00:00Z"]
        );
        assert_eq!(recent_lines(&dir, "info", 10).len(), 3);
        assert_eq!(recent_lines(&dir, "info", 1).len(), 1);
        // The limit keeps the newest of a file, not the first read.
        assert_eq!(recent_lines(&dir, "info", 2)[1].at, "2026-11-21T10:00:01Z");

        let report: Vec<ReportLine> = warn.into_iter().map(ReportLine::from).collect();
        assert_eq!(report[0].target, "integrations::twitch::eventsub");
        assert_eq!(report[0].line, Some(7));
        let text = serde_json::to_string(&report).unwrap();
        for secret in ["小魚", "12345", "token", "abc"] {
            assert!(!text.contains(secret), "{secret}");
        }
        assert_eq!(report[1].code.as_deref(), Some("chat.storage_failed"));
    }

    #[test]
    fn the_report_has_the_code_of_an_error_without_the_rest_of_its_text() {
        let code = |code: &str| {
            let line = LogLine {
                at: "2026-11-21T10:00:00Z".into(),
                level: "ERROR".into(),
                target: "songs".into(),
                line: None,
                code: Some(code.into()),
                message: "m".into(),
                location: None,
            };
            ReportLine::from(line).code
        };
        for (whole, kept) in [
            ("songs.not_found", Some("songs.not_found")),
            (
                "songs.storage_failed: error returned from database: near \"小魚\"",
                Some("songs.storage_failed"),
            ),
            ("no such group", None),
            // Could be a viewer's login.
            ("some_viewer", None),
            ("小魚.kai: x", None),
        ] {
            assert_eq!(code(whole).as_deref(), kept, "{whole}");
        }
    }

    #[test]
    fn a_crash_location_names_no_folder_of_the_computer_that_built_it() {
        for (location, shown) in [
            (r"crates\host\src\lib.rs:1:2", r"crates\host\src\lib.rs:1:2"),
            (
                r"C:\Users\someone\.cargo\registry\src\index\axum-0.8\src\lib.rs:1:2",
                r"index\axum-0.8\src\lib.rs:1:2",
            ),
            (
                r"D:\someone\registry\src\index\axum-0.8\src\lib.rs:1:2",
                r"index\axum-0.8\src\lib.rs:1:2",
            ),
            (r"C:\Users\someone\deps\src\lib.rs:1:2", "lib.rs:1:2"),
            (r"\\server\someone\lib.rs:1:2", "lib.rs:1:2"),
            (
                "/rustc/0a1b/library/core/src/option.rs:1:2",
                "option.rs:1:2",
            ),
            ("unknown", "unknown"),
        ] {
            assert_eq!(without_folders(location), shown);
        }
    }

    #[test]
    fn a_broken_line_hides_no_later_one_and_only_a_crash_says_where_it_happened() {
        let tmp = tempfile::tempdir().unwrap();
        let line = |code: &str, location: &str| {
            serde_json::json!({ "timestamp": "t", "level": "ERROR", "fields": {
                "message": "m", "code": code, "location": location,
            }})
            .to_string()
        };
        let ours = "crates/host/src/lib.rs:1:2";
        let mut log = "{\"level\":\"ERROR\",\"fields\":{\"message\":\"魚"
            .as_bytes()
            .to_vec();
        // Cut inside the last character.
        log.pop();
        log.extend(
            format!(
                "\n{}\r\n{}\n{}\n",
                line("obs.unreachable", ours),
                line("desktop.panic", ours),
                line("desktop.panic", r"C:\Users\someone\deps\lib.rs:3:4")
            )
            .bytes(),
        );
        std::fs::write(tmp.path().join("streamer-toolkit.2026-11-21.log"), log).unwrap();

        let report: Vec<ReportLine> = recent_lines(tmp.path(), "error", 10)
            .into_iter()
            .map(ReportLine::from)
            .collect();
        assert_eq!(
            report
                .iter()
                .map(|l| (l.code.as_deref().unwrap(), l.location.as_deref()))
                .collect::<Vec<_>>(),
            [
                ("desktop.panic", Some("lib.rs:3:4")),
                ("desktop.panic", Some(ours)),
                ("obs.unreachable", None),
            ]
        );
    }
}
