//! Adapters: the admin API (behind the admin token, added by the host), the remote console's part, the read-only
//! music file route and the player's overlay events.

pub(crate) mod http;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    modules::Modules,
};
use utoipa::{OpenApi, ToSchema};

use crate::application::{
    BgmService,
    player::{BgmPlayer, PlayState, PlayerStatus},
};
use toolkit_core::time::{self, Timestamp};

pub use http::{console_routes, file_routes, routes};

const PLAYER: &str = "bgm.player";
const PLAYER_VERSION: u32 = 1;
const TEST: &str = "bgm.test";
const TEST_VERSION: u32 = 1;
/// How long a test plays.
const TEST_MS: u32 = 5000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlayStateName {
    Stopped,
    Playing,
    Paused,
}

/// The scene rule that started the music. `name` is broadcaster text: render it as text.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PlayerRule {
    pub id: String,
    pub name: String,
}

/// The track playing. `title` is broadcaster text: render it as text.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlayerTrack {
    pub id: String,
    pub title: String,
    /// Its file: `/music/{id}`.
    pub url: String,
    pub duration_ms: u32,
}

/// The `payload` of a `bgm.player` event. The track is at `positionMs` at the event's `occurredAt`, and goes on
/// from there only while `state` is `playing` and `onAir` is true.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BgmPlayerPayload {
    pub state: PlayStateName,
    /// The playlist chosen last; kept after a stop.
    #[schema(required)]
    pub playlist: Option<String>,
    /// `null` while stopped.
    #[schema(required)]
    pub track: Option<PlayerTrack>,
    pub position_ms: u64,
    /// A music overlay is open in OBS; without one nothing plays and the position stands still.
    pub on_air: bool,
    pub shuffle: bool,
    /// 0–100 (%).
    pub volume: u8,
    /// `null` once the player is used by hand, and while stopped.
    #[schema(required)]
    pub rule: Option<PlayerRule>,
    /// The track's place in this run's play order, from 0; `null` while stopped.
    #[schema(required)]
    pub track_index: Option<u32>,
    #[schema(required)]
    pub track_count: Option<u32>,
}

impl From<&PlayerStatus> for BgmPlayerPayload {
    fn from(s: &PlayerStatus) -> Self {
        Self {
            state: match s.state {
                PlayState::Stopped => PlayStateName::Stopped,
                PlayState::Playing => PlayStateName::Playing,
                PlayState::Paused => PlayStateName::Paused,
            },
            playlist: s.playlist.clone(),
            track: s.track.as_ref().map(|t| PlayerTrack {
                id: t.id.clone(),
                title: t.title.clone(),
                url: format!("/music/{}", t.id),
                duration_ms: t.duration_ms,
            }),
            position_ms: s.position_ms,
            on_air: s.on_air,
            shuffle: s.shuffle,
            volume: s.volume,
            rule: s.rule.as_ref().map(|r| PlayerRule {
                id: r.id.clone(),
                name: r.name.clone(),
            }),
            track_index: s.track_index,
            track_count: s.track_count,
        }
    }
}

/// A `bgm.player` event exactly as `/ws/overlay` sends it; the snapshot keeps only the latest one.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BgmPlayerEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: BgmPlayerType,
    pub version: u32,
    pub seq: u64,
    pub occurred_at: String,
    pub source: Source,
    pub payload: BgmPlayerPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub enum BgmPlayerType {
    #[serde(rename = "bgm.player")]
    BgmPlayer,
}

/// The `payload` of a `bgm.test` event: the music overlay plays `track` from its start at `volume` for `durationMs`,
/// on its own and not as the player, and stops early when the player starts playing.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BgmTestPayload {
    pub track: PlayerTrack,
    /// 0–100 (%).
    pub volume: u8,
    pub duration_ms: u32,
}

/// A `bgm.test` event exactly as `/ws/overlay` sends it; never kept in snapshots.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BgmTestEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: BgmTestType,
    pub version: u32,
    pub seq: u64,
    pub occurred_at: String,
    pub source: Source,
    pub payload: BgmTestPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub enum BgmTestType {
    #[serde(rename = "bgm.test")]
    BgmTest,
}

/// Starts the player, publishing every status as `bgm.player` (kept in snapshots); needs a Tokio runtime.
/// `on_air` says whether a music overlay is open, re-read whenever `changes` ticks.
pub fn start(
    service: Arc<BgmService>,
    modules: Arc<Modules>,
    bus: Arc<EventBus>,
    on_air: impl Fn() -> bool + Send + Sync + 'static,
    changes: watch::Receiver<()>,
) -> Arc<BgmPlayer> {
    bus.retain(PLAYER, 1);
    BgmPlayer::start(service, modules, on_air, changes, move |status| {
        bus.publish(Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: PLAYER,
            version: PLAYER_VERSION,
            occurred_at: time::millis(Timestamp::now()),
            source: Source::System,
            payload: serde_json::to_value(BgmPlayerPayload::from(status))
                .expect("player status serializes"),
        });
    })
}

#[derive(OpenApi)]
#[openapi(
    paths(
        http::list_music,
        http::import_music,
        http::update_track,
        http::set_duration,
        http::delete_track,
        http::set_playlists,
        http::set_playlist_tracks,
        http::create_playlist,
        http::rename_playlist,
        http::delete_playlist,
        http::set_scene_rules,
        http::control_player,
        http::set_player_options,
        http::test_player
    ),
    components(schemas(BgmPlayerEvent, BgmTestEvent))
)]
struct BgmApi;

/// This module's part of the Host's OpenAPI document.
pub fn openapi() -> utoipa::openapi::OpenApi {
    BgmApi::openapi()
}

#[cfg(test)]
mod tests;
