//! Admin API (behind the admin token, added by the host), the remote console's part and the read-only music file
//! route.

use std::{io::SeekFrom, sync::Arc};

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{
        DefaultBodyLimit, Path, Query, State,
        rejection::{BytesRejection, JsonRejection, QueryRejection},
    },
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    settings::{BgmSettings, MusicEntry, Playlist, SceneRule},
};
use utoipa::{IntoParams, ToSchema};

use super::{BgmTestPayload, PlayerTrack, TEST, TEST_MS, TEST_VERSION};
use crate::{
    application::{
        BgmError, BgmService,
        player::{BgmPlayer, Command},
    },
    domain::MAX_BYTES,
};
use toolkit_core::time::{self, Timestamp};

/// Same shape as the host's admin error body: a stable `<area>.<reason>` code.
#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    code: String,
}

fn error(status: StatusCode, code: &str) -> Response {
    (status, Json(ErrorBody { code: code.into() })).into_response()
}

fn bgm_error(e: BgmError) -> Response {
    let status = match &e {
        BgmError::UnsupportedType | BgmError::Invalid | BgmError::NoPlaylist => {
            StatusCode::BAD_REQUEST
        }
        BgmError::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        BgmError::NotFound => StatusCode::NOT_FOUND,
        BgmError::NothingToPlay | BgmError::Off | BgmError::Playing => StatusCode::CONFLICT,
        BgmError::SaveFailed(io) => {
            tracing::error!(code = "music.save_failed", error = %io, "music library not saved");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    error(status, &e.to_string())
}

/// One imported track. `title` is broadcaster text: render it as text. Its file is `GET /music/{id}`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Track {
    pub id: String,
    pub title: String,
    /// How long it plays; `null` until the admin window has measured it (`PUT /api/admin/music/{id}/duration`).
    #[schema(required)]
    pub duration_ms: Option<u32>,
    /// Its file is gone from the music folder (deleted outside the app).
    pub missing: bool,
    /// The names of the scene rules whose playlist has it; the admin UI lists them before deleting it.
    pub used_by: Vec<String>,
}

fn track(s: &BgmService, bgm: &BgmSettings, e: MusicEntry) -> Track {
    let lists: Vec<&str> = bgm
        .playlists
        .iter()
        .filter(|p| p.tracks.contains(&e.id))
        .map(|p| p.id.as_str())
        .collect();
    Track {
        missing: s.file_missing(&e),
        used_by: rules_using(bgm, |p| lists.contains(&p)),
        id: e.id,
        title: e.title,
        duration_ms: e.duration_ms,
    }
}

/// The names of the scene rules whose playlist passes `playlist`.
fn rules_using(bgm: &BgmSettings, playlist: impl Fn(&str) -> bool) -> Vec<String> {
    bgm.scene_rules
        .iter()
        .filter(|r| r.playlist.as_deref().is_some_and(&playlist))
        .map(|r| r.name.clone())
        .collect()
}

/// A playlist. `name` is broadcaster text: render it as text.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct MusicPlaylist {
    pub id: String,
    pub name: String,
    /// Track IDs in play order.
    pub tracks: Vec<String>,
    /// The names of the scene rules that play it; the admin UI lists them before deleting it.
    pub used_by: Vec<String>,
}

fn playlist(bgm: &BgmSettings, p: Playlist) -> MusicPlaylist {
    MusicPlaylist {
        used_by: rules_using(bgm, |id| id == p.id),
        id: p.id,
        name: p.name,
        tracks: p.tracks,
    }
}

/// A playlist that plays on some OBS scenes. `name` and `scenes` are broadcaster text: render them as text.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SceneRuleBody {
    /// Empty for a new rule; the Host gives it one.
    pub id: String,
    /// 1–100 characters after trimming.
    pub name: String,
    /// OBS scene names, compared without regard to case; at most 256 characters each.
    pub scenes: Vec<String>,
    /// `null` once its playlist was deleted; an enabled rule needs one.
    #[schema(required)]
    pub playlist: Option<String>,
    pub shuffle: bool,
    /// 0–100 (%).
    pub volume: u8,
    /// Switching to one of its scenes starts its playlist.
    pub autoplay: bool,
    /// Switching away to a scene whose rule does not autoplay stops the music.
    pub stop_on_leave: bool,
    pub enabled: bool,
}

