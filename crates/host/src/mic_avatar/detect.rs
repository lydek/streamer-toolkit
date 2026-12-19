//! 跳跳's mic: tells talking, idle and AFK apart from the volume meter of one OBS input and publishes the result as
//! `mic-avatar.state`. The meter is read only while something shows 跳跳 (its overlay, or the admin page) and the module
//! is on; when reading stops, the state goes back to `idle`, so a reconnect never gets a stale `talking`. The choice
//! of mic and the tuning live in `settings.json`; the mic is 跳跳's own, not the mixer's. Admin routes; the caller adds
//! the token check.

use std::{path::PathBuf, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use tokio::{sync::watch, time::Instant};
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    modules::{self, Modules},
    settings::{self, MicAvatarSettings},
    streaming::{InputMeter, StreamingState},
    time::{self, Timestamp},
};
use utoipa::ToSchema;

use crate::{
    admin::{ErrorBody, error},
    overlay::{Meters, OverlayConnections},
};

pub(crate) const STATE_EVENT: &str = "mic-avatar.state";
const STATE_VERSION: u32 = 1;
/// How often the meter is read while something shows 跳跳.
const POLL: Duration = Duration::from_millis(50);
/// The mixer's meter scale runs from here (`METER_MIN` in `apps/web/src/admin/mixer.ts`, which is private to that
/// file) to 0 dB, so the threshold line on the page sits where the bar reaches it.
const METER_MIN_DB: f32 = -60.0;
/// OBS's −∞ as the meters report it: silent.
const SILENT_DB: f32 = -100.0;
/// Smoothing 0-100 in milliseconds per step: the level must stay above the threshold for `smoothing * 2` ms before
/// it counts as talking, and below it for `smoothing * 5` ms before talking ends. Tune by ear.
const RISE_MS: u64 = 2;
const FALL_MS: u64 = 5;
/// OBS caps nothing, but a name this long is not a real input.
const MAX_NAME_LEN: usize = 256;
pub(crate) const MAX_AFK_MINUTES: u8 = 60;

/// What 跳跳 shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mood {
    Idle,
    Talking,
    Afk,
}

/// The `payload` of a `mic-avatar.state` event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct MicState {
    state: Mood,
}

/// A `mic-avatar.state` event exactly as `/ws/overlay` and `/ws/admin` send it; the snapshot keeps only the latest
/// one, published once with `idle` at start.
// The bus serializes its own envelope; the snapshot test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MicStateEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: MicStateType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: MicState,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum MicStateType {
    #[serde(rename = "mic-avatar.state")]
    MicState,
}

/// What the settings mean in dB and milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tune {
    threshold_db: f32,
    rise_ms: u64,
    fall_ms: u64,
    /// 0 never switches to AFK.
    afk_ms: u64,
}

impl From<&MicAvatarSettings> for Tune {
    fn from(s: &MicAvatarSettings) -> Self {
        Self {
            threshold_db: METER_MIN_DB + f32::from(s.threshold) / 100.0 * -METER_MIN_DB,
            rise_ms: u64::from(s.smoothing) * RISE_MS,
            fall_ms: u64::from(s.smoothing) * FALL_MS,
            afk_ms: u64::from(s.afk_minutes) * 60_000,
        }
    }
}

/// Where the state machine is; times are milliseconds on one clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Track {
    mood: Mood,
    /// Since when the level has stayed above the threshold.
    above_since: Option<u64>,
    /// Since when it has stayed below, while talking.
    below_since: Option<u64>,
    /// The last time the level was above the threshold while talking, or when reading started.
    quiet_since: u64,
}

impl Track {
    fn new(now: u64) -> Self {
        Self {
            mood: Mood::Idle,
            above_since: None,
            below_since: None,
            quiet_since: now,
        }
    }
}

/// The next state from the latest peak level (dB), `None` when there is no level to read (no mic, OBS down, input
/// gone): idle, and the AFK timer starts over. A level above the threshold for the smoothing time is talking, and it
/// stays so until the level has been below for the smoothing time; a shorter sound changes nothing, and does not
/// count as talking for AFK either. AFK counts from the last time it talked.
fn step(prev: Track, peak_db: Option<f32>, now: u64, tune: Tune) -> Track {
    let Some(db) = peak_db else {
        return Track::new(now);
    };
    let mut next = prev;
    let loud = db > tune.threshold_db;
    if loud {
        next.below_since = None;
        let since = *next.above_since.get_or_insert(now);
        if prev.mood == Mood::Talking || now.saturating_sub(since) >= tune.rise_ms {
            next.mood = Mood::Talking;
            next.quiet_since = now;
        }
    } else {
        next.above_since = None;
        if prev.mood == Mood::Talking {
            let since = *next.below_since.get_or_insert(now);
            if now.saturating_sub(since) >= tune.fall_ms {
                next.mood = Mood::Idle;
                next.below_since = None;
            }
        } else {
            next.below_since = None;
        }
    }
    if next.mood != Mood::Talking {
        let away = tune.afk_ms > 0 && now.saturating_sub(next.quiet_since) >= tune.afk_ms;
        next.mood = if away { Mood::Afk } else { Mood::Idle };
    }
    next
}

/// The chosen input's peak level in dB, `None` when there is nothing to read: no input chosen, OBS not connected (a
/// connected OBS always has a scene), or the input is not in OBS's list any more. A muted input, or one OBS does not
/// meter (it meters active inputs only, e.g. not one outside the scene on air), is silent, so AFK keeps counting.
fn reading(chosen: Option<&str>, state: &StreamingState, meters: &[InputMeter]) -> Option<f32> {
    let name = chosen?;
    if state.scenes.is_empty() {
        return None;
    }
    let input = state.inputs.iter().find(|i| i.name == name)?;
    if input.muted {
        return Some(SILENT_DB);
    }
    Some(
        meters
            .iter()
            .find(|m| m.name == name)
            .map_or(SILENT_DB, |m| m.peak_db),
    )
}

