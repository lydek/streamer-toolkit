//! The remote console (docs/design/pairing.md): a second listener, with a router of its own, for a paired OBS dock or
//! browser. Off by default and bound to `127.0.0.1` only. It never serves the admin UI, overlays, templates or media,
//! never accepts the admin token, and allows only the routes listed in [`router`] (default deny); every request passes
//! [`checks`] first. The main listener never reads its cookies. Pairing is managed on the main listener only
//! ([`admin_routes`]); the console has no route that lists, adds or revokes devices.

mod devices;

use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Request, State, WebSocketUpgrade, ws::Message},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    net::TcpListener,
    sync::{Mutex, watch},
    task::JoinHandle,
};
use toolkit_core::{bus::EventBus, settings};
use utoipa::ToSchema;

use crate::admin::{ErrorBody, error};
use devices::PairError;
#[cfg(test)]
pub(crate) use devices::hash as devices_hash;
pub(crate) use devices::{
    CODE_DIGITS, ConsoleDevicesEvent, DEVICE_NAME_MAX, Device, Devices, DevicesPayload,
    MAX_DEVICES, PairingCode,
};
#[cfg(test)]
pub(crate) use {reduced as console_reduced, sent as console_event};

/// The console port of a release build; dev builds use the next one (decided by apps/desktop).
pub const DEFAULT_PORT: u16 = 47820;
/// The header every state-changing console request carries: forms cannot send it, and a cross-origin `fetch` with it
/// needs a preflight, which the console never answers.
const CUSTOM_HEADER: &str = "x-toolkit-console";
/// Strict: nothing inline, nothing from elsewhere, never framed.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; \
base-uri 'none'; form-action 'self'; frame-ancestors 'none'";
/// The session cookie lasts as long as browsers allow; the Host ends it after 90 idle days or on revocation.
const COOKIE_MAX_AGE_SECS: u32 = 400 * 24 * 60 * 60;
/// Every failed pairing waits the same, whatever the reason.
/// How long one send to a console page may take; a page that stops reading is dropped, so it cannot hold up a
/// revoke or the listener stopping.
const SEND_TIMEOUT: Duration = if cfg!(test) {
    Duration::from_secs(1)
} else {
    Duration::from_secs(5)
};
const PAIR_FAIL_DELAY: Duration = if cfg!(test) {
    Duration::from_millis(20)
} else {
    Duration::from_millis(500)
};
/// `/pair` takes a code and a name; nothing bigger.
const PAIR_BODY_LIMIT: usize = 1024;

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
    port >= crate::PORT_MIN && port != main_port
}

struct Running {
    port: u16,
    task: JoinHandle<()>,
}

