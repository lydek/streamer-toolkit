//! Admin API under `/api/admin`, reachable only with the per-launch admin token.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use activity::ActivityService;
use alerts::{AlertKindName, AlertsService};
use axum::{
    Json, Router,
    extract::{Path, Request, State, rejection::JsonRejection},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
};
use chat::ChatService;
use checkin::CheckinService;
use clips::ClipsService;
use integrations::{
    secrets::SecretStore,
    tls::{ClientConfig, HttpsClient},
    twitch::{
        FEATURE_SCOPES, MVP_SCOPES,
        auth::{AuthError, AuthStatus, DeviceLogin, TwitchAuth},
        eventsub::EventSub,
        helix::{Helix, HelixError},
        irc::FirstChats,
        streams::StreamCheck,
    },
};
use redemption::RedemptionService;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sound::SoundService;
use stream::StreamService;
use tokio::{sync::RwLock, task::AbortHandle};
use toolkit_core::{
    events::{Alert, AlertKind, ChatMessage, Fragment, Source, StreamChange},
    modules::{self, ModuleError, ModuleState, Modules},
    outbox::Outbox,
    settings::{self, ExternalService},
};
use viewers::ViewerService;

use utoipa::ToSchema;

use crate::TwitchEndpoints;

/// Helix paths more than one admin screen calls.
const CUSTOM_REWARDS: &str = "/channel_points/custom_rewards";

fn rewards_path(broadcaster_id: &str) -> String {
    format!("{CUSTOM_REWARDS}?broadcaster_id={broadcaster_id}")
}

fn reward_path(broadcaster_id: &str, reward_id: &str) -> String {
    format!("{}&id={reward_id}", rewards_path(broadcaster_id))
}

/// Only the rewards this app's Client ID made.
fn manageable_rewards_path(broadcaster_id: &str) -> String {
    format!(
        "{}&only_manageable_rewards=true",
        rewards_path(broadcaster_id)
    )
}

fn channel_path(broadcaster_id: &str) -> String {
    format!("/channels?broadcaster_id={broadcaster_id}")
}

pub(super) mod bot_account;
pub(super) mod chat_moderation;
pub(super) mod chat_pin;
pub(super) mod chat_send;
pub(super) mod checkin_admin;
mod clip_lookup;
pub(super) mod general_settings;
pub(super) mod polls;
pub(super) mod raids;
pub(super) mod rewards;
pub(super) mod simulate;
pub(super) mod singing_booth;
pub(super) mod stream_info;
pub(super) mod twitch_account;
pub(super) mod viewer_details;
pub(super) mod viewer_groups;
pub(super) mod viewer_list;

use self::raids::{cancel_raid, live_channels, raid_settings, set_raid_settings, start_raid};
use bot_account::{bot_cancel, bot_login, bot_logout};
use chat_moderation::{ban_chatter, delete_chat_message};
use chat_pin::{pin_chat, unpin_chat};
use chat_send::chat_send;
use checkin_admin::{checkin_outbox, checkin_rewards, retry_dead_letter, skip_dead_letter};
use general_settings::{first_run, general, list_modules, set_first_run, set_general, set_module};
use polls::{
    current_polls, end_poll, end_prediction, poll_templates, set_poll_templates, start_poll,
    start_prediction,
};
use rewards::{
    auto_settle, create_reward, delete_reward, list_rewards, set_auto_settle,
    set_redemption_status, take_over_reward, update_reward,
};
use simulate::{simulate_alert, simulate_chat, simulate_checkin};
use singing_booth::{
    booth_overview, find_links, open_singing, open_window, prepare, set_booth_address,
};
use stream_info::{search_categories, set_stream_info, stream_info};
use twitch_account::{login, logout, set_client_id, twitch_overview};

pub(crate) use bot_account::{
    BotAccountPorts, BotAccountStatus, BotRefusal, BotRefusals, BotUser, bot_id, watch_bot_account,
};
pub(crate) use chat_moderation::{ban_user, delete_message};
pub(crate) use chat_pin::{ChatPinnedEvent, publish_chat_pin};
pub(crate) use checkin_admin::{CheckinOutboxEvent, publish_checkin_outbox};
pub(crate) use clip_lookup::TwitchClips;
pub(crate) use twitch_account::{TwitchProfiles, TwitchStatusEvent, publish_twitch_status};

