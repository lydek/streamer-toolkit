//! Read-only overlay channel: the first WebSocket message is a snapshot, then events follow in `seq` order.
//! Overlay pages connect with `?kind=chat|alerts|checkin|sound|bgm|counter|marathon|break|warnings|leaderboard|polls|clip|credits|songs|health|mic-avatar|chatwindow`; the Host counts open sockets per kind so it
//! knows whether an overlay is in OBS (the desktop chat window is not one), and sends each kind only the events its page reads. Sockets without a known
//! kind (old pages) count as other and get only what some built-in overlay reads, plus `obs.status` and `stream.status`, never
//! viewers' chat, check-in, redemption or chat window events.
//! The admin window reads the same stream from `/ws/admin`, after sending the admin token; it is not counted.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{
        Query, State, WebSocketUpgrade,
        ws::{CloseFrame, Message, WebSocket, close_code},
    },
    response::Response,
    routing::get,
};
use chat::{ChatMessageEvent, ChatRemovedEvent};
use tokio::sync::watch;

use crate::{
    admin::AdminState,
    obs::{ObsStateEvent, ObsStatusEvent},
    queue::PresentationQueueEvent,
};
use serde::{Deserialize, Serialize};
use toolkit_core::{bus::EventBus, presentation::Stage};
use utoipa::ToSchema;

/// The overlay pages that count their sockets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OverlayKind {
    Chat,
    Alerts,
    Checkin,
    Sound,
    Bgm,
    Counter,
    Marathon,
    Break,
    Warnings,
    Leaderboard,
    Polls,
    Clip,
    Credits,
    Songs,
    /// 虛擬形象's VTuber Plus health bar.
    Health,
    /// 虛擬形象's 跳跳, the mic avatar.
    MicAvatar,
    /// 桌面置頂聊天室, the desktop app's always-on-top chat window; not an OBS overlay.
    ChatWindow,
}

impl OverlayKind {
    const ALL: [Self; 17] = [
        Self::Chat,
        Self::Alerts,
        Self::Checkin,
        Self::Sound,
        Self::Bgm,
        Self::Counter,
        Self::Marathon,
        Self::Break,
        Self::Warnings,
        Self::Leaderboard,
        Self::Polls,
        Self::Clip,
        Self::Credits,
        Self::Songs,
        Self::Health,
        Self::MicAvatar,
        Self::ChatWindow,
    ];

    /// `None` for no or an unknown `kind`; such sockets are still served.
    fn parse(kind: Option<&str>) -> Option<Self> {
        match kind? {
            "chat" => Some(Self::Chat),
            "alerts" => Some(Self::Alerts),
            "checkin" => Some(Self::Checkin),
            "sound" => Some(Self::Sound),
            "bgm" => Some(Self::Bgm),
            "counter" => Some(Self::Counter),
            "marathon" => Some(Self::Marathon),
            "break" => Some(Self::Break),
            "warnings" => Some(Self::Warnings),
            "leaderboard" => Some(Self::Leaderboard),
            "polls" => Some(Self::Polls),
            "clip" => Some(Self::Clip),
            "credits" => Some(Self::Credits),
            "songs" => Some(Self::Songs),
            "health" => Some(Self::Health),
            "mic-avatar" => Some(Self::MicAvatar),
            "chatwindow" => Some(Self::ChatWindow),
            _ => None,
        }
    }
}

/// Shared by the built-in overlays that follow the theme and text size (`followAppearance`).
const APPEARANCE: &str = "screen.appearance";
/// The presentation queue stopping every stage, or skipping one (`stopsStage`).
const STOPPED: &str = "presentation.stopped";
const SKIPPED: &str = "presentation.skipped";

impl OverlayKind {
    /// The event types this overlay's page reads, from its snapshot or live; it gets no others.
    fn reads(self) -> &'static [&'static str] {
        match self {
            Self::Chat => &[
                "chat.message",
                "chat.removed",
                "chat.text_size",
                "template.changed",
                APPEARANCE,
            ],
            Self::Alerts => &[
                "alert",
                "screen.media",
                "template.changed",
                STOPPED,
                SKIPPED,
                APPEARANCE,
            ],
            Self::Checkin => &[
                "checkin.stamped",
                "checkin.hidden",
                STOPPED,
                SKIPPED,
                APPEARANCE,
            ],
            Self::Sound => &["sound.play", "sound.stopped", STOPPED, SKIPPED],
            Self::Bgm => &["bgm.player", "bgm.test"],
            Self::Counter => &["counter.values", "counter.test", APPEARANCE],
            Self::Marathon => &["counter.marathon", "marathon.test", APPEARANCE],
            Self::Break => &["screen.break", APPEARANCE],
            Self::Warnings => &["screen.warnings", APPEARANCE],
            Self::Leaderboard => &["leaderboard.update", APPEARANCE],
            Self::Polls => &["twitch.contest", APPEARANCE],
            Self::Clip => &["clip.state"],
            Self::Credits => &["credits.play", STOPPED],
            Self::Songs => &[
                crate::song_events::QUEUE,
                crate::song_events::HINT,
                APPEARANCE,
            ],
            Self::Health => &[crate::vtuber_plus::HEALTH_EVENT, APPEARANCE],
            Self::MicAvatar => &[
                crate::mic_avatar::STATE_EVENT,
                crate::mic_avatar::config::CONFIG_EVENT,
            ],
            Self::ChatWindow => &[
                "chat.message",
                "chat.removed",
                "chat.first",
                "chat_window.changed",
                "chat_window.item",
            ],
        }
    }
}

/// Whether a socket of `kind` gets events of `event_type`. Without a known kind (older or custom pages) only what some
/// built-in overlay already shows, minus viewers' chat, check-ins, redemptions and the chat window's events, plus
/// [`NO_KIND_EXTRA`]; a new event type stays off these sockets until listed. How much further to go is a product decision.
fn sends(kind: Option<OverlayKind>, event_type: &str) -> bool {
    match kind {
        Some(kind) => kind.reads().contains(&event_type),
        None => {
            !["chat.", "checkin.", "redemption.", "chat_window."]
                .iter()
                .any(|area| event_type.starts_with(area))
                && (NO_KIND_EXTRA.contains(&event_type)
                    || OverlayKind::ALL
                        .iter()
                        .any(|k| k.reads().contains(&event_type)))
        }
    }
}

/// Status events pages without a kind kept from before the allow-list; no built-in overlay reads them.
const NO_KIND_EXTRA: &[&str] = &["obs.status", "stream.status"];

impl From<Stage> for OverlayKind {
    fn from(stage: Stage) -> Self {
        match stage {
            Stage::Alerts => Self::Alerts,
            Stage::Checkin => Self::Checkin,
            Stage::Sound => Self::Sound,
        }
    }
}

