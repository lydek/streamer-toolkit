//! A fake Twitch: the Device Code Flow (approved at once unless `DeviceMode` says otherwise), the Helix endpoints the app calls, an EventSub
//! WebSocket session and anonymous IRC chat, under `/oauth2`, `/helix`, `/eventsub` and `/irc` of one port.
//! The viewers of `viewers.rs` have Twitch default avatars on Twitch's CDN (some none), so the app's Twitch image
//! check passes as it is; any other user has none.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Form, Json, Router,
    body::{Body, to_bytes},
    extract::{Query, RawQuery, Request, State, WebSocketUpgrade, ws},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{any, delete, get, patch, post},
};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::broadcast};

use crate::metrics::{self, Call, Recorder};

mod channel;
mod chat;
mod contests;
mod raids;
mod rewards;
pub use channel::{CATEGORIES, Channel};
pub use contests::{PollView, PredictionView};
pub use rewards::RewardView;

pub const BROADCASTER_ID: &str = "1000";
pub const BROADCASTER_LOGIN: &str = "fake_streamer";
/// The account that approves a sign-in asking only to speak in chat.
pub const BOT_ID: &str = "2000";
pub const BOT_LOGIN: &str = "fake_bot";
/// The access token of `integrations::twitch::auth::fake_stored_token` (a fakes test checks they match).
pub const PRELOADED_TOKEN: &str = "fake-access";
/// The scopes of that stored token: every scope the app asks for, so the dev build can use every feature without
/// signing in again (a fakes test checks they match `MVP_SCOPES` and `FEATURE_SCOPES`).
pub const PRELOADED_SCOPES: &[&str] = &[
    "user:read:chat",
    "moderator:read:followers",
    "channel:read:subscriptions",
    "channel:read:redemptions",
    "bits:read",
    "channel:manage:broadcast",
    "channel:manage:redemptions",
    "channel:manage:polls",
    "channel:manage:predictions",
    "user:write:chat",
    "moderator:manage:chat_messages",
    "moderator:manage:banned_users",
    "moderation:read",
    "channel:read:vips",
    "moderator:manage:shoutouts",
    "channel:manage:raids",
    "user:read:follows",
];
const BROADCASTER_NAME: &str = "Fake_Streamer";
const TIMESTAMP: &str = "2026-11-26T12:00:00Z";
/// The rewards the channel starts with, made in the Twitch dashboard rather than by the app: `(id, title, cost)`.
pub const REWARDS: &[(&str, &str, u32)] = &[
    ("fake-reward-check-in", "Check in", 100),
    ("fake-reward-hydrate", "Hydrate", 500),
    ("fake-reward-play-a-sound", "Play a sound", 1000),
];

/// What the fake Twitch looks like now, for the control panel.
#[derive(Debug, Clone, PartialEq)]
pub struct TwitchSnapshot {
    /// EventSub and IRC connections open right now.
    pub eventsub_open: u32,
    pub irc_open: u32,
    pub live: bool,
    /// The subscription types the app created.
    pub subscriptions: Vec<String>,
    pub irc_joins: Vec<String>,
    /// The stream info viewers see (`/helix/channels`).
    pub channel: Channel,
    pub rewards: Vec<RewardView>,
    /// The latest poll, running or ended.
    pub poll: Option<PollView>,
    /// The latest prediction, running or ended.
    pub prediction: Option<PredictionView>,
    /// The ID of the last redemption and the last chat message the app received.
    pub last_redemption: Option<String>,
    pub last_chat: Option<String>,
}

#[derive(Clone, Copy)]
enum Socket {
    EventSub,
    Irc,
}

/// Counts a connection as open until dropped.
struct Open(FakeTwitch, Socket);

impl Drop for Open {
    fn drop(&mut self) {
        let mut w = self.0.0.world.lock().unwrap();
        let n = match self.1 {
            Socket::EventSub => &mut w.eventsub_open,
            Socket::Irc => &mut w.irc_open,
        };
        *n = n.saturating_sub(1);
    }
}

