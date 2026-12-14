//! Wiring: starts every module and Host service on one event bus and hands their routes to the router, the admin
//! routes apart from the public ones (health, sockets, files, templates) so the router can put the token on each.

use std::sync::Arc;

use axum::{Router, routing::get};
use toolkit_core::time::Timestamp;

use crate::modes;
use crate::{
    ChatService, Guard, HostConfig, HostError, PageCsp, admin, after_numbers, backup, bot_ports,
    card_packs, chat_display, chat_dock, chat_filter_ports, chat_log, chat_roles, chat_window,
    console, contests, credits, diagnostics, event_feed, home_tiles, hotkeys, image_sizes,
    leaderboard, mic_avatar, mixer, obs, overlay, overlay_test, performance, profiles, queue,
    rehearsal, services, settings, shoutout_suggestions, song_events, source_settings,
    stream_events, stream_summary, tab_bar, template_store, templates, text_size, theme, update,
    vtuber_plus,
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

/// The upgrade that merged the chat overlay's text size into the overlays' appearance: an old size carries over
/// while the appearance is still 100%, then `chat_text_size` is cleared so this runs once. A failed save keeps the
/// old size for the next start.
async fn merge_chat_text_size(
    data_dir: std::path::PathBuf,
    screen_tools: Arc<overlays::Overlays>,
    templates: Arc<templates::Templates>,
) {
    let saved = toolkit_core::settings::load(&data_dir);
    if saved.chat_text_size.is_none() {
        return;
    }
    if let Some(percent) = templates::carried_text_size(saved.chat_text_size, &saved.chat_template)
        && let Err(e) = screen_tools.adopt_text_size(percent).await
    {
        tracing::warn!(error = %e, "chat text size not carried over; trying again on the next start");
        return;
    }
    match toolkit_core::settings::update(&data_dir, |s| s.chat_text_size = None) {
        Ok(_) => templates.forget_text_size(),
        Err(e) => tracing::warn!(error = %e, "old chat text size not cleared"),
    }
}

/// Starts every module and Host service and collects their routes. Needs a Tokio runtime.
pub(crate) fn compose(config: HostConfig) -> Result<Composed, HostError> {
    let guard_state = Guard::new(&config);
    let csp = PageCsp::new(&guard_state.hosts);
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
    let rehearsal_presenter = presenter.clone();
    let overlay_test_routes = overlay_test::routes(bus.clone(), modules.clone());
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
    let alert_routes = alerts::routes(alerts.clone(), sounds.clone());
    let http = integrations::tls::https_client(tls.clone());
    let twitch = Arc::new(tokio::sync::RwLock::new(
        integrations::twitch::auth::TwitchAuth::new(
            settings::load(&config.data_dir).twitch_client_id,
            &config.twitch.oauth,
            http.clone(),
            config.twitch_secrets.clone(),
        ),
    ));
    let profiles = Arc::new(admin::TwitchProfiles {
        helix: config.twitch.helix.clone(),
        http: http.clone(),
        twitch: twitch.clone(),
        data_dir: config.data_dir.clone(),
    });
    let viewers = Arc::new(viewers::start(config.db.clone(), profiles.clone()));
    let clip_twitch = Arc::new(admin::TwitchClips {
        helix: config.twitch.helix.clone(),
        http: http.clone(),
        twitch: twitch.clone(),
    });
    let clips = Arc::new(clips::ClipsService::new(
        bus.clone(),
        modules.clone(),
        config.data_dir.clone(),
        clip_twitch.clone(),
    ));
    let queue_routes = queue::routes(presenter.clone(), bus.clone(), clips.clone());
    let (chat_display, chat_badges) = chat_display::routes(
        config.data_dir.clone(),
        config.db.clone(),
        config.twitch.helix.clone(),
        http.clone(),
        twitch.clone(),
    );
    // Every module's chat commands in one table; a name belongs to one of them.
    let commands = Arc::new(toolkit_core::commands::CommandTable::load(
        config.data_dir.clone(),
        [checkin::COMMANDS, songs::COMMANDS, clips::COMMANDS].concat(),
    ));
    let shoutout_sessions = stream.clone();
    let shoutouts = clips::start_shoutouts(
        config.db.clone(),
        clip_twitch,
        clips.clone(),
        move || shoutout_sessions.session_after_pending(),
        config.data_dir.clone(),
        bus.clone(),
        &commands,
    );
    // 虛擬形象: VTuber Plus and its interactions, which check-ins, song requests, Twitch alerts and redemptions, and
    // health falling to 0 start.
    let vtuber_plus =
        vtuber_plus::VtuberPlusLink::start(config.data_dir.clone(), modules.clone(), bus.clone());
    let interactions = avatar::start(
        config.db.clone(),
        vtuber_plus::InteractionLink(vtuber_plus.clone()),
        {
            let link = vtuber_plus.clone();
            move |key| link.set_running(key)
        },
    );
    {
        let (closed, fallen) = (interactions.clone(), interactions.clone());
        vtuber_plus.on_disconnect(move || closed.stop_all());
        vtuber_plus.on_health_zero(move || fallen.fire(avatar::Trigger::HealthZero));
    }
    let checked_in = interactions.clone();
    let checkin = Arc::new(checkin::start(
        config.db.clone(),
        bus.clone(),
        modules.clone(),
        config.data_dir.clone(),
        profiles,
        sounds.clone(),
        config.checkin_timing,
        presenter.clone(),
        commands.clone(),
        move || checked_in.fire(avatar::Trigger::Checkin),
    ));
    let counter_sessions = stream.clone();
    let counters = counter::start(
        config.db.clone(),
        bus.clone(),
        modules.clone(),
        commands.clone(),
        move || counter_sessions.session_after_pending(),
    );
    // 點歌: the song list and requests.
    let song_list = songs::start(config.db.clone());
    // 聊天機器人: posts as the bot account (else the streamer) through Helix, through one rate-limited queue.
    let bot_account = admin::BotAccountPorts::new(
        &config.data_dir,
        &config.twitch.oauth,
        http.clone(),
        config.bot_secrets,
    );
    let chat_bot = bot::BotService::start(
        config.data_dir.clone(),
        commands.clone(),
        modules.clone(),
        Arc::new(bot_ports::HelixChatSender {
            twitch: twitch.clone(),
            bot: bot_account.auth.clone(),
            refused: bot_account.refused.clone(),
            helix: config.twitch.helix.clone(),
            http: http.clone(),
        }),
        Arc::new(bot_ports::HostLookups {
            counters: counters.clone(),
            twitch: twitch.clone(),
            helix: config.twitch.helix.clone(),
            http: http.clone(),
        }),
        bot_ports::announce_returning(bus.clone()),
    );
    // 聊天過濾: takes down the channel's own messages that break its rules.
    let filter = chat_filter::start(
        config.data_dir.clone(),
        modules.clone(),
        config.db.clone(),
        Arc::new(chat_filter_ports::HelixModeration {
            db: config.db.clone(),
            twitch: twitch.clone(),
            bot: bot_account.user.clone(),
            helix: config.twitch.helix.clone(),
            http: http.clone(),
        }),
        chat_filter_ports::announce_change(bus.clone()),
    );
    // Redemptions are settled on Twitch with the broadcaster's sign-in, like the admin page's buttons.
    let settle = admin::rewards::settler(config.twitch.helix.clone(), http.clone(), twitch.clone());
    // Requests from chat answer through the chat bot's queue; song redemptions settle the same way.
    let replies = chat_bot.clone();
    let settle_song: songs::Settle = {
        let settle = settle.clone();
        Arc::new(move |twitch_redemption_id, reward_id, fulfil| {
            let done = settle(redemption::SettleRequest {
                twitch_redemption_id,
                reward_id,
                fulfil,
            });
            Box::pin(async move {
                match done.await {
                    redemption::SettleOutcome::Done => songs::Settled::Done,
                    redemption::SettleOutcome::Refused(code) => songs::Settled::Refused(code),
                    redemption::SettleOutcome::Failed(code) => songs::Settled::Failed(code),
                }
            })
        })
    };
    let song_requests = songs::start_requests(
        config.db.clone(),
        modules.clone(),
        commands,
        config.data_dir.clone(),
        Arc::new(move |text| replies.say(text)),
        song_events::announce_changes(bus.clone()),
        settle_song,
        song_events::announce_hints(bus.clone()),
        {
            let interactions = interactions.clone();
            Arc::new(move || interactions.fire(avatar::Trigger::SongRequest))
        },
    );
    {
        let song_requests = song_requests.clone();
        tokio::spawn(async move {
            song_requests.announce().await;
            song_requests.resume().await;
        });
    }
    // Per-stream counters go back to 0 once a stream is live (each status repeats it; the counters keep it to once),
    // and the marathon clock runs only while live.
    let (_, stream_events) = bus.subscribe();
    let live_counters = counters.clone();
    let (first_bot, live_bot) = (chat_bot.clone(), chat_bot.clone());
    stream_events::follow(
        stream_events,
        move |id| first_bot.receive_first_chat(id),
        move |live_since| live_bot.stream_status(live_since),
        move |state| {
            let counters = live_counters.clone();
            async move { counters.stream_status(state).await }
        },
    );
    let master = sounds.clone();
    let screen_tools = overlays::start(
        config.db.clone(),
        bus.clone(),
        overlays::Deps {
            data_dir: config.data_dir.clone(),
            presenter: presenter.clone(),
            modules: modules.clone(),
            master_volume: Box::new(move || master.volume()),
        },
    );
    let mut subscriptions = checkin::subscriptions(config.db.clone(), &checkin);
    subscriptions.extend(redemption::subscriptions(
        config.db.clone(),
        bus.clone(),
        settle.clone(),
    ));
    let outbox =
        toolkit_core::outbox::Outbox::new(config.db.clone(), modules.clone(), subscriptions);
    outbox.start();
    // What each Twitch redemption played, from the modules that showed it, goes to the redemption module.
    let report_played: toolkit_core::presentation::ReportPlayed = {
        let outbox = outbox.clone();
        Arc::new(move |played| {
            let outbox = outbox.clone();
            tokio::spawn(async move {
                let event = toolkit_core::outbox::OutboxEvent {
                    id: uuid::Uuid::now_v7().to_string(),
                    event_type: toolkit_core::presentation::REDEMPTION_PLAYED.into(),
                    payload: serde_json::to_value(&played).expect("serializable"),
                    occurred_at: Timestamp::now(),
                };
                // A failed write (a busy or full disk) is tried again with the same event ID, so it is kept once.
                let mut waits = [1, 5, 30].into_iter();
                while let Err(e) = outbox.publish_now(&event).await {
                    let Some(wait) = waits.next() else {
                        tracing::warn!(code = "redemption.storage_failed", error = %e, "what a redemption played not kept");
                        return;
                    };
                    tracing::warn!(code = "redemption.storage_failed", error = %e, "what a redemption played not kept yet");
                    tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                }
            });
        })
    };
    sounds.played().connect(report_played.clone());
    checkin.played().connect(report_played.clone());
    screen_tools.played().connect(report_played);
    let redemption = Arc::new(redemption::start(
        config.db.clone(),
        bus.clone(),
        modules.clone(),
        outbox.clone(),
        settle,
    ));
    let sessions = stream.clone();
    // Chat records share the activity module's record retention.
    let records = || -> activity::OtherRecords {
        vec![
            Arc::new(chat::ChatRecords),
            Arc::new(chat_filter::ChatFilterRecords),
        ]
    };
    let activity = Arc::new(activity::start(
        config.db.clone(),
        config.data_dir.clone(),
        move || sessions.session_after_pending(),
        records(),
    ));
    let activity_routes = activity::routes(config.db.clone(), config.data_dir.clone(), records());
    let chat_routes = chat::routes(config.db.clone(), chat.clone(), chat_roles.lookup())
        .merge(chat_log::routes(config.db.clone()));
    let launched_at = Timestamp::now();
    let stream_summary =
        stream_summary::routes(config.db.clone(), config.data_dir.clone(), launched_at);
    let broadcaster: Arc<dyn Fn() -> Option<String> + Send + Sync> = {
        let twitch = twitch.clone();
        // Never waits: a sign-in being written leaves the broadcaster in this once.
        // The user ID, not the login: records under a login from before a rename stay left out.
        Arc::new(move || Some(twitch.try_read().ok()?.token()?.user_id).filter(|id| !id.is_empty()))
    };
    let credits_routes = credits::routes(credits::CreditsState {
        pool: config.db.clone(),
        presenter: presenter.clone(),
        bus: bus.clone(),
        data_dir: config.data_dir.clone(),
        broadcaster: broadcaster.clone(),
        bot: bot_account.user.clone(),
    });
    let credits_files = credits::file_routes(config.data_dir.clone());
    let mic_config =
        mic_avatar::config::start(config.data_dir.clone(), bus.clone(), modules.clone());
    let mic_avatar_routes = mic_avatar::routes(&config.data_dir, mic_config.clone());
    let mic_avatar_files = mic_avatar::file_routes(&config.data_dir);
    let ranks = leaderboard::LeaderboardState {
        pool: config.db.clone(),
        checkin: checkin.clone(),
        launched_at,
        broadcaster,
        bot_login: {
            let dir = config.data_dir.clone();
            Arc::new(move || settings::load(&dir).bot_account.map(|b| b.login))
        },
        bot: bot_account.user.clone(),
    };
    leaderboard::start(ranks.clone(), bus.clone(), overlays.clone());
    let leaderboard_routes = leaderboard::routes(ranks);
    let feed = event_feed::routes(event_feed::FeedState {
        pool: config.db.clone(),
        launched_at,
        alerts: alerts.clone(),
        sounds: sounds.clone(),
        checkin: checkin.clone(),
        screen_tools: screen_tools.clone(),
    });
    let obs = obs::ObsLink::start(
        config.data_dir.clone(),
        config.port,
        config.obs_secrets,
        bus.clone(),
    );
    // 跳跳 reads its mic from OBS's volume meters.
    let mic_detection = mic_avatar::detect::start(
        config.data_dir.clone(),
        bus.clone(),
        modules.clone(),
        overlays.clone(),
        obs.states(),
        {
            use toolkit_core::streaming::StreamingSoftware as _;
            let obs = obs.clone();
            Arc::new(move || obs.input_meters())
        },
    );
    // Background music follows the scene on air: applied when OBS connects, stopped when it goes away.
    let (mut states, music_player) = (obs.states(), player.clone());
    tokio::spawn(async move {
        loop {
            let scene = states.borrow_and_update().scene.clone();
            music_player.scene_changed(scene);
            if states.changed().await.is_err() {
                return;
            }
        }
    });
    let templates = templates::Templates::start(&config.data_dir, bus.clone());
    // Once: the chat overlay's own text size (px, settings.json) becomes the overlays' text size (percent).
    tokio::spawn(merge_chat_text_size(
        config.data_dir.clone(),
        screen_tools.clone(),
        templates.clone(),
    ));
    let home_tiles = home_tiles::routes(config.data_dir.clone());
    let chat_dock = chat_dock::routes(config.data_dir.clone());
    let chat_window = chat_window::routes(
        config.data_dir.clone(),
        bus.clone(),
        config.chat_window_click_through.clone(),
    );
    let after_numbers = after_numbers::routes(config.data_dir.clone());
    let mixer = mixer::routes(config.data_dir.clone());
    let services_dir = config.data_dir.clone();
    let tab_bar = tab_bar::routes(config.data_dir.clone());
    let text_size = text_size::routes(config.data_dir.clone());
    let theme = theme::routes(config.data_dir.clone());
    let card_packs = card_packs::routes(config.data_dir.clone());
    let card_pack_files = card_packs::file_routes(config.data_dir.clone());
    let template_drafts = template_store::draft_routes(config.data_dir.clone());
    let updates = update::start(
        config.data_dir.clone(),
        config.app_version.clone(),
        http.clone(),
        config.latest_release_url,
    );
    let performance_routes = performance::routes(performance::start(obs.clone()));
    let diagnostics_state = diagnostics::DiagnosticsState {
        data_dir: config.data_dir.clone(),
        app_version: config.app_version.clone(),
        http: http.clone(),
        helix: config.twitch.helix.clone(),
        twitch: twitch.clone(),
        // Set below, once the admin state that follows EventSub exists.
        eventsub_up: Arc::new(|| false),
        obs: obs.states(),
        modules: modules.clone(),
    };
    let backup = backup::routes(backup::BackupState {
        db: config.db.clone(),
        data_dir: config.data_dir.clone(),
        app_version: config.app_version.clone(),
        restart: config.restart,
        lock: Default::default(),
        upload: Default::default(),
        free_space: backup::free_space,
    });
    let console_dir = config.data_dir.clone();
    let chat_window_items = chat_window::ChatWindowItems::start(bus.clone());
    let mode_chat = Arc::new(bot_ports::ModeChatSender {
        sender: bot_ports::HelixChatSender {
            twitch: twitch.clone(),
            bot: bot_account.auth.clone(),
            refused: bot_account.refused.clone(),
            helix: config.twitch.helix.clone(),
            http: http.clone(),
        },
        bot: chat_bot.clone(),
    });
    let admin = Arc::new(admin::AdminState::new(
        config.admin_token,
        config.data_dir,
        config.twitch_secrets,
        config.twitch,
        tls,
        http,
        twitch,
        chat.clone(),
        alerts,
        redemption.clone(),
        checkin.clone(),
        counters.clone(),
        sounds.clone(),
        screen_tools.clone(),
        stream,
        activity,
        viewers,
        outbox.clone(),
        modules.clone(),
        Arc::new(contests::Contests::new(bus.clone())),
        chat_bot.clone(),
        song_requests.clone(),
        clips.clone(),
        shoutouts.clone(),
        filter.clone(),
        config.db.clone(),
        chat_window_items,
        interactions.clone(),
        bot_account,
        config.hotkeys_changed.clone(),
    ));
    let song_rewards: modes::SongRewards = {
        let admin = admin.clone();
        Arc::new(move |paused| {
            let admin = admin.clone();
            Box::pin(async move { admin::rewards::pause_song_rewards(&admin, paused).await })
        })
    };
    let modes_state = modes::ModesState::new(
        services_dir.clone(),
        obs.clone(),
        player.clone(),
        modules.clone(),
        screen_tools.clone(),
        mode_chat,
        clips.clone(),
        song_rewards,
        bus.clone(),
    );
    let hotkeys = Arc::new(hotkeys::Hotkeys::new(
        services_dir.clone(),
        modules.clone(),
        hotkeys::Targets {
            obs: obs.clone(),
            modes: modes_state.clone(),
            player: player.clone(),
            sounds: sounds.clone(),
            counters: counters.clone(),
            admin: admin.clone(),
        },
        config.hotkeys_changed.clone(),
    ));
    let profiles = profiles::routes(profiles::ProfilesState {
        data_dir: services_dir.clone(),
        modules: modules.clone(),
        outbox: outbox.clone(),
        clips: clips.clone(),
        hotkeys: hotkeys.clone(),
    });
    let modes = modes::routes(modes_state);
    watch_warnings(&screen_tools, &overlays, &admin, obs.states(), &modules);
    admin::watch_bot_account(admin.clone());
    admin::publish_twitch_status(admin.clone(), bus.clone());
    admin::publish_checkin_outbox(admin.clone(), bus.clone());
    admin::publish_chat_pin(admin.clone(), bus.clone());
    let services = services::routes(services::ServicesState {
        data_dir: services_dir,
        admin: admin.clone(),
        obs: obs.clone(),
    });
    let eventsub_admin = admin.clone();
    let diagnostics_routes = diagnostics::routes(diagnostics::DiagnosticsState {
        eventsub_up: Arc::new(move || eventsub_admin.eventsub_up()),
        ..diagnostics_state
    });
    // The remote console listens on a port of its own, when switched on (docs/design/pairing.md), and offers only these
    // actions, each with its module's own handler.
    let console_actions = Router::new()
        .merge(queue::console_routes(
            presenter.clone(),
            bus.clone(),
            clips.clone(),
        ))
        .merge(obs::console_routes(obs.clone()))
        .merge(sound::console_routes(sounds.clone()))
        .merge(bgm::console_routes(player.clone()))
        .merge(counter::console_routes(counters.clone()))
        .merge(overlays::console_routes(screen_tools.clone()))
        .merge(admin::console_routes(admin.clone()));
    let console = console::Console::new(
        console_dir,
        config.port,
        config.console_default_port,
        config.extra_origins.clone(),
        bus.clone(),
        console_actions,
    );
    {
        let console = console.clone();
        tokio::spawn(async move { console.apply().await });
    }
    let protected = vec![
        overlay::admin_routes(overlays.clone()),
        source_settings::routes(obs.clone()),
        obs::routes(obs.clone()),
        vtuber_plus::routes(vtuber_plus),
        avatar::routes(interactions),
        redemption::routes(config.db.clone(), redemption.clone(), {
            let admin = admin.clone();
            Arc::new(move || {
                let admin = admin.clone();
                Box::pin(async move { admin.managed_rewards().await })
            })
        }),
        checkin::routes(config.db.clone(), checkin.clone()),
        sound::routes(sounds.clone()),
        clips::routes(clips),
        admin::viewer_list::routes(admin.clone()),
        admin::viewer_details::change_routes(config.db.clone(), bus.clone(), chat_roles.clone()),
        admin::viewer_groups::routes(config.db.clone(), bus.clone(), chat_roles.clone()),
        shoutout_suggestions::routes(shoutout_suggestions::SuggestionsState {
            pool: config.db.clone(),
            shoutouts: shoutouts.clone(),
        }),
        clips::shoutout_routes(shoutouts),
        credits_routes,
        mic_avatar_routes,
        mic_avatar::config::routes(mic_config),
        mic_avatar::detect::routes(mic_detection),
        bgm::routes(music.clone(), player, bus.clone()),
        counter::routes(counters),
        bot::routes(chat_bot),
        chat_filter::routes(filter),
        songs::routes(song_list),
        songs::request_routes(song_requests),
        overlays::routes(screen_tools.clone()),
        overlay_test_routes,
        home_tiles,
        hotkeys::routes(hotkeys.clone()),
        profiles,
        chat_dock,
        chat_window,
        after_numbers,
        mixer,
        modes,
        services,
        tab_bar,
        text_size,
        theme,
        card_packs,
        image_sizes::routes(),
        performance_routes,
        diagnostics_routes,
        leaderboard_routes,
        rehearsal::routes(rehearsal::RehearsalState {
            admin: admin.clone(),
            presenter: rehearsal_presenter,
            bus: bus.clone(),
            running: Default::default(),
        }),
        queue_routes,
        activity_routes,
        stream_summary,
        feed,
        alert_routes,
        chat_routes,
        chat_display,
        backup,
        update::routes(updates),
        templates::admin_routes(templates.clone()),
        console::admin_routes(console),
    ];
    let public = vec![
        Router::new().route("/api/health", get(|| async { "ok" })),
        Router::new()
            .route("/ws/overlay", get(overlay::ws))
            .with_state(overlay::OverlayState {
                bus: bus.clone(),
                connections: overlays.clone(),
            }),
        Router::new()
            .route("/ws/admin", get(overlay::admin_ws))
            .with_state(overlay::AdminSocketState {
                bus: bus.clone(),
                admin: admin.clone(),
                meters: {
                    use toolkit_core::streaming::StreamingSoftware as _;
                    let obs = obs.clone();
                    Arc::new(move || obs.input_meters())
                },
                connections: overlays,
            }),
        checkin::image_routes(checkin),
        sound::file_routes(sounds),
        bgm::file_routes(music),
        overlays::media_file_routes(screen_tools),
        credits_files,
        mic_avatar_files,
        card_pack_files,
        template_drafts,
        chat_badges,
        Router::new()
            .route("/templates/chat/{*path}", get(templates::serve))
            .route(
                "/templates/built-in/chat/{id}/{*path}",
                get(templates::serve_built_in),
            )
            .route("/templates/alerts/{*path}", get(templates::serve_alerts))
            .route(
                "/templates/built-in/alerts/{id}/{*path}",
                get(templates::serve_built_in_alerts),
            )
            .with_state(templates),
    ];
    Ok(Composed {
        guard: guard_state,
        csp,
        admin,
        protected,
        public,
        chat,
        hotkeys,
    })
}