/// Open `/ws/overlay` sockets per overlay kind.
pub(crate) struct OverlayConnections {
    chat: AtomicUsize,
    alerts: AtomicUsize,
    checkin: AtomicUsize,
    sound: AtomicUsize,
    bgm: AtomicUsize,
    counter: AtomicUsize,
    marathon: AtomicUsize,
    break_card: AtomicUsize,
    warnings: AtomicUsize,
    leaderboard: AtomicUsize,
    polls: AtomicUsize,
    clip: AtomicUsize,
    credits: AtomicUsize,
    songs: AtomicUsize,
    health: AtomicUsize,
    mic_avatar: AtomicUsize,
    /// The desktop chat window (not an overlay, so not in [`OverlayCounts`]).
    chat_window: AtomicUsize,
    other: AtomicUsize,
    /// Admin sockets showing the leaderboard page (not overlays, so not in [`OverlayCounts`]).
    leaderboard_pages: AtomicUsize,
    /// Admin sockets showing the 跳跳 page (not overlays, so not in [`OverlayCounts`]).
    mic_avatar_pages: AtomicUsize,
    /// Counts every socket that came to show the leaderboard, so a watcher that comes and goes between two looks is
    /// still seen.
    leaderboard_arrivals: AtomicU64,
    /// Ticks whenever a socket opens or closes.
    changes: watch::Sender<()>,
}

impl Default for OverlayConnections {
    fn default() -> Self {
        Self {
            chat: AtomicUsize::default(),
            alerts: AtomicUsize::default(),
            checkin: AtomicUsize::default(),
            sound: AtomicUsize::default(),
            bgm: AtomicUsize::default(),
            counter: AtomicUsize::default(),
            marathon: AtomicUsize::default(),
            break_card: AtomicUsize::default(),
            warnings: AtomicUsize::default(),
            leaderboard: AtomicUsize::default(),
            polls: AtomicUsize::default(),
            clip: AtomicUsize::default(),
            credits: AtomicUsize::default(),
            songs: AtomicUsize::default(),
            health: AtomicUsize::default(),
            mic_avatar: AtomicUsize::default(),
            chat_window: AtomicUsize::default(),
            other: AtomicUsize::default(),
            leaderboard_pages: AtomicUsize::default(),
            mic_avatar_pages: AtomicUsize::default(),
            leaderboard_arrivals: AtomicU64::default(),
            changes: watch::channel(()).0,
        }
    }
}

impl OverlayConnections {
    fn counter(&self, kind: Option<OverlayKind>) -> &AtomicUsize {
        match kind {
            Some(OverlayKind::Chat) => &self.chat,
            Some(OverlayKind::Alerts) => &self.alerts,
            Some(OverlayKind::Checkin) => &self.checkin,
            Some(OverlayKind::Sound) => &self.sound,
            Some(OverlayKind::Bgm) => &self.bgm,
            Some(OverlayKind::Counter) => &self.counter,
            Some(OverlayKind::Marathon) => &self.marathon,
            Some(OverlayKind::Break) => &self.break_card,
            Some(OverlayKind::Warnings) => &self.warnings,
            Some(OverlayKind::Leaderboard) => &self.leaderboard,
            Some(OverlayKind::Polls) => &self.polls,
            Some(OverlayKind::Clip) => &self.clip,
            Some(OverlayKind::Credits) => &self.credits,
            Some(OverlayKind::Songs) => &self.songs,
            Some(OverlayKind::Health) => &self.health,
            Some(OverlayKind::MicAvatar) => &self.mic_avatar,
            Some(OverlayKind::ChatWindow) => &self.chat_window,
            None => &self.other,
        }
    }

    /// How many sockets of `kind` are open; the presentation queue skips an overlay with none, and the music clock
    /// stands still without one.
    pub(crate) fn count(&self, kind: OverlayKind) -> usize {
        self.counter(Some(kind)).load(Ordering::Relaxed)
    }

    /// Whether anything shows the leaderboard: its overlay, a page without a known kind (it gets the boards too) or
    /// the admin leaderboard page.
    pub(crate) fn leaderboard_watched(&self) -> bool {
        [&self.leaderboard, &self.other, &self.leaderboard_pages]
            .iter()
            .any(|c| c.load(Ordering::Relaxed) > 0)
    }

    /// Whether anything shows 跳跳: its overlay or the admin page. The Host reads the mic only then.
    pub(crate) fn mic_avatar_watched(&self) -> bool {
        [&self.mic_avatar, &self.mic_avatar_pages]
            .iter()
            .any(|c| c.load(Ordering::Relaxed) > 0)
    }

    /// How many sockets came to show the leaderboard so far; it only grows.
    pub(crate) fn leaderboard_arrivals(&self) -> u64 {
        self.leaderboard_arrivals.load(Ordering::Relaxed)
    }

    /// Follows sockets opening and closing (the presentation queue shows which overlays are open).
    pub(crate) fn changes(&self) -> watch::Receiver<()> {
        self.changes.subscribe()
    }

    fn slot(&self, slot: Slot) -> &AtomicUsize {
        match slot {
            Slot::Overlay(kind) => self.counter(kind),
            Slot::LeaderboardPage => &self.leaderboard_pages,
            Slot::MicAvatarPage => &self.mic_avatar_pages,
        }
    }

    /// Counts a socket until the returned guard drops.
    fn open(self: &Arc<Self>, slot: Slot) -> Open {
        self.slot(slot).fetch_add(1, Ordering::Relaxed);
        if matches!(
            slot,
            Slot::LeaderboardPage | Slot::Overlay(None | Some(OverlayKind::Leaderboard))
        ) {
            self.leaderboard_arrivals.fetch_add(1, Ordering::Relaxed);
        }
        self.changes.send_replace(());
        Open {
            connections: self.clone(),
            slot,
        }
    }

    fn counts(&self) -> OverlayCounts {
        let load = |c: &AtomicUsize| c.load(Ordering::Relaxed);
        OverlayCounts {
            chat: load(&self.chat),
            alerts: load(&self.alerts),
            checkin: load(&self.checkin),
            sound: load(&self.sound),
            bgm: load(&self.bgm),
            counter: load(&self.counter),
            marathon: load(&self.marathon),
            break_card: load(&self.break_card),
            warnings: load(&self.warnings),
            leaderboard: load(&self.leaderboard),
            polls: load(&self.polls),
            clip: load(&self.clip),
            credits: load(&self.credits),
            songs: load(&self.songs),
            health: load(&self.health),
            mic_avatar: load(&self.mic_avatar),
            other: load(&self.other),
        }
    }
}