struct World {
    /// The preloaded token's, then those asked for at the last device login; `/validate` grants them.
    scopes: Vec<String>,
    /// When the stream went online (`send online`); `None` while offline.
    live: Option<String>,
    subscriptions: Vec<Value>,
    eventsub_connects: u32,
    eventsub_open: u32,
    irc_open: u32,
    irc_joins: Vec<String>,
    channel: Channel,
    rewards: Vec<rewards::Reward>,
    redemptions: Vec<rewards::Redemption>,
    poll: Option<contests::Poll>,
    prediction: Option<contests::Prediction>,
    last_redemption: Option<String>,
    last_chat: Option<String>,
    /// The latest chat messages, which can be pinned.
    chat: std::collections::VecDeque<chat::Line>,
    /// The pinned one; it lasts until unpinned, replaced or the stream ends.
    pinned: Option<chat::Line>,
    /// Timeouts and bans by user ID, as `GET /helix/moderation/banned` lists them.
    bans: std::collections::HashMap<String, Value>,
    /// When the raid counting down now started.
    raid: Option<Instant>,
    next_id: u64,
    /// Access tokens this fake issued; any other is an unknown token.
    tokens: HashSet<String>,
    /// How the next device code behaves (`device` command); each code keeps its mode and when it was asked for.
    next_device: DeviceMode,
    devices: std::collections::HashMap<String, (DeviceMode, Instant)>,
    /// Device codes and tokens of the bot account.
    bot: HashSet<String>,
    bot_refusal: Option<(String, String)>,
    /// The next bot sign-in is approved by the broadcaster's account instead.
    bot_as_streamer: bool,
}

/// How a device code is answered at the token endpoint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DeviceMode {
    /// `authorization_pending` until this long after the code was asked for, then approved.
    Approve(Duration),
    /// `access_denied`.
    Deny,
    /// `expired_token`.
    Expire,
}

struct Inner {
    world: Mutex<World>,
    /// Notification messages for every EventSub session.
    eventsub: broadcast::Sender<String>,
    /// Ends every EventSub session, as a dropped connection would.
    close: broadcast::Sender<()>,
    /// Ends every IRC connection.
    irc_close: broadcast::Sender<()>,
    /// IRC lines for every chat connection.
    irc: broadcast::Sender<String>,
    keepalive: Duration,
    recorder: Recorder,
}

#[derive(Clone)]
pub struct FakeTwitch(Arc<Inner>);

impl Default for FakeTwitch {
    fn default() -> Self {
        Self::new(Duration::from_secs(10))
    }
}

impl FakeTwitch {
    /// `keepalive` is the EventSub session's keepalive timeout; the fake sends a keepalive every half of it.
    pub fn new(keepalive: Duration) -> Self {
        Self::with_recorder(keepalive, Recorder::default())
    }

    /// Logs requests and events into `recorder`, shared with the fake OBS for one timeline.
    pub fn with_recorder(keepalive: Duration, recorder: Recorder) -> Self {
        Self(Arc::new(Inner {
            world: Mutex::new(World {
                scopes: PRELOADED_SCOPES.iter().map(|s| s.to_string()).collect(),
                live: None,
                subscriptions: Vec::new(),
                eventsub_connects: 0,
                eventsub_open: 0,
                irc_open: 0,
                irc_joins: Vec::new(),
                channel: Channel::default(),
                rewards: rewards::preloaded(),
                redemptions: Vec::new(),
                poll: None,
                prediction: None,
                last_redemption: None,
                last_chat: None,
                chat: Default::default(),
                pinned: None,
                bans: Default::default(),
                raid: None,
                next_id: 0,
                tokens: HashSet::from([PRELOADED_TOKEN.to_owned()]),
                next_device: DeviceMode::Approve(Duration::ZERO),
                devices: Default::default(),
                bot: Default::default(),
                bot_refusal: None,
                bot_as_streamer: false,
            }),
            eventsub: broadcast::channel(1024).0,
            close: broadcast::channel(1).0,
            irc_close: broadcast::channel(1).0,
            irc: broadcast::channel(1024).0,
            keepalive,
            recorder,
        }))
    }

    /// Sets how the next device code is answered; the ones after it are approved at once again.
    pub fn set_next_device(&self, mode: DeviceMode) {
        self.0.world.lock().unwrap().next_device = mode;
    }

    /// The next bot sign-in is approved by the broadcaster's account, as with the wrong browser.
    pub fn approve_bot_as_streamer(&self) {
        self.0.world.lock().unwrap().bot_as_streamer = true;
    }

    /// Twitch takes the bot account's messages but does not send them, giving this reason; `None` sends again.
    pub fn refuse_bot_chat(&self, reason: Option<(&str, &str)>) {
        self.0.world.lock().unwrap().bot_refusal =
            reason.map(|(code, message)| (code.into(), message.into()));
    }

