//! Local Host: HTTP + WebSocket bound to 127.0.0.1 (see docs/architecture.md §5).

mod admin;
mod after_numbers;
mod backup;
mod bot_ports;
mod card_packs;
mod chat_display;
mod chat_dock;
mod chat_filter_ports;
mod chat_log;
mod chat_roles;
mod chat_window;
mod compose;
mod console;
mod contests;
mod credits;
pub mod db;
mod diagnostics;
mod event_feed;
mod file_checks;
mod file_name;
mod home_tiles;
mod hotkeys;
mod image_sizes;
mod language;
mod leaderboard;
mod limits;
mod mic_avatar;
mod mixer;
mod modes;
mod obs;
mod openapi;
mod overlay;
mod overlay_test;
mod performance;
mod profiles;
mod queue;
mod rehearsal;
mod router;
mod services;
mod shoutout_suggestions;
mod song_events;
mod source_settings;
mod stream_events;
mod stream_summary;
mod tab_bar;
mod template_store;
mod templates;
mod text_size;
mod theme;
mod update;
mod vtuber_plus;

/// The lowest port a broadcaster may pick for the app's own listeners: the first unprivileged one.
pub const PORT_MIN: u16 = 1024;

pub use backup::{BackupError, apply_pending, restore_pending};
pub use console::DEFAULT_PORT as CONSOLE_DEFAULT_PORT;
pub use hotkeys::Hotkeys;
pub use limits::limits;
pub use openapi::openapi;

pub use alerts::Timing as AlertTiming;
pub use chat::ChatService;
pub use checkin::Timing as CheckinTiming;
pub use toolkit_core::presentation::DEFAULT_GAP as PRESENTATION_GAP;
pub use toolkit_core::{DEFAULT_PORT, paths, settings};

use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
};

use integrations::secrets::SecretStore;
use secrecy::SecretString;

