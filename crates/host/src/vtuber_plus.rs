//! 虛擬形象's VTuber Plus connection: runs the `integrations` client with the saved address while the `avatar` module
//! is on, and publishes `avatar.status` (kept in the snapshot, admin only). While the module is on and an install
//! folder is set, it also reads VTuber Plus's `hp.txt` and publishes `avatar.health` (kept in the snapshot, for the
//! health overlay too). The admin routes read and change the address and the folder; the caller adds the token check.

use std::{
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, put},
};
use integrations::vtuber_plus::Expression;
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{mpsc, watch},
    task::AbortHandle,
};
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    modules::{self, Modules},
    settings,
    time::{self, Timestamp},
};
use utoipa::ToSchema;

use crate::admin::{ErrorBody, error};

pub(crate) const STATUS_EVENT: &str = "avatar.status";
const STATUS_VERSION: u32 = 1;
pub(crate) const HEALTH_EVENT: &str = "avatar.health";
const HEALTH_VERSION: u32 = 1;
/// How often `hp.txt` is read: VTuber Plus rewrites it on each hit, and 0 must show even when it lasts this long.
const HEALTH_POLL: Duration = Duration::from_millis(200);
/// `hp.txt` holds one number; a longer file is not it.
const HP_MAX_BYTES: usize = 64;
/// The folder an install folder must have; `hp.txt` is in it.
const DATA_DIR: &str = "VTuber Plus_Data";

/// The `payload` of an `avatar.status` event, and the answer of `/api/admin/vtuber-plus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct AvatarStatus {
    /// `<host>:<port>` on this machine.
    address: String,
    /// The WebSocket to VTuber Plus is open. VTuber Plus never replies, so this says nothing about commands.
    connected: bool,
    /// The face this toolkit sent last; `neutral` after a start or a disconnect (VTuber Plus cannot report its own).
    expression: Expression,
    /// The interaction running now: its ID, or `draft` for a test of one not saved yet. Absent when none is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    running: Option<String>,
    /// VTuber Plus's install folder, read for its health only. Absent when none is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    install_dir: Option<String>,
}

/// An `avatar.status` event exactly as `/ws/admin` sends it; the snapshot keeps only the latest one.
// The bus serializes its own envelope; the snapshot test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AvatarStatusEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: AvatarStatusType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: AvatarStatus,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum AvatarStatusType {
    #[serde(rename = "avatar.status")]
    AvatarStatus,
}

/// The `payload` of an `avatar.health` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct AvatarHealth {
    /// 0–100 from VTuber Plus's `hp.txt`; `null` with no folder set, the feature off, or the file missing or not a
    /// number in range.
    hp: Option<u8>,
}

/// An `avatar.health` event exactly as `/ws/overlay` sends it; the snapshot keeps only the latest one.
// The bus serializes its own envelope; the snapshot test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AvatarHealthEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: AvatarHealthType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: AvatarHealth,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum AvatarHealthType {
    #[serde(rename = "avatar.health")]
    AvatarHealth,
}

fn publish(bus: &EventBus, event_type: &'static str, version: u32, payload: impl Serialize) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type,
        version,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::System,
        payload: serde_json::to_value(payload).expect("payload serializes"),
    });
}

/// Publishes the current value of `values` and each change after it.
fn publish_changes<T: Clone + Serialize + Send + Sync + 'static>(
    bus: Arc<EventBus>,
    mut values: watch::Receiver<T>,
    event_type: &'static str,
    version: u32,
) {
    tokio::spawn(async move {
        loop {
            let current = values.borrow_and_update().clone();
            publish(&bus, event_type, version, current);
            if values.changed().await.is_err() {
                return;
            }
        }
    });
}

/// `hp.txt`'s number when it is one from 0 to 100 (VTuber Plus may write a fraction; it is rounded, but never down to
/// 0 while above it: 0 starts the health-at-0 interactions).
fn parse_hp(bytes: &[u8]) -> Option<u8> {
    if bytes.len() > HP_MAX_BYTES {
        return None;
    }
    let text = std::str::from_utf8(bytes)
        .ok()?
        .trim_start_matches('\u{feff}')
        .trim();
    let hp: f64 = text.parse().ok()?;
    (hp.is_finite() && (0.0..=100.0).contains(&hp)).then(|| {
        let n = hp.round() as u8;
        if n == 0 && hp > 0.0 { 1 } else { n }
    })
}