    pub fn recorder(&self) -> &Recorder {
        &self.0.recorder
    }

    pub fn router(&self) -> Router {
        Router::new()
            .route("/oauth2/device", post(device))
            .route("/oauth2/token", post(token))
            .route("/oauth2/validate", get(validate))
            .route("/helix/users", get(users))
            .route("/helix/streams", get(streams))
            .route("/helix/streams/followed", get(raids::followed))
            .route(
                "/helix/channels",
                get(channel::get_channel).patch(channel::patch_channel),
            )
            .route("/helix/channels/followers", get(channel::followers))
            .route("/helix/moderation/moderators", get(channel::moderators))
            .route("/helix/channels/vips", get(channel::vips))
            .route("/helix/subscriptions", get(channel::subscribers))
            .route("/helix/search/categories", get(channel::search_categories))
            .route(
                "/helix/channel_points/custom_rewards",
                get(rewards::list)
                    .post(rewards::create)
                    .patch(rewards::update)
                    .delete(rewards::delete),
            )
            .route(
                "/helix/channel_points/custom_rewards/redemptions",
                patch(rewards::mark),
            )
            .route("/helix/chat/messages", post(chat::send))
            .route("/helix/moderation/chat", delete(chat::delete))
            .route(
                "/helix/moderation/bans",
                post(chat::ban).delete(chat::unban),
            )
            .route("/helix/moderation/banned", get(chat::banned))
            .route(
                "/helix/chat/pins",
                get(chat::pinned).put(chat::pin).delete(chat::unpin),
            )
            .route(
                "/helix/polls",
                get(contests::get_polls)
                    .post(contests::create_poll)
                    .patch(contests::end_poll),
            )
            .route(
                "/helix/predictions",
                get(contests::get_predictions)
                    .post(contests::create_prediction)
                    .patch(contests::end_prediction),
            )
            .route("/helix/raids", post(raids::start).delete(raids::cancel))
            .route("/helix/chat/badges/global", get(badges))
            .route("/helix/chat/badges", get(badges))
            .route(
                "/helix/eventsub/subscriptions",
                post(subscribe).get(subscriptions),
            )
            .route("/eventsub", any(eventsub))
            .route("/irc", any(irc))
            .layer(middleware::from_fn_with_state(self.clone(), record))
            .with_state(self.clone())
    }

    /// Serves until the listener fails; bind it to `127.0.0.1` only.
    pub async fn serve(self, listener: TcpListener) -> std::io::Result<()> {
        axum::serve(listener, self.router()).await
    }

    /// The EventSub subscriptions created so far, as their request bodies.
    pub fn subscriptions(&self) -> Vec<Value> {
        self.0.world.lock().unwrap().subscriptions.clone()
    }

    pub fn eventsub_connects(&self) -> u32 {
        self.0.world.lock().unwrap().eventsub_connects
    }

    /// Channels joined over IRC.
    pub fn irc_joins(&self) -> Vec<String> {
        self.0.world.lock().unwrap().irc_joins.clone()
    }

    pub fn snapshot(&self) -> TwitchSnapshot {
        let w = self.0.world.lock().unwrap();
        TwitchSnapshot {
            eventsub_open: w.eventsub_open,
            irc_open: w.irc_open,
            live: w.live.is_some(),
            subscriptions: w
                .subscriptions
                .iter()
                .filter_map(|s| s["type"].as_str().map(str::to_owned))
                .collect(),
            irc_joins: w.irc_joins.clone(),
            channel: w.channel.clone(),
            rewards: w.rewards.iter().map(rewards::Reward::view).collect(),
            poll: w.poll.as_ref().map(contests::Poll::view),
            prediction: w.prediction.as_ref().map(contests::Prediction::view),
            last_redemption: w.last_redemption.clone(),
            last_chat: w.last_chat.clone(),
        }
    }

    fn open(&self, socket: Socket) -> Open {
        let mut w = self.0.world.lock().unwrap();
        match socket {
            Socket::EventSub => w.eventsub_open += 1,
            Socket::Irc => w.irc_open += 1,
        }
        Open(self.clone(), socket)
    }