impl From<SceneRule> for SceneRuleBody {
    fn from(r: SceneRule) -> Self {
        Self {
            id: r.id,
            name: r.name,
            scenes: r.scenes,
            playlist: r.playlist,
            shuffle: r.shuffle,
            volume: r.volume,
            autoplay: r.autoplay,
            stop_on_leave: r.stop_on_leave,
            enabled: r.enabled,
        }
    }
}

impl From<SceneRuleBody> for SceneRule {
    fn from(r: SceneRuleBody) -> Self {
        Self {
            id: r.id,
            name: r.name,
            scenes: r.scenes,
            playlist: r.playlist,
            shuffle: r.shuffle,
            volume: r.volume,
            autoplay: r.autoplay,
            stop_on_leave: r.stop_on_leave,
            enabled: r.enabled,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct MusicLibrary {
    /// In import order.
    pub tracks: Vec<Track>,
    pub playlists: Vec<MusicPlaylist>,
    pub scene_rules: Vec<SceneRuleBody>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ImportQuery {
    /// The original file name: its extension must match the content; the rest becomes the title.
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TrackUpdate {
    /// 1–100 characters after trimming.
    pub title: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TrackDuration {
    /// How long the track plays, 1 ms to 24 hours.
    pub duration_ms: u32,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TrackPlaylists {
    /// Every playlist the track should be in; it joins the end of new ones and leaves the others.
    pub playlists: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PlaylistTracks {
    /// The playlist's songs in play order, none twice.
    pub tracks: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PlaylistName {
    /// 1–100 characters after trimming.
    pub name: String,
}

/// What to do with the player.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PlayerControl {
    /// Starts `playlist` (or the last chosen one) from its start, or resumes it when it is paused.
    Play {
        #[serde(default)]
        playlist: Option<String>,
    },
    Pause,
    Next,
    /// Within the first 3 seconds the track before; later the same track from its start.
    Previous,
    Stop,
    /// Moves within the track playing; past its end, the next one starts.
    Seek {
        position_ms: u64,
    },
}

impl From<PlayerControl> for Command {
    fn from(c: PlayerControl) -> Self {
        match c {
            PlayerControl::Play { playlist } => Self::Play { playlist },
            PlayerControl::Pause => Self::Pause,
            PlayerControl::Next => Self::Next,
            PlayerControl::Previous => Self::Previous,
            PlayerControl::Stop => Self::Stop,
            PlayerControl::Seek { position_ms } => Self::Seek { position_ms },
        }
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct PlayerOptions {
    /// 0–100 (%).
    pub volume: u8,
    /// Random order instead of the playlist's own.
    pub shuffle: bool,
}
/// The admin API.
pub fn routes(service: Arc<BgmService>, player: Arc<BgmPlayer>, bus: Arc<EventBus>) -> Router {
    Router::new()
        .route(
            "/api/admin/music",
            get(list_music)
                .post(import_music)
                .layer(DefaultBodyLimit::max(MAX_BYTES)),
        )
        .route("/api/admin/music/{id}", put(update_track))
        .route("/api/admin/music/{id}/duration", put(set_duration))
        .route("/api/admin/music/playlists", post(create_playlist))
        .route("/api/admin/music/scene-rules", put(set_scene_rules))
        .route(
            "/api/admin/music/playlists/{id}",
            put(rename_playlist).delete(delete_playlist),
        )
        .with_state(service)
        .merge(
            Router::new()
                .route("/api/admin/music/{id}", delete(delete_track))
                .route("/api/admin/music/{id}/playlists", put(set_playlists))
                .route(
                    "/api/admin/music/playlists/{id}/tracks",
                    put(set_playlist_tracks),
                )
                .route("/api/admin/music/player", post(control_player))
                .route("/api/admin/music/player/options", put(set_player_options))
                .with_state(player.clone()),
        )
        .merge(
            Router::new()
                .route("/api/admin/music/player/test", post(test_player))
                .with_state((player, bus)),
        )
}

/// The remote console's part (docs/design/pairing.md §7): play, pause and next only. The console listener adds its own
/// checks.
pub fn console_routes(player: Arc<BgmPlayer>) -> Router {
    Router::new()
        .route("/api/console/music/player", post(console_player))
        .with_state(player)
}

/// What the console may do with the player: no playlist choice, seeking or stopping.
#[derive(Debug, Deserialize)]
// Empty struct variants: serde ignores extra fields on unit variants, even with `deny_unknown_fields`.
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum ConsoleControl {
    /// Resumes, or starts the last chosen playlist.
    Play {},
    Pause {},
    Next {},
}

async fn console_player(
    State(player): State<Arc<BgmPlayer>>,
    body: Result<Json<ConsoleControl>, JsonRejection>,
) -> Response {
    let Ok(Json(control)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    let command = match control {
        ConsoleControl::Play {} => Command::Play { playlist: None },
        ConsoleControl::Pause {} => Command::Pause,
        ConsoleControl::Next {} => Command::Next,
    };
    match player.command(command) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bgm_error(e),
    }
}

/// The read-only music file route for the music overlay and the admin UI's preview; it needs no token.
pub fn file_routes(service: Arc<BgmService>) -> Router {
    Router::new()
        .route("/music/{id}", get(music_file))
        .with_state(service)
}

#[utoipa::path(
    get,
    path = "/api/admin/music",
    tag = "admin",
    responses((status = 200, body = MusicLibrary))
)]
pub(crate) async fn list_music(State(s): State<Arc<BgmService>>) -> Json<MusicLibrary> {
    let bgm = s.library();
    Json(MusicLibrary {
        tracks: bgm
            .library
            .iter()
            .cloned()
            .map(|e| track(&s, &bgm, e))
            .collect(),
        playlists: bgm
            .playlists
            .iter()
            .cloned()
            .map(|p| playlist(&bgm, p))
            .collect(),
        scene_rules: bgm.scene_rules.into_iter().map(Into::into).collect(),
    })
}

/// Copies an MP3, WAV or OGG file (at most 50 MB) into the music library. The body is the file itself.
#[utoipa::path(
    post,
    path = "/api/admin/music",
    tag = "admin",
    params(ImportQuery),
    request_body(content = String, content_type = "application/octet-stream", description = "The music file"),
    responses(
        (status = 200, body = Track),
        (status = 400, description = "`music.unsupported_type`: not an MP3, WAV or OGG file (by extension and content)", body = ErrorBody),
        (status = 413, description = "`music.too_large`: larger than 50 MB", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn import_music(
    State(s): State<Arc<BgmService>>,
    query: Result<Query<ImportQuery>, QueryRejection>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let Ok(Query(q)) = query else {
        return error(StatusCode::BAD_REQUEST, "music.unsupported_type");
    };
    let bytes = match body {
        Ok(b) => b,
        Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return bgm_error(BgmError::TooLarge);
        }
        Err(_) => return error(StatusCode::BAD_REQUEST, "music.unsupported_type"),
    };
    match s.import(&q.name, &bytes) {
        Ok(entry) => Json(track(&s, &s.library(), entry)).into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Renames a track.
#[utoipa::path(
    put,
    path = "/api/admin/music/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = TrackUpdate,
    responses(
        (status = 200, body = Track),
        (status = 400, description = "`music.invalid`: an empty title", body = ErrorBody),
        (status = 404, description = "`music.not_found`", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn update_track(
    State(s): State<Arc<BgmService>>,
    Path(id): Path<String>,
    body: Result<Json<TrackUpdate>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    match s.rename(&id, &b.title) {
        Ok(entry) => Json(track(&s, &s.library(), entry)).into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Records how long a track plays; the admin window measures each track after import, and unmeasured ones when
/// the music page opens.
#[utoipa::path(
    put,
    path = "/api/admin/music/{id}/duration",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = TrackDuration,
    responses(
        (status = 204),
        (status = 400, description = "`music.invalid`: not between 1 ms and 24 hours", body = ErrorBody),
        (status = 404, description = "`music.not_found`", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_duration(
    State(s): State<Arc<BgmService>>,
    Path(id): Path<String>,
    body: Result<Json<TrackDuration>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    match s.set_duration(&id, b.duration_ms) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Deletes a track, takes it out of every playlist, and deletes its file.
#[utoipa::path(
    delete,
    path = "/api/admin/music/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`music.not_found`", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn delete_track(
    State(player): State<Arc<BgmPlayer>>,
    Path(id): Path<String>,
) -> Response {
    match player.edit_playlists(|s| s.delete(&id)) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Chooses which playlists a track is in.
#[utoipa::path(
    put,
    path = "/api/admin/music/{id}/playlists",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = TrackPlaylists,
    responses(
        (status = 204),
        (status = 400, description = "`music.invalid`", body = ErrorBody),
        (status = 404, description = "`music.not_found`: no such track or playlist", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_playlists(
    State(player): State<Arc<BgmPlayer>>,
    Path(id): Path<String>,
    body: Result<Json<TrackPlaylists>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    match player.edit_playlists(|s| s.set_playlists(&id, &b.playlists)) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Adds an empty playlist at the end.
#[utoipa::path(
    post,
    path = "/api/admin/music/playlists",
    tag = "admin",
    request_body = PlaylistName,
    responses(
        (status = 200, body = MusicPlaylist),
        (status = 400, description = "`music.invalid`: an empty name", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn create_playlist(
    State(s): State<Arc<BgmService>>,
    body: Result<Json<PlaylistName>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    match s.create_playlist(&b.name) {
        Ok(p) => Json(playlist(&s.library(), p)).into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Renames a playlist.
#[utoipa::path(
    put,
    path = "/api/admin/music/playlists/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = PlaylistName,
    responses(
        (status = 200, body = MusicPlaylist),
        (status = 400, description = "`music.invalid`: an empty name", body = ErrorBody),
        (status = 404, description = "`music.not_found`", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn rename_playlist(
    State(s): State<Arc<BgmService>>,
    Path(id): Path<String>,
    body: Result<Json<PlaylistName>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    match s.rename_playlist(&id, &b.name) {
        Ok(p) => Json(playlist(&s.library(), p)).into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Replaces a playlist's songs: added, removed and reordered in one save. A run of the playlist takes it up at once.
#[utoipa::path(
    put,
    path = "/api/admin/music/playlists/{id}/tracks",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = PlaylistTracks,
    responses(
        (status = 204),
        (status = 400, description = "`music.invalid`: a track more than once", body = ErrorBody),
        (status = 404, description = "`music.not_found`: no such playlist or track", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_playlist_tracks(
    State(player): State<Arc<BgmPlayer>>,
    Path(id): Path<String>,
    body: Result<Json<PlaylistTracks>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    match player.edit_playlists(|s| s.set_tracks(&id, b.tracks)) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Deletes a playlist; its tracks stay in the library. The scene rules that played it lose it and are disabled.
#[utoipa::path(
    delete,
    path = "/api/admin/music/playlists/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`music.not_found`", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn delete_playlist(
    State(s): State<Arc<BgmService>>,
    Path(id): Path<String>,
) -> Response {
    match s.delete_playlist(&id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Replaces every scene rule, in order: the first enabled rule naming a scene plays on it. Saving does not apply
/// them to the scene on air; the next scene switch does.
#[utoipa::path(
    put,
    path = "/api/admin/music/scene-rules",
    tag = "admin",
    request_body = Vec<SceneRuleBody>,
    responses(
        (status = 200, body = Vec<SceneRuleBody>),
        (status = 400, description = "`music.invalid`: an empty name, a volume over 100, a scene name over 256 characters, an enabled rule without a playlist, or more than 100 rules", body = ErrorBody),
        (status = 404, description = "`music.not_found`: no such playlist", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_scene_rules(
    State(s): State<Arc<BgmService>>,
    body: Result<Json<Vec<SceneRuleBody>>, JsonRejection>,
) -> Response {
    let Ok(Json(rules)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    match s.set_scene_rules(rules.into_iter().map(Into::into).collect()) {
        Ok(saved) => Json(
            saved
                .into_iter()
                .map(SceneRuleBody::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Plays, pauses, skips, stops or seeks; the result arrives as a `bgm.player` event.
#[utoipa::path(
    post,
    path = "/api/admin/music/player",
    tag = "admin",
    request_body = PlayerControl,
    responses(
        (status = 204),
        (status = 400, description = "`music.invalid`: not a known action; `music.no_playlist`: no playlist chosen yet", body = ErrorBody),
        (status = 404, description = "`music.not_found`: no such playlist", body = ErrorBody),
        (status = 409, description = "`music.nothing_to_play`: none of its tracks can play (files gone, lengths not measured); `music.off`: the feature is turned off", body = ErrorBody),
    )
)]
pub(crate) async fn control_player(
    State(player): State<Arc<BgmPlayer>>,
    body: Result<Json<PlayerControl>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    match player.command(b.into()) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Sets the music volume and whether playlists play shuffled.
#[utoipa::path(
    put,
    path = "/api/admin/music/player/options",
    tag = "admin",
    request_body = PlayerOptions,
    responses(
        (status = 204),
        (status = 400, description = "`music.invalid`: a volume over 100", body = ErrorBody),
        (status = 500, description = "`music.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_player_options(
    State(player): State<Arc<BgmPlayer>>,
    body: Result<Json<PlayerOptions>, JsonRejection>,
) -> Response {
    let Ok(Json(b)) = body else {
        return error(StatusCode::BAD_REQUEST, "music.invalid");
    };
    match player.set_options(b.volume, b.shuffle) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => bgm_error(e),
    }
}

/// Plays the first playable track of the playlist chosen last on the music overlay for 5 seconds, as a `bgm.test`
/// event (`source=simulation`, not kept in snapshots). The player, its track and its position do not change.
#[utoipa::path(
    post,
    path = "/api/admin/music/player/test",
    tag = "admin",
    responses(
        (status = 204),
        (status = 409, description = "`music.nothing_to_play`: no playlist chosen yet, or none of its tracks can play; `music.playing`: the music is playing; `music.off`: the feature is turned off", body = ErrorBody),
    )
)]
pub(crate) async fn test_player(
    State((player, bus)): State<(Arc<BgmPlayer>, Arc<EventBus>)>,
) -> Response {
    // Published under the player's lock (see `BgmPlayer::test`).
    let sent = player.test(|test| {
        let payload = BgmTestPayload {
            track: PlayerTrack {
                url: format!("/music/{}", test.track.id),
                id: test.track.id,
                title: test.track.title,
                duration_ms: test.track.duration_ms,
            },
            volume: test.volume,
            duration_ms: TEST_MS,
        };
        bus.publish(Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: TEST,
            version: TEST_VERSION,
            occurred_at: time::millis(Timestamp::now()),
            source: Source::Simulation,
            payload: serde_json::to_value(payload).expect("test payload serializes"),
        });
    });
    if let Err(e) = sent {
        return bgm_error(e);
    }
    StatusCode::NO_CONTENT.into_response()
}

/// The most bytes one range request is answered with.
const RANGE_MAX: u64 = 1024 * 1024;

/// One `bytes=` range as `[start, end)` within `size`; `None` when it cannot be served.
// shortcut: a single range only, which is what browsers ask for when playing media.
fn byte_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let (first, last) = value.strip_prefix("bytes=")?.split_once('-')?;
    let (start, end) = match (first.parse::<u64>(), last.parse::<u64>()) {
        // The last `n` bytes.
        (Err(_), Ok(n)) if first.is_empty() => (size.saturating_sub(n), size),
        (Ok(start), Err(_)) if last.is_empty() => (start, size),
        (Ok(start), Ok(last)) => (start, last.saturating_add(1).min(size)),
        _ => return None,
    };
    (start < end).then_some((start, end))
}

/// A track's file with the Content-Type of its format, never sniffed. Answers byte ranges, so the overlay can start
/// in the middle of a track.
async fn music_file(
    State(s): State<Arc<BgmService>>,
    Path(id): Path<String>,
    request: HeaderMap,
) -> Response {
    let Some((path, format)) = s.file(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(mut file) = tokio::fs::File::open(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(size) = file.metadata().await.map(|m| m.len()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let range = match request.get(header::RANGE) {
        None => None,
        Some(v) => match v.to_str().ok().and_then(|v| byte_range(v, size)) {
            Some(r) => Some(r),
            None => {
                let mut res = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
                if let Ok(v) = HeaderValue::from_str(&format!("bytes */{size}")) {
                    res.headers_mut().insert(header::CONTENT_RANGE, v);
                }
                return res;
            }
        },
    };
    // A range is answered in pieces, so a long track is never read whole for one request; the player asks again.
    let range = range.map(|(start, end)| (start, end.min(start.saturating_add(RANGE_MAX))));
    let (start, end) = range.unwrap_or((0, size));
    let mut bytes = Vec::new();
    if file.seek(SeekFrom::Start(start)).await.is_err()
        || file
            .take(end - start)
            .read_to_end(&mut bytes)
            .await
            .is_err()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mut res = Response::new(Body::from(bytes));
    if range.is_some() {
        *res.status_mut() = StatusCode::PARTIAL_CONTENT;
        if let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{}/{size}", end - 1)) {
            res.headers_mut().insert(header::CONTENT_RANGE, v);
        }
    }
    let headers = res.headers_mut();
    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.content_type()),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}