async fn read_hp(file: &Path) -> Option<u8> {
    use tokio::io::AsyncReadExt;
    let mut bytes = Vec::with_capacity(HP_MAX_BYTES + 1);
    tokio::fs::File::open(file)
        .await
        .ok()?
        .take(HP_MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .await
        .ok()?;
    parse_hp(&bytes)
}

/// An absolute path on a drive letter: no network share or device path.
fn on_a_drive(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        && path.is_absolute()
}

/// The install folder to save for `input`: `None` for an empty one, which clears it. Only a folder on a drive letter
/// with VTuber Plus's data folder in it.
async fn install_dir(input: &str) -> Result<Option<PathBuf>, ()> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(input);
    // Checked before the path is touched: opening a share would connect to another machine.
    if !on_a_drive(&path) {
        return Err(());
    }
    if tokio::fs::metadata(path.join(DATA_DIR))
        .await
        .is_ok_and(|m| m.is_dir())
    {
        Ok(Some(path))
    } else {
        Err(())
    }
}

pub(crate) struct VtuberPlusLink {
    data_dir: PathBuf,
    modules: Arc<Modules>,
    status: Arc<watch::Sender<AvatarStatus>>,
    /// The current connection's number; a replaced one stops writing the status.
    generation: Arc<AtomicU64>,
    /// The current connection's task and where its commands go.
    task: Mutex<Option<(AbortHandle, mpsc::Sender<String>)>>,
    health: Arc<watch::Sender<AvatarHealth>>,
    /// The current health reader's number; a replaced one stops writing the health.
    health_generation: Arc<AtomicU64>,
    health_task: Mutex<Option<AbortHandle>>,
    /// Hears the health fall from above 0 to 0.
    health_zero: Arc<OnceLock<Box<dyn Fn() + Send + Sync>>>,
}

/// Why a command was not sent.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SendError {
    NotConnected,
    /// More commands are waiting than VTuber Plus takes in at once.
    Busy,
}

impl VtuberPlusLink {
    /// Connects while the `avatar` module is on, follows its switch, and publishes every status change.
    pub(crate) fn start(data_dir: PathBuf, modules: Arc<Modules>, bus: Arc<EventBus>) -> Arc<Self> {
        bus.retain(STATUS_EVENT, 1);
        bus.retain(HEALTH_EVENT, 1);
        let saved = settings::load(&data_dir).vtuber_plus;
        let status = Arc::new(watch::Sender::new(AvatarStatus {
            address: saved.address,
            connected: false,
            expression: Expression::Neutral,
            running: None,
            install_dir: saved.install_dir.map(|d| d.display().to_string()),
        }));
        publish_changes(
            bus.clone(),
            status.subscribe(),
            STATUS_EVENT,
            STATUS_VERSION,
        );
        let health = Arc::new(watch::Sender::new(AvatarHealth { hp: None }));
        publish_changes(bus, health.subscribe(), HEALTH_EVENT, HEALTH_VERSION);
        let link = Arc::new(Self {
            data_dir,
            modules,
            status,
            generation: Arc::default(),
            task: Mutex::new(None),
            health,
            health_generation: Arc::default(),
            health_task: Mutex::new(None),
            health_zero: Arc::default(),
        });
        link.restart();
        link.restart_health();
        let (weak, mut switches) = (Arc::downgrade(&link), link.modules.changes());
        let mut on = link.modules.is_enabled(modules::AVATAR);
        tokio::spawn(async move {
            while switches.changed().await.is_ok() {
                let Some(link) = weak.upgrade() else { return };
                let now = link.modules.is_enabled(modules::AVATAR);
                if now != on {
                    on = now;
                    link.restart();
                    link.restart_health();
                }
            }
        });
        link
    }

