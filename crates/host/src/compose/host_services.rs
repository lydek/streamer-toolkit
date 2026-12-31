//! The Host's own services, the admin state and what is wired to it, and the routes of every module.

use super::*;

/// The mic avatar's settings, the leaderboard and the event feed.
fn start_boards(
    config: &HostConfig,
    shared: &Shared,
    features: &Features,
    routes: &mut Routes,
    launched_at: Timestamp,
    broadcaster: Broadcaster,
) {
    let Shared {
        bus,
        modules,
        overlays,
        sounds,
        ..
    } = shared;
    let Features {
        checkin,
        bot_account,
        screen_tools,
        ..
    } = features;
    let mic_config =
        mic_avatar::config::start(config.data_dir.clone(), bus.clone(), modules.clone());
    mic_avatar::remove_unused(&config.data_dir);
    routes
        .protected
        .push(mic_avatar::routes(&config.data_dir, mic_config.clone()));
    routes
        .protected
        .push(mic_avatar::config::routes(mic_config));
    routes
        .public
        .push(mic_avatar::file_routes(&config.data_dir));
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
    routes.protected.push(leaderboard::routes(ranks));
    routes
        .protected
        .push(event_feed::routes(event_feed::FeedState {
            pool: config.db.clone(),
            launched_at,
            alerts: shared.alerts.clone(),
            sounds: sounds.clone(),
            checkin: checkin.clone(),
            screen_tools: screen_tools.clone(),
        }));
}

/// The activity record and the pages that read the records.
pub(super) fn start_records(
    config: &HostConfig,
    shared: &Shared,
    features: &Features,
    routes: &mut Routes,
) -> Arc<activity::ActivityService> {
    let Shared {
        bus,
        stream,
        chat_roles,
        chat,
        presenter,
        twitch,
        ..
    } = shared;
    let Features { bot_account, .. } = features;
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
    routes.protected.push(activity::routes(
        config.db.clone(),
        config.data_dir.clone(),
        records(),
    ));
    routes.protected.push(
        chat::routes(config.db.clone(), chat.clone(), chat_roles.lookup())
            .merge(chat_log::routes(config.db.clone())),
    );
    let launched_at = Timestamp::now();
    routes.protected.push(stream_summary::routes(
        config.db.clone(),
        config.data_dir.clone(),
        launched_at,
    ));
    let broadcaster: Broadcaster = {
        let twitch = twitch.clone();
        // Never waits: a sign-in being written leaves the broadcaster in this once.
        // The user ID, not the login: records under a login from before a rename stay left out.
        Arc::new(move || Some(twitch.try_read().ok()?.token()?.user_id).filter(|id| !id.is_empty()))
    };
    routes
        .protected
        .push(credits::routes(credits::CreditsState {
            pool: config.db.clone(),
            presenter: presenter.clone(),
            bus: bus.clone(),
            data_dir: config.data_dir.clone(),
            broadcaster: broadcaster.clone(),
            bot: bot_account.user.clone(),
        }));
    routes
        .public
        .push(credits::file_routes(config.data_dir.clone()));
    start_boards(config, shared, features, routes, launched_at, broadcaster);
    activity
}

/// Starts OBS, the templates and the chat dock, chat window and theme routes, and the settings, update, performance and backup routes.
pub(super) fn start_obs(
    config: &HostConfig,
    shared: &Shared,
    routes: &mut Routes,
) -> Arc<obs::ObsLink> {
    let Shared {
        bus,
        modules,
        overlays,
        http,
        player,
        ..
    } = shared;
    let obs = obs::ObsLink::start(
        config.data_dir.clone(),
        config.port,
        config.obs_secrets.clone(),
        bus.clone(),
    );
    let pages = overlays.clone();
    obs::refresh_blank(obs.clone(), move |kind| pages.count(kind) > 0);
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
    routes
        .protected
        .push(mic_avatar::detect::routes(mic_detection));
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
    routes
        .protected
        .push(templates::admin_routes(templates.clone()));
    routes.public.push(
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
    );
    let data_dir = || config.data_dir.clone();
    routes.protected.extend([
        home_tiles::routes(data_dir()),
        chat_dock::routes(data_dir()),
        chat_window::routes(
            data_dir(),
            bus.clone(),
            config.chat_window_click_through.clone(),
        ),
        after_numbers::routes(data_dir()),
        mixer::routes(data_dir()),
        tab_bar::routes(data_dir()),
        text_size::routes(data_dir()),
        theme::routes(data_dir()),
        language::routes(data_dir()),
        card_packs::routes(data_dir()),
    ]);
    routes.public.push(card_packs::file_routes(data_dir()));
    routes.public.push(template_store::draft_routes(data_dir()));
    let updates = update::start(
        config.data_dir.clone(),
        config.app_version.clone(),
        http.clone(),
        config.latest_release_url.clone(),
    );
    routes.protected.push(update::routes(updates));
    routes
        .protected
        .push(performance::routes(performance::start(obs.clone())));
    routes.protected.push(backup::routes(backup::BackupState {
        data_dir: config.data_dir.clone(),
        app_version: config.app_version.clone(),
        restart: config.restart.clone(),
        lock: Default::default(),
        upload: Default::default(),
        free_space: backup::free_space,
    }));
    obs
}

