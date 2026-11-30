use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Knows `KNOWN` (30 s long) only; `failure` overrides every answer from then on. Video files are looked up
/// in `video_delay` of paused time and fail with `video_failure` when set.
pub(crate) struct FakeLookup {
    failure: Mutex<Option<LookupError>>,
    video_failure: Mutex<Option<LookupError>>,
    video_delay: Mutex<Duration>,
    pub(crate) calls: AtomicUsize,
    label_calls: AtomicUsize,
    video_calls: AtomicUsize,
}

pub(crate) const VIDEO_URL: &str =
    "https://d1ndex63qxojbr.cloudfront.net/nauth/a/index.mp4?sig=1&token=t";

pub(crate) const KNOWN: &str = "CrispyJollyGullHassaanChop-nPlLKGxGRcBj37e4";
/// From a channel with a content classification label.
pub(crate) const LABELED: &str = "LabeledChannelClip";
const LABELED_CHANNEL: &str = "999";

impl FakeLookup {
    pub(crate) fn new(failure: Option<LookupError>) -> Arc<Self> {
        Arc::new(Self {
            failure: Mutex::new(failure),
            video_failure: Mutex::new(None),
            video_delay: Mutex::new(Duration::ZERO),
            calls: AtomicUsize::new(0),
            label_calls: AtomicUsize::new(0),
            video_calls: AtomicUsize::new(0),
        })
    }

    fn fail(&self, e: LookupError) {
        *self.failure.lock().unwrap() = Some(e);
    }

    fn fail_video(&self, e: LookupError) {
        *self.video_failure.lock().unwrap() = Some(e);
    }

    fn delay_video(&self, ms: u64) {
        *self.video_delay.lock().unwrap() = Duration::from_millis(ms);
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

    fn video_url<'a>(
        &'a self,
        _id: &'a ClipId,
    ) -> Pin<Box<dyn Future<Output = Result<String, LookupError>> + Send + 'a>> {
        self.video_calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            let delay = *self.video_delay.lock().unwrap();
            tokio::time::sleep(delay).await;
            match self.video_failure.lock().unwrap().clone() {
                Some(e) => Err(e),
                None => Ok(VIDEO_URL.into()),
            }
        })
    }
}

