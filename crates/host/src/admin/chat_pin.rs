//! Pinning chat messages (Helix `/chat/pins`, `moderator:manage:chat_messages`). Nothing is stored. Twitch has no
//! EventSub event for pins, so one task reads the pin and publishes `chat.pinned`: when an admin window connects
//! (at most once per `POLL` for all connections together), after each of its own actions, when the sign-in, the use
//! of Twitch or the stream's state changes, and every `POLL` while live. A read that fails is tried again.

use super::*;
use crate::admin::rewards::{broadcaster_with, valid_twitch_id};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{Notify, broadcast::error::RecvError},
    time::Instant,
};
use toolkit_core::bus::{Event, EventBus};

use toolkit_core::twitch::scopes;
const SCOPE: &str = scopes::MODERATOR_MANAGE_CHAT_MESSAGES;
const PINNED_EVENT: &str = "chat.pinned";
const PINNED_VERSION: u32 = 1;
/// How soon a pin made or removed elsewhere shows, while live; also the first wait after a failed read.
pub(crate) const POLL: Duration = if cfg!(test) {
    Duration::from_millis(200)
} else {
    Duration::from_secs(30)
};

/// What the reading task needs to know from the rest of the Host.
#[derive(Default)]
pub(crate) struct Pins {
    /// Admin event sockets open now; Twitch is not asked for nobody.
    watching: AtomicUsize,
    /// Asks for the pin to be read again.
    stale: Notify,
    /// When an admin socket connecting last asked for a read.
    connect_read: Mutex<Option<Instant>>,
}

/// Counts an admin event socket until it drops.
pub(crate) struct Watching<'a>(&'a Pins);

impl Pins {
    /// Asks for the pin to be read again.
    pub(crate) fn refresh(&self) {
        self.stale.notify_one();
    }

    /// Counts an admin socket and asks for a read, unless another socket connecting asked less than `POLL` ago:
    /// reconnects and the mixer's own socket come often, and a pin rarely changes elsewhere.
    pub(crate) fn watch(&self) -> Watching<'_> {
        self.watching.fetch_add(1, Ordering::Relaxed);
        let mut last = self.connect_read.lock().unwrap();
        if last.is_none_or(|at| at.elapsed() >= POLL) {
            *last = Some(Instant::now());
            self.refresh();
        }
        Watching(self)
    }

    fn watched(&self) -> bool {
        self.watching.load(Ordering::Relaxed) > 0
    }
}

impl Drop for Watching<'_> {
    fn drop(&mut self) {
        self.0.watching.fetch_sub(1, Ordering::Relaxed);
    }
}

/// The pinned message. `userName` and `text` are raw viewer input; `text` is `null` when Twitch does not give it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PinnedMessage {
    message_id: String,
    user_name: String,
    #[schema(required)]
    text: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct PinnedPayload {
    /// `null`: nothing is pinned, or the sign-in cannot read it.
    #[schema(required)]
    pinned: Option<PinnedMessage>,
}

/// A `chat.pinned` event exactly as `/ws/admin` sends it whenever the pinned message changes. Admin only: overlay
/// sockets never get it.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatPinnedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ChatPinnedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: PinnedPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum ChatPinnedType {
    #[serde(rename = "chat.pinned")]
    ChatPinned,
}

#[derive(Deserialize)]
struct PinList {
    data: Vec<HelixPin>,
}

#[derive(Deserialize)]
struct HelixPin {
    message_id: String,
    #[serde(default)]
    sender_user_name: String,
    message: Option<HelixPinText>,
}

#[derive(Deserialize)]
struct HelixPinText {
    text: String,
}

fn pins_path(id: &str) -> String {
    format!("/chat/pins?broadcaster_id={id}&moderator_id={id}")
}

