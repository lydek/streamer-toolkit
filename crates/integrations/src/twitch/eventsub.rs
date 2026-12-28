//! EventSub over WebSocket: one session per signed-in account, reconnecting with backoff. Chat, the follow,
//! subscription, cheer and raid alerts, and channel point redemptions.

use std::{collections::VecDeque, convert::Infallible, sync::Arc, time::Duration};

use futures_util::StreamExt;
use rustls::ClientConfig;
use serde::Deserialize;
use tokio::{net::TcpStream, task::JoinSet};
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream, tungstenite};
use toolkit_core::events::{
    Alert, AlertKind, ChannelPointsRedemption, ChatBadge, ChatMessage, ChatRemoval, ChatReply,
    Contest, Fragment, RedemptionChange, RedemptionStatus, SharedChannel, StreamChange,
    TwitchBadge,
};
use toolkit_core::twitch::scopes;

use super::{
    auth::AuthError,
    helix::{Helix, HelixError},
};

pub const EVENTSUB_URL: &str = "wss://eventsub.wss.twitch.tv/ws";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Twitch sends something at least every keepalive interval; this much extra silence means the link is dead.
const KEEPALIVE_GRACE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });
const SEEN_CAPACITY: usize = 256;
/// How long after a reconnect's welcome the old connection is still read, for notifications already in flight.
const OLD_CONNECTION_DRAIN: Duration = Duration::from_secs(5);

const REDEMPTION_ADD: &str = "channel.channel_points_custom_reward_redemption.add";
const REDEMPTION_UPDATE: &str = "channel.channel_points_custom_reward_redemption.update";
const STREAM_ONLINE: &str = "stream.online";
const CHAT_DELETE: &str = "channel.chat.message_delete";
const CHAT_CLEAR_USER: &str = "channel.chat.clear_user_messages";
const CHAT_CLEAR: &str = "channel.chat.clear";
const STREAM_OFFLINE: &str = "stream.offline";
const POLL_BEGIN: &str = "channel.poll.begin";
const POLL_PROGRESS: &str = "channel.poll.progress";
const POLL_END: &str = "channel.poll.end";
const PREDICTION_BEGIN: &str = "channel.prediction.begin";
const PREDICTION_PROGRESS: &str = "channel.prediction.progress";
const PREDICTION_LOCK: &str = "channel.prediction.lock";
const PREDICTION_END: &str = "channel.prediction.end";

/// Subscriptions besides chat: type, version and the scope it needs. Raids and the stream's start and end need
/// none, so they cost 1 each of the `max_total_cost` of 10; the others are authorized by the broadcaster and cost 0.
const OTHER_SUBSCRIPTIONS: &[(&str, &str, Option<&str>)] = &[
    (
        "channel.follow",
        "2",
        Some(scopes::MODERATOR_READ_FOLLOWERS),
    ),
    (
        "channel.subscribe",
        "1",
        Some(scopes::CHANNEL_READ_SUBSCRIPTIONS),
    ),
    (
        "channel.subscription.message",
        "1",
        Some(scopes::CHANNEL_READ_SUBSCRIPTIONS),
    ),
    (
        "channel.subscription.gift",
        "1",
        Some(scopes::CHANNEL_READ_SUBSCRIPTIONS),
    ),
    ("channel.cheer", "1", Some(scopes::BITS_READ)),
    ("channel.raid", "1", None),
    (REDEMPTION_ADD, "1", Some(scopes::CHANNEL_READ_REDEMPTIONS)),
    (
        REDEMPTION_UPDATE,
        "1",
        Some(scopes::CHANNEL_READ_REDEMPTIONS),
    ),
    (STREAM_ONLINE, "1", None),
    (STREAM_OFFLINE, "1", None),
    // The same scope as chat itself.
    (CHAT_DELETE, "1", Some(scopes::USER_READ_CHAT)),
    (CHAT_CLEAR_USER, "1", Some(scopes::USER_READ_CHAT)),
    (CHAT_CLEAR, "1", Some(scopes::USER_READ_CHAT)),
    // Only once 投票與預測 asked for it (a feature scope).
    (POLL_BEGIN, "1", Some(scopes::CHANNEL_MANAGE_POLLS)),
    (POLL_PROGRESS, "1", Some(scopes::CHANNEL_MANAGE_POLLS)),
    (POLL_END, "1", Some(scopes::CHANNEL_MANAGE_POLLS)),
    (
        PREDICTION_BEGIN,
        "1",
        Some(scopes::CHANNEL_MANAGE_PREDICTIONS),
    ),
    (
        PREDICTION_PROGRESS,
        "1",
        Some(scopes::CHANNEL_MANAGE_PREDICTIONS),
    ),
    (
        PREDICTION_LOCK,
        "1",
        Some(scopes::CHANNEL_MANAGE_PREDICTIONS),
    ),
    (
        PREDICTION_END,
        "1",
        Some(scopes::CHANNEL_MANAGE_PREDICTIONS),
    ),
];

