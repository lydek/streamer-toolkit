use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Knows `KNOWN` (30 s long) only; `failure` overrides every answer from then on.
pub(crate) struct FakeLookup {
    failure: Mutex<Option<LookupError>>,
    pub(crate) calls: AtomicUsize,
    label_calls: AtomicUsize,
}

pub(crate) const KNOWN: &str = "CrispyJollyGullHassaanChop-nPlLKGxGRcBj37e4";
/// From a channel with a content classification label.
pub(crate) const LABELED: &str = "LabeledChannelClip";
const LABELED_CHANNEL: &str = "999";

impl FakeLookup {
    pub(crate) fn new(failure: Option<LookupError>) -> Arc<Self> {
        Arc::new(Self {
            failure: Mutex::new(failure),
            calls: AtomicUsize::new(0),
            label_calls: AtomicUsize::new(0),
        })
    }

    fn fail(&self, e: LookupError) {
        *self.failure.lock().unwrap() = Some(e);
    }
}

impl ClipLookup for FakeLookup {
    fn clip<'a>(
        &'a self,
        id: &'a ClipId,
    ) -> Pin<Box<dyn Future<Output = Result<Clip, LookupError>> + Send + 'a>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            // Gives way once, like a real request, so concurrent adds interleave in tests.
            tokio::task::yield_now().await;
            if let Some(e) = self.failure.lock().unwrap().clone() {
                return Err(e);
            }
            if id.as_str() != KNOWN && id.as_str() != LABELED {
                return Err(LookupError::NotFound);
            }
            Ok(Clip {
                id: id.as_str().into(),
                title: "F1 2017 E3 Gameplay!".into(),
                broadcaster_name: "Twitch".into(),
                broadcaster_id: match id.as_str() {
                    LABELED => LABELED_CHANNEL.into(),
                    _ => "12826".into(),
                },
                duration_ms: 30_000,
                labels: Vec::new(),
            })
        })
    }

    fn labels<'a>(
        &'a self,
        broadcaster_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, LookupError>> + Send + 'a>> {
        self.label_calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            Ok(match broadcaster_id {
                LABELED_CHANNEL => vec!["Gambling".into()],
                _ => Vec::new(),
            })
        })
    }
}

/// A service whose published states are recorded, and the data folder it needs for as long as the test holds it.
fn service(
    lookup: Arc<FakeLookup>,
) -> (ClipsService, Arc<Mutex<Vec<Playback>>>, tempfile::TempDir) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let published = Arc::new(Mutex::new(Vec::new()));
    let record = published.clone();
    let service = ClipsService::with_publisher(
        lookup,
        Arc::new(Modules::load(dir.clone())),
        dir,
        move |p| record.lock().unwrap().push(p.clone()),
    );
    (service, published, tmp)
}

/// Lets the player task catch up, `ms` of paused time later.
async fn after(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

fn session(service: &ClipsService) -> String {
    service.playback().session_id.unwrap()
}

#[tokio::test(start_paused = true)]
async fn adds_look_the_clip_up_and_queue_it_in_order() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.stop(); // a stop while idle changes nothing
    let first = service
        .add(&format!("https://clips.twitch.tv/{KNOWN}"))
        .await
        .unwrap();
    assert_eq!(first.clip.duration_ms, 30_000);
    let second = service.add(KNOWN).await.unwrap();
    assert_ne!(
        first.entry, second.entry,
        "the same clip twice is two entries"
    );
    after(1).await;
    assert_eq!(
        service.list(),
        vec![second],
        "the first one started playing"
    );
}