/// How long the Twitch connections wait for the chat module to mark this run.
const CHAT_READY_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

pub(crate) struct AdminState {
    token: SecretString,
    data_dir: PathBuf,
    secrets: Arc<dyn SecretStore>,
    /// The bot account's own sign-in and secret slot, replaced with the Client ID like `twitch`.
    bot_auth: Arc<RwLock<TwitchAuth>>,
    bot_secrets: Arc<dyn SecretStore>,
    bot_refused: bot_account::BotRefusals,
    /// The bot account's user ID, or empty: its chat messages are only shown and logged.
    bot_user: Arc<Mutex<String>>,
    endpoints: TwitchEndpoints,
    http: HttpsClient,
    tls: Arc<ClientConfig>,
    chat: Arc<ChatService>,
    alerts: Arc<AlertsService>,
    redemption: Arc<RedemptionService>,
    checkin: Arc<CheckinService>,
    counters: Arc<counter::Counters>,
    sounds: Arc<SoundService>,
    screen_tools: Arc<overlays::Overlays>,
    stream: Arc<StreamService>,
    activity: Arc<ActivityService>,
    viewers: Arc<ViewerService>,
    outbox: Arc<Outbox>,
    modules: Arc<Modules>,
    /// Shared with [`TwitchProfiles`], which looks up profile images with the same sign-in.
    twitch: Arc<RwLock<TwitchAuth>>,
    /// The EventSub task belongs to the current TwitchAuth and is replaced with it.
    eventsub: Mutex<Option<AbortHandle>>,
    /// Which EventSub task may report (bumped when one is replaced), and whether its session is subscribed.
    eventsub_connected: Arc<Mutex<(u64, bool)>>,
    /// The same for the anonymous IRC connection that reads Twitch's first-chat mark.
    irc_connected: Arc<Mutex<(u64, bool)>>,
    /// Woken when something in the Twitch overview changed that has no signal of its own (a connection coming up or
    /// going down, a new Client ID), so `twitch.status` is published again.
    status_changed: tokio::sync::watch::Sender<()>,
    /// 投票與預測: the latest poll, from EventSub and Helix answers.
    contests: Arc<crate::contests::Contests>,
    /// 聊天機器人: answers chat; the send box's messages count toward its rate.
    pub(crate) bot: Arc<bot::BotService>,
    /// 點歌: takes requests from chat.
    songs: Arc<songs::Requests>,
    /// 置頂訊息: who is watching, and when to read it again.
    pub(crate) pins: chat_pin::Pins,
    clips: Arc<ClipsService>,
    /// SO: raids get a shoutout by itself when switched on.
    shoutouts: Arc<clips::Shoutouts>,
    chat_filter: Arc<chat_filter::ChatFilter>,
    /// 揪團: the started raids (the raids module's table).
    db: sqlx::SqlitePool,
    /// 桌面置頂聊天室: shows new redemptions among the chat.
    chat_window: crate::chat_window::ChatWindowItems,
    /// What was last read of the channel's rewards (see `managed_rewards` and `list_rewards`).
    rewards: Mutex<rewards::RewardsCache>,
    /// One change of a reward's pause at a time (the reward page's and 模式's).
    reward_pause: tokio::sync::Mutex<()>,
    /// 虛擬形象: Twitch alerts and redemptions, and simulated alerts and check-ins, start interactions.
    avatar: Arc<avatar::Interactions>,
    /// Told when a feature is switched, which changes the shortcuts to register.
    hotkeys_changed: Arc<dyn Fn() + Send + Sync>,
}