    /// Starts a connection with the saved address and stops the previous one; none while the module is off.
    fn restart(&self) {
        // Held while reading settings too, so concurrent restarts end with the task for the latest address.
        let mut current = self.task.lock().unwrap();
        // Bumped before the status is reset: the old connection checks it under the status lock, so it cannot
        // write "connected" after this.
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some((old, _)) = current.take() {
            old.abort();
        }
        let address = settings::load(&self.data_dir).vtuber_plus.address;
        // The interactions say what is running; a disconnect stops them, and they report that themselves.
        self.status.send_modify(|s| {
            s.address = address.clone();
            s.connected = false;
            s.expression = Expression::Neutral;
        });
        if !self.modules.is_enabled(modules::AVATAR) {
            return;
        }
        let Some(url) = integrations::vtuber_plus::url(&address) else {
            return;
        };
        let (status, latest) = (self.status.clone(), self.generation.clone());
        let (commands, waiting) = mpsc::channel(COMMANDS_WAITING);
        let task = tokio::spawn(integrations::vtuber_plus::run(
            url,
            waiting,
            move |connected| {
                status.send_if_modified(|s| {
                    let changes =
                        latest.load(Ordering::SeqCst) == generation && s.connected != connected;
                    if changes {
                        s.connected = connected;
                        // VTuber Plus starts over at its own face when it comes back.
                        s.expression = Expression::Neutral;
                    }
                    changes
                });
            },
        ));
        *current = Some((task.abort_handle(), commands));
    }

    /// Reads `hp.txt` from the saved folder while the module is on; otherwise the health is `null`.
    fn restart_health(&self) {
        let mut current = self.health_task.lock().unwrap();
        // Bumped before anything else, so a replaced reader cannot write after this.
        let generation = self.health_generation.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(old) = current.take() {
            old.abort();
        }
        // Checked again here: settings.json may have been edited or restored from a backup since it was saved.
        let dir = settings::load(&self.data_dir).vtuber_plus.install_dir;
        let Some(dir) = dir.filter(|d| on_a_drive(d) && self.modules.is_enabled(modules::AVATAR))
        else {
            self.health.send_if_modified(|h| h.hp.take().is_some());
            return;
        };
        let (health, latest) = (self.health.clone(), self.health_generation.clone());
        let zero = self.health_zero.clone();
        let file = dir.join(DATA_DIR).join("hp.txt");
        let task = tokio::spawn(async move {
            // The last number this reader read: a read that fails keeps it, and the first one only sets it, so a 0
            // found at start or after a folder change starts nothing.
            let mut last: Option<u8> = None;
            loop {
                let hp = read_hp(&file).await;
                let current = latest.load(Ordering::SeqCst) == generation;
                health.send_if_modified(|now| {
                    let changes = current && now.hp != hp;
                    if changes {
                        now.hp = hp;
                    }
                    changes
                });
                if let Some(now) = hp {
                    if current
                        && now == 0
                        && last.is_some_and(|was| was > 0)
                        && let Some(zero) = zero.get()
                    {
                        zero();
                    }
                    last = Some(now);
                }
                tokio::time::sleep(HEALTH_POLL).await;
            }
        });
        *current = Some(task.abort_handle());
    }

    /// Sends one command now, or says why not; a command is never kept for later.
    pub(crate) fn send(&self, command: String) -> Result<(), SendError> {
        if !self.status.borrow().connected {
            return Err(SendError::NotConnected);
        }
        let current = self.task.lock().unwrap();
        let Some((_, commands)) = current.as_ref() else {
            return Err(SendError::NotConnected);
        };
        commands.try_send(command).map_err(|e| match e {
            mpsc::error::TrySendError::Full(_) => SendError::Busy,
            mpsc::error::TrySendError::Closed(_) => SendError::NotConnected,
        })
    }

    /// Shows `expression` and remembers it as the current one.
    pub(crate) fn express(&self, expression: Expression) -> Result<(), SendError> {
        self.send(expression.command().into())?;
        self.status.send_if_modified(|s| {
            let changes = s.expression != expression;
            s.expression = expression;
            changes
        });
        Ok(())
    }

    /// Publishes the interaction running now (its queue key), or that none is.
    pub(crate) fn set_running(&self, key: Option<&str>) {
        self.status.send_if_modified(|s| {
            let changes = s.running.as_deref() != key;
            s.running = key.map(Into::into);
            changes
        });
    }

    /// Calls `zero` (once) each time the health falls from above 0 to 0. A start, a folder change or the module
    /// switching starts over: the first number read then only says where it starts from.
    pub(crate) fn on_health_zero(&self, zero: impl Fn() + Send + Sync + 'static) {
        let _ = self.health_zero.set(Box::new(zero));
    }