/// Starts, stops and moves the console listener as `settings.json` says (`console`), and keeps its devices.
pub(crate) struct Console {
    data_dir: PathBuf,
    main_port: u16,
    default_port: u16,
    extra_origins: Vec<String>,
    devices: Arc<Devices>,
    bus: Arc<EventBus>,
    /// The allowed actions (`/api/console/*`), each module's handlers with their state; see [`router`].
    actions: Router,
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
        bus: Arc<EventBus>,
        actions: Router,
    ) -> Arc<Self> {
        Arc::new(Self {
            devices: Devices::load(&data_dir, bus.clone()),
            bus,
            actions,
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

    #[cfg(test)]
    pub(crate) fn devices(&self) -> &Arc<Devices> {
        &self.devices
    }

    fn saved(&self) -> settings::ConsoleSettings {
        settings::load(&self.data_dir).console.unwrap_or_default()
    }

    fn view(&self) -> ConsoleView {
        let saved = self.saved();
        ConsoleView {
            enabled: saved.enabled,
            port: saved.port.unwrap_or(self.default_port),
            status: self.status(),
        }
    }

    /// Follows the saved settings: starts, stops or moves the listener. One change at a time.
    pub(crate) async fn apply(self: &Arc<Self>) {
        let saved = self.saved();
        let port = saved.port.unwrap_or(self.default_port);
        let mut running = self.running.lock().await;
        let wanted = saved.enabled.then_some(port);
        if running.as_ref().map(|r| r.port) == wanted && wanted.is_some() {
            return;
        }
        if let Some(old) = running.take() {
            old.task.abort();
            self.generation.send_modify(|g| *g += 1);
            // Not listening from here on, before anything waits: a code asked for now is refused, and one shown for
            // the listener that is gone could only pair on the next one by surprise.
            self.status.send_replace(ConsoleStatus::Off);
            self.devices.cancel_code();
            tracing::info!(port = old.port, "console stopped");
            // Wait until the listener is dropped, so the port is free for the next bind.
            let _ = old.task.await;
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
        // Devices paired on another port (a restored or edited settings.json) are revoked before anything is served.
        self.devices.listen_on(bound);
        let app = router(self.state(bound), self.actions.clone());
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
            // Per port, so a release and a dev build on one computer never overwrite each other's cookie.
            cookie: format!("st_console_{port}").into(),
            devices: self.devices.clone(),
            bus: self.bus.clone(),
            generation: *self.generation.borrow(),
            stopped: self.generation.subscribe(),
        }
    }
}

#[derive(Clone)]
struct ConsoleState {
    hosts: Arc<Vec<String>>,
    origins: Arc<Vec<String>>,
    cookie: Arc<str>,
    devices: Arc<Devices>,
    bus: Arc<EventBus>,
    /// The listener this router serves; once `stopped` moves past it, nothing is served any more.
    generation: u64,
    stopped: watch::Receiver<u64>,
}

impl ConsoleState {
    fn current(&self) -> bool {
        *self.stopped.borrow() == self.generation
    }

    /// The paired device the request's session cookie belongs to.
    fn device(&self, req: &Request) -> Option<String> {
        let value = req
            .headers()
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .find(|(name, _)| *name == &*self.cookie)
            .map(|(_, value)| value)?;
        self.devices.session(value)
    }
}

/// The console as the admin window shows it.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ConsoleView {
    enabled: bool,
    /// The port it listens on when switched on.
    port: u16,
    status: ConsoleStatus,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct ConsoleBody {
    enabled: bool,
    /// 1024-65535 and not the main port. A different port than before revokes every device.
    port: u16,
}

/// Admin routes on the main listener; the caller adds the token check.
pub(crate) fn admin_routes(console: Arc<Console>) -> Router {
    Router::new()
        .route("/api/admin/console", get(console_view).put(set_console))
        .route(
            "/api/admin/console/pairing",
            post(start_pairing).delete(cancel_pairing),
        )
        .route(
            "/api/admin/console/devices",
            get(list_devices).delete(revoke_all),
        )
        .route("/api/admin/console/devices/{id}", delete(revoke_device))
        .with_state(console)
}

/// Whether the remote console is on, its port, and whether it listens or why not.
#[utoipa::path(get, path = "/api/admin/console", tag = "admin", responses((status = 200, body = ConsoleView)))]
pub(crate) async fn console_view(State(console): State<Arc<Console>>) -> Json<ConsoleView> {
    Json(console.view())
}

/// Switches the console on or off and picks its port. A new port revokes every device and voids the pairing code:
/// the devices' cookies belong to the old one.
#[utoipa::path(
    put,
    path = "/api/admin/console",
    tag = "admin",
    request_body = ConsoleBody,
    responses(
        (status = 200, body = ConsoleView),
        (status = 400, description = "`console.port_invalid`", body = ErrorBody),
        (status = 500, description = "`settings.save_failed`, `console.save_failed`", body = ErrorBody)
    )
)]
pub(crate) async fn set_console(
    State(console): State<Arc<Console>>,
    Json(body): Json<ConsoleBody>,
) -> Response {
    if body.port != console.default_port && !valid_port(body.port, console.main_port) {
        return error(StatusCode::BAD_REQUEST, "console.port_invalid");
    }
    let before = console.saved().port.unwrap_or(console.default_port);
    let saved = settings::update(&console.data_dir, |s| {
        s.console = Some(settings::ConsoleSettings {
            enabled: body.enabled,
            port: (body.port != console.default_port).then_some(body.port),
        })
    });
    if saved.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    let revoked = if body.port == before {
        Ok(())
    } else {
        console.devices.revoke_all()
    };
    // Detached, so a client that leaves halfway never cancels a switch in the middle.
    let applying = console.clone();
    let _ = tokio::spawn(async move { applying.apply().await }).await;
    match revoked {
        Ok(()) => Json(console.view()).into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "console.save_failed"),
    }
}

