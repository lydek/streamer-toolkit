//! 虛擬形象's VTuber Plus connection: runs the `integrations` client with the saved address while the `avatar` module
//! is on, and publishes `avatar.status` (kept in the snapshot, admin only). The admin routes read and change the
//! address; the caller adds the token check.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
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
    settings::{self, VtuberPlusSettings},
    time::{self, Timestamp},
};
use utoipa::ToSchema;

use crate::admin::{ErrorBody, error};

pub(crate) const STATUS_EVENT: &str = "avatar.status";
const STATUS_VERSION: u32 = 1;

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

pub(crate) fn publish(bus: &EventBus, status: &AvatarStatus) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: STATUS_EVENT,
        version: STATUS_VERSION,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::System,
        payload: serde_json::to_value(status).expect("status serializes"),
    });
}

pub(crate) struct VtuberPlusLink {
    data_dir: PathBuf,
    modules: Arc<Modules>,
    status: Arc<watch::Sender<AvatarStatus>>,
    /// The current connection's number; a replaced one stops writing the status.
    generation: Arc<AtomicU64>,
    /// The current connection's task and where its commands go.
    task: Mutex<Option<(AbortHandle, mpsc::Sender<String>)>>,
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
        let status = Arc::new(watch::Sender::new(AvatarStatus {
            address: settings::load(&data_dir).vtuber_plus.address,
            connected: false,
            expression: Expression::Neutral,
            running: None,
        }));
        let mut changes = status.subscribe();
        tokio::spawn(async move {
            loop {
                let current = changes.borrow_and_update().clone();
                publish(&bus, &current);
                if changes.changed().await.is_err() {
                    return;
                }
            }
        });
        let link = Arc::new(Self {
            data_dir,
            modules,
            status,
            generation: Arc::default(),
            task: Mutex::new(None),
        });
        link.restart();
        let (weak, mut switches) = (Arc::downgrade(&link), link.modules.changes());
        let mut on = link.modules.is_enabled(modules::AVATAR);
        tokio::spawn(async move {
            while switches.changed().await.is_ok() {
                let Some(link) = weak.upgrade() else { return };
                let now = link.modules.is_enabled(modules::AVATAR);
                if now != on {
                    on = now;
                    link.restart();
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
    if settings::update(&link.data_dir, |set| {
        set.vtuber_plus = VtuberPlusSettings { address }
    })
    .is_err()
    {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    link.restart();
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