    /// Calls `closed` each time an open connection closes (VTuber Plus quits, or the address or switch changes).
    pub(crate) fn on_disconnect(&self, closed: impl Fn() + Send + 'static) {
        let mut changes = self.status.subscribe();
        tokio::spawn(async move {
            let mut was = changes.borrow_and_update().connected;
            while changes.changed().await.is_ok() {
                let now = changes.borrow_and_update().connected;
                if was && !now {
                    closed();
                }
                was = now;
            }
        });
    }
}

/// VTuber Plus as the `avatar` module's interactions use it.
pub(crate) struct InteractionLink(pub(crate) Arc<VtuberPlusLink>);

fn link_error(e: SendError) -> avatar::LinkError {
    match e {
        SendError::NotConnected => avatar::LinkError::NotConnected,
        SendError::Busy => avatar::LinkError::Busy,
    }
}

impl avatar::Link for InteractionLink {
    fn connected(&self) -> bool {
        self.0.status.borrow().connected
    }

    fn send(&self, command: String) -> Result<(), avatar::LinkError> {
        self.0.send(command).map_err(link_error)
    }

    fn express(&self, face: avatar::Face) -> Result<(), avatar::LinkError> {
        let expression = match face {
            avatar::Face::Joy => Expression::Joy,
            avatar::Face::Angry => Expression::Angry,
            avatar::Face::Sorrow => Expression::Sorrow,
            avatar::Face::Fun => Expression::Fun,
            avatar::Face::Surprised => Expression::Surprised,
            avatar::Face::Neutral => Expression::Neutral,
        };
        self.0.express(expression).map_err(link_error)
    }
}

/// Commands waiting for the socket, at most; VTuber Plus is on this machine, so they leave at once.
const COMMANDS_WAITING: usize = 64;

fn send_error(e: SendError) -> Response {
    match e {
        SendError::NotConnected => error(StatusCode::CONFLICT, "vtuber_plus.not_connected"),
        SendError::Busy => error(StatusCode::SERVICE_UNAVAILABLE, "vtuber_plus.busy"),
    }
}

pub(crate) fn routes(link: Arc<VtuberPlusLink>) -> Router {
    Router::new()
        .route(
            "/api/admin/vtuber-plus",
            get(vtuber_plus_status).put(set_vtuber_plus_address),
        )
        .route(
            "/api/admin/vtuber-plus/install-dir",
            put(set_vtuber_plus_folder),
        )
        .route("/api/admin/vtuber-plus/expression", put(set_expression))
        .with_state(link)
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct VtuberPlusAddress {
    /// `127.0.0.1:<port>` or `localhost:<port>`.
    address: String,
}

#[utoipa::path(
    get,
    path = "/api/admin/vtuber-plus",
    tag = "admin",
    responses((status = 200, body = AvatarStatus))
)]
pub(crate) async fn vtuber_plus_status(State(link): State<Arc<VtuberPlusLink>>) -> Response {
    Json(link.status.borrow().clone()).into_response()
}

