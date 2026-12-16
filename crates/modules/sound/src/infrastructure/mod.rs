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

use crate::{application::SoundService, domain::Cue};
use toolkit_core::time::{self, Timestamp};

pub use http::{console_routes, file_routes, routes};

/// A library sound to play: `url` is its file (`/sounds/{id}`), `volume` 0–100 (%).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct PlaySound {
    pub url: String,
    pub volume: u8,
}

impl PlaySound {
    /// `None` when nothing from the library plays.
    pub fn from_cue(cue: Cue) -> Option<Self> {
        match cue {
            Cue::File { id, volume } => Some(Self {
                url: format!("/sounds/{id}"),
                volume,
            }),
            Cue::BuiltIn { .. } | Cue::Silent => None,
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
    payload: PlaySound,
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
            move |id, volume, source| publish_play(&bus, id, volume, source),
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

fn publish_play(bus: &EventBus, id: &str, volume: u8, source: Source) {
    let payload = PlaySound::from_cue(Cue::File {
        id: id.into(),
        volume,
    });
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