pub(crate) struct Detection {
    data_dir: PathBuf,
    /// The saved settings, followed by the reader at its next look.
    tune: watch::Sender<MicAvatarSettings>,
}

fn publish(bus: &EventBus, mood: Mood) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: STATE_EVENT,
        version: STATE_VERSION,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::System,
        payload: serde_json::to_value(MicState { state: mood }).expect("mic state serializes"),
    });
}

/// Publishes `idle` now (kept in the snapshot), then follows the mic while the module is on and something shows
/// 跳跳, publishing on change only. Needs a Tokio runtime.
pub(crate) fn start(
    data_dir: PathBuf,
    bus: Arc<EventBus>,
    modules: Arc<Modules>,
    watchers: Arc<OverlayConnections>,
    obs: watch::Receiver<StreamingState>,
    meters: Meters,
) -> Arc<Detection> {
    bus.retain(STATE_EVENT, 1);
    publish(&bus, Mood::Idle);
    let tune = watch::Sender::new(settings::load(&data_dir).mic_avatar);
    let settings = tune.subscribe();
    let (mut sockets, mut switches) = (watchers.changes(), modules.changes());
    tokio::spawn(async move {
        let origin = Instant::now();
        let mut tick = tokio::time::interval(POLL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let (mut track, mut published): (Option<Track>, Mood) = (None, Mood::Idle);
        loop {
            // Marked seen before reading, so a change while reading wakes the next turn.
            sockets.borrow_and_update();
            switches.borrow_and_update();
            let watched = modules.is_enabled(modules::MIC_AVATAR) && watchers.mic_avatar_watched();
            let mood = if watched {
                let now = u64::try_from(origin.elapsed().as_millis()).unwrap_or(u64::MAX);
                let prev = track.unwrap_or_else(|| Track::new(now));
                let (chosen, tune) = {
                    let s = settings.borrow();
                    (s.input.clone(), Tune::from(&*s))
                };
                let level = reading(chosen.as_deref(), &obs.borrow(), &meters());
                let next = step(prev, level, now, tune);
                track = Some(next);
                next.mood
            } else {
                track = None;
                Mood::Idle
            };
            if mood != published {
                publish(&bus, mood);
                published = mood;
            }
            tokio::select! {
                _ = tick.tick(), if watched => {}
                r = sockets.changed() => if r.is_err() { return },
                r = switches.changed() => if r.is_err() { return },
            }
        }
    });
    Arc::new(Detection { data_dir, tune })
}

pub(crate) fn routes(detection: Arc<Detection>) -> Router {
    Router::new()
        .route(
            "/api/admin/mic-avatar/detect",
            get(get_detect).put(put_detect),
        )
        .with_state(detection)
}

/// 跳跳's mic and tuning.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MicDetect {
    /// An OBS input's name (1 to 256 characters); `null`: not chosen. Not the mixer's mic.
    #[schema(required)]
    input: Option<String>,
    /// Speaking threshold, 0 to 100 % of the mixer meter's scale (-60 to 0 dB).
    threshold: u8,
    /// 0 to 100: how long the level must hold above (talking) or below (idle) the threshold before the state changes.
    smoothing: u8,
    /// 0 to 60 minutes without talking before AFK; 0 never switches.
    afk_minutes: u8,
}

impl From<MicAvatarSettings> for MicDetect {
    fn from(s: MicAvatarSettings) -> Self {
        Self {
            input: s.input,
            threshold: s.threshold,
            smoothing: s.smoothing,
            afk_minutes: s.afk_minutes,
        }
    }
}

impl MicDetect {
    fn valid(&self) -> bool {
        self.threshold <= 100
            && self.smoothing <= 100
            && self.afk_minutes <= MAX_AFK_MINUTES
            && self.input.as_ref().is_none_or(|name| {
                !name.is_empty()
                    && name.chars().count() <= MAX_NAME_LEN
                    && !name.chars().any(char::is_control)
            })
    }
}

/// The mic and tuning in use.
#[utoipa::path(
    get,
    path = "/api/admin/mic-avatar/detect",
    tag = "admin",
    responses((status = 200, body = MicDetect))
)]
pub(crate) async fn get_detect(State(d): State<Arc<Detection>>) -> Json<MicDetect> {
    Json(settings::load(&d.data_dir).mic_avatar.into())
}

/// Saves the mic and tuning; they take effect at once. The input is not checked against OBS, which may be closed.
#[utoipa::path(
    put,
    path = "/api/admin/mic-avatar/detect",
    tag = "admin",
    request_body = MicDetect,
    responses(
        (status = 204),
        (status = 400, description = "`mic_avatar.invalid_detect`: a value out of range", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn put_detect(
    State(d): State<Arc<Detection>>,
    body: Result<Json<MicDetect>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "mic_avatar.invalid_detect");
    };
    if !body.valid() {
        return error(StatusCode::BAD_REQUEST, "mic_avatar.invalid_detect");
    }
    let saved = settings::update(&d.data_dir, |s| {
        let mic = &mut s.mic_avatar;
        (mic.input, mic.threshold) = (body.input, body.threshold);
        (mic.smoothing, mic.afk_minutes) = (body.smoothing, body.afk_minutes);
    });
    let Ok(saved) = saved else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    };
    d.tune.send_replace(saved.mic_avatar);
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
mod tests;
