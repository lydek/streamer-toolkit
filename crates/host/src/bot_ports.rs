//! The chat bot's ports (docs/modules/chat-bot.md): posting through Helix as the bot account, or as the streamer
//! without one, counter values for its `{計數:名稱}` variable, and follow dates for `{追隨時間}`.

use std::sync::Arc;

use bot::{BotLookups, BoxFuture, ChatSender};
use integrations::{
    tls::HttpsClient,
    twitch::{auth::TwitchAuth, helix::Helix},
};
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
};
use utoipa::ToSchema;

use crate::admin::{
    BotRefusal, BotRefusals,
    chat_send::{Posted, post_chat},
    rewards::{Denied, broadcaster_with},
};
use toolkit_core::time::{self, Timestamp};

use toolkit_core::twitch::scopes;
const SCOPE: &str = scopes::USER_WRITE_CHAT;

/// A mode's chat message: sent like the chat bot's (the bot account, else the streamer), and like the send box's it
/// counts toward the bot's 30 seconds. Sign-in and scope are checked before anything is sent, and the error says
/// which feature to authorize.
pub(crate) struct ModeChatSender {
    pub(crate) sender: HelixChatSender,
    pub(crate) bot: Arc<bot::BotService>,
}

impl ChatSender for ModeChatSender {
    fn can_send(&self) -> bool {
        self.sender.can_send()
    }

    fn send(&self, text: String) -> BoxFuture<Result<String, String>> {
        let (twitch, bot) = (self.sender.twitch.clone(), self.bot.clone());
        let as_broadcaster = self.sender.as_broadcaster();
        let send = self.sender.send(text);
        Box::pin(async move {
            match broadcaster_with(&*twitch.read().await, SCOPE) {
                Err(Denied::SignedOut) => return Err("twitch.sign_in_required".into()),
                // The streamer's scope matters only when there is no bot account to speak.
                Err(Denied::NoScope) if as_broadcaster => return Err("modes.chat_scope".into()),
                Err(Denied::NoScope) => {}
                Ok(_) => {}
            }
            let sent = send.await;
            bot.note_manual_send();
            sent
        })
    }
}

fn speaks(scopes: &[String]) -> bool {
    scopes.iter().any(|s| s == SCOPE)
}

pub(crate) struct HelixChatSender {
    pub(crate) twitch: Arc<RwLock<TwitchAuth>>,
    pub(crate) bot: Arc<RwLock<TwitchAuth>>,
    pub(crate) refused: BotRefusals,
    pub(crate) helix: String,
    pub(crate) http: HttpsClient,
}

impl ChatSender for HelixChatSender {
    fn can_send(&self) -> bool {
        // Only while a Client ID change holds a lock is it busy; then the message is not queued.
        let token = |auth: &RwLock<TwitchAuth>| auth.try_read().ok().and_then(|t| t.token());
        token(&self.twitch).is_some_and(|streamer| {
            speaks(&streamer.scopes) || token(&self.bot).is_some_and(|t| speaks(&t.scopes))
        })
    }

    fn as_broadcaster(&self) -> bool {
        !self
            .bot
            .try_read()
            .ok()
            .and_then(|t| t.token())
            .is_some_and(|t| speaks(&t.scopes))
    }

    fn send(&self, text: String) -> BoxFuture<Result<String, String>> {
        let (twitch, bot, refused) = (self.twitch.clone(), self.bot.clone(), self.refused.clone());
        let (base, http) = (self.helix.clone(), self.http.clone());
        Box::pin(async move {
            let twitch = twitch.read().await.clone();
            let id = broadcaster(&twitch)?;
            let bot = bot.read().await.clone();
            // The bot account speaks while it can; while it needs signing in again, the broadcaster does.
            let account = bot
                .token()
                .filter(|t| speaks(&t.scopes) && t.user_id != id)
                .map(|t| t.user_id);
            let (auth, sender) = match &account {
                Some(bot_id) => (bot, bot_id.clone()),
                None => (twitch, id.clone()),
            };
            // A message Twitch refuses from the bot account is not sent again as the broadcaster.
            let result = post_chat(&Helix::new(&base, auth, http), &id, &sender, &text).await;
            if let Some(bot_id) = account
                && let Some(refusal) = BotRefusal::of(&result)
            {
                if let Some(why) = &refusal {
                    tracing::warn!(
                        code = "bot.account_refused",
                        ?why,
                        "Twitch refused the bot account"
                    );
                }
                let now = refusal.map(|r| (bot_id, r));
                refused.send_if_modified(|last| {
                    let changed = *last != now;
                    *last = now;
                    changed
                });
            }
            match result {
                Ok(Posted::Sent(message_id)) => Ok(message_id),
                Ok(Posted::Dropped(_)) => Err("chat.send_dropped".into()),
                Err(e) => Err(e.to_string()),
            }
        })
    }
}