pub(super) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Stable error codes, kept for the connection status shown in a later slice.
#[derive(Debug, thiserror::Error)]
pub enum EventSubError {
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error("eventsub.connect_failed")]
    Connect,
    #[error("eventsub.closed")]
    Closed,
    #[error("eventsub.silent_too_long")]
    Silent,
    #[error("eventsub.invalid_message")]
    InvalidMessage,
    #[error(transparent)]
    Helix(#[from] HelixError),
    #[error("eventsub.revoked")]
    Revoked,
}

pub type RemovalDelivery = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

pub struct EventSub {
    pub url: String,
    pub helix: Helix,
    pub tls: Arc<ClientConfig>,
    pub deliver: Arc<dyn Fn(ChatMessage) + Send + Sync>,
    pub deliver_alert: Arc<dyn Fn(Alert) + Send + Sync>,
    pub deliver_redemption: Arc<dyn Fn(ChannelPointsRedemption) + Send + Sync>,
    pub deliver_stream: Arc<dyn Fn(StreamChange) + Send + Sync>,
    /// A poll (or prediction) starting, changing or ending.
    pub deliver_contest: Arc<dyn Fn(Contest) + Send + Sync>,
    /// A message, a viewer's messages or the whole chat taken down by a moderator, with the channel (broadcaster
    /// user ID) it happened in.
    pub deliver_removal: Arc<dyn Fn(String, ChatRemoval) -> RemovalDelivery + Send + Sync>,
    /// `true` once a session is subscribed, `false` when it ends or the account signs out.
    pub connected: Arc<dyn Fn(bool) + Send + Sync>,
}

/// Timings a test can shorten so it need not wait out Twitch's; [`EventSub::run`] uses the real ones.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Timing {
    /// Silence that ends a session; `None`: the session's keepalive plus a grace.
    pub silence: Option<Duration>,
    /// Wait before connecting again; `None`: the growing backoff.
    pub backoff: Option<Duration>,
}

impl EventSub {
    /// Runs until the task is dropped: connects while signed in, stops on logout, retries with backoff.
    pub async fn run(self) {
        self.run_with(Timing::default()).await;
    }

