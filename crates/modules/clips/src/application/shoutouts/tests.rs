use super::*;
use crate::application::tests::{FakeLookup, KNOWN};
use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};
use toolkit_core::modules::{self, Modules};

/// Knows the channel `twitch` only; its clips are `clips`, and the shoutout fails with `refuse` when set.
struct FakeTwitch {
    clips: Mutex<Vec<(Clip, u64)>>,
    refuse: Mutex<Option<String>>,
    calls: AtomicUsize,
    /// A stream session that starts while the shoutout is out: this session holder is set to this value.
    starts_meanwhile: Mutex<Option<(SessionHolder, String)>>,
}

/// The test's stream session now, shared with the service.
type SessionHolder = Arc<Mutex<Option<String>>>;

impl ShoutoutTwitch for FakeTwitch {
    fn channel<'a>(&'a self, login: &'a str) -> Answer<'a, Result<Option<Channel>, LookupError>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            Ok((login == "twitch").then(|| Channel {
                id: "12826".into(),
                login: "twitch".into(),
                display_name: "Twitch".into(),
            }))
        })
    }

    fn recent_clips<'a>(
        &'a self,
        _: &'a str,
        _: u32,
    ) -> Answer<'a, Result<Vec<(Clip, u64)>, LookupError>> {
        Box::pin(async move { Ok(self.clips.lock().unwrap().clone()) })
    }

    fn shoutout<'a>(&'a self, _: &'a str) -> Answer<'a, Result<(), String>> {
        Box::pin(async move {
            if let Some((session, next)) = self.starts_meanwhile.lock().unwrap().take() {
                *session.lock().unwrap() = Some(next);
            }
            match self.refuse.lock().unwrap().clone() {
                Some(code) => Err(code),
                None => Ok(()),
            }
        })
    }
}

#[derive(Default)]
struct MemoryRepo(
    Mutex<Vec<Shoutout>>,
    /// Writes fail.
    std::sync::atomic::AtomicBool,
);

impl ShoutoutRepository for Arc<MemoryRepo> {
    async fn insert(&self, s: &Shoutout) -> Result<(), RepositoryError> {
        if self.1.load(Ordering::SeqCst) {
            return Err(RepositoryError("disk full".into()));
        }
        self.0.lock().unwrap().push(s.clone());
        Ok(())
    }

    async fn list(&self, session: Option<&str>) -> Result<Vec<Shoutout>, RepositoryError> {
        let all = self.0.lock().unwrap();
        Ok(all
            .iter()
            .rev()
            .filter(|s| s.session.as_deref() == session)
            .cloned()
            .collect())
    }

    async fn get(&self, id: &str) -> Result<Option<Shoutout>, RepositoryError> {
        Ok(self.0.lock().unwrap().iter().find(|s| s.id == id).cloned())
    }

    async fn channels(&self, _limit: u32) -> Result<Vec<ShoutoutChannel>, RepositoryError> {
        unimplemented!("covered by the SQLite tests")
    }
}

fn clip(id: &str, secs: u64) -> Clip {
    Clip {
        id: id.into(),
        title: "F1 2017 E3 Gameplay!".into(),
        broadcaster_name: "Twitch".into(),
        broadcaster_id: "12826".into(),
        duration_ms: secs * 1000,
        labels: Vec::new(),
    }
}

struct Setup {
    service: Arc<ShoutoutService<Arc<MemoryRepo>>>,
    twitch: Arc<FakeTwitch>,
    clips: Arc<ClipsService>,
    session: Arc<Mutex<Option<String>>>,
    /// How many times the SO page was told the list changed.
    changed: Arc<AtomicUsize>,
    repo: Arc<MemoryRepo>,
    _tmp: tempfile::TempDir,
}