    /// Whether `/helix/streams` reports the broadcaster live; going live stamps the start time, staying live keeps it.
    pub fn set_live(&self, live: bool) {
        let mut w = self.0.world.lock().unwrap();
        w.live = if live {
            w.live.take().or_else(|| Some(now()))
        } else {
            None
        };
    }

    /// When the stream went online, while it is.
    pub fn started_at(&self) -> Option<String> {
        self.0.world.lock().unwrap().live.clone()
    }

    /// Sends `event` as a notification of `kind` to every EventSub session, as Twitch does only for a type the app
    /// subscribed to: `false` (nothing sent, logged as undelivered) when there is no such subscription. `id` is the
    /// message or redemption the event is about; the last delivered ones are kept for the panel.
    pub fn notify(&self, kind: &str, event: Value, id: Option<&str>) -> bool {
        // Twitch has the message, or ends the pin, whether or not anything listens.
        chat::remember(&mut self.0.world.lock().unwrap(), kind, &event);
        let Some(subscription) = self
            .subscriptions()
            .into_iter()
            .rev()
            .find(|s| s["type"] == kind)
        else {
            self.0.recorder.event_with("twitch", kind, id, false);
            return false;
        };
        if let Some(id) = id {
            let mut w = self.0.world.lock().unwrap();
            match kind {
                "channel.channel_points_custom_reward_redemption.add" => {
                    w.last_redemption = Some(id.into())
                }
                "channel.chat.message" => w.last_chat = Some(id.into()),
                _ => {}
            }
        }
        let message = json!({"metadata": {"message_id": self.id("message"), "message_type": "notification",
                                          "message_timestamp": now(), "subscription_type": kind,
                                          "subscription_version": subscription["version"]},
                             "payload": {"subscription": subscription, "event": event}});
        self.0.recorder.event_with("twitch", kind, id, true);
        let _ = self.0.eventsub.send(message.to_string());
        true
    }

    /// Twitch's first-chat mark over IRC for the chat message `id`.
    pub fn first_chat(&self, id: &str, login: &str, text: &str) {
        let line = format!(
            "@first-msg=1;id={id} :{login}!{login}@{login}.tmi.twitch.tv PRIVMSG #{BROADCASTER_LOGIN} :{text}\r\n"
        );
        let _ = self.0.irc.send(line);
    }

    /// Ends every IRC connection; the app connects again on its own.
    pub fn drop_irc(&self) {
        let _ = self.0.irc_close.send(());
    }

    /// Ends every EventSub session; the app connects again on its own.
    pub fn drop_eventsub(&self) {
        let _ = self.0.close.send(());
    }

    pub(crate) fn id(&self, prefix: &str) -> String {
        let mut w = self.0.world.lock().unwrap();
        w.next_id += 1;
        format!("{prefix}-{}", w.next_id)
    }
}

/// A Helix refusal in Twitch's error shape.
fn rejected(status: StatusCode, message: &str) -> Response {
    let body =
        json!({"error": status.canonical_reason(), "status": status.as_u16(), "message": message});
    (status, Json(body)).into_response()
}

/// The first value of `key` in a raw query (`a=1&b=2`), as sent.
fn param<'a>(query: &'a Option<String>, key: &str) -> Option<&'a str> {
    query
        .as_deref()?
        .split('&')
        .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
}

/// The current UTC time as RFC 3339, as Twitch stamps messages.
pub(crate) fn now() -> String {
    stamp(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default(),
    )
}

/// With nanoseconds, as Twitch stamps EventSub messages, so two sent in the same second keep their order.
fn stamp(since_epoch: Duration) -> String {
    let whole = rfc3339(since_epoch.as_secs());
    format!(
        "{}.{:09}Z",
        whole.trim_end_matches('Z'),
        since_epoch.subsec_nanos()
    )
}

