//! Admin API: the latest stored chat, so the admin window shows chat from before a restart. The caller adds the
//! token check.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use utoipa::ToSchema;

use super::{ChatMessagePayload, RoleLookup, db};
use crate::application::{ChatService, Gap};
use toolkit_core::time;

/// How many messages the admin window loads; the same as its live log keeps.
const RECENT: u32 = 200;

pub fn routes(pool: SqlitePool, chat: Arc<ChatService>, roles: RoleLookup) -> Router {
    Router::new()
        .route("/api/admin/chat/gaps", get(gaps))
        .with_state((pool.clone(), chat))
        .merge(
            Router::new()
                .route("/api/admin/chat/messages", get(messages))
                .with_state((pool, roles)),
        )
}

/// A stored chat message.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StoredChatMessage {
    /// Twitch's message ID, the same as the live `chat.message` event's `id`.
    pub id: String,
    /// RFC 3339.
    pub sent_at: String,
    /// A moderator took it down; its text and fragments are empty.
    pub deleted: bool,
    pub payload: ChatMessagePayload,
}

impl From<db::StoredMessage> for StoredChatMessage {
    fn from(m: db::StoredMessage) -> Self {
        Self {
            id: m.id,
            sent_at: time::millis(m.sent_at),
            deleted: m.deleted,
            payload: m.payload,
        }
    }
}

#[derive(Serialize, Deserialize, ToSchema)]
pub(crate) struct ErrorBody {
    code: String,
}

/// The latest 200 stored chat messages from Twitch, oldest first.
#[utoipa::path(
    get,
    path = "/api/admin/chat/messages",
    tag = "admin",
    responses((status = 200, body = Vec<StoredChatMessage>), (status = 500, body = ErrorBody))
)]
pub(crate) async fn messages(State((pool, roles)): State<(SqlitePool, RoleLookup)>) -> Response {
    match db::recent_messages(&pool, RECENT).await {
        Ok(messages) => Json(
            messages
                .into_iter()
                .map(|m| {
                    let mut m = StoredChatMessage::from(m);
                    m.payload.custom_roles = roles(&m.payload.user_id);
                    m
                })
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => storage_failed(e, "stored chat not read"),
    }
}

/// A time range in which chat received from Twitch may not be saved.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChatGap {
    /// RFC 3339.
    pub from: String,
    /// RFC 3339.
    pub to: String,
    /// Messages not saved.
    pub messages: u64,
    /// Takedowns not applied to the stored chat: text a moderator removed may still be there.
    pub removals: u64,
    /// First-chat marks not saved.
    pub first_marks: u64,
    /// A run ended without having saved everything: the range is a guess and the counts are all zero.
    pub estimated: bool,
}

impl From<Gap> for ChatGap {
    fn from(g: Gap) -> Self {
        Self {
            from: time::millis(g.from),
            to: time::millis(g.to),
            messages: g.messages,
            removals: g.removals,
            first_marks: g.first_marks,
            estimated: g.estimated,
        }
    }
}

/// The latest 200 recorded gaps, oldest first, then what was missed and is not in the database yet.
#[utoipa::path(
    get,
    path = "/api/admin/chat/gaps",
    tag = "admin",
    responses((status = 200, body = Vec<ChatGap>), (status = 500, body = ErrorBody))
)]
pub(crate) async fn gaps(State((pool, chat)): State<(SqlitePool, Arc<ChatService>)>) -> Response {
    // Read first: a gap saved between the two reads would be listed twice, not lost.
    let unsaved = chat.unsaved_gap();
    match db::gaps(&pool).await {
        Ok(saved) => Json(
            saved
                .into_iter()
                .chain(unsaved)
                .map(ChatGap::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => storage_failed(e, "chat gaps not read"),
    }
}

fn storage_failed(e: sqlx::Error, what: &str) -> Response {
    tracing::error!(error = %e, "{what}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(ErrorBody {
            code: "chat.storage_failed".into(),
        }),
    )
        .into_response()
}