#[tokio::test(start_paused = true)]
async fn refused_adds_leave_the_queue_alone() {
    let lookup = FakeLookup::new(None);
    let (service, _, _tmp) = service(lookup.clone());
    assert_eq!(
        service.add("https://example.com/x").await,
        Err(ClipError::InvalidInput)
    );
    assert_eq!(
        lookup.calls.load(Ordering::SeqCst),
        0,
        "invalid input is not looked up"
    );
    assert_eq!(service.add("GoneClip").await, Err(ClipError::NotFound));

    let twitch = LookupError::Twitch {
        status: 409,
        code: "twitch.sign_in_required".into(),
    };
    let (signed_out, _, _tmp) = self::service(FakeLookup::new(Some(twitch)));
    let e = signed_out.add(KNOWN).await.unwrap_err();
    assert_eq!(e.to_string(), "twitch.sign_in_required");
    after(1).await;
    assert!(service.list().is_empty() && signed_out.list().is_empty());
    assert_eq!(service.playback().state, State::Idle);
}

#[tokio::test(start_paused = true)]
async fn the_queue_holds_at_most_50() {
    let lookup = FakeLookup::new(None);
    let (service, _, _tmp) = service(lookup.clone());
    service.add(KNOWN).await.unwrap(); // starts playing and leaves the queue
    after(1).await;
    for _ in 0..QUEUE_MAX {
        service.add(KNOWN).await.unwrap();
    }
    let calls = lookup.calls.load(Ordering::SeqCst);
    assert_eq!(service.add(KNOWN).await, Err(ClipError::QueueFull));
    assert_eq!(
        lookup.calls.load(Ordering::SeqCst),
        calls,
        "a full queue skips the lookup"
    );
    assert_eq!(service.list().len(), QUEUE_MAX);
}

#[tokio::test(start_paused = true)]
async fn concurrent_adds_never_pass_the_cap() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.add(KNOWN).await.unwrap(); // starts playing and leaves the queue
    after(1).await;
    for _ in 0..QUEUE_MAX - 1 {
        service.add(KNOWN).await.unwrap();
    }
    // Both pass the check before the lookup; only the check at insert stops the second.
    let (a, b) = tokio::join!(service.add(KNOWN), service.add(KNOWN));
    assert_eq!(
        [a.is_ok(), b.is_ok()].iter().filter(|ok| **ok).count(),
        1,
        "{a:?} {b:?}"
    );
    assert!(
        [a, b]
            .iter()
            .any(|r| r.as_ref().err() == Some(&ClipError::QueueFull))
    );
    assert_eq!(service.list().len(), QUEUE_MAX);
}

#[tokio::test(start_paused = true)]
async fn remove_and_clear_leave_the_playing_clip_alone() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.add(KNOWN).await.unwrap();
    after(1).await;
    let a = service.add(KNOWN).await.unwrap();
    let b = service.add(KNOWN).await.unwrap();
    service.remove("not-queued");
    service.remove(&a.entry);
    assert_eq!(service.list(), vec![b]);
    service.clear();
    after(1).await;
    assert!(service.list().is_empty());
    assert_eq!(service.playback().state, State::Loading);
}