    /// [`EventSub::run`] with `timing` in place of Twitch's.
    #[doc(hidden)]
    pub async fn run_with(self, timing: Timing) {
        let mut account = self.helix.auth().account();
        let mut backoff = crate::Backoff::default();
        loop {
            let user_id = account.borrow_and_update().clone();
            let Some(user_id) = user_id else {
                (self.connected)(false);
                if account.changed().await.is_err() {
                    return;
                }
                continue;
            };
            let error = tokio::select! {
                result = self.session(&user_id, &mut backoff, timing.silence) => match result {
                    Err(e) => e,
                },
                changed = account.changed() => {
                    (self.connected)(false);
                    if changed.is_err() {
                        return;
                    }
                    continue;
                }
            };
            (self.connected)(false);
            let delay = backoff.ended();
            let delay = timing.backoff.unwrap_or(delay);
            // A 429 with a reset time waits at least that long (Helix points bucket).
            let wait = match &error {
                EventSubError::Helix(HelixError::RateLimited(Some(reset))) => delay.max(*reset),
                _ => delay,
            };
            tracing::warn!(code = "eventsub.session_ended", error = %error, retry_in = ?wait, "EventSub session ended");
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                changed = account.changed() => if changed.is_err() { return },
            }
        }
    }

    async fn session(
        &self,
        user_id: &str,
        backoff: &mut crate::Backoff,
        silence: Option<Duration>,
    ) -> Result<Infallible, EventSubError> {
        let limit = |keepalive: Duration| silence.unwrap_or(keepalive + KEEPALIVE_GRACE);
        let mut socket = connect(&self.url, &self.tls).await?;
        // Until the welcome names the real interval; Twitch sends the welcome right after connecting.
        let mut keepalive = Duration::from_secs(10);
        let mut seen = VecDeque::new();
        let mut old = None;
        // Removals the new connection delivered while the old one is still read. They can overtake the messages they
        // take down, which the old connection sent first.
        let mut overtaking = Vec::new();
        // Subscriptions Twitch could not make just now, tried again while the session lasts; `trying` ends with the
        // one it made or gave up.
        let mut missing: Vec<serde_json::Value> = Vec::new();
        let mut trying = JoinSet::new();
        loop {
            let message = tokio::select! {
                result = receive(&mut socket, limit(keepalive)) => result?,
                Some(tried) = trying.join_next() => {
                    settle(&mut missing, tried)?;
                    continue;
                }
                Some(late) = drain_old(&mut old) => {
                    if late.metadata.message_type == "notification" {
                        self.notify(late, &mut seen, &overtaking).await;
                    }
                    continue;
                }
            };
            match message.metadata.message_type.as_str() {
                "session_welcome" => {
                    let session = message
                        .payload
                        .session
                        .ok_or(EventSubError::InvalidMessage)?;
                    keepalive = session.keepalive()?;
                    missing = self.subscribe(user_id, &session.id).await?;
                    for body in &missing {
                        trying.spawn(subscribe_later(self.helix.clone(), body.clone()));
                    }
                    (self.connected)(true);
                    backoff.up();
                }
                "session_reconnect" => {
                    let url = message
                        .payload
                        .session
                        .and_then(|s| s.reconnect_url)
                        .ok_or(EventSubError::InvalidMessage)?;
                    let mut next = connect(&url, &self.tls).await?;
                    // Subscriptions carry over; keep reading the old socket until the new one says welcome.
                    let welcome = self
                        .move_session(&mut socket, &mut next, limit(keepalive), &mut seen)
                        .await?;
                    keepalive = welcome.keepalive()?;
                    // One made just now is carried over; those still missing never were on the old session.
                    while let Some(tried) = trying.try_join_next() {
                        settle(&mut missing, tried)?;
                    }
                    trying = JoinSet::new();
                    for body in &mut missing {
                        body["transport"]["session_id"] = welcome.id.clone().into();
                        trying.spawn(subscribe_later(self.helix.clone(), body.clone()));
                    }
                    // Frames the old connection already sent are still on their way: read them for a while.
                    let closing = std::mem::replace(&mut socket, next);
                    old = Some((closing, tokio::time::Instant::now() + OLD_CONNECTION_DRAIN));
                    overtaking.clear();
                }
                "notification" => {
                    let removal = self.notify(message, &mut seen, &[]).await;
                    if old.is_some() {
                        overtaking.extend(removal);
                    }
                }
                "revocation" => return Err(EventSubError::Revoked),
                _ => {} // session_keepalive
            }
        }
    }

    async fn move_session(
        &self,
        old: &mut Socket,
        next: &mut Socket,
        limit: Duration,
        seen: &mut VecDeque<String>,
    ) -> Result<Session, EventSubError> {
        let mut old_open = true;
        loop {
            tokio::select! {
                result = receive(next, limit) => {
                    let message = result?;
                    return match message.metadata.message_type.as_str() {
                        "session_welcome" => message.payload.session.ok_or(EventSubError::InvalidMessage),
                        _ => Err(EventSubError::InvalidMessage),
                    };
                }
                result = receive(old, limit), if old_open => match result {
                    Ok(message) if message.metadata.message_type == "notification" => { self.notify(message, seen, &[]).await; }
                    Ok(_) => {}
                    Err(_) => old_open = false,
                },
            }
        }
    }

    /// Handles one notification and returns the chat removal it carried, if any. A chat message that one of
    /// `removed` takes down is dropped.
    async fn notify(
        &self,
        message: Message,
        seen: &mut VecDeque<String>,
        removed: &[ChatRemoval],
    ) -> Option<ChatRemoval> {
        let id = message.metadata.message_id;
        // Twitch may deliver a notification more than once.
        if id.is_empty() || seen.contains(&id) {
            return None;
        }
        if seen.len() == SEEN_CAPACITY {
            seen.pop_front();
        }
        seen.push_back(id.clone());
        let (Some(kind), Some(event)) = (message.metadata.subscription_type, message.payload.event)
        else {
            return None;
        };
        let sent_at = message.metadata.message_timestamp;
        if kind == "channel.chat.message" {
            match serde_json::from_value::<ChatEvent>(event) {
                Ok(chat) if removed.iter().any(|r| chat.taken_down_by(r)) => {}
                Ok(chat) => (self.deliver)(chat.into_message(sent_at)),
                Err(e) => {
                    tracing::warn!(code = %unreadable(&kind), error = %e, "unreadable chat notification")
                }
            }
            return None;
        }
        if matches!(kind.as_str(), CHAT_DELETE | CHAT_CLEAR_USER | CHAT_CLEAR) {
            let channel = event["broadcaster_user_id"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let removal = chat_removal(&kind, event);
            match &removal {
                Some(removal) => (self.deliver_removal)(channel, removal.clone()).await,
                None => tracing::warn!(code = %unreadable(&kind), "unreadable chat removal"),
            }
            return removal;
        }
        if kind == STREAM_ONLINE || kind == STREAM_OFFLINE {
            match stream_change(&kind, event) {
                Some(change) => (self.deliver_stream)(change),
                None => tracing::debug!(subscription = %kind, "stream notification skipped"),
            }
            return None;
        }
        if matches!(kind.as_str(), POLL_BEGIN | POLL_PROGRESS | POLL_END) {
            match super::contests::poll_from_json(event) {
                Some(poll) => (self.deliver_contest)(Contest::Poll(poll)),
                None => tracing::warn!(code = %unreadable(&kind), "unreadable poll notification"),
            }
            return None;
        }
        if matches!(
            kind.as_str(),
            PREDICTION_BEGIN | PREDICTION_PROGRESS | PREDICTION_LOCK | PREDICTION_END
        ) {
            match super::contests::prediction_from_json(event, kind == PREDICTION_LOCK) {
                Some(p) => (self.deliver_contest)(Contest::Prediction(p)),
                None => {
                    tracing::warn!(code = %unreadable(&kind), "unreadable prediction notification")
                }
            }
            return None;
        }
        let change = match kind.as_str() {
            REDEMPTION_ADD => Some(RedemptionChange::Added),
            REDEMPTION_UPDATE => Some(RedemptionChange::Updated),
            _ => None,
        };
        if let Some(change) = change {
            match serde_json::from_value::<RedemptionEvent>(event) {
                Ok(r) => (self.deliver_redemption)(r.into_redemption(change)),
                Err(e) => {
                    tracing::warn!(code = %unreadable(&kind), error = %e, "unreadable redemption notification")
                }
            }
            return None;
        }
        match serde_json::from_value::<AlertEvent>(event)
            .ok()
            .and_then(|e| e.into_alert(&kind, id, sent_at))
        {
            Some(alert) => (self.deliver_alert)(alert),
            None => tracing::warn!(code = %unreadable(&kind), "unreadable alert notification"),
        }
        None
    }

    /// One session subscribes once; a reconnect URL keeps its subscriptions and does not count as a new connection.
    /// Returns the requests Twitch answered with a server error, still to be made; chat is never among them.
    async fn subscribe(
        &self,
        user_id: &str,
        session_id: &str,
    ) -> Result<Vec<serde_json::Value>, EventSubError> {
        let mut missing = Vec::new();
        let chat = serde_json::json!({ "broadcaster_user_id": user_id, "user_id": user_id });
        let request = |kind: &str, version: &str, condition: serde_json::Value| {
            serde_json::json!({
                "type": kind,
                "version": version,
                "condition": condition,
                "transport": { "method": "websocket", "session_id": session_id },
            })
        };
        create(
            &self.helix,
            &request("channel.chat.message", "1", chat.clone()),
        )
        .await?;
        let granted = self
            .helix
            .auth()
            .token()
            .map(|t| t.scopes)
            .unwrap_or_default();
        for &(kind, version, scope) in OTHER_SUBSCRIPTIONS {
            // A token from before the scope was added; the admin UI asks to sign in again.
            if !allowed(scope, &granted) {
                continue;
            }
            let condition = match kind {
                "channel.follow" => {
                    serde_json::json!({ "broadcaster_user_id": user_id, "moderator_user_id": user_id })
                }
                "channel.raid" => serde_json::json!({ "to_broadcaster_user_id": user_id }),
                CHAT_DELETE | CHAT_CLEAR_USER | CHAT_CLEAR => chat.clone(),
                _ => serde_json::json!({ "broadcaster_user_id": user_id }),
            };
            let body = request(kind, version, condition);
            match create(&self.helix, &body).await {
                // E.g. a channel Twitch does not offer it to (channel points need Affiliate or Partner), or an
                // EventSub limit (a 429 with points left, or one without a reset time); chat and the others carry
                // on. After a 5xx the session does too, and this one is tried again meanwhile. A 401 ends the session,
                // which subscribes again after a backoff; so does an empty points bucket with a reset time, waited
                // for first.
                Err(EventSubError::Helix(e)) if not_offered(&e) => {
                    tracing::warn!(code = %format_args!("eventsub.refused.{kind}"), error = ?e, "EventSub subscription refused");
                }
                Err(EventSubError::Helix(HelixError::Refused(500..600))) => missing.push(body),
                other => other?,
            }
        }
        Ok(missing)
    }
}