/// What an open socket counts as.
#[derive(Clone, Copy)]
enum Slot {
    Overlay(Option<OverlayKind>),
    LeaderboardPage,
    MicAvatarPage,
}

struct Open {
    connections: Arc<OverlayConnections>,
    slot: Slot,
}

impl Drop for Open {
    fn drop(&mut self) {
        self.connections
            .slot(self.slot)
            .fetch_sub(1, Ordering::Relaxed);
        self.connections.changes.send_replace(());
    }
}

#[derive(Clone)]
pub(crate) struct OverlayState {
    pub(crate) bus: Arc<EventBus>,
    pub(crate) connections: Arc<OverlayConnections>,
}

#[derive(Deserialize)]
pub(crate) struct WsQuery {
    kind: Option<String>,
}

pub(crate) async fn ws(
    ws: WebSocketUpgrade,
    State(s): State<OverlayState>,
    Query(query): Query<WsQuery>,
) -> Response {
    let kind = OverlayKind::parse(query.kind.as_deref());
    ws.on_upgrade(move |socket| async move {
        let _open = s.connections.open(Slot::Overlay(kind));
        serve(socket, s.bus, |event_type| sends(kind, event_type), None).await;
    })
}

/// Open overlay sockets per kind; `other` counts sockets without a known kind (the admin window uses `/ws/admin`).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct OverlayCounts {
    chat: usize,
    alerts: usize,
    checkin: usize,
    sound: usize,
    bgm: usize,
    counter: usize,
    marathon: usize,
    #[serde(rename = "break")]
    break_card: usize,
    warnings: usize,
    leaderboard: usize,
    polls: usize,
    clip: usize,
    credits: usize,
    songs: usize,
    health: usize,
    #[serde(rename = "mic-avatar")]
    mic_avatar: usize,
    other: usize,
}

const CONNECTIONS_EVENT: &str = "overlay.connections";

/// An `overlay.connections` event exactly as `/ws/admin` sends it whenever an overlay socket opens or closes (the same
/// body as `GET /api/admin/overlays`). Admin only: overlay sockets never get it.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OverlayConnectionsEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: OverlayConnectionsType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: toolkit_core::events::Source,
    payload: OverlayCounts,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum OverlayConnectionsType {
    #[serde(rename = "overlay.connections")]
    OverlayConnections,
}

/// Publishes `overlay.connections` now and whenever the counts change; retained, so every admin snapshot has them.
/// Needs a Tokio runtime.
pub(crate) fn publish_connections(connections: Arc<OverlayConnections>, bus: Arc<EventBus>) {
    bus.retain(CONNECTIONS_EVENT, 1);
    tokio::spawn(async move {
        // Subscribed before counting, so a socket opening meanwhile is not missed.
        let mut changes = connections.changes();
        let mut last: Option<OverlayCounts> = None;
        loop {
            let now = connections.counts();
            if last.as_ref() != Some(&now) {
                bus.publish(toolkit_core::bus::Event {
                    id: uuid::Uuid::now_v7().to_string(),
                    event_type: CONNECTIONS_EVENT,
                    version: 1,
                    occurred_at: toolkit_core::time::millis(toolkit_core::time::Timestamp::now()),
                    source: toolkit_core::events::Source::System,
                    payload: serde_json::to_value(&now).expect("overlay counts serialize"),
                });
                last = Some(now);
            }
            if changes.changed().await.is_err() {
                return;
            }
        }
    });
}

/// Admin route; the caller adds the token check.
pub(crate) fn admin_routes(connections: Arc<OverlayConnections>) -> Router {
    Router::new()
        .route("/api/admin/overlays", get(overlay_counts))
        .with_state(connections)
}

/// How many OBS sources each overlay has open right now.
#[utoipa::path(
    get,
    path = "/api/admin/overlays",
    tag = "admin",
    responses((status = 200, body = OverlayCounts))
)]
pub(crate) async fn overlay_counts(
    State(connections): State<Arc<OverlayConnections>>,
) -> Json<OverlayCounts> {
    Json(connections.counts())
}

/// How long a new `/ws/admin` socket may take to send the admin token.
const ADMIN_AUTH_TIMEOUT: Duration = if cfg!(test) {
    Duration::from_millis(300)
} else {
    Duration::from_secs(5)
};

/// The inputs' latest audio levels (OBS's volume meters), read for each `obs.meters` message.
pub(crate) type Meters = Arc<dyn Fn() -> Vec<toolkit_core::streaming::InputMeter> + Send + Sync>;

#[derive(Clone)]
pub(crate) struct AdminSocketState {
    pub(crate) bus: Arc<EventBus>,
    pub(crate) admin: Arc<AdminState>,
    pub(crate) meters: Meters,
    pub(crate) connections: Arc<OverlayConnections>,
}

/// At most this often an admin socket that asked for the meters gets them.
const METERS_EVERY: Duration = Duration::from_millis(100);

/// What an admin socket may send after the token: asking for the volume meters while the mixer shows, or saying the
/// leaderboard or 跳跳 page shows (the Host works the boards out and reads the mic only while something shows
/// them). It holds until the socket
/// closes; the page closes its own socket when it no longer shows.
#[derive(Deserialize)]
#[serde(tag = "action", content = "topic", rename_all = "snake_case")]
enum AdminRequest {
    Subscribe(Topic),
}

#[derive(Deserialize)]
enum Topic {
    #[serde(rename = "obs.meters")]
    ObsMeters,
    #[serde(rename = "leaderboard")]
    Leaderboard,
    #[serde(rename = "mic-avatar")]
    MicAvatar,
}

/// An `obs.meters` message exactly as `/ws/admin` sends it to a socket that subscribed (at most 10 a second, only
/// when the levels changed). Not part of the event stream: `seq` is always 0 and nothing is kept in snapshots;
/// each socket gets its own, and it stops when the socket closes.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ObsMetersEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ObsMetersType,
    version: u32,
    /// Always 0: not in the event sequence.
    seq: u64,
    occurred_at: String,
    source: toolkit_core::events::Source,
    payload: Vec<toolkit_core::streaming::InputMeter>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum ObsMetersType {
    #[serde(rename = "obs.meters")]
    ObsMeters,
}

fn meters_message(meters: Vec<toolkit_core::streaming::InputMeter>) -> String {
    serde_json::to_string(&ObsMetersEvent {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: ObsMetersType::ObsMeters,
        version: 1,
        seq: 0,
        occurred_at: toolkit_core::time::millis(toolkit_core::time::Timestamp::now()),
        source: toolkit_core::events::Source::Obs,
        payload: meters,
    })
    .expect("meters serialize")
}