#[tokio::test(start_paused = true)]
async fn clips_switch_after_load_duration_and_buffer() {
    let (service, published, _tmp) = service(FakeLookup::new(None));
    assert_eq!(
        published.lock().unwrap()[0].state,
        State::Idle,
        "published at start"
    );
    service.add(KNOWN).await.unwrap();
    service.add(KNOWN).await.unwrap();
    after(1).await;
    let first = service.playback();
    assert_eq!(first.state, State::Loading);
    assert_eq!(first.clip.as_ref().unwrap().id, KNOWN);
    assert_eq!(first.elapsed_ms, None);

    after(3_000).await; // load allowance
    assert_eq!(service.playback().state, State::EstimatedPlaying);
    after(10_000).await;
    let elapsed = service.playback().elapsed_ms.unwrap();
    assert!((9_990..=10_010).contains(&elapsed), "{elapsed}");

    after(20_000).await; // the 30 s duration is over
    let transitioning = service.playback();
    assert_eq!(transitioning.state, State::Transitioning);
    assert_eq!(transitioning.elapsed_ms, Some(30_000));
    after(2_000).await; // default buffer
    let second = service.playback();
    assert_eq!(second.state, State::Loading);
    assert_ne!(
        second.session_id, first.session_id,
        "every play has a new session"
    );

    after(35_000).await;
    let idle = service.playback();
    assert_eq!((idle.state, idle.clip), (State::Idle, None));
    assert_eq!(
        idle.session_id, second.session_id,
        "idle keeps the last session"
    );
    let states: Vec<State> = published.lock().unwrap().iter().map(|p| p.state).collect();
    use State::*;
    assert_eq!(
        states,
        [
            Idle,
            Loading,
            EstimatedPlaying,
            Transitioning,
            Loading,
            EstimatedPlaying,
            Transitioning,
            Idle
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn replay_after_idle_plays_the_last_clip_again() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.add(KNOWN).await.unwrap();
    after(1).await;
    after(40_000).await;
    let idle = service.playback();
    assert_eq!(idle.state, State::Idle);

    service.replay(idle.session_id.as_deref().unwrap());
    after(1).await;
    let again = service.playback();
    assert_eq!(again.state, State::Loading);
    assert!(again.clip.is_some());
    assert_ne!(again.session_id, idle.session_id);
}

#[tokio::test(start_paused = true)]
async fn the_buffer_setting_is_checked_and_used() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    assert_eq!(service.buffer_secs(), 2);
    assert_eq!(
        service.set_settings(31, true),
        Err(ClipError::InvalidBuffer)
    );
    service.set_settings(0, true).unwrap();
    assert_eq!(service.buffer_secs(), 0);
    service.add(KNOWN).await.unwrap();
    after(33_001).await;
    assert_eq!(
        service.playback().state,
        State::Idle,
        "no buffer after the clip"
    );
}

#[tokio::test(start_paused = true)]
async fn labeled_channels_are_refused_unless_allowed() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.stop(); // keep the queue still: nothing is playing yet
    assert!(service.skip_labeled(), "on by default");
    assert_eq!(service.add(LABELED).await, Err(ClipError::ContentLabels));
    assert!(service.list().is_empty());
    service.add(KNOWN).await.unwrap();

    service.set_settings(2, false).unwrap();
    assert!(!service.skip_labeled());
    let entry = service.add(LABELED).await.unwrap();
    assert_eq!(entry.clip.labels, ["Gambling"]);
}

#[tokio::test(start_paused = true)]
async fn starting_a_clip_looks_up_the_clip_only() {
    let lookup = FakeLookup::new(None);
    let (service, _, _tmp) = service(lookup.clone());
    service.add(KNOWN).await.unwrap();
    after(3_001).await;
    assert_eq!(service.playback().state, State::EstimatedPlaying);
    // Adding asked for the clip and its labels; starting it asked for the clip again, not the labels.
    assert_eq!(lookup.calls.load(Ordering::SeqCst), 2);
    assert_eq!(lookup.label_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_stale_skip_does_nothing_so_a_double_click_skips_once() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    for _ in 0..3 {
        service.add(KNOWN).await.unwrap();
    }
    after(1).await;
    let first = session(&service);
    service.skip(&first);
    service.skip(&first);
    after(1).await;
    assert_eq!(
        service.list().len(),
        1,
        "skipped once: the second clip plays, one waits"
    );
    assert_ne!(session(&service), first);
}

#[tokio::test(start_paused = true)]
async fn skip_plays_the_next_clip_and_the_player_idles_when_none_is_left() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    for _ in 0..3 {
        service.add(KNOWN).await.unwrap();
    }
    after(1).await;
    for waiting in [1, 0] {
        service.skip(&session(&service));
        after(1).await;
        assert_eq!(service.playback().state, State::Loading);
        assert_eq!(service.list().len(), waiting);
    }

    // The last clip: skipping it leaves nothing playing, and the next one added starts at once.
    service.skip(&session(&service));
    after(1).await;
    assert_eq!(service.playback().state, State::Idle);
    service.add(KNOWN).await.unwrap();
    after(1).await;
    assert_eq!(service.playback().state, State::Loading);
}