fn allowed(scope: Option<&str>, granted: &[String]) -> bool {
    scope.is_none_or(|s| granted.iter().any(|g| g == s))
}

/// The notifications a session with the scopes `granted` asks for that are not among the types `made`: Twitch refused
/// them (channel points need Affiliate or Partner), or could not make them yet.
pub fn missing_subscriptions(granted: &[String], made: &[&str]) -> Vec<&'static str> {
    OTHER_SUBSCRIPTIONS
        .iter()
        .filter(|(kind, _, scope)| allowed(*scope, granted) && !made.contains(kind))
        .map(|(kind, ..)| *kind)
        .collect()
}

/// The log code of a notification of type `kind` that could not be read. The diagnostic report carries only codes, so
/// the subscription's type is part of it.
fn unreadable(kind: &str) -> String {
    format!("eventsub.unreadable.{kind}")
}

async fn create(helix: &Helix, body: &serde_json::Value) -> Result<(), EventSubError> {
    Ok(helix.post_json("/eventsub/subscriptions", body).await?)
}

/// Makes a subscription Twitch answered with a server error, trying until it is made or refused for good; gives `body`
/// back then. The session it belongs to works without it, so nothing but a lost sign-in ends that one.
async fn subscribe_later(
    helix: Helix,
    body: serde_json::Value,
) -> Result<serde_json::Value, EventSubError> {
    let kind = body["type"].as_str().unwrap_or_default();
    let mut backoff = crate::Backoff::default();
    let mut reset = Duration::ZERO;
    loop {
        let wait = backoff.ended().max(reset);
        tracing::warn!(code = %format_args!("eventsub.delayed.{kind}"), retry_in = ?wait, "EventSub subscription not made yet");
        tokio::time::sleep(wait).await;
        match create(&helix, &body).await {
            Err(EventSubError::Helix(HelixError::RateLimited(Some(wait)))) => reset = wait,
            // A new token that could not be stored is still in use.
            Err(EventSubError::Helix(
                HelixError::Refused(500..600)
                | HelixError::Auth(AuthError::Unreachable | AuthError::StorageFailed),
            )) => reset = Duration::ZERO,
            Err(EventSubError::Helix(e)) if not_offered(&e) => {
                tracing::warn!(code = %format_args!("eventsub.refused.{kind}"), error = ?e, "EventSub subscription refused");
                return Ok(body);
            }
            other => return other.map(|()| body),
        }
    }
}