impl AdminState {
    // One argument per dependency the composition root hands over; a wrapper struct would only rename them.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        token: SecretString,
        data_dir: PathBuf,
        secrets: Arc<dyn SecretStore>,
        endpoints: TwitchEndpoints,
        tls: Arc<ClientConfig>,
        http: HttpsClient,
        twitch: Arc<RwLock<TwitchAuth>>,
        chat: Arc<ChatService>,
        alerts: Arc<AlertsService>,
        redemption: Arc<RedemptionService>,
        checkin: Arc<CheckinService>,
        counters: Arc<counter::Counters>,
        sounds: Arc<SoundService>,
        screen_tools: Arc<overlays::Overlays>,
        stream: Arc<StreamService>,
        activity: Arc<ActivityService>,
        viewers: Arc<ViewerService>,
        outbox: Arc<Outbox>,
        modules: Arc<Modules>,
        contests: Arc<crate::contests::Contests>,
        bot: Arc<bot::BotService>,
        songs: Arc<songs::Requests>,
        clips: Arc<ClipsService>,
        shoutouts: Arc<clips::Shoutouts>,
        chat_filter: Arc<chat_filter::ChatFilter>,
        db: sqlx::SqlitePool,
        chat_window: crate::chat_window::ChatWindowItems,
        avatar: Arc<avatar::Interactions>,
        bot_account: BotAccountPorts,
        hotkeys_changed: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        let current = twitch.try_read().expect("not locked yet").clone();
        let state = Self {
            token,
            data_dir,
            secrets,
            bot_auth: bot_account.auth,
            bot_secrets: bot_account.secrets,
            bot_refused: bot_account.refused,
            bot_user: bot_account.user,
            endpoints,
            http,
            tls,
            chat,
            alerts,
            redemption,
            checkin,
            counters,
            sounds,
            screen_tools,
            stream,
            activity,
            viewers,
            outbox,
            modules,
            twitch,
            eventsub: Mutex::new(None),
            eventsub_connected: Arc::new(Mutex::new((0, false))),
            irc_connected: Arc::new(Mutex::new((0, false))),
            status_changed: tokio::sync::watch::Sender::new(()),
            contests,
            bot,
            songs,
            pins: Default::default(),
            clips,
            shoutouts,
            chat_filter,
            db,
            chat_window,
            rewards: Default::default(),
            reward_pause: Default::default(),
            avatar,
            hotkeys_changed,
        };
        state.start_eventsub(current);
        state
    }

    /// Starts or stops the Twitch connections for the saved choice of services, with the current sign-in.
    pub(crate) async fn apply_services(&self) {
        let auth = self.twitch.read().await.clone();
        self.start_eventsub(auth);
    }

    /// Whether the Twitch event connection is up right now.
    pub(crate) fn eventsub_up(&self) -> bool {
        self.eventsub_connected.lock().unwrap().1
    }

    /// Ticks whenever a Twitch connection comes up or goes down, or the Client ID changes.
    pub(crate) fn status_changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.status_changed.subscribe()
    }

    /// Hands a chat message from Twitch to everything that acts on chat, then to the chat itself. A partner channel's
    /// Shared Chat message is only shown and logged here: nothing else gets it.
    pub(crate) fn chat_delivery(&self) -> Arc<dyn Fn(ChatMessage) + Send + Sync> {
        let chat = self.chat.clone();
        let checkin = self.checkin.clone();
        let counters = self.counters.clone();
        let chat_viewers = self.viewers.clone();
        let chat_bot = self.bot.clone();
        let song_requests = self.songs.clone();
        let so_commands = self.shoutouts.clone();
        let chat_filter = self.chat_filter.clone();
        // While Twitch's first-chat mark cannot be read, a viewer the toolkit never saw before counts instead.
        let irc_up = self.irc_connected.clone();
        let bot_user = self.bot_user.clone();
        Arc::new(move |m| {
            // The bot account is the toolkit talking: shown and logged, and nothing else acts on it. Never the
            // broadcaster, whatever an old backup's marker says; never a sender with no ID while there is no bot.
            if !m.user_id.is_empty()
                && m.user_id != m.broadcaster_id
                && m.user_id == *bot_user.lock().unwrap()
            {
                return chat.receive_from_bot(m, Source::Twitch);
            }
            if m.shared_from.is_none() {
                // Whatever the chat switch says; only the filter's own stops it.
                chat_filter.receive_chat(&m, Source::Twitch);
                let seen = chat_viewers.receive_chat_seen(&m, Source::Twitch);
                let irc = irc_up.lock().unwrap().1;
                let (firsts, returns, message) = (chat.clone(), chat_bot.clone(), m.clone());
                tokio::spawn(async move {
                    let seen = seen.await;
                    if seen.new && !irc {
                        firsts.first_chat(message.id.clone());
                    }
                    // The last sighting before this message, so 回訪 never counts the message itself.
                    returns.receive_return(&message, seen.last_seen_before);
                });
                chat_bot.receive_chat(&m, Source::Twitch);
                // The chat bot's replies (posted as the broadcaster when it has no account of its own) never check
                // in, request a song, give a shoutout or count.
                if !chat_bot.is_own(&m) {
                    checkin.receive_chat(&m, Source::Twitch);
                    song_requests.receive_chat(&m, Source::Twitch);
                    so_commands.receive_chat(&m, Source::Twitch);
                    counters.receive_chat(&m, Source::Twitch);
                }
            }
            chat.receive(m, Source::Twitch)
        })
    }

    /// Connects chat (and its check-in and counter commands), alerts, redemptions (and their reward sounds) and the stream's
    /// start and end for `auth`, and checks whether the stream is live (every minute while live, less often offline; both wait until signed in);
    /// stops the tasks of the previous auth.
    pub(crate) fn start_eventsub(&self, auth: TwitchAuth) {
        // Another sign-in, or Twitch in use or not: what is pinned may differ.
        self.pins.refresh();
        // Not using Twitch: the old connections stop and none start (no events, no stream checks).
        if settings::load(&self.data_dir).unused(ExternalService::Twitch) {
            if let Some(old) = self.eventsub.lock().unwrap().take() {
                old.abort();
            }
            for state in [&self.eventsub_connected, &self.irc_connected] {
                let mut c = state.lock().unwrap();
                *c = (c.0 + 1, false);
            }
            self.status_changed.send_replace(());
            // Nothing tells whether the stream is live any more: not "still live" from before.
            self.stream.receive(StreamChange::SignedOut);
            return;
        }
        let removals = self.chat.clone();
        let alerts = self.alerts.clone();
        let activity = self.activity.clone();
        let redemption = self.redemption.clone();
        let marathon = self.counters.clone();
        let sounds = self.sounds.clone();
        let media = self.screen_tools.clone();
        let chat_window = self.chat_window.clone();
        let settle_dir = self.data_dir.clone();
        // One handle per delivery: alerts and redemptions each record their viewer.
        let (alert_viewers, redemption_viewers) = (self.viewers.clone(), self.viewers.clone());
        let (stream, checked) = (self.stream.clone(), self.stream.clone());
        let contests = self.contests.clone();
        let song_redemptions = self.songs.clone();
        let thanks = self.bot.clone();
        let raid_shoutouts = self.shoutouts.clone();
        let (alert_avatar, redemption_avatar) = (self.avatar.clone(), self.avatar.clone());
        let avatar_switch = self.modules.clone();
        // A replaced task may still report before it is aborted; only the newest one counts.
        let reporter = |state: &Arc<Mutex<(u64, bool)>>| -> Arc<dyn Fn(bool) + Send + Sync> {
            let state = state.clone();
            let changed = self.status_changed.clone();
            let generation = {
                let mut c = state.lock().unwrap();
                *c = (c.0 + 1, false);
                c.0
            };
            changed.send_replace(());
            Arc::new(move |up| {
                let mut c = state.lock().unwrap();
                if c.0 == generation && c.1 != up {
                    c.1 = up;
                    changed.send_replace(());
                }
            })
        };
        // Wakes the stream check: EventSub connected again, or it said the stream started or ended.
        let check_wake = Arc::new(tokio::sync::watch::Sender::new(None));
        let stream_wake = check_wake.clone();
        let connected_wake = check_wake.clone();
        let eventsub_connected = {
            let report = reporter(&self.eventsub_connected);
            Arc::new(move |up: bool| {
                // Recorded first, so the check reads the new state when woken. A tick either way, keeping what
                // EventSub last said about the stream: connected, a check now; lost, the short cadence until back.
                report(up);
                connected_wake.send_modify(|_| {});
            }) as Arc<dyn Fn(bool) + Send + Sync>
        };
        let irc_connected = reporter(&self.irc_connected);
        let first_chats = self.chat.clone();
        let check = StreamCheck {
            helix: Helix::new(&self.endpoints.helix, auth.clone(), self.http.clone()),
            deliver: Arc::new(move |c| checked.receive(c)),
            wake: check_wake.subscribe(),
            eventsub_up: {
                let state = self.eventsub_connected.clone();
                Arc::new(move || state.lock().unwrap().1)
            },
        };
        let eventsub = EventSub {
            url: self.endpoints.eventsub.clone(),
            helix: Helix::new(&self.endpoints.helix, auth.clone(), self.http.clone()),
            tls: self.tls.clone(),
            deliver: self.chat_delivery(),
            deliver_alert: Arc::new(move |a| {
                alert_viewers.receive_alert(&a, Source::Twitch);
                thanks.receive_alert(&a, Source::Twitch);
                marathon.receive_alert(&a, Source::Twitch);
                raid_shoutouts.receive_alert(&a, Source::Twitch);
                // Whether or not the alerts overlay is on.
                if let Some(trigger) = avatar::Trigger::of_alert(&a.kind) {
                    alert_avatar.fire(trigger);
                }
                activity.receive(a.clone(), Source::Twitch);
                alerts.receive(a, Source::Twitch)
            }),
            // Reward sounds take the in-memory path, not the outbox: a sound played late is worse than none.
            deliver_redemption: Arc::new(move |r| {
                redemption_viewers.receive_redemption(&r, Source::Twitch);
                chat_window.redemption(&r, Source::Twitch);
                if avatar_switch.is_enabled(modules::AVATAR)
                    && let Some(trigger) = avatar::Trigger::of_redemption(&r)
                {
                    redemption_avatar.fire(trigger);
                }
                // Song rewards are settled by the songs module (sung or refunded), never by what they played.
                let song_reward = song_redemptions.receive_redemption(&r, Source::Twitch);
                let parts = u8::from(sounds.receive_redemption(&r, Source::Twitch))
                    + u8::from(media.receive_redemption(&r, Source::Twitch));
                // Settled by what it plays only when switched on as it arrives.
                if !song_reward && parts > 0 && rewards::settles_reward(&settle_dir, &r.reward_id) {
                    redemption.receive_settling(r, parts, Source::Twitch)
                } else {
                    redemption.receive(r, Source::Twitch)
                }
            }),
            // The stream starting or ending is worth a check now (the viewer count comes only from there).
            deliver_stream: Arc::new(move |c| {
                stream_wake.send_replace(Some(matches!(c, StreamChange::Online { .. })));
                stream.receive(c)
            }),
            deliver_contest: Arc::new(move |c| contests.receive(c)),
            deliver_removal: Arc::new(move |channel, r| {
                let chat = removals.clone();
                // Let a removal already received finish even if this EventSub session gets replaced.
                let write = tokio::spawn(async move { chat.remove(channel, r).await });
                Box::pin(async move {
                    if let Err(e) = write.await {
                        tracing::error!(error = %e, "chat removal task failed");
                    }
                })
            }),
            connected: eventsub_connected,
        };
        let irc = FirstChats {
            url: self.endpoints.irc.clone(),
            auth: auth.clone(),
            tls: self.tls.clone(),
            deliver: Arc::new(move |id| first_chats.first_chat(id)),
            connected: irc_connected,
        };
        let chat = self.chat.clone();
        let task = tokio::spawn(async move {
            // Chat is taken in only after its run is marked, so a kill leaves a trace. A database that cannot be
            // written does not keep Twitch disconnected for ever.
            let _ = tokio::time::timeout(CHAT_READY_WAIT, chat.ready()).await;
            tokio::join!(eventsub.run(), check.run(), irc.run());
        });
        if let Some(old) = self.eventsub.lock().unwrap().replace(task.abort_handle()) {
            old.abort();
        }
    }
}