/// The admin state every admin route, the hotkeys and the modes reach the modules through.
pub(super) fn start_admin(
    config: &HostConfig,
    shared: &Shared,
    features: &Features,
    services: &Services,
) -> Arc<admin::AdminState> {
    let chat_window_items = chat_window::ChatWindowItems::start(shared.bus.clone());
    Arc::new(admin::AdminState::new(
        config.admin_token.clone(),
        config.data_dir.clone(),
        config.twitch_secrets.clone(),
        config.twitch.clone(),
        shared.tls.clone(),
        shared.http.clone(),
        shared.twitch.clone(),
        shared.chat.clone(),
        shared.alerts.clone(),
        features.redemption.clone(),
        features.checkin.clone(),
        features.counters.clone(),
        shared.sounds.clone(),
        features.screen_tools.clone(),
        shared.stream.clone(),
        services.activity.clone(),
        features.viewers.clone(),
        features.outbox.clone(),
        shared.modules.clone(),
        Arc::new(contests::Contests::new(shared.bus.clone())),
        features.chat_bot.clone(),
        features.song_requests.clone(),
        features.clips.clone(),
        features.shoutouts.clone(),
        features.filter.clone(),
        config.db.clone(),
        chat_window_items,
        features.interactions.clone(),
        features.bot_account.clone(),
        config.hotkeys_changed.clone(),
    ))
}

/// Modes, shortcuts and profiles.
pub(super) fn start_modes(
    config: &HostConfig,
    shared: &Shared,
    features: &Features,
    services: &Services,
    admin: &Arc<admin::AdminState>,
    routes: &mut Routes,
) -> Arc<hotkeys::Hotkeys> {
    let Shared {
        bus,
        modules,
        sounds,
        http,
        twitch,
        player,
        ..
    } = shared;
    let Features {
        clips,
        counters,
        bot_account,
        chat_bot,
        screen_tools,
        outbox,
        ..
    } = features;
    let obs = &services.obs;
    let services_dir = config.data_dir.clone();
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
    routes
        .protected
        .push(profiles::routes(profiles::ProfilesState {
            data_dir: services_dir.clone(),
            modules: modules.clone(),
            outbox: outbox.clone(),
            clips: clips.clone(),
            hotkeys: hotkeys.clone(),
        }));
    routes.protected.push(modes::routes(modes_state));
    routes.protected.push(hotkeys::routes(hotkeys.clone()));
    hotkeys
}

/// The on-stream warnings, the status watchers, the services and diagnostics routes and the remote console.
pub(super) fn wire_status(
    config: &HostConfig,
    shared: &Shared,
    features: &Features,
    services: &Services,
    admin: &Arc<admin::AdminState>,
    routes: &mut Routes,
) {
    let Shared {
        bus,
        modules,
        overlays,
        presenter,
        sounds,
        http,
        twitch,
        player,
        ..
    } = shared;
    let Features {
        clips,
        counters,
        screen_tools,
        ..
    } = features;
    let obs = &services.obs;
    let services_dir = config.data_dir.clone();
    watch_warnings(screen_tools, overlays, admin, obs.states(), modules);
    admin::watch_bot_account(admin.clone());
    admin::publish_twitch_status(admin.clone(), bus.clone());
    admin::publish_checkin_outbox(admin.clone(), bus.clone());
    admin::publish_chat_pin(admin.clone(), bus.clone());
    routes
        .protected
        .push(services::routes(services::ServicesState {
            data_dir: services_dir,
            admin: admin.clone(),
            obs: obs.clone(),
        }));
    let eventsub_admin = admin.clone();
    routes
        .protected
        .push(diagnostics::routes(diagnostics::DiagnosticsState {
            data_dir: config.data_dir.clone(),
            app_version: config.app_version.clone(),
            http: http.clone(),
            helix: config.twitch.helix.clone(),
            twitch: twitch.clone(),
            eventsub_up: Arc::new(move || eventsub_admin.eventsub_up()),
            obs: obs.states(),
            modules: modules.clone(),
            port: config.port,
            overlays: overlays.clone(),
        }));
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
        config.data_dir.clone(),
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
    routes.protected.push(console::admin_routes(console));
}

