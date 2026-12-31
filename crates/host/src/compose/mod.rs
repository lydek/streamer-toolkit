//! Wiring: starts every module and Host service on one event bus and hands their routes to the router, the admin
//! routes apart from the public ones (health, sockets, files, templates) so the router can put the token on each.

use std::sync::Arc;

use axum::{Router, routing::get};
use tokio_util::task::TaskTracker;
use toolkit_core::time::Timestamp;

use crate::modes;
use crate::{
    ChatService, Guard, HostConfig, HostError, PageCsp, admin, after_numbers, backup, bot_ports,
    card_packs, chat_display, chat_dock, chat_filter_ports, chat_log, chat_roles, chat_window,
    console, contests, credits, diagnostics, event_feed, home_tiles, hotkeys, image_sizes,
    language, leaderboard, mic_avatar, mixer, obs, overlay, overlay_test, performance, profiles,
    queue, rehearsal, services, settings, shoutout_suggestions, song_events, source_settings,
    stream_events, stream_summary, tab_bar, template_store, templates, text_size, theme, update,
    vtuber_plus,
};

mod features;
mod host_services;

use features::start_features;
use host_services::{
    module_routes, public_routes, start_admin, start_modes, start_obs, start_records, wire_status,
};

/// What the router is built from.
pub(crate) struct Composed {
    pub(crate) guard: Guard,
    pub(crate) csp: PageCsp,
    pub(crate) admin: Arc<admin::AdminState>,
    /// Each module's admin routes; the router puts the token check on each.
    pub(crate) protected: Vec<Router>,
    /// Routes without the token: health, the sockets, files and templates.
    pub(crate) public: Vec<Router>,
    pub(crate) chat: Arc<ChatService>,
    /// The writes of what each redemption played.
    pub(crate) played: TaskTracker,
    pub(crate) hotkeys: Arc<hotkeys::Hotkeys>,
}

/// Feeds the on-stream warnings what the host sees: whether a chat overlay is open, Twitch's event connection and
/// OBS's audio inputs, twice a second so a change shows within a second (the screen tools announce only changes).
fn watch_warnings(
    screen_tools: &Arc<overlays::Overlays>,
    connections: &Arc<overlay::OverlayConnections>,
    admin: &Arc<admin::AdminState>,
    obs: tokio::sync::watch::Receiver<toolkit_core::streaming::StreamingState>,
    modules: &Arc<toolkit_core::modules::Modules>,
) {
    let (screen_tools, connections, admin, modules) = (
        screen_tools.clone(),
        connections.clone(),
        admin.clone(),
        modules.clone(),
    );
    // Looked at again whenever one of its inputs changes: OBS, the overlay sockets, the module switches, the Twitch
    // connection. The overlay itself times the muted-mic wait from `micMutedSince`, so no clock is needed here.
    let mut sockets = connections.changes();
    let mut switches = modules.changes();
    let mut status = admin.status_changes();
    let mut obs = obs;
    tokio::spawn(async move {
        loop {
            // Marked seen before reading, so a change while reading wakes the next turn.
            sockets.borrow_and_update();
            switches.borrow_and_update();
            status.borrow_and_update();
            let inputs = {
                let state = obs.borrow_and_update();
                // A connected OBS always has a scene; without one, no input can be said to be gone.
                (!state.scenes.is_empty()).then(|| state.inputs.clone())
            };
            // Turned off, the warnings see nothing wrong, so none shows.
            let conditions = if modules.is_enabled(toolkit_core::modules::WARNINGS) {
                overlays::Conditions {
                    chat_overlay_open: connections.count(overlay::OverlayKind::Chat) > 0,
                    twitch_connected: admin.eventsub_up(),
                    inputs,
                }
            } else {
                overlays::Conditions {
                    chat_overlay_open: true,
                    twitch_connected: true,
                    inputs: None,
                }
            };
            screen_tools.see(conditions, Timestamp::now());
            tokio::select! {
                changed = obs.changed() => if changed.is_err() { return },
                _ = sockets.changed() => {}
                _ = switches.changed() => {}
                _ = status.changed() => {}
            }
        }
    });
}

/// Sends the song redemption settlements that waited for a sign-in, whenever Twitch's event connection comes up.
fn resend_after_sign_in(admin: &Arc<admin::AdminState>, song_requests: &Arc<songs::Requests>) {
    let mut status = admin.status_changes();
    let (admin, song_requests) = (admin.clone(), song_requests.clone());
    tokio::spawn(async move {
        let mut up = false;
        while status.changed().await.is_ok() {
            let now = admin.eventsub_up();
            if now && !up {
                song_requests.resume().await;
            }
            up = now;
        }
    });
}

/// The broadcaster's Twitch user ID while signed in, for leaving them out of the records.
type Broadcaster = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// The routes the router is built from, collected by every step.
#[derive(Default)]
struct Routes {
    protected: Vec<Router>,
    public: Vec<Router>,
}

/// What the other steps are built on: the bus, the module switches, the Twitch sign-in, and the pieces that carry
/// the chat, the stream and what is shown on screen.
struct Shared {
    tls: Arc<integrations::tls::ClientConfig>,
    bus: Arc<toolkit_core::bus::EventBus>,
    modules: Arc<toolkit_core::modules::Modules>,
    stream: Arc<stream::StreamService>,
    chat_roles: chat_roles::ChatRoles,
    chat: Arc<ChatService>,
    overlays: Arc<overlay::OverlayConnections>,
    presenter: Arc<toolkit_core::presentation::Presenter>,
    sounds: Arc<sound::SoundService>,
    music: Arc<bgm::BgmService>,
    player: Arc<bgm::BgmPlayer>,
    alerts: Arc<alerts::AlertsService>,
    http: integrations::tls::HttpsClient,
    twitch: Arc<tokio::sync::RwLock<integrations::twitch::auth::TwitchAuth>>,
}