/// `/ws/admin`: the admin window's event stream. A browser WebSocket cannot send `Authorization`, so the first message
/// is the admin token (kept out of the URL); until it checks out the socket subscribes to nothing and sends nothing,
/// and a wrong token or none in time closes it.
pub(crate) async fn admin_ws(ws: WebSocketUpgrade, State(s): State<AdminSocketState>) -> Response {
    ws.on_upgrade(move |mut socket| async move {
        let first = tokio::time::timeout(ADMIN_AUTH_TIMEOUT, socket.recv()).await;
        let signed_in = matches!(
            &first,
            Ok(Some(Ok(Message::Text(token)))) if s.admin.token_matches(token.as_str())
        );
        if !signed_in {
            let close = CloseFrame {
                code: close_code::POLICY,
                reason: "admin token required".into(),
            };
            let _ = socket.send(Message::Close(Some(close))).await;
            return;
        }
        let _watching = s.admin.pins.watch();
        serve(socket, s.bus.clone(), |_| true, Some(&s)).await;
    })
}

/// The snapshot, then live events, both limited to the types `wanted` accepts. With `admin` (admin sockets only),
/// the socket may also subscribe to `obs.meters`, `leaderboard` and `mic-avatar`; overlay sockets ignore everything they are sent.
async fn serve(
    mut socket: WebSocket,
    bus: Arc<EventBus>,
    wanted: impl Fn(&str) -> bool,
    admin: Option<&AdminSocketState>,
) {
    let (snapshot, mut events) = bus.subscribe_for(&wanted);
    if socket.send(Message::Text(snapshot.into())).await.is_err() {
        return;
    }
    // The subscription lives with this socket: it ends with it, however it ends.
    let mut subscribed = false;
    let mut _showing_leaderboard: Option<Open> = None;
    let mut _showing_mic_avatar: Option<Open> = None;
    let mut last_sent: Option<Vec<toolkit_core::streaming::InputMeter>> = None;
    let mut tick = tokio::time::interval(METERS_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = tick.tick(), if subscribed => {
                let Some(admin) = admin else { continue };
                let now = (admin.meters)();
                if last_sent.as_ref() != Some(&now) {
                    if socket.send(Message::Text(meters_message(now.clone()).into())).await.is_err() {
                        return;
                    }
                    last_sent = Some(now);
                }
            }
            event = events.recv() => match event {
                Ok(event) if !wanted(event.event_type) => {}
                Ok(event) => {
                    if socket.send(Message::Text(event.text.as_ref().into())).await.is_err() {
                        return;
                    }
                }
                // Lagged: close so the overlay reconnects and resyncs from a fresh snapshot.
                Err(_) => return,
            },
            // Overlay sockets are read-only: what they send is ignored. Admin sockets may ask for the meters or say
            // the leaderboard page shows.
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                Some(Ok(Message::Text(text))) => match (admin, serde_json::from_str::<AdminRequest>(text.as_str())) {
                    (Some(_), Ok(AdminRequest::Subscribe(Topic::ObsMeters))) => subscribed = true,
                    (Some(admin), Ok(AdminRequest::Subscribe(Topic::Leaderboard))) => {
                        _showing_leaderboard
                            .get_or_insert_with(|| admin.connections.open(Slot::LeaderboardPage));
                    }
                    (Some(admin), Ok(AdminRequest::Subscribe(Topic::MicAvatar))) => {
                        _showing_mic_avatar
                            .get_or_insert_with(|| admin.connections.open(Slot::MicAvatarPage));
                    }
                    _ => {}
                },
                Some(Ok(_)) => {}
            },
        }
    }
}

/// The first message on `/ws/overlay`: the recent retained events of each type.
// The bus builds the snapshot itself; this type documents it in OpenAPI and a test keeps the two in step.
#[derive(Serialize, Deserialize, ToSchema)]
pub(crate) struct Snapshot {
    #[serde(rename = "type")]
    kind: SnapshotType,
    version: u32,
    seq: u64,
    payload: SnapshotPayload,
}

#[derive(Serialize, Deserialize, ToSchema)]
enum SnapshotType {
    #[serde(rename = "snapshot")]
    Snapshot,
}