#[tokio::test(start_paused = true)]
async fn skip_advances_again_after_a_stop_and_a_play() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    for _ in 0..3 {
        service.add(KNOWN).await.unwrap();
    }
    after(1).await;
    // The emergency stop (or a mode pause) keeps the queue and does not advance by itself, skip included.
    service.stop();
    after(1).await;
    service.skip(&session(&service));
    after(1).await;
    assert_eq!(service.playback().state, State::Stopped);
    assert_eq!(service.list().len(), 2);

    service.play();
    after(1).await;
    assert_eq!(service.playback().state, State::Loading);
    assert_eq!(service.list().len(), 1);
    service.skip(&session(&service));
    after(1).await;
    assert_eq!(service.playback().state, State::Loading);
    assert_eq!(service.list().len(), 0, "skip played the last waiting clip");
}

#[tokio::test(start_paused = true)]
async fn an_old_deadline_never_restarts_a_stopped_or_replayed_clip() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.add(KNOWN).await.unwrap();
    service.add(KNOWN).await.unwrap();
    after(5_000).await;
    service.stop();
    after(1).await;
    let stopped = service.playback();
    assert_eq!(stopped.state, State::Stopped);
    assert!(stopped.clip.is_some(), "the stopped clip stays for replay");
    after(60_000).await;
    assert_eq!(
        service.playback().state,
        State::Stopped,
        "the old deadline passed"
    );
    assert_eq!(service.list().len(), 1);

    let old = stopped.session_id.unwrap();
    service.replay(&old);
    after(1).await;
    let replayed = service.playback();
    assert_eq!(replayed.state, State::Loading);
    assert_ne!(replayed.session_id.as_deref(), Some(old.as_str()));
    assert_eq!(
        service.list().len(),
        1,
        "replay does not take from the queue"
    );
    service.replay(&old); // stale
    after(4_000).await;
    assert_eq!(service.playback().session_id, replayed.session_id);
    assert_eq!(service.playback().state, State::EstimatedPlaying);

    service.stop();
    service.play();
    after(1).await;
    assert_eq!(
        service.playback().state,
        State::Loading,
        "play takes the next one"
    );
    assert!(service.list().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_deleted_clip_errors_and_the_queue_moves_on() {
    let lookup = FakeLookup::new(None);
    let (service, _, _tmp) = service(lookup.clone());
    service.add(KNOWN).await.unwrap();
    service.add(KNOWN).await.unwrap();
    after(1).await;
    lookup.fail(LookupError::NotFound); // deleted after it was queued
    service.skip(&session(&service));
    after(1).await;
    assert_eq!(service.playback().state, State::Error);
    after(2_000).await;
    assert_eq!(
        service.playback().state,
        State::Idle,
        "moved on after a pause"
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_lookup_plays_the_queued_data() {
    let lookup = FakeLookup::new(None);
    let (service, _, _tmp) = service(lookup.clone());
    service.add(KNOWN).await.unwrap();
    service.add(KNOWN).await.unwrap();
    after(1).await;
    lookup.fail(LookupError::Twitch {
        status: 409,
        code: "twitch.sign_in_required".into(),
    });
    service.skip(&session(&service));
    after(3_001).await;
    let p = service.playback();
    assert_eq!(p.state, State::EstimatedPlaying);
    assert_eq!(p.clip.unwrap().duration_ms, 30_000);
}

#[tokio::test(start_paused = true)]
async fn a_disabled_module_stops_and_starts_nothing() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.add(KNOWN).await.unwrap();
    service.add(KNOWN).await.unwrap();
    after(5_000).await;
    service
        .0
        .modules
        .set_enabled(modules::CLIPS, false)
        .unwrap();
    service.stop(); // what the host does when the module is turned off
    after(1).await;
    assert_eq!(service.playback().state, State::Stopped);
    service.play();
    service.replay(&session(&service));
    after(60_000).await;
    assert_eq!(service.playback().state, State::Stopped);
    assert_eq!(service.list().len(), 1, "the queue is kept");

    service.0.modules.set_enabled(modules::CLIPS, true).unwrap();
    after(1).await;
    assert_eq!(
        service.playback().state,
        State::Stopped,
        "enabling starts nothing"
    );
}

#[tokio::test(start_paused = true)]
async fn a_hold_stops_the_clip_and_queues_until_released() {
    let (service, published, tmp) = service(FakeLookup::new(None));
    service.add(KNOWN).await.unwrap();
    after(1).await;
    service.hold().unwrap();
    after(1).await;
    assert_eq!(service.playback().state, State::Stopped);
    service.add(KNOWN).await.unwrap();
    after(1).await;
    assert_eq!(service.list().len(), 1, "queued, not played");
    assert!(settings::load(tmp.path()).clips.held, "a restart keeps it");

    // Released: the queued one plays.
    service.resume().unwrap();
    after(1).await;
    assert!(!service.held() && service.list().is_empty());
    assert_eq!(service.playback().state, State::Loading);

    // With nothing queued, releasing goes back to idle and later clips start by themselves.
    service.hold().unwrap();
    after(1).await;
    service.resume().unwrap();
    after(1).await;
    assert_eq!(service.playback().state, State::Idle);
    service.add(KNOWN).await.unwrap();
    after(1).await;
    assert_eq!(service.playback().state, State::Loading);

    // Holding and releasing always publish a state, the pages re-read on it.
    service.skip(&session(&service));
    after(1).await;
    let states = published.lock().unwrap().len();
    service.hold().unwrap();
    after(1).await;
    service.play();
    after(1).await;
    assert_eq!(published.lock().unwrap().len(), states + 2);
    assert!(
        !service.held(),
        "a play releases it, even with nothing queued"
    );
}

#[tokio::test(start_paused = true)]
async fn a_manual_replay_or_stop_ends_the_hold_and_a_user_stop_is_never_held() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.add(KNOWN).await.unwrap();
    after(1).await;
    service.hold().unwrap();
    after(1).await;
    service.replay(&session(&service));
    after(1).await;
    assert!(!service.held());
    assert_eq!(service.playback().state, State::Loading);

    // A stop turns the hold into a plain stop, which holding again leaves alone; 恢復 resumes it.
    service.hold().unwrap();
    after(1).await;
    service.stop();
    after(1).await;
    assert!(!service.held());
    service.add(KNOWN).await.unwrap();
    after(1).await;
    service.hold().unwrap();
    after(1).await;
    assert!(!service.held());
    assert_eq!(service.playback().state, State::Stopped);
    service.resume().unwrap();
    after(1).await;
    assert_eq!(service.playback().state, State::Loading);
}

#[tokio::test(start_paused = true)]
async fn the_stop_sent_when_the_feature_is_turned_off_keeps_the_hold() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.hold().unwrap();
    after(1).await;
    service
        .0
        .modules
        .set_enabled(modules::CLIPS, false)
        .unwrap();
    service.turned_off();
    after(1).await;
    assert!(service.held());
    // An emergency stop while it is off is still a stop.
    service.stop();
    after(1).await;
    assert!(!service.held());
}

#[tokio::test(start_paused = true)]
async fn a_hold_right_after_a_release_holds() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.add(KNOWN).await.unwrap();
    after(1).await;
    service.stop();
    after(1).await;
    // Both before the player task runs: its stopped state is not yet the released one.
    service.resume().unwrap();
    service.hold().unwrap();
    after(1).await;
    assert!(service.held());
}

#[tokio::test(start_paused = true)]
async fn a_hold_released_before_the_player_got_it_stops_nothing() {
    let (service, _, _tmp) = service(FakeLookup::new(None));
    service.add(KNOWN).await.unwrap();
    after(1).await;
    let playing = service.playback().state;
    // A manual replay handled between `hold` writing the flag and sending its command.
    service.0.send(Command::Hold);
    after(1).await;
    assert_eq!(service.playback().state, playing);
}

#[tokio::test(start_paused = true)]
async fn a_clip_queued_during_a_hold_is_published() {
    let (service, published, _tmp) = service(FakeLookup::new(None));
    service.hold().unwrap();
    after(1).await;
    let before = published.lock().unwrap().len();
    service.add(KNOWN).await.unwrap();
    after(1).await;
    assert_eq!(published.lock().unwrap().len(), before + 1);
}