fn setup() -> Setup {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let clips = Arc::new(ClipsService::with_publisher(
        FakeLookup::new(None),
        Arc::new(Modules::load(dir.clone())),
        dir.clone(),
        |_| {},
    ));
    let twitch = Arc::new(FakeTwitch {
        clips: Mutex::new(vec![(clip("Unknown", 30), 5), (clip(KNOWN, 30), 50)]),
        refuse: Mutex::new(None),
        calls: AtomicUsize::new(0),
        starts_meanwhile: Mutex::new(None),
    });
    let changed = Arc::new(AtomicUsize::new(0));
    let count = changed.clone();
    let session = Arc::new(Mutex::new(Some("s1".to_owned())));
    let current = session.clone();
    let repo = Arc::new(MemoryRepo::default());
    let service = Arc::new(ShoutoutService::new(
        repo.clone(),
        twitch.clone(),
        clips.clone(),
        Box::new(move || {
            let s = current.lock().unwrap().clone();
            Box::pin(async move { s })
        }),
        dir,
        Box::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }),
    ));
    Setup {
        service,
        twitch,
        clips,
        session,
        changed,
        repo,
        _tmp: tmp,
    }
}

#[tokio::test(start_paused = true)]
async fn a_shoutout_queues_the_most_viewed_clip_and_is_kept_for_the_session() {
    let s = setup();
    let sent = s.service.send("@Twitch").await.unwrap();
    assert_eq!(sent.clip_error, None);
    let shoutout = sent.shoutout;
    assert_eq!(shoutout.channel.display_name, "Twitch");
    assert_eq!(shoutout.session.as_deref(), Some("s1"));
    assert_eq!(shoutout.shoutout_error, None);
    assert!(!shoutout.raid);
    assert_eq!(shoutout.clip.as_ref().unwrap().id, KNOWN);
    settle().await;
    let playing = s.clips.playback().clip.unwrap();
    assert_eq!(playing.id, KNOWN, "queued and playing");
    assert_eq!(s.service.list().await.unwrap(), vec![shoutout.clone()]);

    *s.session.lock().unwrap() = Some("s2".into());
    assert!(
        s.service.list().await.unwrap().is_empty(),
        "a new stream starts empty"
    );

    s.service.replay(&shoutout.id).await.unwrap();
    settle().await;
    assert_eq!(
        s.clips.list().len(),
        1,
        "queued again behind the playing one"
    );
    assert_eq!(
        s.service.list().await.unwrap().len(),
        0,
        "a replay is no new shoutout"
    );
}

#[tokio::test(start_paused = true)]
async fn a_shoutout_that_went_out_but_was_not_kept_is_no_failure() {
    let s = setup();
    s.repo.1.store(true, Ordering::SeqCst);
    let sent = s.service.send("twitch").await.unwrap();
    assert!(!sent.recorded);
    assert!(sent.shoutout.clip.is_some());
    // Nothing went out: asking again is safe.
    *s.twitch.refuse.lock().unwrap() = Some("shoutout.cooldown".into());
    *s.twitch.clips.lock().unwrap() = vec![];
    assert!(s.service.send("twitch").await.is_err());
}

#[tokio::test(start_paused = true)]
async fn a_refused_shoutout_still_plays_the_clip() {
    let s = setup();
    *s.twitch.refuse.lock().unwrap() = Some("shoutout.cooldown".into());
    let sent = s.service.send("twitch").await.unwrap();
    assert_eq!(
        sent.shoutout.shoutout_error.as_deref(),
        Some("shoutout.cooldown")
    );
    assert!(sent.shoutout.clip.is_some());
    settle().await;
    assert!(s.clips.playback().clip.is_some(), "playing");
}

#[tokio::test(start_paused = true)]
async fn no_fitting_clip_sends_the_shoutout_only() {
    let s = setup();
    *s.twitch.clips.lock().unwrap() = vec![(clip(KNOWN, 61), 50)];
    let sent = s.service.send("twitch").await.unwrap();
    assert_eq!((sent.shoutout.clip.clone(), sent.clip_error), (None, None));
    settle().await;
    assert!(s.clips.playback().clip.is_none(), "nothing queued");
    let replay = s.service.replay(&sent.shoutout.id).await;
    assert_eq!(replay.unwrap_err().to_string(), "shoutout.no_clip");
    let unknown = s.service.replay("nope").await;
    assert_eq!(unknown.unwrap_err().to_string(), "shoutout.not_found");

    // A clip Twitch no longer has is skipped for the shoutout alone.
    *s.twitch.clips.lock().unwrap() = vec![(clip("GoneClip", 30), 50)];
    let sent = s.service.send("twitch").await.unwrap();
    assert_eq!(sent.shoutout.clip, None);
    assert_eq!(sent.clip_error.as_deref(), Some("clip.not_found"));
}

