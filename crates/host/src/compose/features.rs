//! The modules that react to chat, redemptions and the stream.

use super::*;

/// What the channel's own services build on: viewers, clips, shoutouts, the avatar and check-ins.
struct Channel {
    viewers: Arc<viewers::ViewerService>,
    clips: Arc<clips::ClipsService>,
    shoutouts: Arc<clips::Shoutouts>,
    commands: Arc<toolkit_core::commands::CommandTable>,
    vtuber_plus: Arc<vtuber_plus::VtuberPlusLink>,
    interactions: Arc<avatar::Interactions>,
    checkin: Arc<checkin::CheckinService>,
}

/// The modules that talk in chat: counters, the song list, the chat bot and the chat filter.
struct Chatters {
    counters: Arc<counter::Counters>,
    song_list: Arc<songs::Songs>,
    bot_account: admin::BotAccountPorts,
    chat_bot: Arc<bot::BotService>,
    filter: Arc<chat_filter::ChatFilter>,
}

/// Song requests, what is shown on screen and the redemption record, which settle through Twitch.
struct Screen {
    song_requests: Arc<songs::Requests>,
    screen_tools: Arc<overlays::Overlays>,
    outbox: Arc<toolkit_core::outbox::Outbox>,
    played: TaskTracker,
    redemption: Arc<redemption::RedemptionService>,
}

/// Starts the channel services, the chat modules and the screen services, in the order they depend on each other.
pub(super) fn start_features(
    config: &HostConfig,
    shared: &Shared,
    routes: &mut Routes,
) -> Features {
    let channel = start_channel(config, shared, routes);
    let chatters = start_chatters(config, shared, &channel);
    let screen = start_screen(config, shared, &channel, &chatters);
    Features {
        viewers: channel.viewers,
        clips: channel.clips,
        shoutouts: channel.shoutouts,
        vtuber_plus: channel.vtuber_plus,
        interactions: channel.interactions,
        checkin: channel.checkin,
        counters: chatters.counters,
        song_list: chatters.song_list,
        bot_account: chatters.bot_account,
        chat_bot: chatters.chat_bot,
        filter: chatters.filter,
        song_requests: screen.song_requests,
        screen_tools: screen.screen_tools,
        outbox: screen.outbox,
        played: screen.played,
        redemption: screen.redemption,
    }
}

/// Viewers, clips, shoutouts, the chat commands, the avatar and check-ins.
fn start_channel(config: &HostConfig, shared: &Shared, routes: &mut Routes) -> Channel {
    let Shared {
        bus,
        modules,
        stream,
        presenter,
        sounds,
        http,
        twitch,
        ..
    } = shared;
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
    routes
        .protected
        .push(queue::routes(presenter.clone(), bus.clone(), clips.clone()));
    let (chat_display, chat_badges) = chat_display::routes(
        config.data_dir.clone(),
        config.db.clone(),
        config.twitch.helix.clone(),
        http.clone(),
        twitch.clone(),
    );
    routes.protected.push(chat_display);
    routes.public.push(chat_badges);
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
    Channel {
        viewers,
        clips,
        shoutouts,
        commands,
        vtuber_plus,
        interactions,
        checkin,
    }
}

/// Counters, the song list, the chat bot and the chat filter.
fn start_chatters(config: &HostConfig, shared: &Shared, channel: &Channel) -> Chatters {
    let Shared {
        bus,
        modules,
        stream,
        http,
        twitch,
        ..
    } = shared;
    let Channel { commands, .. } = channel;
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
        config.bot_secrets.clone(),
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
    Chatters {
        counters,
        song_list,
        bot_account,
        chat_bot,
        filter,
    }
}

/// Song requests from chat and redemptions: answered through the chat bot's queue, settled on Twitch.
fn start_song_requests(
    config: &HostConfig,
    shared: &Shared,
    channel: &Channel,
    chatters: &Chatters,
    settle: &redemption::Settle,
) -> Arc<songs::Requests> {
    let Shared { bus, modules, .. } = shared;
    let Channel {
        commands,
        interactions,
        ..
    } = channel;
    let Chatters {
        chat_bot,
        song_list,
        ..
    } = chatters;
    // Requests from chat answer through the chat bot's queue; song redemptions settle the same way.
    let replies = chat_bot.clone();
    let settle_song: songs::Settle = {
        let (settle, db, bus) = (settle.clone(), config.db.clone(), bus.clone());
        Arc::new(move |twitch_redemption_id, reward_id, fulfil| {
            let (db, bus, id) = (db.clone(), bus.clone(), twitch_redemption_id.clone());
            let done = settle(redemption::SettleRequest {
                twitch_redemption_id,
                reward_id,
                fulfil,
            });
            Box::pin(async move {
                match done.await {
                    redemption::SettleOutcome::Done => songs::Settled::Done,
                    redemption::SettleOutcome::Elsewhere(status) => {
                        redemption::settled_elsewhere(&db, &bus, &id, status).await;
                        songs::Settled::Done
                    }
                    // Not signed in, or without the permission: sent again once that is put right.
                    redemption::SettleOutcome::Refused(code)
                        if code
                            == integrations::twitch::auth::AuthError::SignInRequired
                                .to_string()
                            || code == "twitch.scope_required" =>
                    {
                        songs::Settled::Waiting(code)
                    }
                    redemption::SettleOutcome::Refused(code) => songs::Settled::Refused(code),
                    redemption::SettleOutcome::Failed(code) => songs::Settled::Failed(code),
                }
            })
        })
    };
    let song_requests = songs::start_requests(
        song_list,
        modules.clone(),
        commands.clone(),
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
    song_requests
}

/// Starts song requests, the overlays' data services and the redemption record.
fn start_screen(
    config: &HostConfig,
    shared: &Shared,
    channel: &Channel,
    chatters: &Chatters,
) -> Screen {
    let Shared {
        bus,
        modules,
        presenter,
        sounds,
        http,
        twitch,
        ..
    } = shared;
    let Channel { checkin, .. } = channel;
    let Chatters {
        counters, chat_bot, ..
    } = chatters;
    // Redemptions are settled on Twitch with the broadcaster's sign-in, like the admin page's buttons.
    let settle = admin::rewards::settler(config.twitch.helix.clone(), http.clone(), twitch.clone());
    let song_requests = start_song_requests(config, shared, channel, chatters, &settle);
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
    let mut subscriptions = checkin::subscriptions(config.db.clone(), checkin);
    subscriptions.extend(redemption::subscriptions(
        config.db.clone(),
        bus.clone(),
        settle.clone(),
    ));
    let outbox =
        toolkit_core::outbox::Outbox::new(config.db.clone(), modules.clone(), subscriptions);
    outbox.start();
    // What each Twitch redemption played, from the modules that showed it, goes to the redemption module.
    let writes = TaskTracker::new();
    let report_played: toolkit_core::presentation::ReportPlayed = {
        let (outbox, writes) = (outbox.clone(), writes.clone());
        Arc::new(move |played| {
            let outbox = outbox.clone();
            writes.spawn(async move {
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
    Screen {
        song_requests,
        screen_tools,
        outbox,
        played: writes,
        redemption,
    }
}
