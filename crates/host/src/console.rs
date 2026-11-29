//! The remote console (docs/design/pairing.md): a second listener, with a router of its own, for a paired OBS dock or
//! browser. Off by default and bound to `127.0.0.1` only. It never serves the admin UI, overlays, templates or media,
//! never accepts the admin token, and allows only the routes listed in [`router`] (default deny); every request passes
//! [`checks`] first. The main listener never reads its cookies.

use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
};

use axum::{
    Json, Router,
    extract::{Request, State, WebSocketUpgrade, ws::Message},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use tokio::{
    net::TcpListener,
    sync::{Mutex, watch},
    task::JoinHandle,
};
use toolkit_core::settings;
use utoipa::ToSchema;

/// The console port of a release build; dev builds use the next one (decided by apps/desktop).
pub const DEFAULT_PORT: u16 = 47820;
/// The header every state-changing console request carries: forms cannot send it, and a cross-origin `fetch` with it
/// needs a preflight, which the console never answers.
const CUSTOM_HEADER: &str = "x-toolkit-console";
/// Strict: nothing inline, nothing from elsewhere, never framed.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; \
base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// Whether the console listens, and why not when it should.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum ConsoleStatus {
    Off,
    Listening {
        port: u16,
    },
    /// Switched on but not listening: `console.port_in_use`, `console.port_invalid` or `console.unavailable`.
    Failed {
        port: u16,
        code: String,
    },
}

/// A port the broadcaster may pick: unprivileged, and never the main listener's.
pub(crate) fn valid_port(port: u16, main_port: u16) -> bool {
    port >= 1024 && port != main_port
}

struct Running {
    port: u16,
    task: JoinHandle<()>,
}

/// Starts, stops and moves the console listener as `settings.json` says (`console`).
pub(crate) struct Console {
    data_dir: PathBuf,
    main_port: u16,
    default_port: u16,
    extra_origins: Vec<String>,
    running: Mutex<Option<Running>>,
    status: watch::Sender<ConsoleStatus>,
    /// Bumped whenever the listener stops: requests still on an old connection and open sockets of an earlier
    /// listener end.
    generation: watch::Sender<u64>,
}

impl Console {
    pub(crate) fn new(
        data_dir: PathBuf,
        main_port: u16,
        default_port: u16,
        extra_origins: Vec<String>,
    ) -> Arc<Self> {
        Arc::new(Self {
            data_dir,
            main_port,
            default_port,
            extra_origins,
            running: Mutex::new(None),
            status: watch::Sender::new(ConsoleStatus::Off),
            generation: watch::Sender::new(0),
        })
    }

    pub(crate) fn status(&self) -> ConsoleStatus {
        self.status.borrow().clone()
    }

    /// Follows the saved settings: starts, stops or moves the listener. One change at a time.
    pub(crate) async fn apply(self: &Arc<Self>) {
        let saved = settings::load(&self.data_dir).console.unwrap_or_default();
        let port = saved.port.unwrap_or(self.default_port);
        let mut running = self.running.lock().await;
        let wanted = saved.enabled.then_some(port);
        if running.as_ref().map(|r| r.port) == wanted && wanted.is_some() {
            return;
        }
        if let Some(old) = running.take() {
            old.task.abort();
            self.generation.send_modify(|g| *g += 1);
            tracing::info!(port = old.port, "console stopped");
        }
        let Some(port) = wanted else {
            self.status.send_replace(ConsoleStatus::Off);
            return;
        };
        // A saved port is checked; the default (0 in tests: any free port) is trusted.
        if saved.port.is_some() && !valid_port(port, self.main_port) {
            self.fail(port, "console.port_invalid");
            return;
        }
        let listener = match TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await
        {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                self.fail(port, "console.port_in_use");
                return;
            }
            Err(e) => {
                tracing::warn!(error = %e, port, "console not started");
                self.fail(port, "console.unavailable");
                return;
            }
        };
        let bound = listener.local_addr().map_or(port, |a| a.port());
        let app = router(self.state(bound));
        let task = tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                tracing::warn!(error = %e, "console listener ended");
            }
        });
        *running = Some(Running { port, task });
        self.status
            .send_replace(ConsoleStatus::Listening { port: bound });
        tracing::info!(port = bound, "console listening");
    }

    fn fail(&self, port: u16, code: &str) {
        tracing::warn!(code, port, "console not started");
        self.status.send_replace(ConsoleStatus::Failed {
            port,
            code: code.into(),
        });
    }

    fn state(self: &Arc<Self>, port: u16) -> ConsoleState {
        let hosts = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
        let mut origins: Vec<String> = hosts.iter().map(|h| format!("http://{h}")).collect();
        origins.extend(self.extra_origins.iter().cloned());
        ConsoleState {
            hosts: Arc::new(hosts),
            origins: Arc::new(origins),
            generation: *self.generation.borrow(),
            stopped: self.generation.subscribe(),
        }
    }
}

