//! Adapters: the admin API (behind the admin token, added by the host), the remote console's part, the read-only
//! sound file route and the overlay events.

pub(crate) mod http;

use std::{path::PathBuf, sync::Arc};

use serde::{Deserialize, Serialize};
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    modules::Modules,
    presentation::Presenter,
};
use utoipa::{OpenApi, ToSchema};

use crate::{
    application::SoundService,
    domain::{Cue, CuePoint},
};
use toolkit_core::time::{self, Timestamp};

pub use http::{console_routes, file_routes, routes};

/// A library sound to play: `url` is its file (`/sounds/{id}`), `volume` 0–100 (%).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PlaySound {
    pub url: String,
    pub volume: u8,
}

impl PlaySound {
    /// `Some` for a single library sound; `None` for anything else (see [`SoundCue::from_cue`]).
    pub fn from_cue(cue: Cue) -> Option<Self> {
        match cue {
            Cue::File { id, volume } => Some(Self {
                url: format!("/sounds/{id}"),
                volume,
            }),
            _ => None,
        }
    }
}

/// One sound start of a combo's timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TimelinePoint {
    /// The member's file (`/sounds/{id}`).
    pub url: String,
    /// Milliseconds after the timeline begins.
    pub at_ms: u64,
    /// 0–100 (%): the step's volume times the combo's and the master volume (never the member's own).
    pub volume: u8,
}

/// A combo as the whole timeline: the overlay schedules every point itself, so the sounds overlap exactly as
/// planned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlayTimeline {
    /// In start order; the members still in the library, so it may be empty.
    pub timeline: Vec<TimelinePoint>,
    /// Where the last sound ends; the Host holds the presentation queue this long.
    pub duration_ms: u64,
}

/// What a sound payload plays: one library sound, or a combo's timeline. A single sound is `{url, volume}`, as it
/// was before combos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum SoundCue {
    Sound(PlaySound),
    Timeline(PlayTimeline),
}

impl SoundCue {
    /// `None` when nothing from the library plays.
    pub fn from_cue(cue: Cue) -> Option<Self> {
        match cue {
            file @ Cue::File { .. } => PlaySound::from_cue(file).map(Self::Sound),
            Cue::Timeline { points, length, .. } => Some(Self::Timeline(PlayTimeline {
                timeline: points.into_iter().map(Into::into).collect(),
                duration_ms: u64::try_from(length.as_millis()).unwrap_or(u64::MAX),
            })),
            Cue::BuiltIn { .. } | Cue::Silent => None,
        }
    }
}

impl From<CuePoint> for TimelinePoint {
    fn from(p: CuePoint) -> Self {
        Self {
            url: format!("/sounds/{}", p.id),
            at_ms: p.at_ms,
            volume: p.volume,
        }
    }
}

const PLAY: &str = "sound.play";
const PLAY_VERSION: u32 = 1;
const STOPPED: &str = "sound.stopped";
const STOPPED_VERSION: u32 = 1;

/// A `sound.play` event exactly as `/ws/overlay` sends it: a reward sound for `/overlay/sound/`, which plays them
/// one at a time in order. Not kept in snapshots, so nothing replays after a reload or restart.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SoundPlayEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: SoundPlayType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: SoundCue,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum SoundPlayType {
    #[serde(rename = "sound.play")]
    SoundPlay,
}

/// A `sound.stopped` event exactly as `/ws/overlay` sends it: `/overlay/sound/` silences the test sound playing
/// (`sound.play` with `source=simulation`) and drops the waiting ones; reward sounds play on. Not kept in snapshots.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SoundStoppedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: SoundStoppedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: SoundStoppedPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum SoundStoppedType {
    #[serde(rename = "sound.stopped")]
    SoundStopped,
}

/// Empty: the event itself is the stop.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SoundStoppedPayload {}

impl SoundService {
    /// Plays reward sounds as `presenter` paces them, and test sounds at once, by publishing on `bus`.
    pub fn new(
        data_dir: PathBuf,
        modules: Arc<Modules>,
        bus: Arc<EventBus>,
        presenter: Arc<Presenter>,
    ) -> Self {
        let stopping = bus.clone();
        Self::with_player(
            data_dir,
            modules,
            presenter,
            move |cue, source| publish_play(&bus, cue, source),
            move || publish_stopped(&stopping),
        )
    }
}

fn publish_stopped(bus: &EventBus) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: STOPPED,
        version: STOPPED_VERSION,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::Simulation,
        payload: serde_json::json!({}),
    });
}

fn publish_play(bus: &EventBus, cue: Cue, source: Source) {
    let payload = SoundCue::from_cue(cue);
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: PLAY,
        version: PLAY_VERSION,
        occurred_at: time::millis(Timestamp::now()),
        source,
        payload: serde_json::to_value(payload).expect("serializable"),
    });
}

/// The sound an alert plays: the overlay's built-in one, none, or a library sound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlertSound {
    /// `volume`: 0–100, the event's built-in sound volume with the master volume applied.
    BuiltIn {
        volume: u8,
    },
    Silent,
    File {
        url: String,
        volume: u8,
    },
    /// A combo: every sound with its start time, played as one timeline.
    #[serde(rename_all = "camelCase")]
    Timeline {
        timeline: Vec<TimelinePoint>,
        duration_ms: u64,
    },
}

impl From<Cue> for AlertSound {
    fn from(cue: Cue) -> Self {
        match cue {
            Cue::BuiltIn { volume } => Self::BuiltIn { volume },
            Cue::Silent => Self::Silent,
            Cue::File { id, volume } => Self::File {
                url: format!("/sounds/{id}"),
                volume,
            },
            Cue::Timeline { points, length, .. } => Self::Timeline {
                timeline: points.into_iter().map(Into::into).collect(),
                duration_ms: u64::try_from(length.as_millis()).unwrap_or(u64::MAX),
            },
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        http::list_sounds,
        http::import_sound,
        http::update_sound,
        http::create_combo,
        http::update_combo,
        http::delete_sound,
        http::set_slot,
        http::play_sound,
        http::stop_test_sounds,
        http::set_duration,
        http::set_volume
    ),
    components(schemas(SoundPlayEvent, SoundStoppedEvent))
)]
struct SoundApi;

/// This module's part of the Host's OpenAPI document.
pub fn openapi() -> utoipa::openapi::OpenApi {
    SoundApi::openapi()
}

#[cfg(test)]
mod tests;
