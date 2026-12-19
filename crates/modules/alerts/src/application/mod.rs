//! Receives alerts from Twitch or the simulator and queues them on the shared presentation queue, which hands
//! each on to the overlays once the one before has shown. Keeps the latest alerts and what became of each, for
//! 最近事件, and replays one with the current settings.

use std::{
    collections::{BTreeMap, VecDeque},
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use toolkit_core::{
    events::{Alert, AlertKind, Source},
    modules::{self, Modules},
    presentation::{Item, Outcome, Presenter, Shown, Stage, Subject},
    settings,
};

use sound::Cue;

use crate::domain::{self, Length};

#[derive(Debug, thiserror::Error)]
pub enum AlertError {
    #[error("alerts.invalid")]
    Invalid,
    #[error("alerts.save_failed")]
    SaveFailed(#[from] io::Error),
}

/// One kind's display time, as the 每種事件 page shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KindSeconds {
    /// `None`: as long as the sound.
    pub seconds: Option<u8>,
    pub default_seconds: u8,
}

/// How many alerts 最近事件 keeps (in memory, this launch only).
const RECENT: usize = 50;

/// One alert in 最近事件.
#[derive(Debug, Clone)]
pub struct RecentAlert {
    pub alert: Alert,
    pub source: Source,
    /// How long it shows, as of its latest queueing.
    pub(crate) length: Length,
    /// `None` while it waits or plays.
    pub outcome: Option<Outcome>,
    /// Counts replays; only the latest play reports its outcome.
    plays: u32,
}

/// How long an alert shows; the pause before the next item belongs to the presentation queue.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// A kind with no display time chosen.
    pub show: Duration,
    /// The same for resubs and cheers.
    pub show_long: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            show: Duration::from_secs(domain::DEFAULT_SECONDS.into()),
            show_long: Duration::from_secs(domain::LONG_DEFAULT_SECONDS.into()),
        }
    }
}

/// Tells the admin window an alert arrived; `infrastructure` publishes it on the bus.
type Announce = Box<dyn Fn(&Alert, Source, Length) + Send + Sync>;

/// Tells the admin window what became of an alert in 最近事件 (`None`: waiting again, after a replay), with its play
/// count; `infrastructure` publishes it on the bus.
type Report = Arc<dyn Fn(&str, u32, Option<Outcome>) + Send + Sync>;

/// Shows an alert on the overlays for the given time, with the sound its length was taken from (`None`: the kind's
/// current sound); `infrastructure` publishes it on the bus and says whether its sound file is missing.
type Publish = Arc<dyn Fn(Alert, Source, Length, Option<Cue>) -> Shown + Send + Sync>;

/// The sound a kind plays now and how long it lasts, when known.
type SoundLength = Box<dyn Fn(&str) -> Option<(Duration, Cue)> + Send + Sync>;

pub struct AlertsService {
    data_dir: PathBuf,
    sound_length: SoundLength,
    modules: Arc<Modules>,
    timing: Timing,
    presenter: Arc<Presenter>,
    announce: Announce,
    publish: Publish,
    report: Report,
    /// Newest first.
    recent: Arc<Mutex<VecDeque<RecentAlert>>>,
}

impl AlertsService {
    /// `announce` tells the admin window an alert arrived, at once and whether or not it will play; `publish` hands
    /// it to the overlays when its turn comes.
    pub(crate) fn with_publisher(
        data_dir: PathBuf,
        modules: Arc<Modules>,
        timing: Timing,
        presenter: Arc<Presenter>,
        announce: impl Fn(&Alert, Source, Length) + Send + Sync + 'static,
        publish: impl Fn(Alert, Source, Length, Option<Cue>) -> Shown + Send + Sync + 'static,
    ) -> Self {
        Self {
            data_dir,
            sound_length: Box::new(|_| None),
            modules,
            timing,
            presenter,
            announce: Box::new(announce),
            publish: Arc::new(publish),
            report: Arc::new(|_, _, _| {}),
            recent: Arc::default(),
        }
    }