fn rfc3339(secs: u64) -> String {
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// A Helix user; a list viewer has its display name and, for most, a Twitch default avatar.
fn user(id: &str, login: &str) -> Value {
    let viewer = crate::viewers::find(login);
    json!({"id": id, "login": login, "display_name": viewer.map_or(login, |v| v.name), "type": "",
           "broadcaster_type": "affiliate", "description": "", "profile_image_url": crate::viewers::avatar_url(viewer),
           "offline_image_url": "", "created_at": TIMESTAMP})
}

/// A stable digit ID for a login, so the same viewer keeps one ID.
pub(crate) fn id_for(login: &str) -> String {
    if login == BROADCASTER_LOGIN {
        return BROADCASTER_ID.into();
    }
    let n = login
        .bytes()
        .fold(0u64, |n, b| (n * 31 + b as u64) % 1_000_000);
    (2_000_000 + n).to_string()
}

async fn device(
    State(fake): State<FakeTwitch>,
    Form(form): Form<Vec<(String, String)>>,
) -> Response {
    let scopes = form
        .iter()
        .find(|(k, _)| k == "scopes")
        .map(|(_, v)| v.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
        .unwrap_or_default();
    let device_code = fake.id("device");
    {
        let mut w = fake.0.world.lock().unwrap();
        if scopes != ["user:write:chat"] {
            w.scopes = scopes;
        } else if !std::mem::take(&mut w.bot_as_streamer) {
            w.bot.insert(device_code.clone());
        }
        // The mode set by `device` is for this one code; the next ones are approved at once again.
        let mode = std::mem::replace(&mut w.next_device, DeviceMode::Approve(Duration::ZERO));
        w.devices
            .insert(device_code.clone(), (mode, Instant::now()));
    }
    Json(json!({"device_code": device_code, "user_code": "FAKE-CODE",
                "verification_uri": "https://www.twitch.tv/activate", "expires_in": 1800, "interval": 1}))
    .into_response()
}

/// A device code is approved as `DeviceMode` says (at once by default); refresh tokens always work.
async fn token(
    State(fake): State<FakeTwitch>,
    Form(form): Form<Vec<(String, String)>>,
) -> Response {
    let field = |key: &str| form.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
    if field("grant_type").is_some_and(|g| g.ends_with("device_code")) {
        let code = field("device_code").unwrap_or_default();
        let known = fake.0.world.lock().unwrap().devices.get(code).copied();
        let error = match known {
            Some((DeviceMode::Deny, _)) => Some("access_denied"),
            Some((DeviceMode::Expire, _)) => Some("expired_token"),
            Some((DeviceMode::Approve(after), asked)) if asked.elapsed() < after => {
                Some("authorization_pending")
            }
            _ => None,
        };
        if let Some(error) = error {
            return rejected(StatusCode::BAD_REQUEST, error);
        }
    }
    let access = fake.id("access");
    let refresh = fake.id("refresh");
    let mut w = fake.0.world.lock().unwrap();
    let for_bot = ["device_code", "refresh_token"]
        .iter()
        .any(|k| field(k).is_some_and(|v| w.bot.contains(v)));
    if for_bot {
        w.bot.extend([access.clone(), refresh.clone()]);
    }
    w.tokens.insert(access.clone());
    let scopes = w.scopes.clone();
    drop(w);
    Json(json!({"access_token": access, "refresh_token": refresh,
                "expires_in": 14400, "scope": scopes, "token_type": "bearer"}))
    .into_response()
}

async fn validate(State(fake): State<FakeTwitch>, headers: HeaderMap) -> Response {
    let token = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("OAuth "));
    let authorized = token.is_some_and(|t| fake.0.world.lock().unwrap().tokens.contains(t));
    if !authorized {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"status": 401, "message": "invalid access token"})),
        )
            .into_response();
    }
    let w = fake.0.world.lock().unwrap();
    let (user_id, login, scopes) = if token.is_some_and(|t| w.bot.contains(t)) {
        (BOT_ID, BOT_LOGIN, vec!["user:write:chat".to_owned()])
    } else {
        let scopes = w.scopes.clone();
        (BROADCASTER_ID, BROADCASTER_LOGIN, scopes)
    };
    Json(json!({"client_id": "", "login": login, "scopes": scopes,
                "user_id": user_id, "expires_in": 14400}))
    .into_response()
}

/// `?id=…&login=…` (repeatable); no parameters means the signed-in broadcaster.
async fn users(RawQuery(query): RawQuery) -> Response {
    let mut data = Vec::new();
    for pair in query.as_deref().unwrap_or_default().split('&') {
        match pair.split_once('=') {
            Some(("id", id)) if id == BROADCASTER_ID => data.push(user(id, BROADCASTER_LOGIN)),
            Some(("id", id)) => {
                let login = crate::viewers::VIEWERS
                    .iter()
                    .find(|v| id_for(v.login) == id)
                    .map_or_else(|| format!("viewer_{id}"), |v| v.login.to_owned());
                data.push(user(id, &login))
            }
            Some(("login", login)) => data.push(user(&id_for(login), login)),
            _ => {}
        }
    }
    if data.is_empty() && query.as_deref().is_none_or(str::is_empty) {
        data.push(user(BROADCASTER_ID, BROADCASTER_LOGIN));
    }
    Json(json!({ "data": data })).into_response()
}