use axum::{
    Router,
    body::Body,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, Uri, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use rust_embed::Embed;
use tokio::net::TcpListener;

// frame-src is added per port by `PageCsp`.
const ADMIN_CSP: &str = "default-src 'none'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost; \
style-src 'self' 'unsafe-inline'; img-src 'self' data: https://static-cdn.jtvnw.net; font-src 'self' data:; \
media-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
/// Every overlay page, before `PageCsp` adds `connect-src` (with this port's WebSocket) and `frame-src`. Images from
/// elsewhere only from Twitch's image CDN (emotes, badges, avatars); templates bring their own fonts.
const OVERLAY_CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data: https://static-cdn.jtvnw.net; font-src 'self' data:; media-src 'self'; object-src 'none'; \
base-uri 'none'";
/// Template and card pack files (`/templates/`): no script at all, nothing from elsewhere, never framed.
const TEMPLATE_CSP: &str = "default-src 'none'; script-src 'none'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data:; font-src 'self' data:; media-src 'self'; base-uri 'none'; frame-ancestors 'none'";
/// The only pages the admin window may frame: the built-in overlays that take the theme and text size, as the
/// previews of 畫面工具's overlay look, of templates and of the card style, all in `sandbox="allow-scripts"` iframes. The release IPC
/// capability covers the whole Host origin, so no other same-origin page may be framed.
const PREVIEW_PATHS: [&str; 10] = [
    "/overlay/chat/",
    "/overlay/alerts/",
    "/overlay/checkin/",
    "/overlay/break/",
    "/overlay/warnings/",
    "/overlay/leaderboard/",
    "/overlay/polls/",
    "/overlay/songs/",
    "/overlay/counter/",
    "/overlay/marathon/",
];

/// The CSP of each kind of built page, for this Host's addresses.
#[derive(Clone)]
pub(crate) struct PageCsp {
    admin: HeaderValue,
    overlay: HeaderValue,
    clip: HeaderValue,
    chat_window: HeaderValue,
}

impl PageCsp {
    fn new(hosts: &[String]) -> Self {
        let value = |s: String| HeaderValue::from_str(&s).expect("hosts are ASCII");
        let frames: Vec<String> = hosts
            .iter()
            .flat_map(|h| PREVIEW_PATHS.map(|p| format!("http://{h}{p}")))
            .collect();
        // Listed, not left to `'self'`: older browsers do not count `ws:` as `'self'`.
        let ws: Vec<String> = hosts.iter().map(|h| format!("ws://{h}")).collect();
        let connect = format!("connect-src 'self' {}", ws.join(" "));
        Self {
            admin: value(format!("{ADMIN_CSP}; frame-src {}", frames.join(" "))),
            // Framed only by the admin window's previews, which this same Host serves.
            overlay: value(format!(
                "{OVERLAY_CSP}; {connect}; frame-src 'none'; frame-ancestors 'self'"
            )),
            // The clip overlay may frame Twitch's official clip embed and nothing else.
            clip: value(format!(
                "{OVERLAY_CSP}; {connect}; frame-src https://clips.twitch.tv; frame-ancestors 'none'"
            )),
            // 桌面置頂聊天室 drags and closes its own window over Tauri IPC, and is never framed.
            chat_window: value(format!(
                "{OVERLAY_CSP}; {connect} ipc: http://ipc.localhost; frame-src 'none'; frame-ancestors 'none'"
            )),
        }
    }

    /// The CSP for a built file, by its path; none for shared assets.
    fn for_file(&self, path: &str) -> Option<&HeaderValue> {
        if path.starts_with("admin/") {
            Some(&self.admin)
        } else if path.starts_with("overlay/clip/") {
            Some(&self.clip)
        } else if path.starts_with("overlay/chat-window/") {
            Some(&self.chat_window)
        } else if path.starts_with("overlay/") {
            Some(&self.overlay)
        } else {
            None
        }
    }
}

#[derive(Embed)]
#[folder = "../../apps/web/dist"]
struct Web;

pub struct HostConfig {
    pub port: u16,
    /// Extra allowed origins, e.g. the Vite dev server in dev mode (decided by apps/desktop).
    pub extra_origins: Vec<String>,
    /// Per-launch random token required by `/api/admin`; never written to disk.
    pub admin_token: SecretString,
    /// The data folder this copy owns (`settings.json`, logs, later the database).
    pub data_dir: PathBuf,
    /// Where the broadcaster's Twitch tokens live (Windows Credential Manager in production).
    pub twitch_secrets: Arc<dyn SecretStore>,
    pub twitch: TwitchEndpoints,
    /// Where the obs-websocket password lives (Windows Credential Manager in production).
    pub obs_secrets: Arc<dyn SecretStore>,
    /// Where the bot account's Twitch tokens live, apart from the broadcaster's.
    pub bot_secrets: Arc<dyn SecretStore>,
    /// How long alerts show; the default except in tests.
    pub alert_timing: AlertTiming,
    /// How long stamp cards show; the default except in tests.
    pub checkin_timing: CheckinTiming,
    /// The pause between two alerts or stamp cards; [`PRESENTATION_GAP`] except in tests.
    pub presentation_gap: std::time::Duration,
    /// The database, opened and migrated by [`db::open`] before the Host starts.
    pub db: db::SqlitePool,
    /// The app's version, recorded in backups and compared with the newest release.
    pub app_version: String,
    /// GitHub's latest-release API for the new-version notice; `None` (dev builds, tests): never checked.
    pub latest_release_url: Option<String>,
    /// Restarts the app; a confirmed restore is applied on the next start.
    pub restart: Arc<dyn Fn() + Send + Sync>,
    /// Told the chat window's click-through setting each time it is saved; the desktop app applies it to an open
    /// window.
    pub chat_window_click_through: Arc<dyn Fn(bool) + Send + Sync>,
    /// Told when the global shortcuts to register may have changed; the desktop app reads them from
    /// [`BoundHost::hotkeys`].
    pub hotkeys_changed: Arc<dyn Fn() + Send + Sync>,
    /// The remote console's port unless the broadcaster saved another ([`CONSOLE_DEFAULT_PORT`] in release builds;
    /// 0 in tests: any free port).
    pub console_default_port: u16,
}

/// Twitch addresses; tests point them at fake services.
#[derive(Clone)]
pub struct TwitchEndpoints {
    pub oauth: String,
    pub helix: String,
    pub eventsub: String,
    /// Anonymous chat over IRC, read only for Twitch's first-chat mark.
    pub irc: String,
}

impl Default for TwitchEndpoints {
    fn default() -> Self {
        use integrations::twitch::{auth, eventsub, helix, irc};
        Self {
            oauth: auth::OAUTH_BASE.into(),
            helix: helix::HELIX_BASE.into(),
            eventsub: eventsub::EVENTSUB_URL.into(),
            irc: irc::IRC_URL.into(),
        }
    }
}

impl TwitchEndpoints {
    /// The fake Twitch of `crates/fakes` at `<host>:<port>`; only this machine (the host exactly `127.0.0.1` or
    /// `localhost`), so a setting can never send a signed-in app elsewhere.
    pub fn fake(addr: &str) -> Option<Self> {
        let (host, port) = addr.trim().rsplit_once(':')?;
        let port = port.parse::<u16>().ok().filter(|p| *p != 0)?;
        if host != "127.0.0.1" && host != "localhost" {
            return None;
        }
        let base = format!("{host}:{port}");
        Some(Self {
            oauth: format!("http://{base}/oauth2"),
            helix: format!("http://{base}/helix"),
            eventsub: format!("ws://{base}/eventsub"),
            irc: format!("ws://{base}/irc"),
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HostError {
    #[error("port {0} is already in use")]
    PortInUse(u16),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub struct BoundHost {
    listener: TcpListener,
    router: Router,
    port: u16,
    exit_work: ExitWork,
    hotkeys: Arc<Hotkeys>,
}

/// What still has to reach the database before the app closes.
#[derive(Clone)]
pub struct ExitWork {
    chat: Arc<ChatService>,
    played: tokio_util::task::TaskTracker,
}

impl ExitWork {
    /// Waits up to `within` for the chat already accepted and the results of redemptions already played. Storage
    /// retries a failing database for long; closing must still close.
    pub async fn finish(&self, within: std::time::Duration) {
        self.played.close();
        let (chat, played) = tokio::join!(
            self.chat.drain(within),
            tokio::time::timeout(within, self.played.wait()),
        );
        if !chat {
            tracing::error!(
                missed = self.chat.missed_writes(),
                "chat writes still pending at exit; leaving them unsaved"
            );
        }
        if played.is_err() {
            tracing::error!(
                missed = self.played.len(),
                "what redemptions played still pending at exit; leaving it unsaved"
            );
        }
    }
}

/// Another program has the port, or Windows keeps it for one (Hyper-V, WSL or Docker reserve ranges; binding there
/// answers "permission denied"). Either way only another port helps.
pub(crate) fn port_taken(kind: std::io::ErrorKind) -> bool {
    use std::io::ErrorKind::{AddrInUse, PermissionDenied};
    matches!(kind, AddrInUse | PermissionDenied)
}

/// Binds before serving so the caller can open the port-change page when the port is taken.
/// Port 0 picks a free port; the Host and Origin allowlists use the port actually bound.
pub async fn bind(mut config: HostConfig) -> Result<BoundHost, HostError> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
    let listener = TcpListener::bind(addr).await.map_err(|e| match e.kind() {
        kind if port_taken(kind) => HostError::PortInUse(config.port),
        _ => HostError::Io(e),
    })?;
    config.port = listener.local_addr()?.port();
    let port = config.port;
    let (router, exit_work, hotkeys) = router_with_handles(config)?;
    Ok(BoundHost {
        listener,
        router,
        port,
        exit_work,
        hotkeys,
    })
}

impl BoundHost {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn exit_work(&self) -> ExitWork {
        self.exit_work.clone()
    }

    pub fn hotkeys(&self) -> Arc<Hotkeys> {
        self.hotkeys.clone()
    }

    pub async fn serve(self) -> std::io::Result<()> {
        axum::serve(self.listener, self.router).await
    }
}

#[derive(Clone)]
struct Guard {
    hosts: Vec<String>,
    origins: Vec<String>,
}

impl Guard {
    fn new(config: &HostConfig) -> Self {
        let hosts = vec![
            format!("127.0.0.1:{}", config.port),
            format!("localhost:{}", config.port),
        ];
        let mut origins: Vec<String> = hosts.iter().map(|h| format!("http://{h}")).collect();
        origins.extend(config.extra_origins.iter().cloned());
        Self { hosts, origins }
    }
}

pub fn router(config: HostConfig) -> Result<Router, HostError> {
    router_with_handles(config).map(|(router, ..)| router)
}
type Handles = (Router, ExitWork, Arc<Hotkeys>);
fn router_with_handles(config: HostConfig) -> Result<Handles, HostError> {
    let composed = compose::compose(config)?;
    let exit_work = ExitWork {
        chat: composed.chat.clone(),
        played: composed.played.clone(),
    };
    let hotkeys = composed.hotkeys.clone();
    Ok((router::router(composed), exit_work, hotkeys))
}

/// Blocks DNS rebinding (Host header) and cross-site WebSocket / state-changing requests (Origin).
async fn guard(State(g): State<Guard>, req: Request, next: Next) -> Response {
    // Scoped so the borrow of `req` ends before `.await` (keeps the future `Send`).
    let allowed = {
        let header_str = |name| {
            req.headers()
                .get(name)
                .and_then(|v: &HeaderValue| v.to_str().ok())
        };
        let host_ok = header_str(header::HOST).is_some_and(|h| g.hosts.iter().any(|a| a == h));
        let is_ws =
            header_str(header::UPGRADE).is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
        let changes_state = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
        let origin_ok =
            header_str(header::ORIGIN).is_some_and(|o| g.origins.iter().any(|a| a == o));
        host_ok && (origin_ok || !(is_ws || changes_state))
    };
    if !allowed {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(req).await
}

fn static_file(uri: &Uri, csp: &PageCsp) -> Response {
    let path = uri.path().trim_start_matches('/').trim_end_matches('/');
    // The remote console page is the console listener's alone (console.rs).
    if path == "console" || path.starts_with("console/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let candidates = [path.to_owned(), format!("{path}/index.html")];
    let found = candidates
        .iter()
        .find_map(|p| Web::get(p).map(|f| (p.clone(), f)));
    // The admin UI is an SPA: unknown /admin/* paths fall back to its index.
    let found = found.or_else(|| {
        (path == "admin" || path.starts_with("admin/"))
            .then(|| Web::get("admin/index.html").map(|f| ("admin/index.html".to_owned(), f)))
            .flatten()
    });
    let Some((file_path, file)) = found else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let mime = mime_guess::from_path(&file_path).first_or_octet_stream();
    let mut res = Response::new(Body::from(file.data.into_owned()));
    let headers = res.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime.as_ref()).unwrap(),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Some(policy) = csp.for_file(&file_path) {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy.clone());
    }
    if file_path.starts_with("admin/") {
        headers.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
    } else if file_path.starts_with("assets/") {
        // Shared public chunks; the sandboxed (null-origin) preview iframe loads them via CORS.
        headers.insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static("*"),
        );
    }
    res
}

#[cfg(test)]
mod tests;