    /// Where it asks which sound a kind plays and how long it lasts, for alerts that show as long as their sound.
    pub(crate) fn sound_lengths(
        mut self,
        sound_length: impl Fn(&str) -> Option<(Duration, Cue)> + Send + Sync + 'static,
    ) -> Self {
        self.sound_length = Box::new(sound_length);
        self
    }

    fn default_show(&self, kind: &str) -> Duration {
        if domain::long_by_default(kind) {
            self.timing.show_long
        } else {
            self.timing.show
        }
    }

    /// How long an alert of `kind` queued now shows, by the current settings and sound; when that is the sound's
    /// length, also the sound, so the alert plays the one it was timed by even if the setting changes meanwhile.
    fn length(&self, kind: &str) -> (Length, Option<Cue>) {
        let chosen = settings::load(&self.data_dir)
            .alert_seconds
            .get(kind)
            .copied();
        let sound = matches!(chosen, Some(None))
            .then(|| (self.sound_length)(kind))
            .flatten();
        let length = domain::length(
            chosen,
            self.default_show(kind),
            sound.as_ref().map(|(d, _)| *d),
        );
        (length, sound.map(|(_, cue)| cue))
    }

    /// Each kind's display time.
    pub fn seconds(&self) -> BTreeMap<String, KindSeconds> {
        let saved = settings::load(&self.data_dir).alert_seconds;
        domain::KINDS
            .iter()
            .map(|kind| {
                let default_seconds = if domain::long_by_default(kind) {
                    domain::LONG_DEFAULT_SECONDS
                } else {
                    domain::DEFAULT_SECONDS
                };
                let seconds = match saved.get(*kind) {
                    Some(None) => None,
                    Some(Some(s)) if domain::DISPLAY_SECONDS.contains(s) => Some(*s),
                    _ => Some(default_seconds),
                };
                let kept = KindSeconds {
                    seconds,
                    default_seconds,
                };
                ((*kind).to_owned(), kept)
            })
            .collect()
    }

    /// Sets how long alerts of `kind` show: one of the offered seconds, or `None` for as long as the sound.
    pub fn set_seconds(&self, kind: &str, seconds: Option<u8>) -> Result<(), AlertError> {
        if !domain::KINDS.contains(&kind)
            || seconds.is_some_and(|s| !domain::DISPLAY_SECONDS.contains(&s))
        {
            return Err(AlertError::Invalid);
        }
        settings::update(&self.data_dir, |s| {
            s.alert_seconds.insert(kind.to_owned(), seconds);
        })?;
        Ok(())
    }

    /// Also tells the admin window each change of an outcome in 最近事件.
    pub(crate) fn reporting(
        mut self,
        report: impl Fn(&str, u32, Option<Outcome>) + Send + Sync + 'static,
    ) -> Self {
        self.report = Arc::new(report);
        self
    }

    /// Announces `alert` and queues it. A gifted sub is covered by its gift's alert, so one gift of N plays once.
    /// An alert reaching the front while the module is disabled is dropped.
    pub fn receive(&self, alert: Alert, source: Source) {
        if matches!(alert.kind, AlertKind::Subscribe { gifted: true, .. }) {
            return;
        }
        let (length, cue) = self.length(alert.kind.name());
        (self.announce)(&alert, source, length);
        {
            let mut recent = self.recent.lock().unwrap();
            recent.push_front(RecentAlert {
                alert: alert.clone(),
                source,
                length,
                outcome: None,
                plays: 0,
            });
            recent.truncate(RECENT);
        }
        self.queue(alert, source, length, cue, 0);
    }

    /// The latest alerts, newest first, with what became of each.
    pub fn recent(&self) -> Vec<RecentAlert> {
        self.recent.lock().unwrap().iter().cloned().collect()
    }