/// A new pairing code; the one before stops working.
#[utoipa::path(
    post,
    path = "/api/admin/console/pairing",
    tag = "admin",
    responses(
        (status = 200, body = PairingCode),
        (status = 409, description = "`console.off`, `console.devices_full`", body = ErrorBody),
        (status = 500, description = "`console.unavailable`", body = ErrorBody)
    )
)]
pub(crate) async fn start_pairing(State(console): State<Arc<Console>>) -> Response {
    // Checked under the devices' lock: a listener that stops in between voids the code after this, or this sees it off.
    let listening = || matches!(console.status(), ConsoleStatus::Listening { .. });
    match console.devices.start_code(listening) {
        Ok(code) => Json(code).into_response(),
        Err(code @ ("console.off" | "console.devices_full")) => error(StatusCode::CONFLICT, code),
        Err(code) => error(StatusCode::INTERNAL_SERVER_ERROR, code),
    }
}

/// Voids the pairing code (the dialog showing it was closed).
#[utoipa::path(delete, path = "/api/admin/console/pairing", tag = "admin", responses((status = 204)))]
pub(crate) async fn cancel_pairing(State(console): State<Arc<Console>>) -> StatusCode {
    console.devices.cancel_code();
    StatusCode::NO_CONTENT
}

#[utoipa::path(get, path = "/api/admin/console/devices", tag = "admin", responses((status = 200, body = Vec<Device>)))]
pub(crate) async fn list_devices(State(console): State<Arc<Console>>) -> Json<Vec<Device>> {
    Json(console.devices.list())
}

/// Revokes one device at once: its requests get 401 and its open connection closes.
#[utoipa::path(
    delete,
    path = "/api/admin/console/devices/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`console.device_not_found`", body = ErrorBody),
        (status = 500, description = "`console.save_failed`: revoked, but back after a restart", body = ErrorBody)
    )
)]
pub(crate) async fn revoke_device(
    State(console): State<Arc<Console>>,
    Path(id): Path<String>,
) -> Response {
    match console.devices.revoke(&id) {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "console.device_not_found"),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "console.save_failed"),
    }
}

/// Revokes every device and voids the pairing code.
#[utoipa::path(
    delete,
    path = "/api/admin/console/devices",
    tag = "admin",
    responses(
        (status = 204),
        (status = 500, description = "`console.save_failed`: revoked, but back after a restart", body = ErrorBody)
    )
)]
pub(crate) async fn revoke_all(State(console): State<Arc<Console>>) -> Response {
    match console.devices.revoke_all() {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "console.save_failed"),
    }
}

/// The allowlist: these routes and the `actions` (docs/design/pairing.md §7), nothing else (every other path is 404,
/// every other method 405). A `GET` here never changes anything.
fn router(state: ConsoleState, actions: Router) -> Router {
    Router::new()
        .route("/", get(page))
        .route("/assets/{file}", get(asset))
        .route(
            "/pair",
            post(pair).layer(DefaultBodyLimit::max(PAIR_BODY_LIMIT)),
        )
        .route("/api/console/session", get(session))
        .route("/ws/console", get(socket))
        .with_state(state.clone())
        .merge(actions)
        .fallback(|| async { StatusCode::NOT_FOUND })
        .layer(middleware::from_fn_with_state(state, checks))
        .layer(middleware::from_fn(headers))
}

