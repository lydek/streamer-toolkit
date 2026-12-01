//! 桌面置頂聊天室: the always-on-top chat window's look, kept in `settings.json` and sent to the window as
//! `chat_window.changed`. Where the window was left is the desktop app's; these routes never touch it. Admin routes;
//! the caller adds the token check.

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
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    settings,
    time::{self, Timestamp},
};
use utoipa::ToSchema;

use crate::admin::{ErrorBody, error};

const CHANGED_EVENT: &str = "chat_window.changed";
const CHANGED_VERSION: u32 = 1;
const OPACITY: std::ops::RangeInclusive<u16> = 20..=100;
const ZOOM: std::ops::RangeInclusive<u16> = 50..=200;

/// The window's look as the admin UI edits it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct ChatWindowLook {
    /// Background opacity in percent, 20-100; the text stays solid.
    opacity: u16,
    /// Page zoom in percent, 50-200 in steps of 10.
    zoom: u16,
}

impl ChatWindowLook {
    fn of(saved: &settings::ChatWindow) -> Self {
        Self {
            opacity: saved.opacity,
            zoom: saved.zoom,
        }
    }

    fn valid(self) -> bool {
        OPACITY.contains(&self.opacity) && ZOOM.contains(&self.zoom) && self.zoom.is_multiple_of(10)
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
}

/// Starts keeping the latest look for snapshots, with the saved one (an edited file's out-of-range values mean the
/// defaults).
pub(crate) fn routes(data_dir: PathBuf, bus: Arc<EventBus>) -> Router {
    bus.retain(CHANGED_EVENT, 1);
    let saved = ChatWindowLook::of(&settings::load(&data_dir).chat_window);
    publish(
        &bus,
        if saved.valid() {
            saved
        } else {
            ChatWindowLook::of(&Default::default())
        },
    );
    Router::new()
        .route(
            "/api/admin/chat-window",
            get(chat_window).put(set_chat_window),
        )
        .with_state(ChatWindowState {
            data_dir,
            bus,
            saving: Arc::default(),
        })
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
    });
    if saved.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    publish(&s.bus, look);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let look = |opacity, zoom| ChatWindowLook { opacity, zoom };
        assert!(look(20, 50).valid() && look(100, 200).valid() && look(70, 110).valid());
        assert!(!look(19, 100).valid() && !look(101, 100).valid());
        assert!(!look(70, 40).valid() && !look(70, 210).valid() && !look(70, 105).valid());
    }
}
