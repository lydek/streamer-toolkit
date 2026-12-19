//! 桌面置頂聊天室: the always-on-top chat window's look, kept in `settings.json` and sent to the window as
//! `chat_window.changed`, and the redemptions, subs, cheers and raids it shows among the chat as `chat_window.item`.
//! Where the window was left is the desktop app's; these routes never touch it. Admin routes; the caller adds the
//! token check.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::error::RecvError;
use toolkit_core::{
    bus::{Event, EventBus},
    events::{ChannelPointsRedemption, RedemptionChange, Source},
    settings,
    time::{self, Timestamp},
};
use utoipa::ToSchema;

use crate::{
    admin::{ErrorBody, error},
    templates::ChatTemplate,
};

const CHANGED_EVENT: &str = "chat_window.changed";
const CHANGED_VERSION: u32 = 1;
const ITEM_EVENT: &str = "chat_window.item";
const ITEM_VERSION: u32 = 1;
/// Items kept for snapshots, as many as the chat messages shown with them.
const ITEMS: usize = 50;
pub(crate) const OPACITY: std::ops::RangeInclusive<u16> = 0..=100;
pub(crate) const ZOOM_STEP: u16 = 10;
pub(crate) const ZOOM: std::ops::RangeInclusive<u16> = 50..=200;

/// The window's look as the admin UI edits it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatWindowLook {
    /// Background opacity in percent, 0-100; the text stays solid.
    opacity: u16,
    /// Page zoom in percent, 50-200 in steps of 10.
    zoom: u16,
    /// `obs` follows the chat overlay's template; the event the window reads names the style it draws instead.
    style: settings::ChatWindowStyle,
    show: settings::ChatWindowShow,
    /// Clicks go through the window; the unlock hotkey (Ctrl+Shift+L by default) unlocks it for a moment.
    click_through: bool,
}

impl ChatWindowLook {
    fn of(saved: &settings::ChatWindow) -> Self {
        Self {
            opacity: saved.opacity,
            zoom: saved.zoom,
            style: saved.style,
            show: saved.show,
            click_through: saved.click_through,
        }
    }

    fn valid(self) -> bool {
        OPACITY.contains(&self.opacity)
            && ZOOM.contains(&self.zoom)
            && self.zoom.is_multiple_of(ZOOM_STEP)
    }
}

/// A `chat_window.changed` event exactly as `/ws/overlay` sends it; the snapshot keeps only the latest one, so the
/// window has its look as soon as it connects.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatWindowChangedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ChatWindowChangedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: ChatWindowLook,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum ChatWindowChangedType {
    #[serde(rename = "chat_window.changed")]
    ChatWindowChanged,
}

#[derive(Clone)]
pub(crate) struct ChatWindowState {
    data_dir: PathBuf,
    bus: Arc<EventBus>,
    /// Saving and publishing in one step, so the last event is the saved look.
    saving: Arc<Mutex<()>>,
    click_through: Arc<dyn Fn(bool) + Send + Sync>,
}

/// Starts keeping the latest look for snapshots, with the saved one, and sends it again when the chat overlay's
/// template changes, which the `obs` style follows.
pub(crate) fn routes(
    data_dir: PathBuf,
    bus: Arc<EventBus>,
    click_through: Arc<dyn Fn(bool) + Send + Sync>,
) -> Router {
    bus.retain(CHANGED_EVENT, 1);
    let state = ChatWindowState {
        data_dir,
        bus,
        saving: Arc::default(),
        click_through,
    };
    // Subscribed before the first publish, so no switch falls in between.
    let (_, mut events) = state.bus.subscribe();
    state.publish_saved();
    let follower = state.clone();
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(e) if e.event_type == "template.changed" => follower.publish_saved(),
                // A switch may be among the missed events.
                Err(RecvError::Lagged(_)) => follower.publish_saved(),
                Ok(_) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
    Router::new()
        .route(
            "/api/admin/chat-window",
            get(chat_window).put(set_chat_window),
        )
        .with_state(state)
}

