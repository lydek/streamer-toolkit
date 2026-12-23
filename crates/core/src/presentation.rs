//! The queues for what the overlays present (alerts, stamp cards, reward sounds and videos): one queue per [`Stage`], so
//! what two different overlays show does not wait for each other, and the items of one overlay play one at a time, in
//! the order they came, so nothing on it overlaps. At most [`MAX_WAITING`] wait per queue; an item past that is not
//! played. Modules still decide what to show; the queues only pace it. The broadcaster can skip the item playing,
//! clear what waits (on one overlay or on all), or stop everything at once.

use std::{
    collections::VecDeque,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::Duration,
};

use crate::time::{self, Timestamp};
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, watch};
use utoipa::ToSchema;

/// The pause between two items.
pub const DEFAULT_GAP: Duration = Duration::from_secs(1);

/// How many items can wait; one pushed while this many wait is not played.
pub const MAX_WAITING: usize = 200;

/// Simulated items take at most these places, so a rehearsal never turns a real redemption away.
pub const MAX_WAITING_SIMULATED: usize = MAX_WAITING / 2;

/// The overlay that presents an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Alerts,
    Checkin,
    Sound,
}

impl Stage {
    /// Every overlay with a queue.
    pub const ALL: [Stage; 3] = [Stage::Alerts, Stage::Checkin, Stage::Sound];

    fn index(self) -> usize {
        match self {
            Stage::Alerts => 0,
            Stage::Checkin => 1,
            Stage::Sound => 2,
        }
    }
}

/// What an item is, as the queue area names it; names are raw text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Subject {
    /// An alert; `alert` is its kind as in the `alert` payload (`follow`, `subscribe`, ...). No viewer for an
    /// anonymous gift or cheer.
    Alert {
        alert: String,
        viewer: Option<String>,
    },
    /// A stamp card with `stamps` of its `slots` filled.
    Card {
        viewer: String,
        stamps: u32,
        slots: u32,
    },
    /// A reward sound and the viewer who redeemed it.
    Sound { sound: String, viewer: String },
    /// A reward's video or GIF and the viewer who redeemed it.
    Media { media: String, viewer: String },
}

/// Something the Host itself can see went wrong with an item (overlays do not report back).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// Its sound file is gone from the sounds folder; the rest still shows.
    SoundMissing,
}

/// What `present` did with an item when its turn came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// Skipped after all (e.g. its module was turned off while it waited); it costs no time.
    No,
    Yes,
    /// Shown, but its sound file is missing.
    WithoutSound,
}

/// What finally became of an item, as far as the Host can tell (overlays do not report back).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Shown for its whole time.
    Played,
    /// Shown for its whole time, without its sound: the file is missing.
    SoundMissing,
    /// Its overlay was not open in OBS when its turn came.
    OffAir,
    /// Its module turned it down when its turn came (e.g. turned off meanwhile).
    Declined,
    /// Ended by 跳過.
    Skipped,
    /// Dropped by 清空排隊 before its turn.
    Cleared,
    /// Ended or dropped by the emergency stop.
    Stopped,
    /// Not queued: [`MAX_WAITING`] items were already waiting.
    QueueFull,
}

pub struct Item {
    pub stage: Stage,
    /// What the queue area shows for it.
    pub subject: Subject,
    /// How long the overlay shows it.
    pub show: Duration,
    /// From the simulator: shown even when the overlay is not open in OBS, so the admin window's preview still
    /// gets it.
    pub simulated: bool,
    /// Work it needs before it can show (a stamp card's avatar lookup); it holds its place meanwhile, and a stop
    /// ends it.
    pub ready: Option<Pin<Box<dyn Future<Output = ()> + Send>>>,
    /// Publishes it to the overlay.
    pub present: Box<dyn FnOnce() -> Shown + Send>,
    /// Told what finally became of it; called outside the queue's lock.
    pub done: Option<Box<dyn FnOnce(Outcome) + Send>>,
}

fn report(done: Option<Box<dyn FnOnce(Outcome) + Send>>, outcome: Outcome) {
    if let Some(done) = done {
        done(outcome);
    }
}