#[derive(Serialize, Deserialize, ToSchema)]
struct SnapshotPayload {
    #[serde(rename = "chat.message")]
    chat_message: Vec<ChatMessageEvent>,
    /// The latest removals, oldest first: what was taken down before this snapshot.
    #[serde(rename = "chat.removed")]
    chat_removed: Vec<ChatRemovedEvent>,
    /// At most one: the latest status.
    #[serde(rename = "obs.status")]
    obs_status: Vec<ObsStatusEvent>,
    /// At most one: the latest streaming-software state.
    #[serde(rename = "obs.state")]
    obs_state: Vec<ObsStateEvent>,
    /// At most one: the latest presentation queue status.
    #[serde(rename = "presentation.queue")]
    presentation_queue: Vec<PresentationQueueEvent>,
    /// At most one: the latest live state.
    #[serde(rename = "stream.status")]
    stream_status: Vec<stream::StreamStatusEvent>,
    /// At most one: the latest background music player status.
    #[serde(rename = "bgm.player")]
    bgm_player: Vec<bgm::BgmPlayerEvent>,
    /// At most one: every counter's latest value.
    #[serde(rename = "counter.values")]
    counter_values: Vec<counter::CounterValuesEvent>,
    /// At most one: the latest sub marathon timer.
    #[serde(rename = "counter.marathon")]
    counter_marathon: Vec<counter::MarathonEvent>,
    /// At most one: the break card.
    #[serde(rename = "screen.break")]
    screen_break: Vec<overlays::BreakEvent>,
    /// At most one: the on-stream warnings.
    #[serde(rename = "screen.warnings")]
    screen_warnings: Vec<overlays::WarningsEvent>,
    /// At most one: the built-in overlays' theme and text size.
    #[serde(rename = "screen.appearance")]
    screen_appearance: Vec<overlays::AppearanceEvent>,
    /// At most one: the latest leaderboard.
    #[serde(rename = "leaderboard.update")]
    leaderboard_update: Vec<crate::leaderboard::LeaderboardEvent>,
    /// At most one: the clip player's latest state, published once at start.
    #[serde(rename = "clip.state")]
    clip_state: Vec<clips::ClipStateEvent>,
    /// At most one: the chat overlay's text size.
    #[serde(rename = "chat.text_size")]
    chat_text_size: Vec<crate::templates::ChatTextSizeEvent>,
    /// At most one: the latest poll.
    #[serde(rename = "twitch.contest")]
    twitch_contest: Vec<crate::contests::ContestEvent>,
    /// At most one: what the 點歌 overlay shows.
    #[serde(rename = "songs.queue")]
    songs_queue: Vec<crate::song_events::SongsQueueEvent>,
    /// At most one: the chat window's look. Only the chat window reads it, so empty in other snapshots.
    #[serde(rename = "chat_window.changed", default)]
    chat_window_changed: Vec<crate::chat_window::ChatWindowChangedEvent>,
    /// The latest redemptions, subs, cheers and raids, oldest first. Only the chat window reads them, so empty in
    /// other snapshots.
    #[serde(rename = "chat_window.item", default)]
    chat_window_item: Vec<crate::chat_window::ChatWindowItemEvent>,
    /// At most one: the Twitch overview. Admin only, so absent from overlay snapshots.
    #[serde(rename = "twitch.status", default)]
    twitch_status: Vec<crate::admin::TwitchStatusEvent>,
    /// At most one: open overlay sockets per kind. Admin only, so absent from overlay snapshots.
    #[serde(rename = "overlay.connections", default)]
    overlay_connections: Vec<OverlayConnectionsEvent>,
    /// At most one: the chat template in use and its error. Admin only, so absent from overlay snapshots.
    #[serde(rename = "template.status", default)]
    template_status: Vec<crate::templates::TemplateStatusEvent>,
    /// At most one: the check-in backlog and dead letters. Admin only, so absent from overlay snapshots.
    #[serde(rename = "checkin.outbox", default)]
    checkin_outbox: Vec<crate::admin::CheckinOutboxEvent>,
    /// At most one: the pinned chat message. Admin only, so empty in overlay snapshots.
    #[serde(rename = "chat.pinned", default)]
    chat_pinned: Vec<crate::admin::ChatPinnedEvent>,
    /// At most one: the paired console devices. Admin only, so absent from overlay snapshots.
    #[serde(rename = "console.devices", default)]
    console_devices: Vec<crate::console::ConsoleDevicesEvent>,
    /// At most one: the rehearsal script running. Admin only, so absent from overlay snapshots.
    #[serde(rename = "rehearsal.state", default)]
    rehearsal_state: Vec<crate::rehearsal::RehearsalEvent>,
    /// At most one: the VTuber Plus connection. Admin only, so absent from overlay snapshots.
    #[serde(rename = "avatar.status", default)]
    avatar_status: Vec<crate::vtuber_plus::AvatarStatusEvent>,
    /// At most one: VTuber Plus's health, for the health overlay.
    #[serde(rename = "avatar.health", default)]
    avatar_health: Vec<crate::vtuber_plus::AvatarHealthEvent>,
    /// At most one: 跳跳's state, published once at start.
    #[serde(rename = "mic-avatar.state", default)]
    mic_avatar_state: Vec<crate::mic_avatar::MicStateEvent>,
    /// At most one: what 跳跳's overlay shows (set in use, animation, module on).
    #[serde(rename = "mic-avatar.config", default)]
    mic_avatar_config: Vec<crate::mic_avatar::MicConfigEvent>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lists_every_kind() {
        // A new variant fails to compile here until it is matched; bump the count with it, and that fails until it is in
        // ALL too.
        let variants = |kind: OverlayKind| match kind {
            OverlayKind::Chat
            | OverlayKind::Alerts
            | OverlayKind::Checkin
            | OverlayKind::Sound
            | OverlayKind::Bgm
            | OverlayKind::Counter
            | OverlayKind::Marathon
            | OverlayKind::Break
            | OverlayKind::Warnings
            | OverlayKind::Leaderboard
            | OverlayKind::Polls
            | OverlayKind::Clip
            | OverlayKind::Credits
            | OverlayKind::Songs
            | OverlayKind::Health
            | OverlayKind::MicAvatar
            | OverlayKind::ChatWindow => 17,
        };
        let all = OverlayKind::ALL;
        for (i, kind) in all.iter().enumerate() {
            assert_eq!(variants(*kind), all.len());
            assert!(!all[..i].contains(kind), "{kind:?} twice");
        }
    }

    #[test]
    fn each_overlay_gets_only_what_its_page_reads() {
        use OverlayKind::*;
        for kind in OverlayKind::ALL {
            for private in [
                "twitch.status",
                "alert.outcome",
                "overlay.connections",
                "template.status",
                "checkin.outbox",
                "console.devices",
                "rehearsal.state",
                "checkin.changed",
                "redemption.changed",
                "presentation.queue",
                "obs.status",
                "songs.changed",
                "bot.returning",
                "avatar.status",
                "modes.changed",
            ] {
                assert!(!sends(Some(kind), private), "{kind:?} gets {private}");
            }
            assert_eq!(
                sends(Some(kind), "chat.message"),
                matches!(kind, Chat | ChatWindow),
                "{kind:?}"
            );
            // The chat window marks 第一次聊天 too; no OBS overlay does.
            for own in ["chat.first", "chat_window.changed", "chat_window.item"] {
                assert_eq!(sends(Some(kind), own), kind == ChatWindow, "{kind:?} {own}");
            }
            assert_eq!(sends(Some(kind), "alert"), kind == Alerts, "{kind:?}");
        }
        assert!(sends(Some(Checkin), "checkin.stamped"));
        assert!(sends(Some(Sound), "presentation.stopped"));
        assert!(sends(Some(Polls), APPEARANCE) && !sends(Some(Bgm), APPEARANCE));
        assert!(sends(Some(Credits), "credits.play") && !sends(Some(Leaderboard), "credits.play"));
        assert!(sends(Some(Songs), "songs.queue") && sends(Some(Songs), APPEARANCE));
        assert!(sends(Some(Songs), "songs.hint") && !sends(Some(Chat), "songs.hint"));
        assert!(!sends(Some(Polls), "songs.queue"));
        assert!(sends(Some(Health), "avatar.health") && sends(Some(Health), APPEARANCE));
        assert!(!sends(Some(Health), "avatar.status") && !sends(Some(Songs), "avatar.health"));
        assert!(
            sends(Some(MicAvatar), "mic-avatar.state") && !sends(Some(Health), "mic-avatar.state")
        );
        assert!(
            sends(Some(MicAvatar), "mic-avatar.config")
                && !sends(Some(Health), "mic-avatar.config")
                && !sends(Some(MicAvatar), APPEARANCE)
        );
        // No kind or an unknown one: what built-in overlays show, minus viewers' chat, check-ins and redemptions.
        for kept in [
            "alert",
            "sound.play",
            "template.changed",
            STOPPED,
            "obs.status",
            "stream.status",
            "songs.queue",
            "counter.values",
        ] {
            assert!(sends(None, kept), "{kept}");
        }
        for dropped in [
            "twitch.status",
            "alert.outcome",
            "overlay.connections",
            "template.status",
            "checkin.outbox",
            "console.devices",
            "clips.shoutouts",
            "rehearsal.state",
            "chat.message",
            "chat.removed",
            "chat.first",
            "chat.pinned",
            "checkin.stamped",
            "checkin.changed",
            "redemption.changed",
            "chat_window.changed",
            "chat_window.item",
            "avatar.status",
            "chat_filter.changed",
            "modes.changed",
            // No built-in overlay reads these, so a page without a kind gets them neither.
            "songs.changed",
            "viewers.changed",
            "bot.returning",
            "obs.state",
            "some.future_event",
        ] {
            assert!(!sends(None, dropped), "{dropped}");
        }
    }

