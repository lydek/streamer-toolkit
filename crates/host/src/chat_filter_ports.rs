//! The chat filter's Twitch side (docs/modules/chat-filter.md): deleting, timing out, banning and lifting either as
//! the broadcaster through Helix.

use std::{future::Future, sync::Arc};

use chat_filter::{Ban, BoxFuture, Moderation, ModerationError};
use integrations::{
    tls::HttpsClient,
    twitch::{
        auth::TwitchAuth,
        helix::{Helix, HelixError},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use tokio::sync::RwLock;
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    time::{self, Timestamp},
};
use utoipa::ToSchema;

use crate::admin::{BotUser, bot_id};

use toolkit_core::twitch::scopes;
const DELETE_SCOPE: &str = scopes::MODERATOR_MANAGE_CHAT_MESSAGES;
const BAN_SCOPE: &str = scopes::MODERATOR_MANAGE_BANNED_USERS;
/// The admin page reads the record again when it hears this; it carries nothing.
const CHANGED_EVENT: &str = "chat_filter.changed";

/// A `chat_filter.changed` event exactly as `/ws/admin` sends it: the filter's record changed; read it again. Admin
/// only.
// The bus serializes its own envelope; this is its shape for the web's types.
#[derive(Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ChatFilterChangedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ChatFilterChangedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
}

#[derive(Serialize, Deserialize, ToSchema)]
enum ChatFilterChangedType {
    #[serde(rename = "chat_filter.changed")]
    Changed,
}

pub(crate) fn announce_change(bus: Arc<EventBus>) -> impl Fn() + Send + Sync + 'static {
    move || {
        bus.publish(Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: CHANGED_EVENT,
            version: 1,
            occurred_at: time::millis(Timestamp::now()),
            source: Source::System,
            payload: json!({}),
        });
    }
}

pub(crate) struct HelixModeration {
    pub(crate) db: SqlitePool,
    pub(crate) twitch: Arc<RwLock<TwitchAuth>>,
    pub(crate) bot: BotUser,
    pub(crate) helix: String,
    pub(crate) http: HttpsClient,
}

impl HelixModeration {
    /// The signed-in broadcaster's user ID, when the sign-in has `scope`.
    fn broadcaster_with(twitch: &TwitchAuth, scope: &str) -> Option<String> {
        twitch
            .token()
            .filter(|t| t.scopes.iter().any(|s| s == scope))
            .map(|t| t.user_id)
            .filter(|id| is_user_id(id))
    }

    fn can(&self, scope: &str) -> bool {
        self.twitch
            .try_read()
            .is_ok_and(|t| Self::broadcaster_with(&t, scope).is_some())
    }

    /// A client signed in with `scope`, and the broadcaster's ID to name in the path.
    fn client(
        &self,
        scope: &'static str,
    ) -> impl Future<Output = Result<(Helix, String), ModerationError>> + Send + 'static {
        let (twitch, base, http) = (self.twitch.clone(), self.helix.clone(), self.http.clone());
        async move {
            let twitch = twitch.read().await.clone();
            let id = Self::broadcaster_with(&twitch, scope)
                .ok_or_else(|| refused("twitch.scope_required"))?;
            Ok((Helix::new(&base, twitch, http), id))
        }
    }
}

fn is_user_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

fn refused(why: &str) -> ModerationError {
    ModerationError::Refused(why.into())
}

fn failed(e: HelixError) -> ModerationError {
    match e {
        HelixError::RateLimited(wait) => ModerationError::RateLimited(wait),
        e => ModerationError::Refused(e.to_string()),
    }
}

/// The first entry of `data` as a timeout or ban; a ban has no end (`null` or `""`).
fn ban_in(body: &Value, end: &str) -> Option<Ban> {
    let entry = body["data"].get(0)?;
    Some(Ban {
        created_at: entry["created_at"].as_str()?.into(),
        ends_at: entry[end]
            .as_str()
            .filter(|at| !at.is_empty())
            .map(Into::into),
    })
}

impl Moderation for HelixModeration {
    fn exempt_ids(&self) -> Vec<String> {
        // Busy only while a Client ID change holds the lock; the channel's own messages are exempt either way.
        let token = self.twitch.try_read().ok().and_then(|t| t.token());
        token
            .map(|t| t.user_id)
            .into_iter()
            .chain(bot_id(&self.bot))
            .collect()
    }

    fn can_delete(&self) -> bool {
        self.can(DELETE_SCOPE)
    }

    fn can_ban(&self) -> bool {
        self.can(BAN_SCOPE)
    }

    fn group_ids(&self, user_id: String) -> BoxFuture<Result<Vec<String>, String>> {
        let db = self.db.clone();
        Box::pin(async move {
            viewers::memberships(&db, std::slice::from_ref(&user_id))
                .await
                .map(|mut of| of.remove(&user_id).unwrap_or_default())
                .map_err(|e| e.to_string())
        })
    }

    fn delete(&self, message_id: String) -> BoxFuture<Result<(), ModerationError>> {
        let client = self.client(DELETE_SCOPE);
        Box::pin(async move {
            if !message_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err(refused("chat.invalid_message_id"));
            }
            let (helix, id) = client.await?;
            helix
                .delete(&format!(
                    "/moderation/chat?broadcaster_id={id}&moderator_id={id}&message_id={message_id}"
                ))
                .await
                .map_err(failed)
        })
    }

    fn ban(
        &self,
        user_id: String,
        seconds: Option<u32>,
    ) -> BoxFuture<Result<Ban, ModerationError>> {
        let client = self.client(BAN_SCOPE);
        Box::pin(async move {
            let (helix, id) = client.await?;
            let mut data = json!({ "user_id": user_id });
            if let Some(seconds) = seconds {
                data["duration"] = seconds.into();
            }
            let body = helix
                .post_json_read(
                    &format!("/moderation/bans?broadcaster_id={id}&moderator_id={id}"),
                    &json!({ "data": data }),
                )
                .await
                .map_err(failed)?;
            ban_in(&body, "end_time").ok_or_else(|| refused("twitch.invalid_response"))
        })
    }

    fn banned(&self, user_id: String) -> BoxFuture<Result<Option<Ban>, ModerationError>> {
        let client = self.client(BAN_SCOPE);
        Box::pin(async move {
            if !is_user_id(&user_id) {
                return Err(refused("viewers.invalid_user_id"));
            }
            let (helix, id) = client.await?;
            let body = helix
                .get_json(&format!(
                    "/moderation/banned?broadcaster_id={id}&user_id={user_id}"
                ))
                .await
                .map_err(failed)?;
            if !body["data"].is_array() {
                return Err(refused("twitch.invalid_response"));
            }
            Ok(ban_in(&body, "expires_at"))
        })
    }

    fn unban(&self, user_id: String) -> BoxFuture<Result<(), ModerationError>> {
        let client = self.client(BAN_SCOPE);
        Box::pin(async move {
            if !is_user_id(&user_id) {
                return Err(refused("viewers.invalid_user_id"));
            }
            let (helix, id) = client.await?;
            let path =
                format!("/moderation/bans?broadcaster_id={id}&moderator_id={id}&user_id={user_id}");
            match helix.delete(&path).await {
                // Twitch's 400 here: the viewer is not banned any more.
                Ok(()) | Err(HelixError::Refused(400)) => Ok(()),
                Err(e) => Err(failed(e)),
            }
        })
    }
}