impl ChatWindowState {
    /// Sends the saved look; an edited file's out-of-range values mean the defaults.
    fn publish_saved(&self) {
        let _saving = self.saving.lock().unwrap();
        let settings = settings::load(&self.data_dir);
        let saved = ChatWindowLook::of(&settings.chat_window);
        let look = if saved.valid() {
            saved
        } else {
            ChatWindowLook::of(&Default::default())
        };
        publish(&self.bus, drawn(look, &settings.chat_template));
    }
}

/// The look as the window draws it: `obs` becomes the chat overlay's built-in template, `default` for the user's own,
/// which the window never runs.
fn drawn(mut look: ChatWindowLook, chat_template: &str) -> ChatWindowLook {
    use settings::ChatWindowStyle as Style;
    if look.style == Style::Obs {
        look.style = match ChatTemplate::from_id(chat_template) {
            ChatTemplate::Compact => Style::Compact,
            ChatTemplate::Bubble => Style::Bubble,
            ChatTemplate::Default | ChatTemplate::Custom => Style::Default,
        };
    }
    look
}

/// The window's look.
#[utoipa::path(
    get,
    path = "/api/admin/chat-window",
    tag = "admin",
    responses((status = 200, body = ChatWindowLook))
)]
pub(crate) async fn chat_window(State(s): State<ChatWindowState>) -> Json<ChatWindowLook> {
    Json(ChatWindowLook::of(&settings::load(&s.data_dir).chat_window))
}

/// Saves the window's look and applies it to an open window; where the window is stays as it was.
#[utoipa::path(
    put,
    path = "/api/admin/chat-window",
    tag = "admin",
    request_body = ChatWindowLook,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn set_chat_window(
    State(s): State<ChatWindowState>,
    body: Result<Json<ChatWindowLook>, JsonRejection>,
) -> Response {
    // Malformed bodies get the same error code as a bad value instead of axum's plain-text rejection.
    let Ok(Json(look)) = body else {
        return error(StatusCode::BAD_REQUEST, "chat_window.invalid");
    };
    if !look.valid() {
        return error(StatusCode::BAD_REQUEST, "chat_window.invalid");
    }
    let _saving = s.saving.lock().unwrap();
    let saved = settings::update(&s.data_dir, |settings| {
        settings.chat_window.opacity = look.opacity;
        settings.chat_window.zoom = look.zoom;
        settings.chat_window.style = look.style;
        settings.chat_window.show = look.show;
        settings.chat_window.click_through = look.click_through;
    });
    let Ok(saved) = saved else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    };
    publish(&s.bus, drawn(look, &saved.chat_template));
    (s.click_through)(look.click_through);
    StatusCode::NO_CONTENT.into_response()
}

fn publish(bus: &EventBus, look: ChatWindowLook) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: CHANGED_EVENT,
        version: CHANGED_VERSION,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::System,
        payload: serde_json::to_value(look).expect("a look serializes"),
    });
}

/// What a `chat_window.item` is: a redemption, or the alert kind it came from (follows are not shown).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ChatWindowItemKind {
    Redemption,
    Subscribe,
    Resubscribe,
    Gift,
    Cheer,
    Raid,
}

/// The `payload` of a `chat_window.item`. Fields the kind does not have are left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatWindowItemPayload {
    kind: ChatWindowItemKind,
    /// Raw viewer text, or for a raid the raiding channel; `null` for an anonymous gift or cheer. The window escapes
    /// it.
    #[schema(required)]
    user_name: Option<String>,
    /// Raw Twitch text: `redemption`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reward_title: Option<String>,
    /// Months subscribed in total: `resubscribe`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    months: Option<u32>,
    /// Subs gifted: `gift`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bits: Option<u32>,
    /// Raiders: `raid`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    viewers: Option<u32>,
}

/// A `chat_window.item` event exactly as `/ws/overlay` sends it, only to the chat window: published as the
/// redemption or alert arrives, whether or not anything plays it. The snapshot keeps the latest ones, so the window
/// shows them among the chat when it opens.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatWindowItemEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ChatWindowItemType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: ChatWindowItemPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum ChatWindowItemType {
    #[serde(rename = "chat_window.item")]
    ChatWindowItem,
}