/// The remote console's part (docs/design/pairing.md §7): sending a chat message as the streamer, counted like the
/// admin window's. The console listener adds its own checks.
pub(crate) fn console_routes(state: Arc<AdminState>) -> Router {
    Router::new()
        .route("/api/console/chat/send", post(chat_send))
        .with_state(state)
}

pub(crate) fn routes(state: Arc<AdminState>) -> Router {
    Router::new()
        .route("/api/admin/twitch", get(twitch_overview))
        .route("/api/admin/twitch/client-id", put(set_client_id))
        .route("/api/admin/twitch/login", post(login))
        .route("/api/admin/twitch/logout", post(logout))
        .route("/api/admin/twitch/bot/login", post(bot_login))
        .route("/api/admin/twitch/bot/cancel", post(bot_cancel))
        .route("/api/admin/twitch/bot/logout", post(bot_logout))
        .route("/api/admin/general", get(general).put(set_general))
        .route("/api/admin/first-run", get(first_run).put(set_first_run))
        .route("/api/admin/modules", get(list_modules))
        .route("/api/admin/modules/{id}", put(set_module))
        .route("/api/admin/checkin/rewards", get(checkin_rewards))
        .route(
            "/api/admin/stream-info",
            get(stream_info).put(set_stream_info),
        )
        .route("/api/admin/stream-info/categories", get(search_categories))
        .route("/api/admin/chat/send", post(chat_send))
        .route(
            "/api/admin/chat/messages/{message_id}",
            delete(delete_chat_message),
        )
        .route("/api/admin/chat/bans", post(ban_chatter))
        .route("/api/admin/chat/pin", put(pin_chat))
        .route("/api/admin/chat/pin/{message_id}", delete(unpin_chat))
        .route("/api/admin/rewards", get(list_rewards).post(create_reward))
        .route(
            "/api/admin/rewards/{id}",
            patch(update_reward).delete(delete_reward),
        )
        .route("/api/admin/rewards/{id}/takeover", post(take_over_reward))
        .route("/api/admin/polls", get(current_polls).post(start_poll))
        .route("/api/admin/polls/{id}/end", post(end_poll))
        .route("/api/admin/predictions", post(start_prediction))
        .route("/api/admin/raids", post(start_raid).delete(cancel_raid))
        .route("/api/admin/raids/live", get(live_channels))
        .route(
            "/api/admin/raids/settings",
            get(raid_settings).put(set_raid_settings),
        )
        .route("/api/admin/predictions/{id}/end", post(end_prediction))
        .route(
            "/api/admin/polls/templates",
            get(poll_templates).put(set_poll_templates),
        )
        .route(
            "/api/admin/redemptions/{twitch_id}/status",
            put(set_redemption_status),
        )
        .route(
            "/api/admin/redemptions/auto-settle",
            get(auto_settle).put(set_auto_settle),
        )
        .route("/api/admin/checkin/outbox", get(checkin_outbox))
        .route(
            "/api/admin/checkin/outbox/{event_id}/retry",
            post(retry_dead_letter),
        )
        .route(
            "/api/admin/checkin/outbox/{event_id}/skip",
            post(skip_dead_letter),
        )
        .route("/api/admin/simulate/chat", post(simulate_chat))
        .route("/api/admin/simulate/alert", post(simulate_alert))
        .route("/api/admin/simulate/checkin", post(simulate_checkin))
        .route(
            "/api/admin/singing-booth",
            get(booth_overview).put(set_booth_address),
        )
        .route("/api/admin/singing-booth/prepare", post(prepare))
        .route("/api/admin/singing-booth/open", post(open_singing))
        .route("/api/admin/singing-booth/window", post(open_window))
        .route("/api/admin/singing-booth/find-links", post(find_links))
        .layer(middleware::from_fn_with_state(state.clone(), require_token))
        .with_state(state)
}