/// What is pinned now. Outer `None`: not read (nobody watching, or Twitch did not answer), so keep what is shown.
async fn read(s: &AdminState) -> Option<Option<PinnedMessage>> {
    if settings::load(&s.data_dir).unused(ExternalService::Twitch) {
        return Some(None);
    }
    let twitch = s.twitch.read().await.clone();
    // Signed out or not granted: nothing to show, and nothing is asked.
    let Ok(id) = broadcaster_with(&twitch, SCOPE) else {
        return Some(None);
    };
    if !s.pins.watched() {
        return None;
    }
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    let list = helix.get_json(&pins_path(&id)).await.and_then(|body| {
        serde_json::from_value::<PinList>(body)
            .map_err(|_| HelixError::Auth(AuthError::InvalidResponse))
    });
    match list {
        Ok(list) => Some(list.data.into_iter().next().map(|p| PinnedMessage {
            message_id: p.message_id,
            user_name: p.sender_user_name,
            text: p.message.map(|m| m.text),
        })),
        Err(e) => {
            tracing::warn!(error = %e, "pinned chat message not read");
            None
        }
    }
}

/// Whose pin can be read: the signed-in broadcaster with the scope.
async fn reader(s: &AdminState) -> Option<String> {
    broadcaster_with(&*s.twitch.read().await, SCOPE).ok()
}

/// Whether a `stream.status` envelope says live.
fn says_live(event: &serde_json::Value) -> bool {
    event["payload"]["state"] == "live"
}

fn announce(bus: &EventBus, pinned: &Option<PinnedMessage>) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: PINNED_EVENT,
        version: PINNED_VERSION,
        occurred_at: toolkit_core::time::millis(toolkit_core::time::Timestamp::now()),
        source: Source::System,
        payload: serde_json::to_value(PinnedPayload {
            pinned: pinned.clone(),
        })
        .expect("pin serializes"),
    });
}