/// What is left: each module's own admin routes.
pub(super) fn module_routes(
    config: &HostConfig,
    shared: &Shared,
    features: &Features,
    services: &Services,
    admin: &Arc<admin::AdminState>,
    routes: &mut Routes,
) {
    let Shared {
        bus,
        overlays,
        sounds,
        music,
        player,
        chat_roles,
        presenter,
        ..
    } = shared;
    let Features {
        clips,
        shoutouts,
        vtuber_plus,
        interactions,
        checkin,
        counters,
        song_list,
        chat_bot,
        filter,
        song_requests,
        screen_tools,
        redemption,
        ..
    } = features;
    let obs = &services.obs;
    routes.protected.extend([
        overlay::admin_routes(overlays.clone()),
        source_settings::routes(obs.clone()),
        obs::routes(obs.clone()),
        vtuber_plus::routes(vtuber_plus.clone()),
        avatar::routes(interactions.clone()),
        redemption::routes(config.db.clone(), redemption.clone(), {
            let admin = admin.clone();
            Arc::new(move || {
                let admin = admin.clone();
                Box::pin(async move { admin.managed_rewards().await })
            })
        }),
        checkin::routes(config.db.clone(), checkin.clone()),
        sound::routes(sounds.clone()),
        clips::routes(clips.clone()),
        admin::viewer_list::routes(admin.clone()),
        admin::viewer_details::change_routes(config.db.clone(), bus.clone(), chat_roles.clone()),
        admin::viewer_groups::routes(config.db.clone(), bus.clone(), chat_roles.clone()),
        shoutout_suggestions::routes(shoutout_suggestions::SuggestionsState {
            pool: config.db.clone(),
            shoutouts: shoutouts.clone(),
        }),
        clips::shoutout_routes(shoutouts.clone()),
        bgm::routes(music.clone(), player.clone(), bus.clone()),
        counter::routes(counters.clone()),
        bot::routes(chat_bot.clone()),
        chat_filter::routes(filter.clone()),
        songs::routes(song_list.clone()),
        songs::request_routes(song_requests.clone()),
        overlays::routes(screen_tools.clone()),
        image_sizes::routes(),
        rehearsal::routes(rehearsal::RehearsalState {
            admin: admin.clone(),
            presenter: presenter.clone(),
            bus: bus.clone(),
            running: Default::default(),
        }),
    ]);
}

/// Routes without the token: health, the sockets and the files the overlays read.
pub(super) fn public_routes(
    shared: &Shared,
    features: &Features,
    services: &Services,
    admin: &Arc<admin::AdminState>,
    routes: &mut Routes,
) {
    let obs = services.obs.clone();
    routes.public.extend([
        Router::new().route("/api/health", get(|| async { "ok" })),
        Router::new()
            .route("/ws/overlay", get(overlay::ws))
            .with_state(overlay::OverlayState {
                bus: shared.bus.clone(),
                connections: shared.overlays.clone(),
            }),
        Router::new()
            .route("/ws/admin", get(overlay::admin_ws))
            .with_state(overlay::AdminSocketState {
                bus: shared.bus.clone(),
                admin: admin.clone(),
                meters: {
                    use toolkit_core::streaming::StreamingSoftware as _;
                    Arc::new(move || obs.input_meters())
                },
                connections: shared.overlays.clone(),
            }),
        checkin::image_routes(features.checkin.clone()),
        sound::file_routes(shared.sounds.clone()),
        bgm::file_routes(shared.music.clone()),
        overlays::media_file_routes(features.screen_tools.clone()),
    ]);
}