/// Takes a subscription [`subscribe_later`] made or gave up out of `missing`.
fn settle(
    missing: &mut Vec<serde_json::Value>,
    tried: Result<Result<serde_json::Value, EventSubError>, tokio::task::JoinError>,
) -> Result<(), EventSubError> {
    match tried {
        Ok(settled) => {
            let settled = settled?;
            missing.retain(|body| *body != settled);
        }
        Err(e) => {
            tracing::error!(code = "eventsub.retry_ended", error = %e, "EventSub subscription no longer tried")
        }
    }
    Ok(())
}

/// Whether Twitch refused one subscription for good, so the session can do without it.
fn not_offered(e: &HelixError) -> bool {
    matches!(e, HelixError::Refused(status) if (400..500).contains(status) && *status != 401)
        || matches!(e, HelixError::RateLimited(None))
}

/// A chat removal notification; `None` when a field it needs is missing.
fn chat_removal(kind: &str, event: serde_json::Value) -> Option<ChatRemoval> {
    let field = |name: &str| event.get(name)?.as_str().map(str::to_owned);
    match kind {
        CHAT_DELETE => Some(ChatRemoval::Message {
            id: field("message_id")?,
        }),
        CHAT_CLEAR_USER => Some(ChatRemoval::User {
            user_id: field("target_user_id")?,
        }),
        CHAT_CLEAR => Some(ChatRemoval::All),
        _ => None,
    }
}