/// Publishes `chat.pinned` whenever the pinned message changes. Retained, so every snapshot carries the latest.
/// Needs a Tokio runtime.
pub(crate) fn publish_chat_pin(s: Arc<AdminState>, bus: Arc<EventBus>) {
    bus.retain(PINNED_EVENT, 1);
    // Subscribed here, before the stream reports anything.
    let (_, mut events) = bus.subscribe_for(|_| false);
    tokio::spawn(async move {
        let mut live = false;
        let mut shown: Option<PinnedMessage> = None;
        // Whose pin is shown.
        let mut owner = None;
        // Failed reads in a row.
        let mut failures = 0u32;
        loop {
            // Subscribed before reading, so a change while reading is not missed.
            let mut auth = s.twitch.read().await.changes();
            let asked_as = reader(&s).await;
            // Another account (or none): its pin goes at once, whether or not the new one can be read.
            if asked_as != owner {
                owner = asked_as.clone();
                if shown.take().is_some() {
                    announce(&bus, &shown);
                }
            }
            let answer = {
                let reading = read(&s);
                tokio::pin!(reading);
                loop {
                    tokio::select! {
                        answer = &mut reading => break answer,
                        // Not dropped: the read may be in the middle of a token refresh.
                        Ok(()) = auth.changed() => {
                            if reader(&s).await != owner && shown.take().is_some() {
                                announce(&bus, &shown);
                            }
                        }
                    }
                }
            };
            // Asked for a sign-in that is gone: the answer is not about the one there now.
            if reader(&s).await != asked_as {
                continue;
            }
            failures = match answer {
                None if s.pins.watched() => failures.saturating_add(1),
                _ => 0,
            };
            match answer {
                Some(now) if now != shown => {
                    shown = now;
                    announce(&bus, &shown);
                }
                _ => {}
            }
            // While live every POLL; otherwise only after a failure, waiting longer each time (at most 8 × POLL).
            let wait = if live {
                Some(POLL)
            } else {
                (failures > 0).then(|| POLL * (1 << (failures - 1).min(3)))
            };
            let next = Instant::now() + wait.unwrap_or_default();
            loop {
                let poll = wait.is_some() && s.pins.watched();
                tokio::select! {
                    // A token refresh for the same reader changes nothing (and a read may cause one itself).
                    changed = auth.changed() => if changed.is_err() || reader(&s).await != asked_as {
                        break;
                    },
                    () = s.pins.stale.notified() => break,
                    () = tokio::time::sleep_until(next), if poll => break,
                    event = events.recv() => match event {
                        Ok(event) if event.event_type == "stream.status" => {
                            let now = serde_json::from_str(&event.text).is_ok_and(|e| says_live(&e));
                            // A pin lasts at most until the stream ends: read again when it starts or ends.
                            if now != live {
                                live = now;
                                break;
                            }
                        }
                        // A missed status is repeated by the next check.
                        Ok(_) | Err(RecvError::Lagged(_)) => {}
                        Err(RecvError::Closed) => return,
                    },
                }
            }
        }
    });
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct PinBody {
    /// Twitch's ID of the message, as chat events carry it.
    message_id: String,
}

/// The signed-in broadcaster, when `message_id` can go into a URL and the sign-in has the scope.
async fn pinner(s: &AdminState, message_id: &str) -> Result<(Helix, String), Response> {
    if !valid_twitch_id(message_id) {
        return Err(error(StatusCode::BAD_REQUEST, "chat.pin_invalid"));
    }
    let twitch = s.twitch.read().await.clone();
    let id = broadcaster_with(&twitch, SCOPE).map_err(|denied| denied.response())?;
    Ok((Helix::new(&s.endpoints.helix, twitch, s.http.clone()), id))
}

/// Twitch's answer to a pin or unpin. Either way the pin is read again, so the screen shows what is true.
fn done(s: &AdminState, result: Result<(), HelixError>) -> Response {
    s.pins.refresh();
    match result {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(HelixError::Auth(e)) => auth_error(e),
        Err(HelixError::Refused(401)) => error(StatusCode::FORBIDDEN, "twitch.scope_required"),
        Err(HelixError::Refused(404)) => error(StatusCode::NOT_FOUND, "chat.pin_not_found"),
        Err(HelixError::Refused(409)) => error(StatusCode::CONFLICT, "chat.pin_already"),
        Err(HelixError::RateLimited(_) | HelixError::Refused(429)) => {
            error(StatusCode::TOO_MANY_REQUESTS, "twitch.rate_limited")
        }
        Err(HelixError::Refused(status)) => {
            tracing::warn!(status, "Twitch refused a pin change");
            error(StatusCode::BAD_GATEWAY, "chat.pin_refused")
        }
    }
}

#[utoipa::path(
    put,
    path = "/api/admin/chat/pin",
    tag = "admin",
    request_body = PinBody,
    responses(
        (status = 204, description = "Pinned until the stream ends; a message already pinned is replaced"),
        (status = 400, description = "`chat.pin_invalid`", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`: the sign-in lacks `moderator:manage:chat_messages`", body = ErrorBody),
        (status = 404, description = "`chat.pin_not_found`", body = ErrorBody),
        (status = 409, description = "`chat.pin_already`, or not signed in", body = ErrorBody),
        (status = 429, description = "`twitch.rate_limited`", body = ErrorBody),
        (status = 502, description = "`chat.pin_refused`, or Twitch unreachable", body = ErrorBody),
    )
)]
pub(super) async fn pin_chat(
    State(s): State<Arc<AdminState>>,
    Json(body): Json<PinBody>,
) -> Response {
    let (helix, id) = match pinner(&s, &body.message_id).await {
        Ok(ready) => ready,
        Err(refused) => return refused,
    };
    let path = format!("{}&message_id={}", pins_path(&id), body.message_id);
    done(&s, helix.put(&path).await)
}

#[utoipa::path(
    delete,
    path = "/api/admin/chat/pin/{message_id}",
    tag = "admin",
    params(("message_id" = String, Path, description = "The pinned message's ID")),
    responses(
        (status = 204),
        (status = 400, description = "`chat.pin_invalid`", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`", body = ErrorBody),
        (status = 404, description = "`chat.pin_not_found`", body = ErrorBody),
        (status = 409, description = "Not signed in", body = ErrorBody),
        (status = 429, description = "`twitch.rate_limited`", body = ErrorBody),
        (status = 502, description = "`chat.pin_refused`, or Twitch unreachable", body = ErrorBody),
    )
)]
pub(super) async fn unpin_chat(
    State(s): State<Arc<AdminState>>,
    Path(message_id): Path<String>,
) -> Response {
    let (helix, id) = match pinner(&s, &message_id).await {
        Ok(ready) => ready,
        Err(refused) => return refused,
    };
    let path = format!("{}&message_id={message_id}", pins_path(&id));
    done(&s, helix.delete(&path).await)
}