/// Hands the chat window its redemptions (from the Twitch delivery) and its subs, cheers and raids (from
/// `alert.received`, so simulated ones show too).
#[derive(Clone)]
pub(crate) struct ChatWindowItems {
    bus: Arc<EventBus>,
}

impl ChatWindowItems {
    pub(crate) fn start(bus: Arc<EventBus>) -> Self {
        bus.retain(ITEM_EVENT, ITEMS);
        let (_, mut events) = bus.subscribe();
        let items = Self { bus };
        let alerts = items.clone();
        tokio::spawn(async move {
            loop {
                match events.recv().await {
                    Ok(e) if e.event_type == "alert.received" => {
                        if let Some((envelope, payload)) = from_alert(&e.text) {
                            alerts.publish(envelope, payload);
                        }
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return,
                }
            }
        });
        items
    }

    /// A new redemption; status changes are not shown.
    pub(crate) fn redemption(&self, r: &ChannelPointsRedemption, source: Source) {
        if r.change != RedemptionChange::Added {
            return;
        }
        let envelope = Envelope {
            id: r.id.clone(),
            occurred_at: r.redeemed_at.clone(),
            source,
        };
        self.publish(
            envelope,
            ChatWindowItemPayload {
                kind: ChatWindowItemKind::Redemption,
                user_name: Some(r.user_name.clone()),
                reward_title: Some(r.reward_title.clone()),
                months: None,
                count: None,
                bits: None,
                viewers: None,
            },
        );
    }

    fn publish(&self, envelope: Envelope, payload: ChatWindowItemPayload) {
        self.bus.publish(Event {
            id: envelope.id,
            event_type: ITEM_EVENT,
            version: ITEM_VERSION,
            occurred_at: envelope.occurred_at,
            source: envelope.source,
            payload: serde_json::to_value(payload).expect("an item serializes"),
        });
    }
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    id: String,
    occurred_at: String,
    source: Source,
}

/// The item for an `alert.received` event's text; `None` for a follow (or anything that does not parse).
fn from_alert(text: &str) -> Option<(Envelope, ChatWindowItemPayload)> {
    #[derive(Deserialize)]
    struct Received {
        #[serde(flatten)]
        envelope: Envelope,
        payload: serde_json::Value,
    }
    let received: Received = serde_json::from_str(text).ok()?;
    // The alert payload names the fields an item keeps the same way; a follow's kind is no item kind.
    let payload = serde_json::from_value(received.payload).ok()?;
    Some((received.envelope, payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let look = |opacity, zoom| ChatWindowLook {
            opacity,
            zoom,
            style: Default::default(),
            show: Default::default(),
            click_through: false,
        };
        assert!(look(0, 50).valid() && look(100, 200).valid() && look(70, 110).valid());
        assert!(!look(101, 100).valid());
        assert!(!look(70, 40).valid() && !look(70, 210).valid() && !look(70, 105).valid());
    }

    #[tokio::test]
    async fn the_obs_style_follows_the_chat_overlays_template() {
        let dir = tempfile::tempdir().unwrap();
        let select = |id: &str| {
            settings::update(dir.path(), |s| s.chat_template = id.into()).unwrap();
        };
        select("bubble");
        let bus = Arc::new(EventBus::default());
        let _routes = routes(dir.path().into(), bus.clone(), Arc::new(|_| {}));
        let style = || {
            let snapshot: serde_json::Value = serde_json::from_str(&bus.subscribe().0).unwrap();
            snapshot["payload"][CHANGED_EVENT][0]["payload"]["style"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(style(), "bubble");
        // The user's own template is never run in the window.
        for (template, drawn) in [("compact", "compact"), ("custom", "default")] {
            select(template);
            bus.publish(Event {
                id: template.into(),
                event_type: "template.changed",
                version: 1,
                occurred_at: "2026-12-04T10:00:00Z".into(),
                source: Source::System,
                payload: serde_json::json!({ "overlay": "chat" }),
            });
            // Sent again by the task following the bus.
            for _ in 0..100 {
                if style() == drawn {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            assert_eq!(style(), drawn, "{template}");
        }
    }

    #[test]
    fn subs_cheers_and_raids_become_items_but_follows_do_not() {
        let alert = |payload: serde_json::Value| {
            serde_json::json!({
                "id": "a1", "type": "alert.received", "version": 1, "seq": 3,
                "occurredAt": "2026-12-01T10:00:00Z", "source": "simulation", "payload": payload
            })
            .to_string()
        };
        let (envelope, item) = from_alert(&alert(serde_json::json!({
            "kind": "resubscribe", "userId": "7", "userLogin": "fish", "userName": "小魚", "tier": 1,
            "months": 12, "message": "hi", "durationMs": 6000, "sound": { "type": "silent" }
        })))
        .unwrap();
        assert_eq!(
            envelope,
            Envelope {
                id: "a1".into(),
                occurred_at: "2026-12-01T10:00:00Z".into(),
                source: Source::Simulation
            }
        );
        assert_eq!(
            serde_json::to_value(item).unwrap(),
            serde_json::json!({ "kind": "resubscribe", "userName": "小魚", "months": 12 })
        );
        let (_, anonymous) = from_alert(&alert(serde_json::json!({
            "kind": "cheer", "userId": null, "userLogin": null, "userName": null, "bits": 100,
            "durationMs": 6000, "sound": { "type": "silent" }
        })))
        .unwrap();
        assert_eq!(
            serde_json::to_value(anonymous).unwrap(),
            serde_json::json!({ "kind": "cheer", "userName": null, "bits": 100 })
        );
        assert!(
            from_alert(&alert(serde_json::json!({
                "kind": "follow", "userId": "7", "userLogin": "fish", "userName": "小魚",
                "durationMs": 6000, "sound": { "type": "silent" }
            })))
            .is_none()
        );
    }

    #[tokio::test]
    async fn a_new_redemption_and_an_arriving_alert_become_items_kept_for_the_snapshot() {
        let bus = Arc::new(EventBus::default());
        let items = ChatWindowItems::start(bus.clone());
        let redemption = |change| ChannelPointsRedemption {
            id: "r1".into(),
            change,
            user_id: "7".into(),
            user_login: "orange".into(),
            user_name: "橘子".into(),
            reward_id: "w".into(),
            reward_title: "喝水提醒".into(),
            reward_cost: 100,
            user_input: String::new(),
            status: toolkit_core::events::RedemptionStatus::Unfulfilled,
            redeemed_at: "2026-12-01T10:00:00Z".into(),
        };
        items.redemption(&redemption(RedemptionChange::Updated), Source::Twitch);
        items.redemption(&redemption(RedemptionChange::Added), Source::Twitch);
        bus.publish(Event {
            id: "a1".into(),
            event_type: "alert.received",
            version: 1,
            occurred_at: "2026-12-01T10:01:00Z".into(),
            source: Source::Simulation,
            payload: serde_json::json!({ "kind": "raid", "userId": "8", "userLogin": "cat", "userName": "貓",
                "viewers": 12, "durationMs": 6000, "sound": { "type": "silent" } }),
        });
        // The alert is handed over by the task following the bus.
        let mut kept = Vec::new();
        for _ in 0..100 {
            let snapshot: serde_json::Value = serde_json::from_str(&bus.subscribe().0).unwrap();
            kept = snapshot["payload"][ITEM_EVENT].as_array().unwrap().clone();
            if kept.len() == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(kept.len(), 2, "the status change is not an item");
        assert_eq!(kept[0]["id"], "r1");
        assert_eq!(
            kept[0]["payload"],
            serde_json::json!({ "kind": "redemption", "userName": "橘子", "rewardTitle": "喝水提醒" })
        );
        assert_eq!(kept[1]["source"], "simulation");
        assert_eq!(
            kept[1]["payload"],
            serde_json::json!({ "kind": "raid", "userName": "貓", "viewers": 12 })
        );
    }
}