    #[test]
    fn the_leaderboard_is_watched_by_its_overlay_a_page_without_a_kind_or_the_admin_page() {
        let connections = Arc::new(OverlayConnections::default());
        let _chat = connections.open(Slot::Overlay(Some(OverlayKind::Chat)));
        assert!(
            !connections.leaderboard_watched(),
            "other overlays do not count"
        );
        assert_eq!(connections.leaderboard_arrivals(), 0);
        for (n, slot) in [
            Slot::Overlay(Some(OverlayKind::Leaderboard)),
            Slot::Overlay(None),
            Slot::LeaderboardPage,
        ]
        .into_iter()
        .enumerate()
        {
            let open = connections.open(slot);
            assert!(connections.leaderboard_watched());
            assert_eq!(connections.leaderboard_arrivals(), n as u64 + 1);
            drop(open);
            assert!(!connections.leaderboard_watched());
        }
        // The admin page is not an overlay: the overlay counts leave it out.
        let _page = connections.open(Slot::LeaderboardPage);
        assert_eq!(connections.counts().other, 0);
    }

    #[test]
    fn the_mic_avatar_is_watched_by_its_overlay_or_the_admin_page() {
        let connections = Arc::new(OverlayConnections::default());
        let _other = connections.open(Slot::Overlay(None));
        assert!(!connections.mic_avatar_watched());
        for slot in [
            Slot::Overlay(Some(OverlayKind::MicAvatar)),
            Slot::MicAvatarPage,
        ] {
            let open = connections.open(slot);
            assert!(connections.mic_avatar_watched());
            drop(open);
            assert!(!connections.mic_avatar_watched());
        }
        let _page = connections.open(Slot::MicAvatarPage);
        assert_eq!(connections.counts().mic_avatar, 0, "the page is no overlay");
    }

    #[test]
    fn sockets_count_per_kind_until_they_close() {
        let connections = Arc::new(OverlayConnections::default());
        let chat = connections.open(Slot::Overlay(OverlayKind::parse(Some("chat"))));
        let chat2 = connections.open(Slot::Overlay(OverlayKind::parse(Some("chat"))));
        let sound = connections.open(Slot::Overlay(OverlayKind::parse(Some("sound"))));
        let bgm = connections.open(Slot::Overlay(OverlayKind::parse(Some("bgm"))));
        // Old pages and the admin window send no kind; a kind this Host does not know counts the same.
        let old = connections.open(Slot::Overlay(OverlayKind::parse(None)));
        let unknown = connections.open(Slot::Overlay(OverlayKind::parse(Some("nope"))));
        assert_eq!(
            connections.counts(),
            OverlayCounts {
                chat: 2,
                alerts: 0,
                checkin: 0,
                sound: 1,
                bgm: 1,
                counter: 0,
                marathon: 0,
                break_card: 0,
                warnings: 0,
                leaderboard: 0,
                polls: 0,
                clip: 0,
                credits: 0,
                songs: 0,
                health: 0,
                mic_avatar: 0,
                other: 2
            }
        );
        drop((chat, sound, bgm, old, unknown));
        let counts = connections.counts();
        assert_eq!(
            (counts.chat, counts.sound, counts.bgm, counts.other),
            (1, 0, 0, 0)
        );
        drop(chat2);
        assert_eq!(
            connections.counts(),
            OverlayCounts {
                chat: 0,
                alerts: 0,
                checkin: 0,
                sound: 0,
                bgm: 0,
                counter: 0,
                marathon: 0,
                break_card: 0,
                warnings: 0,
                leaderboard: 0,
                polls: 0,
                clip: 0,
                credits: 0,
                songs: 0,
                health: 0,
                mic_avatar: 0,
                other: 0
            }
        );
    }
    use chat::ChatService;
    use toolkit_core::{
        events::{ChatMessage, Fragment, Source},
        modules::Modules,
    };

    struct NoClips;

    impl clips::ClipLookup for NoClips {
        fn clip<'a>(
            &'a self,
            _: &'a clips::ClipId,
        ) -> std::pin::Pin<
            Box<dyn Future<Output = Result<clips::Clip, clips::LookupError>> + Send + 'a>,
        > {
            Box::pin(async { Err(clips::LookupError::NotFound) })
        }