pub(crate) async fn require_token(
    State(s): State<Arc<AdminState>>,
    req: Request,
    next: Next,
) -> Response {
    let ok = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|given| s.token_matches(given));
    if !ok {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(req).await
}

impl AdminState {
    /// Whether `given` is this launch's admin token, compared in constant time.
    pub(crate) fn token_matches(&self, given: &str) -> bool {
        constant_time_eq(given.as_bytes(), self.token.expose_secret().as_bytes())
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub(crate) fn auth_status(e: &AuthError) -> StatusCode {
    match e {
        AuthError::ClientIdRequired | AuthError::SignInRequired => StatusCode::CONFLICT,
        AuthError::Unreachable => StatusCode::BAD_GATEWAY,
        AuthError::StorageFailed => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    }
}

fn auth_error(e: AuthError) -> Response {
    error(auth_status(&e), &e.to_string())
}

/// Body of the errors admin handlers return: a stable `<area>.<reason>` code the admin UI translates.
/// The missing-token 401 has an empty body, and malformed JSON gets axum's plain-text rejection.
#[derive(Serialize, ToSchema)]
pub(crate) struct ErrorBody {
    code: String,
}

pub(crate) fn error(status: StatusCode, code: &str) -> Response {
    (status, Json(ErrorBody { code: code.into() })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_eq_matches_only_equal_input() {
        assert!(constant_time_eq(b"token", b"token"));
        assert!(!constant_time_eq(b"token", b"tokem"));
        assert!(!constant_time_eq(b"token", b"tok"));
    }
}