/// `wss://` only, except `ws://` to this machine for fake services in tests; a reconnect never leaves TLS.
fn allowed_endpoint(url: &str) -> bool {
    let Ok(uri) = url.parse::<http::Uri>() else {
        return false;
    };
    match uri.scheme_str() {
        Some("wss") => true,
        Some("ws") => uri.host() == Some("127.0.0.1"),
        _ => false,
    }
}

pub(super) async fn connect(url: &str, tls: &Arc<ClientConfig>) -> Result<Socket, EventSubError> {
    if !allowed_endpoint(url) {
        return Err(EventSubError::Connect);
    }
    let connecting = tokio_tungstenite::connect_async_tls_with_config(
        url,
        None,
        false,
        Some(Connector::Rustls(tls.clone())),
    );
    match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
        Ok(Ok((socket, _))) => Ok(socket),
        _ => Err(EventSubError::Connect),
    }
}

/// The next message the old connection sends after a reconnect, or `None` once it closed or its time is up. Never
/// ready while there is no old connection.
async fn drain_old(old: &mut Option<(Socket, tokio::time::Instant)>) -> Option<Message> {
    let Some((socket, until)) = old else {
        return std::future::pending().await;
    };
    let left = until.saturating_duration_since(tokio::time::Instant::now());
    let message = receive(socket, left).await.ok();
    if message.is_none() {
        *old = None;
    }
    message
}

/// Next JSON message, or `Silent` after `limit` without one; tungstenite answers pings itself while reading.
async fn receive(socket: &mut Socket, limit: Duration) -> Result<Message, EventSubError> {
    let read = async {
        loop {
            match socket.next().await {
                Some(Ok(tungstenite::Message::Text(text))) => {
                    return serde_json::from_str(text.as_str())
                        .map_err(|_| EventSubError::InvalidMessage);
                }
                Some(Ok(tungstenite::Message::Close(_))) | None | Some(Err(_)) => {
                    return Err(EventSubError::Closed);
                }
                Some(Ok(_)) => {}
            }
        }
    };
    tokio::time::timeout(limit, read)
        .await
        .map_err(|_| EventSubError::Silent)?
}

#[derive(Deserialize)]
struct Message {
    metadata: Metadata,
    payload: Payload,
}

#[derive(Deserialize)]
struct Metadata {
    message_type: String,
    #[serde(default)]
    message_id: String,
    #[serde(default)]
    message_timestamp: String,
    #[serde(default)]
    subscription_type: Option<String>,
}