/// The modules that react to chat, redemptions and the stream, with the Host's services around them.
struct Features {
    viewers: Arc<viewers::ViewerService>,
    clips: Arc<clips::ClipsService>,
    shoutouts: Arc<clips::Shoutouts>,
    vtuber_plus: Arc<vtuber_plus::VtuberPlusLink>,
    interactions: Arc<avatar::Interactions>,
    checkin: Arc<checkin::CheckinService>,
    counters: Arc<counter::Counters>,
    song_list: Arc<songs::Songs>,
    bot_account: admin::BotAccountPorts,
    chat_bot: Arc<bot::BotService>,
    filter: Arc<chat_filter::ChatFilter>,
    song_requests: Arc<songs::Requests>,
    screen_tools: Arc<overlays::Overlays>,
    outbox: Arc<toolkit_core::outbox::Outbox>,
    /// The writes of what each redemption played.
    played: TaskTracker,
    redemption: Arc<redemption::RedemptionService>,
}

/// What the Host's own services add: the activity record and OBS.
struct Services {
    activity: Arc<activity::ActivityService>,
    obs: Arc<obs::ObsLink>,
}

/// Starts every module and Host service and collects their routes. Needs a Tokio runtime.
pub(crate) fn compose(config: HostConfig) -> Result<Composed, HostError> {
    let guard = Guard::new(&config);
    let csp = PageCsp::new(&guard.hosts);
    let mut routes = Routes::default();
    let shared = start_shared(&config, &mut routes)?;
    let features = start_features(&config, &shared, &mut routes);
    // Order matters: each step pushes its routes in this order.
    let activity = start_records(&config, &shared, &features, &mut routes);
    let obs = start_obs(&config, &shared, &mut routes);
    let services = Services { activity, obs };
    let admin = start_admin(&config, &shared, &features, &services);
    resend_after_sign_in(&admin, &features.song_requests);
    let hotkeys = start_modes(&config, &shared, &features, &services, &admin, &mut routes);
    wire_status(&config, &shared, &features, &services, &admin, &mut routes);
    module_routes(&config, &shared, &features, &services, &admin, &mut routes);
    public_routes(&shared, &features, &services, &admin, &mut routes);
    Ok(Composed {
        guard,
        csp,
        admin,
        protected: routes.protected,
        public: routes.public,
        chat: shared.chat,
        played: features.played,
        hotkeys,
    })
}

/// The bus, the module switches and the Twitch sign-in, then what is built on them directly.
fn start_shared(config: &HostConfig, routes: &mut Routes) -> Result<Shared, HostError> {
    let tls = integrations::tls::client_config().map_err(std::io::Error::other)?;
    let bus = Arc::new(toolkit_core::bus::EventBus::default());
    let modules = Arc::new(toolkit_core::modules::Modules::load(
        config.data_dir.clone(),
    ));
    let stream = Arc::new(stream::start(config.db.clone(), bus.clone()));
    let chat_sessions = stream.clone();
    let chat_roles = chat_roles::ChatRoles::start(config.db.clone(), modules.clone());
    let chat = Arc::new(chat::start(
        bus.clone(),
        modules.clone(),
        config.db.clone(),
        move || chat_sessions.session_after_pending(),
        chat_roles.lookup(),
    ));
    let overlays = Arc::new(overlay::OverlayConnections::default());
    overlay::publish_connections(overlays.clone(), bus.clone());
    let on_air = overlays.clone();
    let presenter =
        toolkit_core::presentation::Presenter::start(config.presentation_gap, move |stage| {
            on_air.count(overlay::OverlayKind::from(stage)) > 0
        });
    // Waiting items say whether their overlay is open; follow OBS opening and closing them.
    let (mut changes, refreshed) = (overlays.changes(), presenter.clone());
    tokio::spawn(async move {
        while changes.changed().await.is_ok() {
            refreshed.refresh();
        }
    });
    queue::follow(&presenter, bus.clone());
    let sounds = Arc::new(sound::SoundService::new(
        config.data_dir.clone(),
        modules.clone(),
        bus.clone(),
        presenter.clone(),
    ));
    let music = Arc::new(bgm::BgmService::new(config.data_dir.clone()));
    let music_on_air = overlays.clone();
    let player = bgm::start(
        music.clone(),
        modules.clone(),
        bus.clone(),
        move || music_on_air.count(overlay::OverlayKind::Bgm) > 0,
        overlays.changes(),
    );
    let alerts = Arc::new(alerts::AlertsService::new(
        config.data_dir.clone(),
        bus.clone(),
        modules.clone(),
        config.alert_timing,
        presenter.clone(),
        sounds.clone(),
    ));
    let http = integrations::tls::https_client(tls.clone());
    let twitch = Arc::new(tokio::sync::RwLock::new(
        integrations::twitch::auth::TwitchAuth::new(
            settings::load(&config.data_dir).twitch_client_id,
            &config.twitch.oauth,
            http.clone(),
            config.twitch_secrets.clone(),
        ),
    ));
    routes
        .protected
        .push(overlay_test::routes(bus.clone(), modules.clone()));
    routes
        .protected
        .push(alerts::routes(alerts.clone(), sounds.clone()));
    Ok(Shared {
        tls,
        bus,
        modules,
        stream,
        chat_roles,
        chat,
        overlays,
        presenter,
        sounds,
        music,
        player,
        alerts,
        http,
        twitch,
    })
}