async fn streams(State(fake): State<FakeTwitch>) -> Response {
    let (live, c) = {
        let w = fake.0.world.lock().unwrap();
        (w.live.clone(), w.channel.clone())
    };
    let data = if let Some(started_at) = live {
        json!([{"id": "fake-stream", "user_id": BROADCASTER_ID, "user_login": BROADCASTER_LOGIN,
                "user_name": BROADCASTER_NAME, "game_id": c.category_id, "game_name": c.category_name(),
                "type": "live", "title": c.title, "tags": c.tags, "language": c.language,
                "viewer_count": 42, "started_at": started_at}])
    } else {
        json!([])
    };
    Json(json!({ "data": data })).into_response()
}

/// Twitch's own badge images (public CDN); offline they simply do not load.
async fn badges() -> Response {
    let version = |id: &str, image: &str, title: &str| {
        let base = format!("https://static-cdn.jtvnw.net/badges/v1/{image}");
        json!({"id": id, "image_url_1x": format!("{base}/1"), "image_url_2x": format!("{base}/2"),
               "image_url_4x": format!("{base}/3"), "title": title, "description": title})
    };
    Json(json!({"data": [
        {"set_id": "broadcaster", "versions": [version("1", "5527c58c-fb7d-422d-b71b-f309dcb85cc1", "Broadcaster")]},
        {"set_id": "moderator", "versions": [version("1", "3267646d-33f0-4b17-b3df-f923a41db1d0", "Moderator")]},
        {"set_id": "vip", "versions": [version("1", "b817aba4-fad8-49e2-b88a-7cc744dfa6ec", "VIP")]},
        {"set_id": "subscriber", "versions": [version("0", "5d9f2208-5dd8-11e7-8513-2ff4adfae661", "Subscriber")]},
    ]}))
    .into_response()
}

async fn subscribe(State(fake): State<FakeTwitch>, Json(body): Json<Value>) -> Response {
    let id = fake.id("subscription");
    let mut row = body.clone();
    row["id"] = json!(id);
    row["status"] = json!("enabled");
    row["created_at"] = json!(TIMESTAMP);
    row["cost"] = json!(0);
    fake.0.world.lock().unwrap().subscriptions.push(row.clone());
    (
        StatusCode::ACCEPTED,
        Json(json!({"data": [row], "total": 1, "total_cost": 0, "max_total_cost": 10000})),
    )
        .into_response()
}

async fn subscriptions(State(fake): State<FakeTwitch>) -> Response {
    let rows = fake.subscriptions();
    Json(
        json!({"data": rows, "total": rows.len(), "total_cost": 0, "max_total_cost": 10000,
                "pagination": {}}),
    )
    .into_response()
}

async fn send(socket: &mut ws::WebSocket, text: String) -> bool {
    socket.send(ws::Message::Text(text.into())).await.is_ok()
}

/// A connection attempt: logged, then refused or closed while a fault for `ws-connect <socket>` lasts.
pub(crate) async fn refused(
    recorder: &Recorder,
    service: &'static str,
    socket: &str,
    upgrade: WebSocketUpgrade,
) -> Result<WebSocketUpgrade, Response> {
    recorder.connect(service, socket);
    let Some(f) = recorder.fault(&format!("ws-connect {socket}")) else {
        return Ok(upgrade);
    };
    tokio::time::sleep(f.delay).await;
    if let Some(status) = f.status {
        return Err(StatusCode::from_u16(status)
            .unwrap_or(StatusCode::SERVICE_UNAVAILABLE)
            .into_response());
    }
    if f.close {
        return Err(upgrade.on_upgrade(|mut s| async move {
            let _ = s.send(ws::Message::Close(None)).await;
        }));
    }
    Ok(upgrade)
}