/// Routes anyone who passed the Host, Origin and header checks may reach without a session.
fn public(method: &Method, path: &str) -> bool {
    match *method {
        Method::GET => path == "/" || path.starts_with("/assets/"),
        Method::POST => path == "/pair",
        _ => false,
    }
}

/// The paired device of a request that passed [`checks`].
#[derive(Clone)]
struct Paired(String);

/// In order: the listener still runs, the Host header, the Origin of state-changing requests and WebSockets, the
/// custom header of state-changing requests, then a session for everything not public.
async fn checks(State(s): State<ConsoleState>, mut req: Request, next: Next) -> Response {
    if !s.current() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let refused = {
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
        !host_ok || ((is_ws || changes_state) && !origin_ok) || (changes_state && !custom_ok)
    };
    if refused {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !public(req.method(), req.uri().path()) {
        let Some(device) = s.device(&req) else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        req.extensions_mut().insert(Paired(device));
    }
    next.run(req).await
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

const PAGE: &str = "console/index.html";

/// The console page (apps/web/console, built with the rest of the frontend). The main listener never serves it.
async fn page() -> Response {
    match crate::Web::get(PAGE) {
        Some(file) => Html(file.data.into_owned()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The build files the console page names (its script, the chunks it preloads, its style sheet): nothing else of
/// the build, so the admin UI's and overlays' own code is never served here.
/// Read from the page each time: it is small, and a debug build reads a rebuilt frontend from disk.
fn page_assets() -> Vec<String> {
    let Some(file) = crate::Web::get(PAGE) else {
        return Vec::new();
    };
    let html = String::from_utf8_lossy(&file.data).into_owned();
    html.split("\"/assets/")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect()
}

async fn asset(Path(file): Path<String>) -> Response {
    if !page_assets().contains(&file) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = format!("assets/{file}");
    let Some(found) = crate::Web::get(&path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    (
        [(header::CONTENT_TYPE, mime.as_ref().to_owned())],
        found.data.into_owned(),
    )
        .into_response()
}

#[derive(Deserialize)]
struct PairBody {
    code: String,
    name: String,
}

/// The device this session belongs to.
#[derive(Serialize)]
struct SessionBody {
    id: String,
    name: String,
}

/// Pairs this device with the code shown in the admin window and sets its session cookie.
async fn pair(State(s): State<ConsoleState>, Json(body): Json<PairBody>) -> Response {
    match s.devices.pair(&body.code, &body.name) {
        Ok((device, value)) => {
            let cookie = format!(
                "{}={value}; HttpOnly; SameSite=Strict; Path=/; Max-Age={COOKIE_MAX_AGE_SECS}",
                s.cookie
            );
            let body = SessionBody {
                id: device.id,
                name: device.name,
            };
            ([(header::SET_COOKIE, cookie)], Json(body)).into_response()
        }
        Err(PairError::Failed) => {
            tokio::time::sleep(PAIR_FAIL_DELAY).await;
            error(StatusCode::UNAUTHORIZED, "console.pair_failed")
        }
        Err(PairError::NameInvalid) => error(StatusCode::BAD_REQUEST, "console.name_invalid"),
        Err(PairError::Full) => error(StatusCode::CONFLICT, "console.devices_full"),
        Err(PairError::SaveFailed) => {
            error(StatusCode::INTERNAL_SERVER_ERROR, "console.save_failed")
        }
    }
}

/// The paired device. Reached only with a session.
async fn session(
    State(s): State<ConsoleState>,
    Extension(Paired(id)): Extension<Paired>,
) -> Response {
    match s.devices.name_of(&id) {
        Some(name) => Json(SessionBody { id, name }).into_response(),
        None => StatusCode::UNAUTHORIZED.into_response(),
    }
}

/// Revocations from now on, if the device is still paired. Subscribed before the check, so a revocation between the
/// session check and the upgrade is never missed.
pub(crate) fn watch_device(devices: &Devices, id: &str) -> Option<watch::Receiver<u64>> {
    let revoked = devices.revocations();
    devices.name_of(id).map(|_| revoked)
}

/// What `/ws/console` sends (default deny): what the console page shows and nothing else.
const EVENTS: &[&str] = &[
    "stream.status",
    "twitch.status",
    "obs.status",
    "obs.state",
    "presentation.queue",
    "chat.message",
    "chat.removed",
    "counter.values",
    "counter.marathon",
    "bgm.player",
    "screen.break",
];

pub(crate) fn sent(event_type: &str) -> bool {
    EVENTS.contains(&event_type)
}

/// `twitch.status` only says whether Twitch is connected: no Client ID, scopes or who is signed in.
pub(crate) fn reduced(mut event: Value) -> Value {
    if event["type"] == "twitch.status" {
        let p = &event["payload"];
        event["payload"] = json!({
            "status": { "state": p["status"]["state"] },
            "eventsub_connected": p["eventsub_connected"],
            "irc_connected": p["irc_connected"],
        });
    }
    event
}

/// The snapshot with only the sent types, `twitch.status` reduced.
fn console_snapshot(text: &str) -> String {
    let mut snapshot: Value = serde_json::from_str(text).expect("the bus sends JSON");
    if let Some(payload) = snapshot["payload"].as_object_mut() {
        payload.retain(|event_type, _| sent(event_type));
        if let Some(Value::Array(events)) = payload.get_mut("twitch.status") {
            for e in events.iter_mut() {
                *e = reduced(e.take());
            }
        }
    }
    snapshot.to_string()
}

/// The console's event stream: a snapshot, then live events, both only of the sent types. Reached only with a
/// session; ends when the listener stops or the device is revoked. What the page sends is ignored.
async fn socket(
    State(s): State<ConsoleState>,
    Extension(Paired(id)): Extension<Paired>,
    ws: WebSocketUpgrade,
) -> Response {
    ws.on_upgrade(move |mut socket| async move {
        let mut stopped = s.stopped.clone();
        let Some(mut revoked) = watch_device(&s.devices, &id) else {
            send(&mut socket, Message::Close(None)).await;
            return;
        };
        let (snapshot, mut events) = s.bus.subscribe_for(sent);
        if !send(&mut socket, Message::Text(console_snapshot(&snapshot).into())).await {
            return;
        }
        loop {
            tokio::select! {
                _ = stopped.changed() => break,
                _ = revoked.changed() => if s.devices.name_of(&id).is_none() {
                    break;
                },
                event = events.recv() => match event {
                    Ok(event) if !sent(event.event_type) => {}
                    Ok(event) => {
                        let text = if event.event_type == "twitch.status" {
                            reduced(serde_json::from_str(&event.text).expect("the bus sends JSON")).to_string()
                        } else {
                            event.text.to_string()
                        };
                        if !send(&mut socket, Message::Text(text.into())).await {
                            return;
                        }
                    }
                    // Lagged: close, so the page reconnects and starts again from a fresh snapshot.
                    Err(_) => break,
                },
                incoming = socket.recv() => match incoming {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                    Some(Ok(_)) => {}
                },
            }
        }
        send(&mut socket, Message::Close(None)).await;
    })
}

/// Sends `message`; false when the page is gone or did not take it within [`SEND_TIMEOUT`].
async fn send(socket: &mut axum::extract::ws::WebSocket, message: Message) -> bool {
    tokio::time::timeout(SEND_TIMEOUT, socket.send(message))
        .await
        .is_ok_and(|sent| sent.is_ok())
}