#[derive(Clone)]
struct ConsoleState {
    hosts: Arc<Vec<String>>,
    origins: Arc<Vec<String>>,
    /// The listener this router serves; once `stopped` moves past it, nothing is served any more.
    generation: u64,
    stopped: watch::Receiver<u64>,
}

impl ConsoleState {
    fn current(&self) -> bool {
        *self.stopped.borrow() == self.generation
    }
}

/// Admin routes on the main listener; the caller adds the token check.
pub(crate) fn admin_routes(console: Arc<Console>) -> Router {
    Router::new()
        .route("/api/admin/console", get(console_status))
        .with_state(console)
}

/// Whether the remote console listens, on which port, or why it does not.
#[utoipa::path(get, path = "/api/admin/console", tag = "admin", responses((status = 200, body = ConsoleStatus)))]
pub(crate) async fn console_status(State(console): State<Arc<Console>>) -> Json<ConsoleStatus> {
    Json(console.status())
}

/// The allowlist: these routes and nothing else (every other path is 404, every other method 405). A `GET` here never
/// changes anything.
fn router(state: ConsoleState) -> Router {
    Router::new()
        .route("/", get(page))
        .route("/api/console/session", get(session))
        .route("/ws/console", get(socket))
        .fallback(|| async { StatusCode::NOT_FOUND })
        .with_state(state.clone())
        .layer(middleware::from_fn_with_state(state, checks))
        .layer(middleware::from_fn(headers))
}

/// Routes anyone who passed the Host and Origin checks may reach without a session.
fn public(method: &Method, path: &str) -> bool {
    *method == Method::GET && path == "/"
}

/// In order: the listener still runs, the Host header, the Origin of state-changing requests and WebSockets, the
/// custom header of state-changing requests, then a session for everything not public.
async fn checks(State(s): State<ConsoleState>, req: Request, next: Next) -> Response {
    if !s.current() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let verdict = {
        let text = |name| {
            req.headers()
                .get(name)
                .and_then(|v: &HeaderValue| v.to_str().ok())
        };
        let host_ok = text(header::HOST).is_some_and(|h| s.hosts.iter().any(|a| a == h));
        let is_ws = text(header::UPGRADE).is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
        let changes_state = !matches!(*req.method(), Method::GET | Method::HEAD);
        let origin_ok = text(header::ORIGIN).is_some_and(|o| s.origins.iter().any(|a| a == o));
        let custom_ok = req
            .headers()
            .get(CUSTOM_HEADER)
            .is_some_and(|v| v.as_bytes() == b"1");
        if !host_ok || ((is_ws || changes_state) && !origin_ok) || (changes_state && !custom_ok) {
            Err(StatusCode::FORBIDDEN)
        } else if !public(req.method(), req.uri().path()) && !has_session(&req) {
            Err(StatusCode::UNAUTHORIZED)
        } else {
            Ok(())
        }
    };
    match verdict {
        Err(status) => status.into_response(),
        Ok(()) => next.run(req).await,
    }
}

/// Whether the request carries a valid device session. None exists until devices can pair.
fn has_session(_req: &Request) -> bool {
    false
}

async fn headers(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CSP),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    res
}

/// Until the console page exists: says this is the console and that the device is not paired.
async fn page() -> Html<&'static str> {
    Html(
        "<!doctype html><html lang=\"zh-Hant-TW\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Streamer Toolkit 遙控台</title><h1>遙控台</h1><p>這個裝置尚未配對。</p></html>",
    )
}

/// The paired device. Reached only with a session.
async fn session() -> StatusCode {
    StatusCode::UNAUTHORIZED
}

/// The console's event stream. Reached only with a session; ends when the listener stops.
async fn socket(State(s): State<ConsoleState>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |mut socket| async move {
        let mut stopped = s.stopped.clone();
        loop {
            tokio::select! {
                _ = stopped.changed() => {
                    let _ = socket.send(Message::Close(None)).await;
                    return;
                }
                incoming = socket.recv() => match incoming {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                    Some(Ok(_)) => {}
                },
            }
        }
    })
}