/// Saves the address and reconnects with it.
#[utoipa::path(
    put,
    path = "/api/admin/vtuber-plus",
    tag = "admin",
    request_body = VtuberPlusAddress,
    responses(
        (status = 200, body = AvatarStatus),
        (status = 400, description = "`vtuber_plus.invalid_address`: not `127.0.0.1:<port>` or `localhost:<port>`", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn set_vtuber_plus_address(
    State(link): State<Arc<VtuberPlusLink>>,
    body: Result<Json<VtuberPlusAddress>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "vtuber_plus.invalid_address");
    };
    let Some(address) = integrations::singing_booth::normalized_address(&body.address) else {
        return error(StatusCode::BAD_REQUEST, "vtuber_plus.invalid_address");
    };
    if settings::update(&link.data_dir, |set| set.vtuber_plus.address = address).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    link.restart();
    Json(link.status.borrow().clone()).into_response()
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct VtuberPlusFolder {
    /// An absolute path on a local drive with `VTuber Plus_Data` in it; empty clears it.
    install_dir: String,
}

/// Saves VTuber Plus's install folder and reads its health from there.
#[utoipa::path(
    put,
    path = "/api/admin/vtuber-plus/install-dir",
    tag = "admin",
    request_body = VtuberPlusFolder,
    responses(
        (status = 200, body = AvatarStatus),
        (status = 400, description = "`vtuber_plus.invalid_folder`: not an absolute path on a local drive, or no `VTuber Plus_Data` in it", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn set_vtuber_plus_folder(
    State(link): State<Arc<VtuberPlusLink>>,
    body: Result<Json<VtuberPlusFolder>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "vtuber_plus.invalid_folder");
    };
    let Ok(dir) = install_dir(&body.install_dir).await else {
        return error(StatusCode::BAD_REQUEST, "vtuber_plus.invalid_folder");
    };
    let shown = dir.as_ref().map(|d| d.display().to_string());
    if settings::update(&link.data_dir, |set| set.vtuber_plus.install_dir = dir).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    link.status.send_modify(|s| s.install_dir = shown);
    link.restart_health();
    Json(link.status.borrow().clone()).into_response()
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct ExpressionBody {
    expression: Expression,
}

/// Shows a face on the avatar (`neutral` goes back to its own).
#[utoipa::path(
    put,
    path = "/api/admin/vtuber-plus/expression",
    tag = "admin",
    request_body = ExpressionBody,
    responses(
        (status = 200, body = AvatarStatus),
        (status = 400, description = "`vtuber_plus.invalid_expression`", body = ErrorBody),
        (status = 409, description = "`vtuber_plus.not_connected`", body = ErrorBody),
        (status = 503, description = "`vtuber_plus.busy`", body = ErrorBody),
    )
)]
pub(crate) async fn set_expression(
    State(link): State<Arc<VtuberPlusLink>>,
    body: Result<Json<ExpressionBody>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "vtuber_plus.invalid_expression");
    };
    match link.express(body.expression) {
        Ok(()) => Json(link.status.borrow().clone()).into_response(),
        Err(e) => send_error(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use toolkit_core::modules::Modules;

    #[test]
    fn hp_is_a_number_from_0_to_100() {
        assert_eq!(parse_hp(b"72"), Some(72));
        assert_eq!(parse_hp(b" 0\r\n"), Some(0));
        assert_eq!(parse_hp(b"\xef\xbb\xbf100"), Some(100));
        assert_eq!(parse_hp(b"99.6"), Some(100));
        // Above 0 is never shown or taken as 0.
        assert_eq!(parse_hp(b"0.4"), Some(1));
        assert_eq!(parse_hp(b"0.0"), Some(0));
        for bad in [&b""[..], b"abc", b"101", b"-1", b"NaN", b"inf", b"\xff"] {
            assert_eq!(parse_hp(bad), None, "{bad:?}");
        }
        let long = format!("{:0>65}", 1);
        assert_eq!(
            parse_hp(long.as_bytes()),
            None,
            "a file longer than 64 bytes"
        );
    }

    #[tokio::test]
    async fn the_install_folder_is_on_a_local_drive_with_vtuber_plus_data_in_it() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(DATA_DIR)).unwrap();
        let shown = dir.path().display().to_string();
        assert_eq!(
            install_dir(&format!(" {shown} ")).await,
            Ok(Some(dir.path().to_path_buf()))
        );
        assert_eq!(install_dir("  ").await, Ok(None));
        let empty = tempfile::tempdir().unwrap();
        for bad in [
            empty.path().display().to_string(),
            "VTuber Plus".into(),
            r"\\server\share\VTuber Plus".into(),
            format!(r"\\?\{shown}"),
            r"\\.\C:\VTuber Plus".into(),
        ] {
            assert_eq!(install_dir(&bad).await, Err(()), "{bad}");
        }
        // A share saved by hand or restored from a backup is never read.
        assert!(on_a_drive(dir.path()));
        assert!(!on_a_drive(Path::new(r"\\server\share\VTuber Plus")));
    }

    #[tokio::test]
    async fn health_follows_hp_txt_while_the_feature_is_on_and_a_folder_is_set() {
        let data = tempfile::tempdir().unwrap();
        let install = tempfile::tempdir().unwrap();
        let hp = install.path().join(DATA_DIR).join("hp.txt");
        std::fs::create_dir(install.path().join(DATA_DIR)).unwrap();
        settings::update(data.path(), |s| {
            s.vtuber_plus.install_dir = Some(install.path().into())
        })
        .unwrap();
        let modules = Arc::new(Modules::load(data.path().into()));
        let bus = Arc::new(EventBus::default());
        let (_, mut events) = bus.subscribe();
        let _link = VtuberPlusLink::start(data.path().into(), modules.clone(), bus);
        let next_hp = async |events: &mut tokio::sync::broadcast::Receiver<
            toolkit_core::bus::Published,
        >| loop {
            let text = tokio::time::timeout(Duration::from_secs(5), events.recv())
                .await
                .expect("an event in time")
                .unwrap();
            let event: serde_json::Value = serde_json::from_str(&text).unwrap();
            if event["type"] == HEALTH_EVENT {
                return event["payload"]["hp"].clone();
            }
        };
        // Off at first: no number, and the file is not read.
        assert_eq!(next_hp(&mut events).await, serde_json::Value::Null);
        std::fs::write(&hp, "72").unwrap();
        modules.set_enabled(modules::AVATAR, true).unwrap();
        assert_eq!(next_hp(&mut events).await, 72);
        std::fs::write(&hp, "0").unwrap();
        assert_eq!(next_hp(&mut events).await, 0);
        // A change only: rewriting the same number sends nothing, so the next event is the file going bad.
        std::fs::write(&hp, "0").unwrap();
        tokio::time::sleep(HEALTH_POLL * 2).await;
        std::fs::write(&hp, "lots").unwrap();
        assert_eq!(next_hp(&mut events).await, serde_json::Value::Null);
        std::fs::write(&hp, "100").unwrap();
        assert_eq!(next_hp(&mut events).await, 100);
        modules.set_enabled(modules::AVATAR, false).unwrap();
        assert_eq!(next_hp(&mut events).await, serde_json::Value::Null);
    }

    #[tokio::test]
    async fn health_falling_to_0_is_told_once_each_time_and_not_for_a_0_found_at_start() {
        use std::sync::atomic::AtomicUsize;
        let data = tempfile::tempdir().unwrap();
        let install = tempfile::tempdir().unwrap();
        let hp = install.path().join(DATA_DIR).join("hp.txt");
        std::fs::create_dir(install.path().join(DATA_DIR)).unwrap();
        std::fs::write(&hp, "0").unwrap();
        settings::update(data.path(), |s| {
            s.vtuber_plus.install_dir = Some(install.path().into())
        })
        .unwrap();
        let modules = Arc::new(Modules::load(data.path().into()));
        modules.set_enabled(modules::AVATAR, true).unwrap();
        let link = VtuberPlusLink::start(
            data.path().into(),
            modules.clone(),
            Arc::new(EventBus::default()),
        );
        let told = Arc::new(AtomicUsize::new(0));
        let count = told.clone();
        link.on_health_zero(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let mut health = link.health.subscribe();
        let read = async |health: &mut watch::Receiver<AvatarHealth>, hp: Option<u8>| {
            tokio::time::timeout(Duration::from_secs(5), health.wait_for(|h| h.hp == hp))
                .await
                .expect("read in time")
                .unwrap();
        };
        let polls = || tokio::time::sleep(HEALTH_POLL * 3);
        read(&mut health, Some(0)).await;
        polls().await;
        assert_eq!(told.load(Ordering::SeqCst), 0, "a 0 found at start");
        std::fs::write(&hp, "50").unwrap();
        read(&mut health, Some(50)).await;
        std::fs::write(&hp, "0").unwrap();
        read(&mut health, Some(0)).await;
        polls().await;
        assert_eq!(told.load(Ordering::SeqCst), 1, "staying at 0 is told once");
        // A bad read keeps the 0 it had, so 0 again is no fall.
        std::fs::write(&hp, "lots").unwrap();
        read(&mut health, None).await;
        std::fs::write(&hp, "0").unwrap();
        read(&mut health, Some(0)).await;
        polls().await;
        assert_eq!(told.load(Ordering::SeqCst), 1);
        std::fs::write(&hp, "30").unwrap();
        read(&mut health, Some(30)).await;
        std::fs::write(&hp, "0").unwrap();
        read(&mut health, Some(0)).await;
        polls().await;
        assert_eq!(told.load(Ordering::SeqCst), 2, "healed, then 0 again");
        // Switched off and on: starts over, so the 0 there is only where it starts from.
        std::fs::write(&hp, "40").unwrap();
        read(&mut health, Some(40)).await;
        modules.set_enabled(modules::AVATAR, false).unwrap();
        read(&mut health, None).await;
        std::fs::write(&hp, "0").unwrap();
        modules.set_enabled(modules::AVATAR, true).unwrap();
        read(&mut health, Some(0)).await;
        polls().await;
        assert_eq!(told.load(Ordering::SeqCst), 2);
    }
}