pub(crate) fn data_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("st-clips-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// A service whose published states are recorded.
fn service(name: &str, lookup: Arc<FakeLookup>) -> (ClipsService, Arc<Mutex<Vec<Playback>>>) {
    let dir = data_dir(name);
    let published = Arc::new(Mutex::new(Vec::new()));
    let record = published.clone();
    let service = ClipsService::with_publisher(
        lookup,
        Arc::new(Modules::load(dir.clone())),
        dir,
        move |p| record.lock().unwrap().push(p.clone()),
    );
    (service, published)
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
    let (service, _) = service("order", FakeLookup::new(None));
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
    let (service, _) = service("refused", lookup.clone());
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
    let (signed_out, _) = self::service("refused-out", FakeLookup::new(Some(twitch)));
    let e = signed_out.add(KNOWN).await.unwrap_err();
    assert_eq!(e.to_string(), "twitch.sign_in_required");
    after(1).await;
    assert!(service.list().is_empty() && signed_out.list().is_empty());
    assert_eq!(service.playback().state, State::Idle);
}

#[tokio::test(start_paused = true)]
async fn the_queue_holds_at_most_50() {
    let lookup = FakeLookup::new(None);
    let (service, _) = service("cap", lookup.clone());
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
    let (service, _) = service("concurrent", FakeLookup::new(None));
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
    let (service, _) = service("remove", FakeLookup::new(None));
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
    let (service, published) = service("timeline", FakeLookup::new(None));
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
        // Each `Loading` is published again once the video file is found.
        [
            Idle,
            Loading,
            Loading,
            EstimatedPlaying,
            Transitioning,
            Loading,
            Loading,
            EstimatedPlaying,
            Transitioning,
            Idle
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn replay_after_idle_plays_the_last_clip_again() {
    let (service, _) = service("replay-idle", FakeLookup::new(None));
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
    let (service, _) = service("buffer", FakeLookup::new(None));
    assert_eq!(service.buffer_secs(), 2);
    assert_eq!(
        service.set_settings(31, true, true),
        Err(ClipError::InvalidBuffer)
    );
    service.set_settings(0, true, true).unwrap();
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
    let (service, _) = service("labels", FakeLookup::new(None));
    service.stop(); // keep the queue still: nothing is playing yet
    assert!(service.skip_labeled(), "on by default");
    assert!(service.video_mode(), "on by default");
    let video = service.add(LABELED).await.unwrap();
    assert_eq!(
        video.clip.labels,
        ["Gambling"],
        "video mode plays without the warning"
    );

    service.set_settings(2, true, false).unwrap();
    assert!(!service.video_mode());
    after(1).await; // the first clip started and left the queue
    let queued = service.list();
    assert_eq!(service.add(LABELED).await, Err(ClipError::ContentLabels));
    assert_eq!(service.list(), queued);
    service.add(KNOWN).await.unwrap();

    service.set_settings(2, false, false).unwrap();
    assert!(!service.skip_labeled());
    let entry = service.add(LABELED).await.unwrap();
    assert_eq!(entry.clip.labels, ["Gambling"]);
}

#[tokio::test(start_paused = true)]
async fn starting_a_clip_looks_up_the_clip_only() {
    let lookup = FakeLookup::new(None);
    let (service, _) = service("start-lookup", lookup.clone());
    service.add(KNOWN).await.unwrap();
    after(3_001).await;
    assert_eq!(service.playback().state, State::EstimatedPlaying);
    // Adding asked for the clip and its labels; starting it asked for the clip again and its video, not the labels.
    assert_eq!(lookup.calls.load(Ordering::SeqCst), 2);
    assert_eq!(lookup.label_calls.load(Ordering::SeqCst), 1);
    assert_eq!(lookup.video_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn video_mode_publishes_the_video_url_or_falls_back_to_the_embed() {
    let lookup = FakeLookup::new(None);
    let (service, published) = service("video", lookup.clone());
    service.add(KNOWN).await.unwrap();
    service.add(KNOWN).await.unwrap();
    after(1).await;
    let media: Vec<Media> = published.lock().unwrap()[1..]
        .iter()
        .map(|p| p.media.clone())
        .collect();
    assert_eq!(
        media,
        [Media::Resolving, Media::Video(VIDEO_URL.into())],
        "the overlay waits for the lookup"
    );
    assert_eq!(service.playback().state, State::Loading);

    lookup.fail_video(LookupError::Twitch {
        status: 502,
        code: "twitch.invalid_response".into(),
    });
    service.skip(&session(&service));
    after(1).await;
    assert_eq!(
        service.playback().media,
        Media::Embed,
        "a failure plays the embed"
    );
    after(3_000).await;
    assert_eq!(service.playback().state, State::EstimatedPlaying);
}

#[tokio::test(start_paused = true)]
async fn a_labelled_clip_whose_video_cannot_be_found_is_skipped_while_skipping_is_on() {
    let lookup = FakeLookup::new(None);
    let (service, _) = service("video-labeled", lookup.clone());
    lookup.fail_video(LookupError::Twitch {
        status: 502,
        code: "twitch.invalid_response".into(),
    });
    service.add(LABELED).await.unwrap();
    service.add(KNOWN).await.unwrap();
    after(1).await;
    let playing = service.playback();
    assert_eq!(
        playing.clip.unwrap().id,
        KNOWN,
        "the labelled one is skipped"
    );
    assert_eq!(playing.media, Media::Embed);

    service.set_settings(2, false, true).unwrap();
    service.add(LABELED).await.unwrap();
    service.skip(&session(&service));
    after(1).await;
    assert_eq!(
        service.playback().clip.unwrap().labels,
        ["Gambling"],
        "with skipping off it plays through the embed"
    );
}

#[tokio::test(start_paused = true)]
async fn a_slow_video_lookup_holds_the_clock() {
    let lookup = FakeLookup::new(None);
    lookup.delay_video(5_000);
    let (service, _) = service("video-slow", lookup.clone());
    service.add(KNOWN).await.unwrap();
    after(4_000).await;
    let p = service.playback();
    assert_eq!((p.state, p.media), (State::Loading, Media::Resolving));
    after(1_001).await;
    let p = service.playback();
    assert_eq!(
        p.state,
        State::EstimatedPlaying,
        "starts once the video is found"
    );
    assert_eq!(p.media, Media::Video(VIDEO_URL.into()));
    assert!(
        p.elapsed_ms.unwrap() <= 1,
        "counted from the lookup's answer"
    );

    // A lookup that answers after its clip was skipped changes nothing.
    service.add(KNOWN).await.unwrap();
    service.add(KNOWN).await.unwrap();
    after(33_000).await; // 30 s clip and 2 s buffer: the next clip started resolving 1 s ago
    let skipped = session(&service);
    assert_eq!(service.playback().media, Media::Resolving);
    service.skip(&skipped);
    after(4_500).await; // the skipped clip's lookup answered 0.5 s ago
    let p = service.playback();
    assert_ne!(p.session_id.as_deref(), Some(skipped.as_str()));
    assert_eq!((p.state, p.media), (State::Loading, Media::Resolving));
    after(1_000).await;
    assert_eq!(service.playback().state, State::EstimatedPlaying);
}

#[tokio::test(start_paused = true)]
async fn without_video_mode_the_embed_plays_and_nothing_is_looked_up() {
    let lookup = FakeLookup::new(None);
    let (service, published) = service("video-off", lookup.clone());
    service.set_settings(2, true, false).unwrap();
    service.add(KNOWN).await.unwrap();
    after(1).await;
    assert_eq!(service.playback().media, Media::Embed);
    after(3_000).await;
    assert_eq!(service.playback().state, State::EstimatedPlaying);
    assert_eq!(lookup.video_calls.load(Ordering::SeqCst), 0);
    let states: Vec<State> = published.lock().unwrap().iter().map(|p| p.state).collect();
    assert_eq!(
        states,
        [State::Idle, State::Loading, State::EstimatedPlaying]
    );
}

#[tokio::test(start_paused = true)]
async fn a_stale_skip_does_nothing_so_a_double_click_skips_once() {
    let (service, _) = service("skip", FakeLookup::new(None));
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
async fn an_old_deadline_never_restarts_a_stopped_or_replayed_clip() {
    let (service, _) = service("stop", FakeLookup::new(None));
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
    let (service, _) = service("deleted", lookup.clone());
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
    let (service, _) = service("signed-out", lookup.clone());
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
    let (service, _) = service("disabled", FakeLookup::new(None));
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