/// What one overlay's queue holds right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueStatus {
    /// The overlay this queue belongs to.
    pub stage: Stage,
    /// The item on its overlay now; `null` while nothing plays.
    #[schema(required)]
    pub current: Option<Playing>,
    /// In the order they will play.
    pub waiting: Vec<Waiting>,
    /// The pause after each item, in ms.
    pub gap_ms: u64,
}

impl QueueStatus {
    /// A queue with nothing in it.
    pub fn empty(stage: Stage, gap: Duration) -> Self {
        Self {
            stage,
            current: None,
            waiting: Vec::new(),
            gap_ms: millis(gap),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Playing {
    pub stage: Stage,
    pub subject: Subject,
    pub show_ms: u64,
    /// RFC 3339 time it started.
    pub started_at: String,
    /// What went wrong that the Host can see; `null` when nothing did.
    #[schema(required)]
    pub problem: Option<Problem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    pub stage: Stage,
    pub subject: Subject,
    pub show_ms: u64,
    /// Its overlay is open in OBS right now; when it is not as its turn comes, the item is skipped.
    pub on_air: bool,
}

type OnAir = Box<dyn Fn(Stage) -> bool + Send + Sync>;

/// One overlay's queue.
#[derive(Default)]
struct Lane {
    waiting: VecDeque<Item>,
    current: Option<Playing>,
    /// `current` came from the simulator.
    simulated: bool,
    /// Set while `current` is on its overlay.
    show: Option<Show>,
    /// `current` was stopped before it was shown.
    stopped_unseen: bool,
    /// The queue turned an item away since it last took one; logged once per full spell.
    full: bool,
}

/// The show time of an item. What ends the item is decided here, under the lock: its player may wake up late, with
/// its timer and a skip or stop both ready.
struct Show {
    ends: tokio::time::Instant,
    /// The skip or stop that came before `ends`; `None`: it shows for its whole time.
    cut: Option<Outcome>,
}

impl Lane {
    /// The item's show time has passed, whether or not its player has noticed yet.
    fn time_is_up(&self) -> bool {
        self.show
            .as_ref()
            .is_some_and(|show| show.ends <= tokio::time::Instant::now())
    }

    fn cut(&mut self, by: Outcome) {
        if let Some(show) = &mut self.show {
            show.cut.get_or_insert(by);
        } else {
            self.stopped_unseen = by == Outcome::Stopped;
        }
    }
}

#[derive(Default)]
struct State {
    /// By [`Stage::index`]. One lock for all of them, so a stop reaches every queue in one step.
    lanes: [Lane; 3],
}

pub struct Presenter {
    state: Mutex<State>,
    ready: [Notify; 3],
    gap: Duration,
    on_air: OnAir,
    status: [watch::Sender<QueueStatus>; 3],
    /// Counts emergency stops; the items playing end their wait when it changes.
    stops: watch::Sender<u64>,
    /// Counts skips of each queue; the item playing there when it changes ends, and the next one follows after the
    /// gap.
    skips: [watch::Sender<u64>; 3],
}

impl Presenter {
    /// Starts the players, one per overlay; `on_air` says whether a stage's overlay is open in OBS right now. Needs a
    /// Tokio runtime.
    pub fn start(
        gap: Duration,
        on_air: impl Fn(Stage) -> bool + Send + Sync + 'static,
    ) -> Arc<Self> {
        let presenter = Arc::new(Self {
            state: Mutex::default(),
            ready: std::array::from_fn(|_| Notify::new()),
            gap,
            on_air: Box::new(on_air),
            status: Stage::ALL.map(|stage| watch::channel(QueueStatus::empty(stage, gap)).0),
            stops: watch::channel(0).0,
            skips: std::array::from_fn(|_| watch::channel(0).0),
        });
        for stage in Stage::ALL {
            tokio::spawn(play(presenter.clone(), stage));
        }
        presenter
    }

    /// Queues `item` behind everything already waiting for its overlay; when [`MAX_WAITING`] already wait there, it
    /// is not played and its `done` hears [`Outcome::QueueFull`]. Simulated ones have [`MAX_WAITING_SIMULATED`] of
    /// those places, and the latest one waiting gives its place up to a real item that finds none.
    pub fn push(&self, item: Item) {
        let stage = item.stage;
        let mut state = self.state.lock().unwrap();
        let lane = &mut state.lanes[stage.index()];
        let simulated = lane.waiting.iter().filter(|i| i.simulated).count();
        let mut gave_way = None;
        if !item.simulated
            && lane.waiting.len() >= MAX_WAITING
            && let Some(last) = lane.waiting.iter().rposition(|i| i.simulated)
        {
            gave_way = lane.waiting.remove(last);
        }
        if lane.waiting.len() >= MAX_WAITING
            || (item.simulated && simulated >= MAX_WAITING_SIMULATED)
        {
            let first = !std::mem::replace(&mut lane.full, true);
            drop(state);
            if first {
                tracing::warn!(?stage, "presentation queue full, items not played");
            }
            report(item.done, Outcome::QueueFull);
            return;
        }
        lane.full = false;
        lane.waiting.push_back(item);
        self.publish(&state, stage);
        drop(state);
        self.ready[stage.index()].notify_one();
        if let Some(simulated) = gave_way {
            report(simulated.done, Outcome::QueueFull);
        }
    }

    /// Follows one overlay's queue: the current status, then every change.
    pub fn subscribe(&self, stage: Stage) -> watch::Receiver<QueueStatus> {
        self.status[stage.index()].subscribe()
    }

    /// Drops every waiting item of `only`'s queue, or of every queue; the ones playing finish. Returns how many were
    /// dropped.
    pub fn clear(&self, only: Option<Stage>) -> usize {
        let mut state = self.state.lock().unwrap();
        let mut dropped: Vec<Item> = Vec::new();
        for stage in Stage::ALL
            .into_iter()
            .filter(|s| only.is_none_or(|o| o == *s))
        {
            dropped.extend(state.lanes[stage.index()].waiting.drain(..));
            self.publish(&state, stage);
        }
        drop(state);
        let cancelled = dropped.len();
        for item in dropped {
            report(item.done, Outcome::Cleared);
        }
        cancelled
    }

    /// Ends the item playing now on `only`'s overlay, or on every overlay; the waiting ones follow after the gap.
    /// Returns whether one was playing.
    ///
    /// `announce` tells the overlays which stage to stop (called with each item's stage) while the queue is still
    /// locked.
    pub fn skip(&self, only: Option<Stage>, mut announce: impl FnMut(Stage)) -> bool {
        let mut state = self.state.lock().unwrap();
        let mut any = false;
        for stage in Stage::ALL
            .into_iter()
            .filter(|s| only.is_none_or(|o| o == *s))
        {
            let lane = &mut state.lanes[stage.index()];
            if lane.time_is_up() {
                continue;
            }
            let Some(playing) = lane.current.take() else {
                continue;
            };
            lane.cut(Outcome::Skipped);
            any = true;
            self.publish(&state, stage);
            self.skips[stage.index()].send_modify(|n| *n += 1);
            announce(playing.stage);
        }
        any
    }

    /// Publishes every status again, e.g. after an overlay opened or closed in OBS.
    pub fn refresh(&self) {
        let state = self.state.lock().unwrap();
        for stage in Stage::ALL {
            self.publish(&state, stage);
        }
    }

    /// Drops every waiting item of every queue and ends the ones playing now; the caller tells the overlays to stop
    /// at once. Returns whether one was playing and how many waiting ones were dropped.
    ///
    /// `announce` tells the overlays (gets the same two values) while the queues are still locked, so nothing taken
    /// after the stop can reach an overlay before the stop does.
    pub fn stop(&self, announce: impl FnOnce(bool, usize)) -> (bool, usize) {
        let mut state = self.state.lock().unwrap();
        let mut dropped: Vec<Item> = Vec::new();
        let mut playing = false;
        for lane in &mut state.lanes {
            dropped.extend(lane.waiting.drain(..));
            let current = lane.current.take();
            if !lane.time_is_up() {
                playing |= current.is_some();
                lane.cut(Outcome::Stopped);
            }
        }
        let cancelled = dropped.len();
        for stage in Stage::ALL {
            self.publish(&state, stage);
        }
        self.stops.send_modify(|n| *n += 1);
        announce(playing, cancelled);
        drop(state);
        for item in dropped {
            report(item.done, Outcome::Stopped);
        }
        (playing, cancelled)
    }

    /// An emergency stop for simulated items only: a rehearsal's stop never drops or refunds a real redemption.
    ///
    /// `announce` tells the overlay of each item ended here to stop, while the queues are still locked, as
    /// [`Self::skip`] does.
    pub fn stop_simulated(&self, mut announce: impl FnMut(Stage)) {
        let mut state = self.state.lock().unwrap();
        let mut dropped: Vec<Item> = Vec::new();
        for stage in Stage::ALL {
            let lane = &mut state.lanes[stage.index()];
            let (simulated, real): (VecDeque<Item>, _) =
                lane.waiting.drain(..).partition(|i| i.simulated);
            lane.waiting = real;
            dropped.extend(simulated);
            if lane.simulated && !lane.time_is_up() && lane.current.take().is_some() {
                lane.cut(Outcome::Stopped);
                self.skips[stage.index()].send_modify(|n| *n += 1);
                announce(stage);
            }
            self.publish(&state, stage);
        }
        drop(state);
        for item in dropped {
            report(item.done, Outcome::Stopped);
        }
    }

    /// How many emergency stops there have been; give it to [`Self::unless_stopped_since`].
    pub fn stops(&self) -> u64 {
        *self.stops.borrow()
    }

    /// Runs `announce` (e.g. publishing a play) unless an emergency stop came after `stops` was read; checked under the
    /// same lock as [`Self::stop`], so a stop is never followed by a play started before it. Returns whether it ran.
    pub fn unless_stopped_since(&self, stops: u64, announce: impl FnOnce()) -> bool {
        let _state = self.state.lock().unwrap();
        if *self.stops.borrow() != stops {
            return false;
        }
        announce();
        true
    }

    fn publish(&self, state: &State, stage: Stage) {
        let lane = &state.lanes[stage.index()];
        self.status[stage.index()].send_replace(QueueStatus {
            stage,
            current: lane.current.clone(),
            waiting: lane
                .waiting
                .iter()
                .map(|i| Waiting {
                    stage: i.stage,
                    subject: i.subject.clone(),
                    show_ms: millis(i.show),
                    on_air: i.simulated || (self.on_air)(i.stage),
                })
                .collect(),
            gap_ms: millis(self.gap),
        });
    }
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// Presents one overlay's waiting items in order, each after the previous one has shown. An item whose overlay is not open
/// is skipped without waiting: nobody would see it. An emergency stop ends the wait of the one playing; a skip
/// ends it and keeps the gap before the next.
async fn play(presenter: Arc<Presenter>, stage: Stage) {
    let lane = stage.index();
    loop {
        // Taken, checked and marked as playing in one step under the lock stop() takes, with the stop signal read
        // there too: a stop after this ends the item, a stop before it never sees it.
        let next = {
            let mut state = presenter.state.lock().unwrap();
            match state.lanes[lane].waiting.pop_front() {
                None => None,
                Some(item) => {
                    let taken = if item.simulated || (presenter.on_air)(item.stage) {
                        state.lanes[lane].simulated = item.simulated;
                        state.lanes[lane].stopped_unseen = false;
                        state.lanes[lane].current = Some(Playing {
                            stage: item.stage,
                            subject: item.subject.clone(),
                            show_ms: millis(item.show),
                            started_at: time::millis(Timestamp::now()),
                            problem: None,
                        });
                        Ok((
                            item,
                            presenter.stops.subscribe(),
                            presenter.skips[lane].subscribe(),
                        ))
                    } else {
                        tracing::debug!(stage = ?item.stage, "overlay not open, item skipped");
                        Err(item.done)
                    };
                    presenter.publish(&state, stage);
                    Some(taken)
                }
            }
        };
        let (item, mut stops, mut skips) = match next {
            Some(Ok(taken)) => taken,
            Some(Err(done)) => {
                report(done, Outcome::OffAir);
                continue;
            }
            None => {
                // A notify sent since the queue was found empty is kept, so nothing waits forever.
                presenter.ready[lane].notified().await;
                continue;
            }
        };
        let Item {
            show,
            ready,
            present,
            done,
            ..
        } = item;
        let mut ended = None;
        if let Some(ready) = ready {
            tokio::select! {
                _ = ready => {}
                _ = stops.changed() => ended = Some(Outcome::Stopped),
                _ = skips.changed() => ended = Some(Outcome::Skipped),
            }
        }
        // Checked and published under the lock stop() and skip() take, so neither is ever followed by this item's
        // picture.
        let shown = {
            let mut state = presenter.state.lock().unwrap();
            if ended.is_none() && stops.has_changed().unwrap_or(false) {
                ended = Some(Outcome::Stopped);
            }
            if ended.is_none() && skips.has_changed().unwrap_or(false) {
                ended = Some(Outcome::Skipped);
            }
            // A rehearsal's stop wakes the player as a skip does.
            if ended == Some(Outcome::Skipped) && state.lanes[lane].stopped_unseen {
                ended = Some(Outcome::Stopped);
            }
            let shown = if ended.is_some() {
                Shown::No
            } else {
                present()
            };
            if shown != Shown::No {
                state.lanes[lane].show = Some(Show {
                    ends: tokio::time::Instant::now() + show,
                    cut: None,
                });
            }
            if shown == Shown::WithoutSound
                && let Some(playing) = &mut state.lanes[lane].current
            {
                playing.problem = Some(Problem::SoundMissing);
                presenter.publish(&state, stage);
            }
            shown
        };
        let mut outcome = match (ended, shown) {
            (Some(outcome), _) => outcome,
            (None, Shown::No) => Outcome::Declined,
            (None, shown) => {
                let full = match shown {
                    Shown::WithoutSound => Outcome::SoundMissing,
                    _ => Outcome::Played,
                };
                let ends = presenter.state.lock().unwrap().lanes[lane]
                    .show
                    .as_ref()
                    .map(|show| show.ends);
                // Only wakes the player; the outcome is read under the lock below. The stop is watched on a clone, so
                // the gap still sees it.
                let mut stopped = stops.clone();
                tokio::select! {
                    _ = tokio::time::sleep_until(ends.expect("set when it was shown")) => {}
                    _ = stopped.changed() => {}
                    _ = skips.changed() => {}
                }
                full
            }
        };
        // The item is over when it ends, so a skip or stop in the gap after it cannot touch its outcome.
        {
            let mut state = presenter.state.lock().unwrap();
            state.lanes[lane].current = None;
            if let Some(cut) = state.lanes[lane].show.take().and_then(|show| show.cut) {
                outcome = cut;
            }
            presenter.publish(&state, stage);
        }
        report(done, outcome);
        // The gap before the next item follows a finished or skipped item, not a stopped or declined one.
        if matches!(
            outcome,
            Outcome::Played | Outcome::SoundMissing | Outcome::Skipped
        ) {
            tokio::select! {
                _ = tokio::time::sleep(presenter.gap) => {}
                _ = stops.changed() => {}
            }
        }
    }
}

/// One item a module queued, and what became of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentItem {
    /// Unique in this launch.
    pub id: u64,
    /// What it was queued for, in its module's terms (e.g. a redemption's Twitch ID); `None` when nothing is
    /// recorded for it (a simulation).
    pub key: Option<String>,
    pub subject: Subject,
    pub source: crate::events::Source,
    /// RFC 3339, UTC.
    pub queued_at: String,
    /// `None` while it waits or plays.
    pub outcome: Option<Outcome>,
}

/// What became of the latest items one module queued (in memory, this launch only), newest first.
#[derive(Clone, Default)]
pub struct Recent {
    items: Arc<Mutex<(u64, VecDeque<RecentItem>)>>,
}

impl Recent {
    /// How many it keeps.
    pub const KEEP: usize = 50;

    /// Records an item as queued; give the returned callback to its [`Item::done`] to record its outcome.
    pub fn record(
        &self,
        key: Option<String>,
        subject: Subject,
        source: crate::events::Source,
    ) -> Box<dyn FnOnce(Outcome) + Send> {
        let id = {
            let mut items = self.items.lock().unwrap();
            items.0 += 1;
            let id = items.0;
            items.1.push_front(RecentItem {
                id,
                key,
                subject,
                source,
                queued_at: time::millis(Timestamp::now()),
                outcome: None,
            });
            items.1.truncate(Self::KEEP);
            id
        };
        let items = self.items.clone();
        Box::new(move |outcome| {
            // An item pushed out of the list meanwhile is simply not found.
            if let Some(r) = items.lock().unwrap().1.iter_mut().find(|r| r.id == id) {
                r.outcome = Some(outcome);
            }
        })
    }

    /// Newest first.
    pub fn list(&self) -> Vec<RecentItem> {
        self.items.lock().unwrap().1.iter().cloned().collect()
    }
}

/// `presentation.redemption_played` in the outbox: what one Twitch redemption showed and how it ended. Sent by the
/// module that showed it (check-in card, reward sound, reward media) once its item ends; simulated and test items
/// never send it. The redemption module keeps it with the record.
pub const REDEMPTION_PLAYED: &str = "presentation.redemption_played";

/// What a redemption showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlayedKind {
    Card,
    Sound,
    Media,
}

/// How it ended: an [`Outcome`], or `file_missing` for media whose file was gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlayResult {
    Played,
    SoundMissing,
    FileMissing,
    OffAir,
    Declined,
    Skipped,
    Cleared,
    Stopped,
    QueueFull,
}

impl From<Outcome> for PlayResult {
    fn from(o: Outcome) -> Self {
        match o {
            Outcome::Played => Self::Played,
            Outcome::SoundMissing => Self::SoundMissing,
            Outcome::OffAir => Self::OffAir,
            Outcome::Declined => Self::Declined,
            Outcome::Skipped => Self::Skipped,
            Outcome::Cleared => Self::Cleared,
            Outcome::Stopped => Self::Stopped,
            Outcome::QueueFull => Self::QueueFull,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedemptionPlayed {
    /// The Twitch redemption ID.
    pub redemption_id: String,
    pub what: PlayedKind,
    pub result: PlayResult,
}

/// Sends a [`RedemptionPlayed`]; the host publishes it to the outbox.
pub type ReportPlayed = Arc<dyn Fn(RedemptionPlayed) + Send + Sync>;

/// Where a module sends [`RedemptionPlayed`]: nowhere until the host connects it, once the outbox exists (it is
/// built after the modules, since it takes their subscriptions).
#[derive(Clone, Default)]
pub struct PlayedReporter(Arc<std::sync::OnceLock<ReportPlayed>>);

impl PlayedReporter {
    /// The first connection stays.
    pub fn connect(&self, report: ReportPlayed) {
        let _ = self.0.set(report);
    }

    pub fn send(&self, played: RedemptionPlayed) {
        if let Some(report) = self.0.get() {
            report(played);
        }
    }
}

/// `done` that also reports what Twitch redemption `redemption` showed, with the result `result` makes of its
/// outcome.
pub fn reporting(
    done: Box<dyn FnOnce(Outcome) + Send>,
    report: PlayedReporter,
    redemption: String,
    what: PlayedKind,
    result: impl FnOnce(Outcome) -> PlayResult + Send + 'static,
) -> Box<dyn FnOnce(Outcome) + Send> {
    Box::new(move |outcome| {
        done(outcome);
        report.send(RedemptionPlayed {
            redemption_id: redemption,
            what,
            result: result(outcome),
        });
    })
}

#[cfg(test)]
mod tests;