async fn eventsub(upgrade: WebSocketUpgrade, State(fake): State<FakeTwitch>) -> Response {
    let upgrade = match refused(&fake.0.recorder, "twitch", "eventsub", upgrade).await {
        Ok(upgrade) => upgrade,
        Err(refused) => return refused,
    };
    upgrade.on_upgrade(move |mut socket| async move {
        let session = fake.id("session");
        fake.0.world.lock().unwrap().eventsub_connects += 1;
        let _open = fake.open(Socket::EventSub);
        let keepalive = fake.0.keepalive;
        let welcome = json!({"metadata": {"message_id": fake.id("message"), "message_type": "session_welcome",
                                          "message_timestamp": TIMESTAMP},
            "payload": {"session": {"id": session, "status": "connected", "connected_at": TIMESTAMP,
                                    "keepalive_timeout_seconds": keepalive.as_secs().max(1),
                                    "reconnect_url": null}}});
        if !send(&mut socket, welcome.to_string()).await {
            return;
        }
        let mut notifications = fake.0.eventsub.subscribe();
        let mut close = fake.0.close.subscribe();
        let mut every = tokio::time::interval(keepalive / 2);
        every.tick().await;
        loop {
            tokio::select! {
                _ = close.recv() => {
                    let _ = socket.send(ws::Message::Close(None)).await;
                    return;
                }
                _ = every.tick() => {
                    let message = json!({"metadata": {"message_id": fake.id("message"),
                        "message_type": "session_keepalive", "message_timestamp": TIMESTAMP}, "payload": {}});
                    if !send(&mut socket, message.to_string()).await {
                        return;
                    }
                }
                notification = notifications.recv() => match notification {
                    Ok(text) => if !send(&mut socket, text).await { return },
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return,
                },
                message = socket.recv() => match message {
                    Some(Ok(_)) => {}
                    _ => return,
                },
            }
        }
    })
}

/// What is wrong with a request's headers for its endpoint, if anything.
fn header_problem(path: &str, headers: &HeaderMap, tokens: &HashSet<String>) -> Option<String> {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    };
    let token = |scheme: &str| -> Option<String> {
        let Some(token) = header("Authorization").strip_prefix(scheme) else {
            return Some(format!("missing Authorization: {}…", scheme));
        };
        (!tokens.contains(token)).then(|| "unknown access token".to_owned())
    };
    if path.starts_with("/helix/") {
        if header("Client-Id").is_empty() {
            return Some("missing Client-Id".into());
        }
        return token("Bearer ");
    }
    if path == "/oauth2/validate" {
        return token("OAuth ");
    }
    // `/oauth2/device` and `/oauth2/token` carry `client_id` in the form body.
    None
}

/// Logs every `/oauth2` and `/helix` request: its key, parameters, status, handling time and header problems.
async fn record(State(fake): State<FakeTwitch>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    if !path.starts_with("/oauth2/") && !path.starts_with("/helix/") {
        return next.run(request).await;
    }
    let key = format!("{} {path}", request.method());
    let query = request.uri().query().unwrap_or_default().to_owned();
    let problem = {
        let tokens = &fake.0.world.lock().unwrap().tokens;
        header_problem(&path, request.headers(), tokens)
    };
    let (parts, body) = request.into_parts();
    let Ok(body) = to_bytes(body, 1 << 20).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let params = metrics::hash(&[query.as_bytes(), &body]);
    let in_flight = fake.0.recorder.start("twitch");
    let started = Instant::now();
    let fault = fake.0.recorder.fault(&key);
    if let Some(f) = fault {
        tokio::time::sleep(f.delay).await;
    }
    let response = match fault.and_then(|f| f.status) {
        Some(status) => (
            StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            Json(json!({"status": status, "message": "fake fault"})),
        )
            .into_response(),
        None => next.run(Request::from_parts(parts, Body::from(body))).await,
    };
    fake.0.recorder.call(Call {
        at: started,
        service: "twitch",
        key,
        params,
        status: response.status().as_u16(),
        handled: started.elapsed(),
        in_flight: in_flight.count,
        problem,
    });
    response
}