    /// Queues the alert with ID `id` from 最近事件 again, with the current template, sounds and display time; nothing is announced
    /// or recorded again. `false` when 最近事件 no longer has it.
    pub fn replay(&self, id: &str) -> bool {
        let found = {
            let mut recent = self.recent.lock().unwrap();
            recent.iter_mut().find(|r| r.alert.id == id).map(|r| {
                r.outcome = None;
                r.plays += 1;
                let (length, cue) = self.length(r.alert.kind.name());
                r.length = length;
                (r.alert.clone(), r.source, length, cue, r.plays)
            })
        };
        let Some((alert, source, length, cue, play)) = found else {
            return false;
        };
        (self.report)(id, play, None);
        self.queue(alert, source, length, cue, play);
        true
    }

    /// `play` is the alert's play count when queued: a play replaced by a later replay reports nothing.
    fn queue(&self, alert: Alert, source: Source, length: Length, cue: Option<Cue>, play: u32) {
        let (modules, publish, recent, report) = (
            self.modules.clone(),
            self.publish.clone(),
            self.recent.clone(),
            self.report.clone(),
        );
        let id = alert.id.clone();
        self.presenter.push(Item {
            stage: Stage::Alerts,
            subject: Subject::Alert {
                alert: alert.kind.name().into(),
                viewer: alert.user_name.clone(),
            },
            show: length.turn(),
            simulated: source == Source::Simulation,
            ready: None,
            present: Box::new(move || {
                if !modules.is_enabled(modules::ALERTS) {
                    return Shown::No;
                }
                publish(alert, source, length, cue)
            }),
            done: Some(Box::new(move |outcome| {
                let kept = recent
                    .lock()
                    .unwrap()
                    .iter_mut()
                    .find(|r| r.alert.id == id && r.plays == play)
                    .map(|r| r.outcome = Some(outcome))
                    .is_some();
                // Said outside the lock; a play a replay replaced says nothing.
                if kept {
                    report(&id, play, Some(outcome));
                }
            })),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use sound::SoundService;
    use tokio::{sync::broadcast, time::Instant};
    use toolkit_core::bus::EventBus;

    fn alert(id: &str, user_name: Option<&str>, kind: AlertKind) -> Alert {
        Alert {
            id: id.into(),
            user_id: user_name.map(|_| "7".into()),
            user_login: user_name.map(str::to_lowercase),
            user_name: user_name.map(Into::into),
            kind,
            occurred_at: "2026-11-16T10:00:00Z".into(),
        }
    }

    fn setup() -> (
        tempfile::TempDir,
        Arc<Modules>,
        AlertsService,
        broadcast::Receiver<toolkit_core::bus::Published>,
    ) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let bus = Arc::new(EventBus::default());
        let modules = Arc::new(Modules::load(dir.clone()));
        let presenter = Presenter::start(toolkit_core::presentation::DEFAULT_GAP, |_| true);
        let sounds = Arc::new(SoundService::new(
            dir.clone(),
            modules.clone(),
            bus.clone(),
            presenter.clone(),
        ));
        let alerts = AlertsService::new(
            dir,
            bus.clone(),
            modules.clone(),
            Timing::default(),
            presenter,
            sounds,
        );
        let (_, rx) = bus.subscribe();
        (tmp, modules, alerts, rx)
    }

    const SOUND_ID: &str = "0190a5b0-0000-7000-8000-000000000001";

    /// The next alert handed to the overlays (announcements skipped).
    async fn next(rx: &mut broadcast::Receiver<toolkit_core::bus::Published>) -> Value {
        loop {
            let event: Value = serde_json::from_str(&rx.recv().await.unwrap()).unwrap();
            if event["type"] == "alert" {
                return event;
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn recent_alerts_keep_what_became_of_each_and_a_replay_plays_again_unannounced() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let modules = Arc::new(Modules::load(dir.clone()));
        let presenter = Presenter::start(Duration::from_millis(100), |_| true);
        let (announced, published) = (
            Arc::new(Mutex::new(Vec::new())),
            Arc::new(Mutex::new(Vec::new())),
        );
        let (a, p) = (announced.clone(), published.clone());
        let reported = Arc::new(Mutex::new(Vec::new()));
        let r = reported.clone();
        let alerts = AlertsService::with_publisher(
            dir.clone(),
            modules,
            Timing::default(),
            presenter.clone(),
            move |alert, _, _| a.lock().unwrap().push(alert.id.clone()),
            move |alert, _, _, _| {
                p.lock().unwrap().push(alert.id);
                Shown::Yes
            },
        )
        .reporting(move |id, play, outcome| r.lock().unwrap().push((id.to_owned(), play, outcome)));
        alerts.receive(alert("a1", Some("Fan"), AlertKind::Follow), Source::Twitch);
        alerts.receive(alert("a2", Some("Kai"), AlertKind::Follow), Source::Twitch);
        let outcomes = |alerts: &AlertsService| -> Vec<(String, Option<Outcome>)> {
            alerts
                .recent()
                .into_iter()
                .map(|r| (r.alert.id, r.outcome))
                .collect()
        };
        assert_eq!(
            outcomes(&alerts),
            [("a2".into(), None), ("a1".into(), None)],
            "newest first, waiting"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
        presenter.clear(None);
        tokio::time::sleep(Duration::from_secs(7)).await;
        assert_eq!(
            outcomes(&alerts),
            [
                ("a2".into(), Some(Outcome::Cleared)),
                ("a1".into(), Some(Outcome::Played))
            ]
        );

        assert!(alerts.replay("a2"));
        assert_eq!(outcomes(&alerts)[0], ("a2".into(), None));
        tokio::time::sleep(Duration::from_secs(7)).await;
        assert_eq!(outcomes(&alerts)[0], ("a2".into(), Some(Outcome::Played)));
        assert_eq!(*published.lock().unwrap(), ["a1", "a2"]);
        assert_eq!(
            *announced.lock().unwrap(),
            ["a1", "a2"],
            "a replay is not announced"
        );
        assert!(!alerts.replay("gone"));
        // Each change of an outcome is told as it happens: a2 cleared while a1 still played, then a2 waiting again
        // after the replay and ended again.
        assert_eq!(
            *reported.lock().unwrap(),
            [
                ("a2".to_owned(), 0, Some(Outcome::Cleared)),
                ("a1".to_owned(), 0, Some(Outcome::Played)),
                ("a2".to_owned(), 1, None),
                ("a2".to_owned(), 1, Some(Outcome::Played)),
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_replay_queued_while_the_alert_plays_is_not_reported_by_the_earlier_play() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let presenter = Presenter::start(Duration::from_millis(100), |_| true);
        let alerts = AlertsService::with_publisher(
            dir.clone(),
            Arc::new(Modules::load(dir.clone())),
            Timing::default(),
            presenter,
            |_, _, _| {},
            |_, _, _, _| Shown::Yes,
        );
        alerts.receive(alert("a1", Some("Fan"), AlertKind::Follow), Source::Twitch);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(alerts.replay("a1"));
        // The first play ends at 6.1 s; the replay is still to finish.
        tokio::time::sleep(Duration::from_secs(6)).await;
        assert_eq!(alerts.recent()[0].outcome, None);
        tokio::time::sleep(Duration::from_secs(7)).await;
        assert_eq!(alerts.recent()[0].outcome, Some(Outcome::Played));
    }

    #[tokio::test]
    async fn an_alert_whose_sound_file_is_gone_still_plays_and_the_queue_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let bus = Arc::new(EventBus::default());
        let modules = Arc::new(Modules::load(dir.clone()));
        let presenter = Presenter::start(Duration::ZERO, |_| true);
        let mut status = presenter.subscribe(toolkit_core::presentation::Stage::Alerts);
        let sounds = Arc::new(SoundService::new(
            dir.clone(),
            modules.clone(),
            bus.clone(),
            presenter.clone(),
        ));
        let alerts = AlertsService::new(
            dir.clone(),
            bus.clone(),
            modules,
            Timing::default(),
            presenter,
            sounds,
        );
        // The library lists the follow sound, but its file was never there.
        toolkit_core::settings::update(&dir, |s| {
            s.sound.library.push(toolkit_core::settings::SoundEntry {
                id: SOUND_ID.into(),
                label: "Ding".into(),
                volume: 40,
                format: "wav".into(),
                duration_ms: None,
                ..Default::default()
            });
            s.sound.slots.insert("alert.follow".into(), SOUND_ID.into());
        })
        .unwrap();
        let (_, mut rx) = bus.subscribe();
        alerts.receive(alert("1", Some("Fan"), AlertKind::Follow), Source::Twitch);
        assert_eq!(
            next(&mut rx).await["payload"]["userName"],
            "Fan",
            "it still plays"
        );
        let playing = status
            .wait_for(|s| s.current.as_ref().is_some_and(|c| c.problem.is_some()))
            .await
            .unwrap()
            .current
            .clone()
            .unwrap();
        assert_eq!(
            playing.subject,
            Subject::Alert {
                alert: "follow".into(),
                viewer: Some("Fan".into())
            }
        );
        assert_eq!(
            playing.problem,
            Some(toolkit_core::presentation::Problem::SoundMissing)
        );
    }

    #[tokio::test]
    async fn an_alert_is_announced_at_once_even_when_no_overlay_plays_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let bus = Arc::new(EventBus::default());
        let modules = Arc::new(Modules::load(dir.clone()));
        // No alerts overlay in OBS: nothing plays.
        let presenter = Presenter::start(toolkit_core::presentation::DEFAULT_GAP, |_| false);
        let sounds = Arc::new(SoundService::new(
            dir.clone(),
            modules.clone(),
            bus.clone(),
            presenter.clone(),
        ));
        let alerts = AlertsService::new(
            dir.clone(),
            bus.clone(),
            modules,
            Timing::default(),
            presenter,
            sounds,
        );
        let (_, mut rx) = bus.subscribe();
        alerts.receive(
            alert("follow", Some("Fan"), AlertKind::Follow),
            Source::Twitch,
        );
        let event: Value = serde_json::from_str(&rx.recv().await.unwrap()).unwrap();
        assert_eq!(
            (
                event["type"].as_str(),
                event["payload"]["userName"].as_str()
            ),
            (Some("alert.received"), Some("Fan"))
        );
        let typed: crate::AlertReceivedEvent = serde_json::from_value(event.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(typed).unwrap(),
            event,
            "the schema type matches the bus"
        );
        // Its outcome is told (`alert.outcome`), but no `alert` ever goes out.
        assert!(
            tokio::time::timeout(Duration::from_millis(200), next(&mut rx))
                .await
                .is_err(),
            "and it never plays"
        );
    }

    // Paused time: the clock jumps ahead whenever every task waits, so the pacing is checked exactly.
    #[tokio::test(start_paused = true)]
    async fn plays_one_at_a_time_in_order_and_a_gift_once() {
        let (_tmp, _, alerts, mut rx) = setup();
        let start = Instant::now();
        alerts.receive(
            alert("follow", Some("Fan"), AlertKind::Follow),
            Source::Twitch,
        );
        alerts.receive(
            alert("gift", None, AlertKind::Gift { tier: 1, count: 3 }),
            Source::Twitch,
        );
        for n in 0..3 {
            let gifted = AlertKind::Subscribe {
                tier: 1,
                gifted: true,
            };
            alerts.receive(
                alert(&format!("gifted-{n}"), Some("Lucky"), gifted),
                Source::Twitch,
            );
        }
        alerts.receive(
            alert(
                "cheer",
                Some("Cheerer"),
                AlertKind::Cheer {
                    bits: 100,
                    message: "hi".into(),
                },
            ),
            Source::Twitch,
        );
        alerts.receive(
            alert("raid", Some("Raider"), AlertKind::Raid { viewers: 5 }),
            Source::Simulation,
        );
        alerts.receive(
            alert(
                "sub",
                Some("Sub"),
                AlertKind::Subscribe {
                    tier: 1,
                    gifted: false,
                },
            ),
            Source::Twitch,
        );

        let mut played = Vec::new();
        for _ in 0..5 {
            let event = next(&mut rx).await;
            played.push((
                event["id"].as_str().unwrap().to_owned(),
                start.elapsed().as_secs(),
                event,
            ));
        }
        let order: Vec<(&str, u64)> = played
            .iter()
            .map(|(id, at, _)| (id.as_str(), *at))
            .collect();
        // 6 s + 1 s each; a cheer shows 9 s + 1 s. The gifted subs never play.
        assert_eq!(
            order,
            [
                ("follow", 0),
                ("gift", 7),
                ("cheer", 14),
                ("raid", 24),
                ("sub", 31)
            ]
        );
        assert_eq!(played[1].2["payload"]["durationMs"], 6000);
        assert_eq!(played[2].2["payload"]["durationMs"], 9000);
        assert_eq!(played[3].2["source"], "simulation");
        assert!(
            tokio::time::timeout(Duration::from_secs(60), next(&mut rx))
                .await
                .is_err(),
            "nothing else plays"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn each_kind_shows_for_its_chosen_time_or_as_long_as_its_sound() {
        let (tmp, _, alerts, mut rx) = setup();
        alerts.set_seconds("follow", Some(20)).unwrap();
        alerts.set_seconds("raid", None).unwrap();
        // The library sound the cheer plays was never measured, and the gift is muted: both fall back.
        alerts.set_seconds("cheer", None).unwrap();
        alerts.set_seconds("gift", None).unwrap();
        toolkit_core::settings::update(tmp.path(), |s| {
            s.sound.library.push(toolkit_core::settings::SoundEntry {
                id: SOUND_ID.into(),
                label: "Ding".into(),
                volume: 40,
                format: "wav".into(),
                duration_ms: None,
                ..Default::default()
            });
            s.sound.slots.insert("alert.cheer".into(), SOUND_ID.into());
            s.sound.slots.insert("alert.gift".into(), "silent".into());
        })
        .unwrap();
        for (kind, seconds) in [("follow", Some(4)), ("host", Some(6))] {
            assert!(alerts.set_seconds(kind, seconds).is_err(), "{kind}");
        }
        assert_eq!(alerts.seconds()["raid"].seconds, None);
        assert_eq!(alerts.seconds()["resubscribe"].seconds, Some(9));

        let cheer = AlertKind::Cheer {
            bits: 1,
            message: String::new(),
        };
        for (id, kind) in [
            ("follow", AlertKind::Follow),
            ("raid", AlertKind::Raid { viewers: 1 }),
            ("cheer", cheer),
            ("gift", AlertKind::Gift { tier: 1, count: 1 }),
        ] {
            alerts.receive(alert(id, Some("Fan"), kind), Source::Twitch);
        }
        let mut sent = Vec::new();
        let mut at = Vec::new();
        let start = Instant::now();
        for _ in 0..4 {
            let payload = next(&mut rx).await["payload"].take();
            at.push(start.elapsed().as_secs());
            sent.push((
                payload["durationMs"].as_u64().unwrap(),
                payload["fallbackDurationMs"].as_u64(),
            ));
        }
        // The built-in chime lasts 1.2 s; if it cannot play, the raid shows its default.
        assert_eq!(
            sent,
            [
                (20000, None),
                (1200, Some(6000)),
                (9000, None),
                (6000, None)
            ]
        );

        // 1 s between turns. The raid's turn covers its 6 s fallback, not only the 1.2 s chime.
        assert_eq!(at, [0, 21, 28, 38]);

        // A replay uses the display time set now.
        alerts.set_seconds("follow", Some(3)).unwrap();
        assert!(alerts.replay("follow"));
        assert_eq!(next(&mut rx).await["payload"]["durationMs"], 3000);
    }

    #[tokio::test(start_paused = true)]
    async fn an_alert_timed_by_its_sound_plays_that_sound_even_if_the_choice_changes_while_it_waits()
     {
        let (tmp, _, alerts, mut rx) = setup();
        alerts.set_seconds("raid", None).unwrap();
        alerts.receive(
            alert("follow", Some("Fan"), AlertKind::Follow),
            Source::Twitch,
        );
        alerts.receive(
            alert("raid", Some("Fan"), AlertKind::Raid { viewers: 1 }),
            Source::Twitch,
        );
        next(&mut rx).await;
        // While the follow shows, the raid switches to a library sound of another length.
        toolkit_core::settings::update(tmp.path(), |s| {
            s.sound.library.push(toolkit_core::settings::SoundEntry {
                id: SOUND_ID.into(),
                label: "Ding".into(),
                volume: 40,
                format: "wav".into(),
                duration_ms: Some(5000),
                ..Default::default()
            });
            s.sound.slots.insert("alert.raid".into(), SOUND_ID.into());
        })
        .unwrap();
        let payload = next(&mut rx).await["payload"].take();
        assert_eq!(payload["durationMs"], 1200);
        assert_eq!(payload["sound"]["kind"], "built_in");
    }

    #[tokio::test(start_paused = true)]
    async fn an_alert_timed_by_a_combo_shows_for_its_timeline_and_sends_all_of_it() {
        use toolkit_core::settings::{ComboStep, SoundEntry, SoundKind};
        let (tmp, _, alerts, mut rx) = setup();
        alerts.set_seconds("follow", None).unwrap();
        // The member's file is there; the combo plays it 3 times, 200 ms apart.
        std::fs::create_dir_all(tmp.path().join("sounds")).unwrap();
        std::fs::write(
            tmp.path().join("sounds").join(format!("{SOUND_ID}.wav")),
            b"RIFF",
        )
        .unwrap();
        toolkit_core::settings::update(tmp.path(), |s| {
            s.sound.library.push(SoundEntry {
                id: SOUND_ID.into(),
                label: "Ding".into(),
                volume: 40,
                format: "wav".into(),
                duration_ms: Some(1000),
                ..Default::default()
            });
            s.sound.library.push(SoundEntry {
                id: "combo-1".into(),
                label: "Ding x3".into(),
                volume: 100,
                kind: SoundKind::Combo,
                steps: vec![ComboStep::Sound {
                    sound_id: SOUND_ID.into(),
                    volume: 100,
                    repeat: 3,
                    gap_ms: 200,
                }],
                ..Default::default()
            });
            s.sound
                .slots
                .insert("alert.follow".into(), "combo-1".into());
        })
        .unwrap();

        alerts.receive(
            alert("follow", Some("Fan"), AlertKind::Follow),
            Source::Twitch,
        );
        let event = next(&mut rx).await;
        let payload = &event["payload"];
        // The last of three starts at 400 ms and ends at 1400 ms; the alert shows that long, not as a missing file.
        assert_eq!(payload["durationMs"], 1400);
        // As for any library sound: the alert's own time is the fallback if the sound cannot play.
        assert_eq!(payload["fallbackDurationMs"], 6000);
        let at = |at_ms: u64| serde_json::json!({ "url": format!("/sounds/{SOUND_ID}"), "atMs": at_ms, "volume": 100 });
        assert_eq!(
            payload["sound"],
            serde_json::json!({ "kind": "timeline", "timeline": [at(0), at(200), at(400)], "durationMs": 1400 })
        );
        let typed: crate::AlertEvent = serde_json::from_value(event.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(typed).unwrap(),
            event,
            "the schema type matches the bus"
        );
    }

    #[tokio::test]
    async fn a_display_time_update_without_seconds_is_refused() {
        use tower::ServiceExt;

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let bus = Arc::new(EventBus::default());
        let modules = Arc::new(Modules::load(dir.clone()));
        let presenter = Presenter::start(Duration::ZERO, |_| true);
        let sounds = Arc::new(SoundService::new(
            dir.clone(),
            modules.clone(),
            bus.clone(),
            presenter.clone(),
        ));
        let alerts = Arc::new(AlertsService::new(
            dir,
            bus,
            modules,
            Timing::default(),
            presenter,
            sounds.clone(),
        ));
        let app = crate::routes(alerts.clone(), sounds);
        for (body, status, kept) in [
            ("{}", 400, Some(6)),
            (r#"{"second":3}"#, 400, Some(6)),
            (r#"{"seconds":null}"#, 204, None),
        ] {
            let request = axum::http::Request::put("/api/admin/alerts/seconds/follow")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(body))
                .unwrap();
            let response = app.clone().oneshot(request).await.unwrap();
            assert_eq!(response.status().as_u16(), status, "{body}");
            assert_eq!(alerts.seconds()["follow"].seconds, kept, "{body}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn publishes_each_kind_only_while_enabled() {
        let (tmp, modules, alerts, mut rx) = setup();
        let kinds = [
            AlertKind::Follow,
            AlertKind::Subscribe {
                tier: 2,
                gifted: false,
            },
            AlertKind::Resubscribe {
                tier: 1,
                months: 12,
                message: "<b>hi</b>".into(),
            },
            AlertKind::Gift { tier: 1, count: 20 },
            AlertKind::Cheer {
                bits: 100,
                message: String::new(),
            },
            AlertKind::Raid { viewers: 42 },
        ];
        // Follows play a library sound, cheers none; other kinds keep the built-in one.
        toolkit_core::settings::update(tmp.path(), |s| {
            s.sound.library.push(toolkit_core::settings::SoundEntry {
                id: SOUND_ID.into(),
                label: "Ding".into(),
                volume: 40,
                format: "wav".into(),
                duration_ms: None,
                ..Default::default()
            });
            s.sound.slots.insert("alert.follow".into(), SOUND_ID.into());
            s.sound.slots.insert("alert.cheer".into(), "silent".into());
        })
        .unwrap();
        for (i, kind) in kinds.into_iter().enumerate() {
            alerts.receive(alert(&i.to_string(), Some("Viewer"), kind), Source::Twitch);
        }
        alerts.receive(
            alert("anon", None, AlertKind::Gift { tier: 3, count: 1 }),
            Source::Simulation,
        );
        let mut sent = Vec::new();
        for _ in 0..7 {
            sent.push(next(&mut rx).await);
        }
        modules.set_enabled(modules::ALERTS, false).unwrap();
        alerts.receive(alert("off", None, AlertKind::Follow), Source::Twitch);
        // Still announced (it happened), but never played.
        assert!(
            tokio::time::timeout(Duration::from_secs(60), next(&mut rx))
                .await
                .is_err(),
            "the alert sent while disabled is dropped"
        );

        let payloads: Vec<&Value> = sent.iter().map(|e| &e["payload"]).collect();
        assert_eq!(
            payloads[0],
            &serde_json::json!({"kind":"follow","userId":"7","userLogin":"viewer","userName":"Viewer","durationMs":6000,
                                "sound":{"kind":"file","url":format!("/sounds/{SOUND_ID}"),"volume":40}})
        );
        assert_eq!(
            payloads[2],
            &serde_json::json!({"kind":"resubscribe","userId":"7","userLogin":"viewer","userName":"Viewer","tier":1,"months":12,
                                "message":"<b>hi</b>","durationMs":9000,"sound":{"kind":"built_in","volume":60}}),
            "viewer text stays raw"
        );
        assert_eq!(
            payloads[4],
            &serde_json::json!({"kind":"cheer","userId":"7","userLogin":"viewer","userName":"Viewer","bits":100,"durationMs":9000,
                                "sound":{"kind":"silent"}}),
            "an empty message is left out"
        );
        assert_eq!(payloads[6]["userName"], Value::Null);
        assert_eq!(
            (&payloads[6]["userId"], &payloads[6]["userLogin"]),
            (&Value::Null, &Value::Null)
        );
        assert_eq!(sent[6]["source"], "simulation");
        assert!(sent.iter().all(|e| e["type"] == "alert"));
        // The OpenAPI type must describe the wire format exactly: no missing, extra or renamed fields.
        for event in &sent {
            let typed: crate::AlertEvent = serde_json::from_value(event.clone()).unwrap();
            assert_eq!(&serde_json::to_value(typed).unwrap(), event);
        }
    }
}