#[tokio::test(start_paused = true)]
async fn bad_or_unknown_channels_send_and_keep_nothing() {
    let s = setup();
    let bad = s.service.send("not a login").await.unwrap_err();
    assert_eq!(bad.to_string(), "shoutout.invalid_channel");
    assert_eq!(s.twitch.calls.load(Ordering::SeqCst), 0, "not looked up");
    let unknown = s.service.send("nobody").await.unwrap_err();
    assert_eq!(unknown.to_string(), "shoutout.channel_not_found");
    assert!(s.service.list().await.unwrap().is_empty());
    settle().await;
    assert!(s.clips.playback().clip.is_none());
}

async fn settle() {
    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
}

#[tokio::test]
async fn the_clip_settings_are_checked() {
    let s = setup();
    assert_eq!(s.service.settings(), (60, 90));
    assert!(!s.service.auto_on_raid(), "off by default");
    for (secs, days) in [(4, 90), (61, 90), (60, 0), (60, 366)] {
        let e = s.service.set_settings(secs, days, true).unwrap_err();
        assert_eq!(e.to_string(), "shoutout.invalid_settings", "{secs} {days}");
    }
    s.service.set_settings(30, 7, true).unwrap();
    assert_eq!(s.service.settings(), (30, 7));
    assert!(s.service.auto_on_raid());
}

fn chat(text: &str, badges: Vec<toolkit_core::events::ChatBadge>) -> ChatMessage {
    ChatMessage {
        id: "m1".into(),
        broadcaster_id: "1".into(),
        user_id: "2".into(),
        user_login: "someone".into(),
        user_name: "Someone".into(),
        color: None,
        text: text.into(),
        fragments: Vec::new(),
        badges,
        highlighted: false,
        bits: 0,
        reply: None,
        twitch_badges: Vec::new(),
        shared_from: None,
        sent_at: "2026-11-30T12:00:00Z".into(),
    }
}

#[tokio::test(start_paused = true)]
async fn moderators_use_so_and_replay_from_chat_and_viewers_cannot() {
    use toolkit_core::events::{ChatBadge, SharedChannel};
    let s = setup();
    let so = |badges| chat("!so @twitch", badges);
    s.service.receive_chat(
        &so(vec![ChatBadge::Vip, ChatBadge::Subscriber]),
        Source::Twitch,
    );
    for source in [Source::Simulation, Source::Obs, Source::System] {
        s.service
            .receive_chat(&so(vec![ChatBadge::Moderator]), source);
    }
    let mut shared = so(vec![ChatBadge::Moderator]);
    shared.shared_from = Some(SharedChannel {
        user_id: "9".into(),
        login: "other".into(),
        name: "Other".into(),
    });
    s.service.receive_chat(&shared, Source::Twitch);
    settle().await;
    assert_eq!(
        s.twitch.calls.load(Ordering::SeqCst),
        0,
        "viewers, simulated and shared chat do nothing"
    );

    s.service.receive_chat(
        &chat("!so nobody", vec![ChatBadge::Moderator]),
        Source::Twitch,
    );
    settle().await;
    assert!(
        s.service.list().await.unwrap().is_empty(),
        "an unknown channel does nothing"
    );

    s.service
        .receive_chat(&so(vec![ChatBadge::Moderator]), Source::Twitch);
    settle().await;
    assert_eq!(s.service.list().await.unwrap().len(), 1);
    let first = s.clips.playback();
    assert_eq!(first.clip.as_ref().unwrap().id, KNOWN);

    // There is no stop or skip command: not even the broadcaster's changes the player.
    for text in ["!stop", "!skip"] {
        let mut broadcaster = chat(text, Vec::new());
        broadcaster.user_id = "1".into();
        s.service.receive_chat(&broadcaster, Source::Twitch);
        settle().await;
        assert_eq!(
            s.clips.playback().state,
            crate::application::State::Loading,
            "{text} does nothing"
        );
    }

    s.service
        .receive_chat(&chat("!replay", vec![ChatBadge::Moderator]), Source::Twitch);
    settle().await;
    let again = s.clips.playback();
    assert_eq!(again.state, crate::application::State::Loading);
    assert_ne!(
        again.session_id, first.session_id,
        "replayed in a new session"
    );
}