/// Anonymous IRC: acknowledges the capabilities, confirms the join and pings now and then.
async fn irc(upgrade: WebSocketUpgrade, State(fake): State<FakeTwitch>) -> Response {
    let upgrade = match refused(&fake.0.recorder, "twitch", "irc", upgrade).await {
        Ok(upgrade) => upgrade,
        Err(refused) => return refused,
    };
    upgrade.on_upgrade(move |mut socket| async move {
        let _open = fake.open(Socket::Irc);
        let mut nick = String::from("justinfan");
        let mut lines = fake.0.irc.subscribe();
        let mut close = fake.0.irc_close.subscribe();
        let mut every = tokio::time::interval(fake.0.keepalive / 2);
        every.tick().await;
        loop {
            tokio::select! {
                _ = close.recv() => {
                    let _ = socket.send(ws::Message::Close(None)).await;
                    return;
                }
                _ = every.tick() => if !send(&mut socket, "PING :tmi.twitch.tv\r\n".into()).await { return },
                line = lines.recv() => match line {
                    Ok(line) => if !send(&mut socket, line).await { return },
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return,
                },
                message = socket.recv() => {
                    let Some(Ok(ws::Message::Text(text))) = message else {
                        if matches!(message, Some(Ok(_))) { continue }
                        return;
                    };
                    for line in text.as_str().split("\r\n").filter(|l| !l.is_empty()) {
                        let reply = if let Some(caps) = line.strip_prefix("CAP REQ :") {
                            format!(":tmi.twitch.tv CAP * ACK :{caps}\r\n")
                        } else if let Some(n) = line.strip_prefix("NICK ") {
                            nick = n.trim().into();
                            continue;
                        } else if let Some(channel) = line.strip_prefix("JOIN #") {
                            fake.0.world.lock().unwrap().irc_joins.push(channel.trim().into());
                            format!(":{nick}!{nick}@{nick}.tmi.twitch.tv JOIN #{}\r\n", channel.trim())
                        } else {
                            continue;
                        };
                        if !send(&mut socket, reply).await {
                            return;
                        }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_rfc3339_utc() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_795_700_000), "2026-11-26T13:33:20Z");
        assert_eq!(
            stamp(Duration::new(1_795_700_000, 5)),
            "2026-11-26T13:33:20.000000005Z"
        );
        assert!(stamp(Duration::new(1, 0) - Duration::from_nanos(1)) < stamp(Duration::new(1, 0)));
        assert_eq!(now().len(), 30);
    }

    #[test]
    fn viewer_ids_are_digits_and_stable() {
        assert_eq!(id_for(BROADCASTER_LOGIN), BROADCASTER_ID);
        let id = id_for("viewer_a");
        assert_eq!(id, id_for("viewer_a"));
        assert_ne!(id, id_for("viewer_b"));
        assert!(id.bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn the_stream_starts_when_it_goes_online() {
        let fake = FakeTwitch::new(Duration::from_secs(10));
        assert_eq!(fake.started_at(), None);
        let before = now();
        fake.set_live(true);
        let started = fake.started_at().unwrap();
        assert!(started >= before && started <= now());
        fake.set_live(true);
        assert_eq!(
            fake.started_at(),
            Some(started),
            "staying live keeps the start"
        );
        fake.set_live(false);
        assert_eq!(fake.started_at(), None);
    }

    #[tokio::test]
    async fn helix_streams_reports_the_start_time() {
        let fake = FakeTwitch::new(Duration::from_secs(10));
        fake.set_live(true);
        let body = to_bytes(streams(State(fake.clone())).await.into_body(), 1 << 20)
            .await
            .unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            body["data"][0]["started_at"],
            json!(fake.started_at().unwrap())
        );
    }

    #[tokio::test]
    async fn validate_knows_the_preloaded_token_and_its_scopes_only() {
        let fake = FakeTwitch::new(Duration::from_secs(10));
        let ask = |token: &str| {
            let mut headers = HeaderMap::new();
            headers.insert("Authorization", format!("OAuth {token}").parse().unwrap());
            validate(State(fake.clone()), headers)
        };
        let ok = ask(PRELOADED_TOKEN).await;
        assert_eq!(ok.status(), StatusCode::OK);
        let body: Value =
            serde_json::from_slice(&to_bytes(ok.into_body(), 1 << 20).await.unwrap()).unwrap();
        assert_eq!(body["scopes"], json!(PRELOADED_SCOPES));
        assert_eq!(ask("made-up").await.status(), StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn list_viewers_have_avatars_and_names_and_others_none() {
        assert_eq!(user("1", "a")["profile_image_url"], "");
        let fish = user(&id_for("fish_tw"), "fish_tw");
        assert!(
            fish["profile_image_url"]
                .as_str()
                .unwrap()
                .starts_with("https://static-cdn.jtvnw.net/")
        );
        assert_eq!(fish["display_name"], "小魚");
        assert_eq!(user("2", "orange_tw")["profile_image_url"], "");
    }
}