        fn labels<'a>(
            &'a self,
            _: &'a str,
        ) -> std::pin::Pin<
            Box<dyn Future<Output = Result<Vec<String>, clips::LookupError>> + Send + 'a>,
        > {
            Box::pin(async { Ok(Vec::new()) })
        }
    }

    #[tokio::test]
    async fn snapshot_type_matches_the_bus() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let bus = Arc::new(EventBus::default());
        let chat = ChatService::new(bus.clone(), Arc::new(Modules::load(dir.clone())));
        chat.receive(
            ChatMessage {
                id: "a".into(),
                broadcaster_id: String::new(),
                user_id: "7".into(),
                user_login: "viewer".into(),
                user_name: "Viewer".into(),
                color: None,
                text: "hi".into(),
                fragments: vec![Fragment::Text("hi".into())],
                badges: Vec::new(),
                highlighted: false,
                bits: 0,
                reply: None,
                twitch_badges: Vec::new(),
                shared_from: None,
                sent_at: "2026-11-13T10:00:00Z".into(),
            },
            Source::Simulation,
        );
        crate::obs::retain(&bus);
        crate::obs::publish(&bus, integrations::obs::ObsStatus::CONNECTING);
        bus.retain("stream.status", 1);
        bus.retain("bgm.player", 1);
        bus.retain("counter.values", 1);
        bus.retain("counter.marathon", 1);
        bus.retain("chat.text_size", 1);
        bus.retain("screen.break", 1);
        bus.retain("screen.warnings", 1);
        bus.retain("screen.appearance", 1);
        bus.retain("leaderboard.update", 1);
        bus.retain("twitch.contest", 1);
        bus.retain("chat.pinned", 1);
        bus.retain("twitch.status", 1);
        let connections = Arc::new(OverlayConnections::default());
        let _chat = connections.open(Slot::Overlay(Some(OverlayKind::Chat)));
        bus.retain(CONNECTIONS_EVENT, 1);
        bus.retain("checkin.outbox", 1);
        bus.publish(toolkit_core::bus::Event {
            id: "co".into(),
            event_type: "checkin.outbox",
            version: 1,
            occurred_at: "2026-11-29T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "pending": 1, "oldest_pending_at": "2026-11-29T09:00:00.000Z", "dead_letters": [{
                "event_id": "e1", "occurred_at": "2026-11-29T08:00:00.000Z", "failed_at": "2026-11-29T08:01:00.000Z",
                "attempts": 5, "error": "boom", "user_name": "小魚", "reward_title": "打卡"
            }] }),
        });
        bus.retain("console.devices", 1);
        bus.publish(toolkit_core::bus::Event {
            id: "cd".into(),
            event_type: "console.devices",
            version: 1,
            occurred_at: "2026-11-29T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "devices": [{
                "id": "d1", "name": "OBS", "createdAt": "2026-11-29T09:00:00.000Z", "lastUsedAt": "2026-11-29T10:00:00.000Z"
            }] }),
        });
        bus.retain(crate::vtuber_plus::STATUS_EVENT, 1);
        bus.publish(toolkit_core::bus::Event {
            id: "av".into(),
            event_type: crate::vtuber_plus::STATUS_EVENT,
            version: 1,
            occurred_at: "2026-12-10T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "address": "localhost:4430", "connected": true, "expression": "joy", "running": "draft", "install_dir": "C:\\VTuber Plus" }),
        });
        bus.retain(crate::vtuber_plus::HEALTH_EVENT, 1);
        bus.publish(toolkit_core::bus::Event {
            id: "hp".into(),
            event_type: crate::vtuber_plus::HEALTH_EVENT,
            version: 1,
            occurred_at: "2026-12-10T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "hp": 72 }),
        });
        bus.retain(crate::mic_avatar::STATE_EVENT, 1);
        bus.publish(toolkit_core::bus::Event {
            id: "ma".into(),
            event_type: crate::mic_avatar::STATE_EVENT,
            version: 1,
            occurred_at: "2026-12-13T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "state": "talking" }),
        });
        bus.retain(crate::mic_avatar::config::CONFIG_EVENT, 1);
        bus.publish(toolkit_core::bus::Event {
            id: "mc".into(),
            event_type: crate::mic_avatar::config::CONFIG_EVENT,
            version: 1,
            occurred_at: "2026-12-13T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "enabled": true, "animation": "bounce", "images": { "talking": "/media/mic-avatar/t.png", "idle": "/media/mic-avatar/i.png", "afk": "/media/mic-avatar/i.png" } }),
        });
        bus.retain("rehearsal.state", 1);
        bus.publish(toolkit_core::bus::Event {
            id: "rh".into(),
            event_type: "rehearsal.state",
            version: 1,
            occurred_at: "2026-12-09T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "running": { "name": "mine.json", "ends_at": "2026-12-09T10:00:09.000Z" } }),
        });
        bus.retain("template.status", 1);
        bus.publish(toolkit_core::bus::Event {
            id: "tpl".into(),
            event_type: "template.status",
            version: 1,
            occurred_at: "2026-11-29T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "selected": "custom", "error": "template.invalid" }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "oc".into(),
            event_type: CONNECTIONS_EVENT,
            version: 1,
            occurred_at: "2026-11-29T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::to_value(connections.counts()).unwrap(),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "ts".into(),
            event_type: "twitch.status",
            version: 1,
            occurred_at: "2026-11-29T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({
                "client_id": "cid", "status": { "state": "signed_in", "user_id": "42", "login": "me" },
                "eventsub_connected": true, "irc_connected": false, "scopes": ["chat:read"],
                "chat_missed_writes": 2
            }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "v".into(),
            event_type: "twitch.contest",
            version: 1,
            occurred_at: "2026-11-27T10:00:00.000Z".into(),
            source: Source::Twitch,
            payload: serde_json::json!({ "poll": {
                "id": "p1", "title": "下一首？", "status": "active", "endsAt": "2026-11-27T10:02:00Z",
                "choices": [{ "id": "c1", "title": "晴天", "votes": 3 }]
            }, "prediction": null }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "l".into(),
            event_type: "leaderboard.update",
            version: 1,
            occurred_at: "2026-11-22T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "boards": [
                { "board": "bits", "period": "stream", "entries": [{ "name": "小魚", "value": 500 }] }
            ]}),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "a".into(),
            event_type: "screen.appearance",
            version: 1,
            occurred_at: "2026-11-22T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "theme": "cream", "textSize": 120 }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "w".into(),
            event_type: "screen.warnings",
            version: 1,
            occurred_at: "2026-11-22T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({
                "chatOverlay": true, "twitch": false, "mic": true, "micSeconds": 30, "micInput": "Mic",
                "chatOverlayDown": true, "twitchDown": false, "micMutedSince": "2026-11-22T10:00:00.000Z",
                "micMissing": false
            }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "k".into(),
            event_type: "screen.break",
            version: 1,
            occurred_at: "2026-11-22T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({
                "shown": true, "text": "休息", "endText": "馬上回來", "endsAt": "2026-11-22T10:10:00.000Z",
                "mode": "minutes", "minutes": 10, "untilTime": "20:00"
            }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "t".into(),
            event_type: "chat.text_size",
            version: 1,
            occurred_at: "2026-11-21T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "textSize": 32 }),
        });
        crate::song_events::announce_changes(bus.clone())(Some(songs::Queue {
            singing: Some(songs::Shown {
                title: "晴天".into(),
                artist: "周杰倫".into(),
                viewer: Some("小魚".into()),
            }),
            next: vec![songs::Shown {
                title: "Lemon".into(),
                artist: String::new(),
                viewer: None,
            }],
        }));
        bus.retain("chat_window.changed", 1);
        bus.publish(toolkit_core::bus::Event {
            id: "cw".into(),
            event_type: "chat_window.changed",
            version: 1,
            occurred_at: "2026-12-01T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "opacity": 70, "zoom": 100, "style": "default", "clickThrough": false, "show": {
                "time": true, "badges": true, "firstChat": true, "redemptions": true, "support": false
            } }),
        });
        bus.retain("chat_window.item", 50);
        bus.publish(toolkit_core::bus::Event {
            id: "ci".into(),
            event_type: "chat_window.item",
            version: 1,
            occurred_at: "2026-12-01T10:00:00.000Z".into(),
            source: Source::Twitch,
            payload: serde_json::json!({ "kind": "redemption", "userName": "橘子", "rewardTitle": "喝水提醒" }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "m".into(),
            event_type: "counter.marathon",
            version: 1,
            occurred_at: "2026-11-21T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({
                "remainingMs": 3_600_000, "running": true, "paused": false, "live": true,
                "subMinutes": 5, "bitsMinutes": 2, "maxHours": 24
            }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "c".into(),
            event_type: "counter.values",
            version: 1,
            occurred_at: "2026-11-21T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({ "counters": [{ "id": "k", "name": "死亡次數", "value": 3 }] }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "b".into(),
            event_type: "bgm.player",
            version: 1,
            occurred_at: "2026-11-21T10:00:00.000Z".into(),
            source: Source::System,
            payload: serde_json::json!({
                "state": "playing", "playlist": "p", "positionMs": 1200, "onAir": true, "shuffle": false,
                "volume": 50, "track": {"id": "t", "title": "Lo-fi", "url": "/music/t", "durationMs": 180000},
                "rule": {"id": "r", "name": "Game"}, "trackIndex": 1, "trackCount": 8
            }),
        });
        bus.publish(toolkit_core::bus::Event {
            id: "s".into(),
            event_type: "stream.status",
            version: 1,
            occurred_at: "2026-11-19T10:00:00.000Z".into(),
            source: Source::Twitch,
            payload: serde_json::json!({"state": "live", "startedAt": "2026-11-19T10:00:00.000Z", "viewers": 42}),
        });
        // Publishes its idle state at once.
        let _clips = clips::ClipsService::new(
            bus.clone(),
            Arc::new(Modules::load(dir.clone())),
            dir.clone(),
            Arc::new(NoClips),
        );
        crate::queue::retain(&bus);
        crate::queue::publish_status(
            &bus,
            &toolkit_core::presentation::QueueStatus {
                current: Some(toolkit_core::presentation::Playing {
                    stage: toolkit_core::presentation::Stage::Alerts,
                    subject: toolkit_core::presentation::Subject::Alert {
                        alert: "follow".into(),
                        viewer: Some("Fan".into()),
                    },
                    show_ms: 6000,
                    started_at: "2026-11-19T10:00:00.000Z".into(),
                    problem: Some(toolkit_core::presentation::Problem::SoundMissing),
                }),
                waiting: vec![toolkit_core::presentation::Waiting {
                    stage: toolkit_core::presentation::Stage::Sound,
                    subject: toolkit_core::presentation::Subject::Sound {
                        sound: "Bell".into(),
                        viewer: "Kai".into(),
                    },
                    show_ms: 1500,
                    on_air: false,
                }],
                gap_ms: 1000,
            },
        );
        crate::obs::publish_state(
            &bus,
            &toolkit_core::streaming::StreamingState {
                scene: Some("Live".into()),
                scenes: vec![toolkit_core::streaming::Scene {
                    name: "Live".into(),
                    items: vec![toolkit_core::streaming::SceneItem {
                        id: 1,
                        source: "Camera".into(),
                        enabled: true,
                        locked: false,
                        kind: "dshow_input".into(),
                        children: vec![],
                    }],
                }],
                inputs: vec![toolkit_core::streaming::Input {
                    name: "Mic".into(),
                    muted: false,
                    ..Default::default()
                }],
                streaming: true,
                recording: false,
                studio_mode: true,
                preview: Some("Live".into()),
                transitions: vec!["Fade".into()],
                transition: Some("Fade".into()),
            },
        );
        let wire: serde_json::Value = serde_json::from_str(&bus.subscribe().0).unwrap();
        // No missing, extra or renamed fields; a new retained event type must be added to SnapshotPayload.
        let typed: Snapshot = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(typed).unwrap(), wire);

        // The generated schema must agree too: every field it marks required is on the wire.
        let event = &wire["payload"]["chat.message"][0];
        assert_required("Snapshot", &wire);
        assert_required("SnapshotPayload", &wire["payload"]);
        assert_required("ChatMessageEvent", event);
        assert_required("ChatMessagePayload", &event["payload"]);
        let clip = &wire["payload"]["clip.state"][0];
        assert_required("ClipStateEvent", clip);
        assert_required("ClipStatePayload", &clip["payload"]);
        let obs = &wire["payload"]["obs.status"][0];
        assert_required("ObsStatusEvent", obs);
        assert_required("ObsStatusPayload", &obs["payload"]);
        let music = &wire["payload"]["bgm.player"][0];
        assert_required("BgmPlayerEvent", music);
        assert_required("BgmPlayerPayload", &music["payload"]);
        assert_required("PlayerTrack", &music["payload"]["track"]);
        let counters = &wire["payload"]["counter.values"][0];
        assert_required("CounterValuesEvent", counters);
        assert_required("CounterValue", &counters["payload"]["counters"][0]);
        let marathon = &wire["payload"]["counter.marathon"][0];
        assert_required("MarathonEvent", marathon);
        assert_required("MarathonPayload", &marathon["payload"]);
        let card = &wire["payload"]["screen.break"][0];
        assert_required("BreakEvent", card);
        assert_required("BreakPayload", &card["payload"]);
        let warnings = &wire["payload"]["screen.warnings"][0];
        assert_required("WarningsEvent", warnings);
        assert_required("WarningsPayload", &warnings["payload"]);
        let queue = &wire["payload"]["songs.queue"][0];
        assert_required("SongsQueueEvent", queue);
        assert_required("SongsQueuePayload", &queue["payload"]);
        assert_required("ShownSong", &queue["payload"]["singing"]);
        let appearance = &wire["payload"]["screen.appearance"][0];
        assert_required("AppearanceEvent", appearance);
        assert_required("AppearancePayload", &appearance["payload"]);
        let board = &wire["payload"]["leaderboard.update"][0];
        assert_required("LeaderboardEvent", board);
        assert_required("LeaderboardPayload", &board["payload"]);
        assert_required("Board", &board["payload"]["boards"][0]);
        assert_required("BoardEntry", &board["payload"]["boards"][0]["entries"][0]);
        let size = &wire["payload"]["chat.text_size"][0];
        assert_required("ChatTextSizeEvent", size);
        assert_required("ChatTextSizePayload", &size["payload"]);
        let look = &wire["payload"]["chat_window.changed"][0];
        assert_required("ChatWindowChangedEvent", look);
        assert_required("ChatWindowLook", &look["payload"]);
        assert_required("ChatWindowShow", &look["payload"]["show"]);
        let item = &wire["payload"]["chat_window.item"][0];
        assert_required("ChatWindowItemEvent", item);
        assert_required("ChatWindowItemPayload", &item["payload"]);
    }

    fn assert_required(schema: &str, value: &serde_json::Value) {
        let doc = serde_json::to_value(crate::openapi()).unwrap();
        let required = doc["components"]["schemas"][schema]["required"]
            .as_array()
            .unwrap_or_else(|| panic!("{schema} has a required list"));
        for key in required {
            let key = key.as_str().unwrap();
            assert!(
                value.get(key).is_some(),
                "{schema}.{key} is required but not sent"
            );
        }
    }
}