#[derive(Deserialize)]
struct Payload {
    #[serde(default)]
    session: Option<Session>,
    #[serde(default)]
    event: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Session {
    id: String,
    #[serde(default)]
    keepalive_timeout_seconds: Option<u64>,
    #[serde(default)]
    reconnect_url: Option<String>,
}

impl Session {
    fn keepalive(&self) -> Result<Duration, EventSubError> {
        self.keepalive_timeout_seconds
            .filter(|s| (1..=600).contains(s))
            .map(Duration::from_secs)
            .ok_or(EventSubError::InvalidMessage)
    }
}

#[derive(Deserialize)]
struct ChatEvent {
    #[serde(default)]
    broadcaster_user_id: String,
    message_id: String,
    chatter_user_id: String,
    chatter_user_login: String,
    chatter_user_name: String,
    #[serde(default)]
    color: String,
    message: ChatBody,
    #[serde(default)]
    badges: Vec<BadgeRef>,
    #[serde(default)]
    message_type: String,
    #[serde(default)]
    cheer: Option<CheerRef>,
    #[serde(default)]
    reply: Option<ReplyRef>,
    /// Set during a shared chat: the channel the message was sent in (this channel's own too).
    #[serde(default)]
    source_broadcaster_user_id: Option<String>,
    #[serde(default)]
    source_broadcaster_user_login: Option<String>,
    #[serde(default)]
    source_broadcaster_user_name: Option<String>,
}

impl ChatEvent {
    fn taken_down_by(&self, removal: &ChatRemoval) -> bool {
        match removal {
            ChatRemoval::Message { id } => self.message_id == *id,
            ChatRemoval::User { user_id } => self.chatter_user_id == *user_id,
            ChatRemoval::All => true,
        }
    }
}

#[derive(Deserialize)]
struct BadgeRef {
    set_id: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    info: String,
}

#[derive(Deserialize)]
struct CheerRef {
    bits: u32,
}

#[derive(Deserialize)]
struct ReplyRef {
    parent_message_id: String,
    parent_user_id: String,
    parent_user_login: String,
    parent_user_name: String,
}

#[derive(Deserialize)]
struct ChatBody {
    text: String,
    #[serde(default)]
    fragments: Vec<ChatFragment>,
}

#[derive(Deserialize)]
struct ChatFragment {
    #[serde(rename = "type")]
    kind: String,
    text: String,
    #[serde(default)]
    emote: Option<EmoteRef>,
}

#[derive(Deserialize)]
struct EmoteRef {
    id: String,
}

impl ChatEvent {
    fn into_message(self, sent_at: String) -> ChatMessage {
        let valid_color = self.color.len() == 7
            && self.color.starts_with('#')
            && self.color[1..].bytes().all(|b| b.is_ascii_hexdigit());
        // Cheermotes and unknown types are plain text.
        let fragments = self
            .message
            .fragments
            .into_iter()
            .map(|f| match (f.kind.as_str(), f.emote) {
                ("emote", Some(e)) => Fragment::Emote {
                    id: e.id,
                    text: f.text,
                },
                ("mention", _) => Fragment::Mention(f.text),
                _ => Fragment::Text(f.text),
            })
            .collect();
        let twitch_badges = self
            .badges
            .iter()
            .map(|b| TwitchBadge {
                set_id: b.set_id.clone(),
                id: b.id.clone(),
                info: b.info.clone(),
            })
            .collect();
        let shared_from = match (
            self.source_broadcaster_user_id,
            self.source_broadcaster_user_login,
            self.source_broadcaster_user_name,
        ) {
            (Some(user_id), Some(login), Some(name)) if user_id != self.broadcaster_user_id => {
                Some(SharedChannel {
                    user_id,
                    login,
                    name,
                })
            }
            _ => None,
        };
        // Roles: badges for other things (Turbo, bits, predictions…) are left out.
        let mut badges: Vec<ChatBadge> = Vec::new();
        for badge in self.badges {
            let role = match badge.set_id.as_str() {
                "broadcaster" => ChatBadge::Broadcaster,
                "moderator" | "lead_moderator" => ChatBadge::Moderator,
                "vip" => ChatBadge::Vip,
                "subscriber" | "founder" => ChatBadge::Subscriber,
                _ => continue,
            };
            if !badges.contains(&role) {
                badges.push(role);
            }
        }
        ChatMessage {
            id: self.message_id,
            broadcaster_id: self.broadcaster_user_id,
            user_id: self.chatter_user_id,
            user_login: self.chatter_user_login,
            user_name: self.chatter_user_name,
            color: valid_color.then_some(self.color),
            text: self.message.text,
            fragments,
            badges,
            highlighted: self.message_type == "channel_points_highlighted",
            bits: self.cheer.map_or(0, |c| c.bits),
            twitch_badges,
            shared_from,
            reply: self.reply.map(|r| ChatReply {
                message_id: r.parent_message_id,
                user_id: r.parent_user_id,
                user_login: r.parent_user_login,
                user_name: r.parent_user_name,
            }),
            sent_at,
        }
    }
}

/// The fields of the six alert notifications this adapter reads; each type has only some of them.
#[derive(Deserialize)]
struct AlertEvent {
    #[serde(default)]
    user_id: Option<String>,
    #[serde(default)]
    user_login: Option<String>,
    #[serde(default)]
    user_name: Option<String>,
    #[serde(default)]
    from_broadcaster_user_id: Option<String>,
    #[serde(default)]
    from_broadcaster_user_login: Option<String>,
    #[serde(default)]
    from_broadcaster_user_name: Option<String>,
    #[serde(default)]
    is_anonymous: bool,
    #[serde(default)]
    tier: Option<String>,
    #[serde(default)]
    is_gift: bool,
    #[serde(default)]
    total: Option<u32>,
    #[serde(default)]
    cumulative_months: Option<u32>,
    #[serde(default)]
    message: Option<AlertText>,
    #[serde(default)]
    bits: Option<u32>,
    #[serde(default)]
    viewers: Option<u32>,
}

/// A cheer message is a string; a resub message is an object with its text and emotes.
#[derive(Deserialize)]
#[serde(untagged)]
enum AlertText {
    Plain(String),
    Rich { text: String },
}

impl AlertEvent {
    /// `None` when a field the type needs is missing.
    fn into_alert(self, subscription: &str, id: String, occurred_at: String) -> Option<Alert> {
        let tier = match self.tier.as_deref() {
            Some("2000") => 2,
            Some("3000") => 3,
            _ => 1,
        };
        let message = match self.message {
            Some(AlertText::Plain(text) | AlertText::Rich { text }) => text,
            None => String::new(),
        };
        let kind = match subscription {
            "channel.follow" => AlertKind::Follow,
            "channel.subscribe" => AlertKind::Subscribe {
                tier,
                gifted: self.is_gift,
            },
            "channel.subscription.message" => AlertKind::Resubscribe {
                tier,
                months: self.cumulative_months?,
                message,
            },
            "channel.subscription.gift" => AlertKind::Gift {
                tier,
                count: self.total?,
            },
            "channel.cheer" => AlertKind::Cheer {
                bits: self.bits?,
                message,
            },
            "channel.raid" => AlertKind::Raid {
                viewers: self.viewers?,
            },
            _ => return None,
        };
        // A raid's viewer is the raiding channel.
        let (user_id, user_login, user_name) = match self.is_anonymous {
            true => (None, None, None),
            false => (
                self.from_broadcaster_user_id.or(self.user_id),
                self.from_broadcaster_user_login.or(self.user_login),
                self.from_broadcaster_user_name.or(self.user_name),
            ),
        };
        Some(Alert {
            id,
            user_id,
            user_login,
            user_name,
            kind,
            occurred_at,
        })
    }
}

#[derive(Deserialize)]
struct StreamOnline {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    started_at: String,
}

/// `None` for an unreadable event, or a start that is not a live stream (a rerun, a premiere, a watch party).
fn stream_change(subscription: &str, event: serde_json::Value) -> Option<StreamChange> {
    match subscription {
        STREAM_OFFLINE => Some(StreamChange::Offline),
        _ => {
            let online: StreamOnline = serde_json::from_value(event).ok()?;
            (online.kind == "live").then_some(StreamChange::Online {
                id: online.id,
                started_at: online.started_at,
            })
        }
    }
}

/// A custom reward redemption; `.add` and `.update` carry the same fields.
#[derive(Deserialize)]
struct RedemptionEvent {
    id: String,
    user_id: String,
    user_login: String,
    user_name: String,
    #[serde(default)]
    user_input: String,
    status: String,
    reward: RedemptionReward,
    redeemed_at: String,
}

#[derive(Deserialize)]
struct RedemptionReward {
    id: String,
    title: String,
    cost: u32,
}

/// A redemption as Helix returns it (Update Redemption Status), which has the EventSub fields with uppercase
/// statuses; `None` when it does not parse.
pub fn helix_redemption(value: serde_json::Value) -> Option<ChannelPointsRedemption> {
    serde_json::from_value::<RedemptionEvent>(value)
        .ok()
        .map(|r| r.into_redemption(RedemptionChange::Updated))
}

impl RedemptionEvent {
    fn into_redemption(self, change: RedemptionChange) -> ChannelPointsRedemption {
        // EventSub statuses are lowercase and Helix's uppercase; "cancelled" appears in Twitch's own docs, so both
        // spellings count.
        let status = match self.status.to_ascii_lowercase().as_str() {
            "unfulfilled" => RedemptionStatus::Unfulfilled,
            "fulfilled" => RedemptionStatus::Fulfilled,
            "canceled" | "cancelled" => RedemptionStatus::Canceled,
            _ => RedemptionStatus::Unknown,
        };
        ChannelPointsRedemption {
            id: self.id,
            change,
            user_id: self.user_id,
            user_login: self.user_login,
            user_name: self.user_name,
            reward_id: self.reward.id,
            reward_title: self.reward.title,
            reward_cost: self.reward.cost,
            user_input: self.user_input,
            status,
            redeemed_at: self.redeemed_at,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