#[tokio::test(start_paused = true)]
async fn each_kept_shoutout_tells_the_page_even_without_a_clip() {
    let s = setup();
    s.twitch.clips.lock().unwrap().clear();
    let sent = s.service.send("twitch").await.unwrap();
    assert_eq!(sent.shoutout.clip, None);
    assert_eq!(s.changed.load(Ordering::SeqCst), 1);
    assert!(s.service.send("nobody").await.is_err());
    assert_eq!(
        s.changed.load(Ordering::SeqCst),
        1,
        "nothing kept, nothing said"
    );
}

#[tokio::test(start_paused = true)]
async fn a_shoutout_belongs_to_the_session_it_was_asked_in() {
    let s = setup();
    *s.twitch.starts_meanwhile.lock().unwrap() = Some((s.session.clone(), "s2".into()));
    let sent = s.service.send("twitch").await.unwrap();
    assert_eq!(sent.shoutout.session.as_deref(), Some("s1"));
    assert_eq!(
        s.session.lock().unwrap().as_deref(),
        Some("s2"),
        "a stream started meanwhile"
    );
}

#[tokio::test(start_paused = true)]
async fn a_chat_command_whose_name_another_command_had_first_stays_off() {
    use toolkit_core::{
        commands::{Allowed, CommandEntry, CommandTable},
        events::ChatBadge,
    };
    let s = setup();
    let table_tmp = tempfile::tempdir().unwrap();
    let dir = table_tmp.path().to_path_buf();
    settings::update(&dir, |st| {
        st.chat_commands.insert(
            "bot.custom.so".into(),
            CommandEntry {
                name: "SO".into(),
                allowed: Allowed::Everyone,
                module: modules::BOT.into(),
                label: None,
            },
        );
    })
    .unwrap();
    let table = CommandTable::load(dir, COMMANDS.to_vec());
    let service = Arc::new(
        Arc::into_inner(s.service)
            .unwrap()
            .without_clashing_commands(&table),
    );
    service.receive_chat(
        &chat("!so twitch", vec![ChatBadge::Moderator]),
        Source::Twitch,
    );
    settle().await;
    assert_eq!(
        s.twitch.calls.load(Ordering::SeqCst),
        0,
        "the bot's !so keeps it"
    );
    assert_eq!(service.off, vec!["clips.so"], "the others stay on");
}

fn alert(kind: AlertKind) -> Alert {
    Alert {
        id: "a1".into(),
        user_id: Some("12826".into()),
        user_login: Some("twitch".into()),
        user_name: Some("Twitch".into()),
        kind,
        occurred_at: "2026-11-30T12:00:00Z".into(),
    }
}

#[tokio::test(start_paused = true)]
async fn raids_get_a_shoutout_only_while_switched_on_and_never_simulated() {
    let s = setup();
    let raid = alert(AlertKind::Raid { viewers: 42 });
    s.service.receive_alert(&raid, Source::Twitch);
    settle().await;
    assert!(s.service.list().await.unwrap().is_empty(), "off by default");
    assert_eq!(s.twitch.calls.load(Ordering::SeqCst), 0);

    s.service.set_settings(60, 90, true).unwrap();
    s.service.receive_alert(&raid, Source::Simulation);
    s.service
        .receive_alert(&alert(AlertKind::Follow), Source::Twitch);
    settle().await;
    assert!(
        s.service.list().await.unwrap().is_empty(),
        "simulated raids and follows send nothing"
    );
    assert_eq!(s.twitch.calls.load(Ordering::SeqCst), 0);

    s.service.receive_alert(&raid, Source::Twitch);
    settle().await;
    let list = s.service.list().await.unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].raid);
    assert_eq!(list[0].clip.as_ref().unwrap().id, KNOWN);
    assert!(s.clips.playback().clip.is_some(), "the clip plays");

    s.clips
        .0
        .modules
        .set_enabled(modules::CLIPS, false)
        .unwrap();
    s.service.receive_alert(&raid, Source::Twitch);
    settle().await;
    assert_eq!(
        s.service.list().await.unwrap().len(),
        1,
        "nothing while the module is off"
    );
}