/// The signed-in broadcaster's user ID.
fn broadcaster(twitch: &TwitchAuth) -> Result<String, String> {
    twitch
        .token()
        .map(|t| t.user_id)
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        .ok_or_else(|| "twitch.sign_in_required".to_owned())
}

/// Helix Get Channel Followers for one viewer (`moderator:read:followers`, a base scope).
pub(crate) async fn followed_at(
    twitch: TwitchAuth,
    base: &str,
    http: HttpsClient,
    user_id: &str,
) -> Result<Option<Timestamp>, String> {
    if user_id.is_empty() || !user_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("twitch.invalid_user".into());
    }
    let id = broadcaster(&twitch)?;
    let body = Helix::new(base, twitch, http)
        .get_json(&format!(
            "/channels/followers?broadcaster_id={id}&user_id={user_id}"
        ))
        .await
        .map_err(|e| e.to_string())?;
    let followers = body["data"].as_array().ok_or("twitch.invalid_response")?;
    followers
        .first()
        .map(|f| {
            f["followed_at"]
                .as_str()
                .and_then(|at| at.parse().ok())
                .ok_or_else(|| "twitch.invalid_response".to_owned())
        })
        .transpose()
}

pub(crate) const RETURNING: &str = "bot.returning";

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BotReturningPayload {
    /// Twitch's ID of the chat message to tag.
    message_id: String,
    /// Days since the viewer was last seen before it.
    days: u64,
}

/// A `bot.returning` event exactly as `/ws/overlay` sends it (only 只提示我): the chat log and the docked chat tag
/// that message 回訪 · N 天沒來. Not kept in the snapshot: the tag is for now.
// The bus serializes its own envelope.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BotReturningEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: BotReturningType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: BotReturningPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum BotReturningType {
    #[serde(rename = "bot.returning")]
    BotReturning,
}

/// Announces a 回訪 tag on the bus.
pub(crate) fn announce_returning(bus: Arc<EventBus>) -> bot::application::OnReturning {
    Arc::new(move |message_id, days| {
        let payload = BotReturningPayload { message_id, days };
        bus.publish(Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: RETURNING,
            version: 1,
            occurred_at: time::millis(Timestamp::now()),
            source: Source::Twitch,
            payload: serde_json::to_value(&payload).expect("tag serializes"),
        });
    })
}

pub(crate) struct HostLookups {
    pub(crate) counters: Arc<counter::Counters>,
    pub(crate) twitch: Arc<RwLock<TwitchAuth>>,
    pub(crate) helix: String,
    pub(crate) http: HttpsClient,
}

impl BotLookups for HostLookups {
    fn followed_at(&self, user_id: String) -> BoxFuture<Result<Option<Timestamp>, String>> {
        let (twitch, base, http) = (self.twitch.clone(), self.helix.clone(), self.http.clone());
        Box::pin(async move {
            let twitch = twitch.read().await.clone();
            followed_at(twitch, &base, http, &user_id).await
        })
    }

    fn counter_value(&self, name: String) -> BoxFuture<Option<i64>> {
        let counters = self.counters.clone();
        Box::pin(async move {
            let list = counters.list().await.ok()?;
            list.into_iter().find(|c| c.name == name).map(|c| c.value)
        })
    }
}
