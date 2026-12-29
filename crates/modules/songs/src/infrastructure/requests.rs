//! Admin API for song requests (the 點歌 page); the Host puts these routes behind the admin token.

use std::{path::PathBuf, sync::Arc};

use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use serde::{Deserialize, Serialize};
use toolkit_core::{
    commands::CommandTable,
    modules::Modules,
    settings::{SongReplies, SongRules},
};
use utoipa::{OpenApi, ToSchema};

use super::{
    Songs, db,
    db::SqliteSongs,
    http::{ErrorBody, error},
};
use crate::{
    application::requests::{
        Changed, Hinted, RequestError, Requested, RequestsService, Say, Settle,
    },
    domain::{
        Song,
        requests::{Request, Review},
    },
};

pub type Requests = RequestsService<SqliteSongs>;

/// Song requests from the list in `songs`: replies go out through `say`, `changed` tells the page and the
/// overlay, redemptions are settled on Twitch through `settle`, `hinted` shows hints on the overlay, and `requested` hears each
/// viewer's request entering the queue. Call
/// [`Requests::announce`] and [`Requests::resume`] once at startup.
#[allow(clippy::too_many_arguments)]
pub fn start_requests(
    songs: &Songs,
    modules: Arc<Modules>,
    commands: Arc<CommandTable>,
    data_dir: PathBuf,
    say: Say,
    changed: Changed,
    settle: Settle,
    hinted: Hinted,
    requested: Requested,
) -> Arc<Requests> {
    Arc::new(RequestsService::new(
        songs, modules, commands, data_dir, say, changed, settle, hinted, requested,
    ))
}

fn request_error(e: RequestError) -> Response {
    let status = match e {
        RequestError::NotFound => StatusCode::NOT_FOUND,
        RequestError::Invalid | RequestError::InvalidRules | RequestError::InvalidKey => {
            StatusCode::BAD_REQUEST
        }
        RequestError::AlreadyQueued
        | RequestError::QueueFull
        | RequestError::NotAllowed
        | RequestError::NothingToPick
        | RequestError::Finished => StatusCode::CONFLICT,
        RequestError::Storage(_) | RequestError::SaveFailed => StatusCode::INTERNAL_SERVER_ERROR,
    };
    let code = match e {
        RequestError::Storage(_) => "songs.storage_failed".to_owned(),
        e => e.to_string(),
    };
    error(status, &code)
}

fn done(result: Result<(), RequestError>) -> Response {
    match result {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => request_error(e),
    }
}

/// A request. `title`, `artist` and `viewer` are text from the list or from chat, shown as text.
#[derive(Serialize, ToSchema)]
pub struct RequestView {
    id: String,
    /// `None` once the song was deleted from the list.
    #[schema(required)]
    song_id: Option<String>,
    title: String,
    artist: String,
    /// Who it is for (a display name); `None`: nobody.
    #[schema(required)]
    viewer: Option<String>,
    /// Requested by the streamer on the page.
    by_hand: bool,
    /// Requested with channel points.
    points: bool,
    /// How many points; `None` without `points`, and for requests from before this was kept.
    #[schema(required)]
    cost: Option<u32>,
    /// Picked at random (隨機點歌).
    random: bool,
    /// RFC 3339.
    requested_at: String,
    /// RFC 3339: when it began to be sung; `None` until then, and for songs started before this was kept.
    #[schema(required)]
    started_at: Option<String>,
    /// RFC 3339: when it was sung; `None` until then.
    #[schema(required)]
    finished_at: Option<String>,
    /// Semitones up (+) or down (−) to sing it in; 0: the song's own key.
    #[schema(minimum = -6, maximum = 6)]
    key_shift: i8,
}

impl From<Request> for RequestView {
    fn from(r: Request) -> Self {
        Self {
            id: r.id,
            song_id: r.song_id,
            title: r.title,
            artist: r.artist,
            viewer: r.viewer_name,
            by_hand: r.by_hand,
            points: r.redemption.is_some(),
            cost: r.redemption.and_then(|x| x.cost),
            random: r.random,
            requested_at: db::time(r.requested_at),
            started_at: r.started_at.map(db::time),
            finished_at: r.finished_at.map(db::time),
            key_shift: r.key_shift,
        }
    }
}

/// A song suggested for a review.
#[derive(Serialize, ToSchema)]
pub struct SuggestedSong {
    id: String,
    title: String,
    artist: String,
}

/// A request from chat no song matched for sure. `words` and `viewer` are text from chat, shown as text.
#[derive(Serialize, ToSchema)]
pub struct ReviewView {
    id: String,
    /// What the viewer typed.
    words: String,
    /// Who asked (a display name).
    #[schema(required)]
    viewer: Option<String>,
    /// The closest song open to requests; `None` when none was close enough, or it was deleted.
    #[schema(required)]
    song: Option<SuggestedSong>,
    /// How close `song` is, in percent (0–99); 0 without one.
    score: u8,
    /// Requested with channel points: skipping it refunds them, unless the reward skips the queue on Twitch.
    points: bool,
    /// Twitch's ID of that redemption, as in the home page's event feed.
    #[schema(required)]
    redemption_id: Option<String>,
    /// RFC 3339.
    requested_at: String,
}

impl From<(Review, Option<Song>)> for ReviewView {
    fn from((r, song): (Review, Option<Song>)) -> Self {
        Self {
            id: r.id,
            words: r.words,
            viewer: r.viewer_name,
            score: if song.is_some() { r.score } else { 0 },
            points: r.redemption.is_some(),
            redemption_id: r.redemption.map(|r| r.id),
            song: song.map(|s| SuggestedSong {
                id: s.id,
                title: s.title,
                artist: s.artist,
            }),
            requested_at: db::time(r.requested_at),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct RequestBoard {
    /// The song being sung.
    #[schema(required)]
    singing: Option<RequestView>,
    /// In order; the first one is next.
    queued: Vec<RequestView>,
    /// The latest first, at most 50.
    sung: Vec<RequestView>,
    /// Waiting for review (待審核), the oldest first.
    reviews: Vec<ReviewView>,
    /// Redemptions Twitch refused to fulfill or refund, the latest first, at most 50.
    unsettled: Vec<UnsettledView>,
}

/// A redemption to fulfill or refund by hand on Twitch.
#[derive(Serialize, ToSchema)]
pub struct UnsettledView {
    /// Twitch's redemption ID.
    id: String,
    /// `false`: a refund.
    fulfil: bool,
    #[schema(required)]
    viewer: Option<String>,
    /// The song's title, or the viewer's words when none was found; `None` for a random one never drawn.
    #[schema(required)]
    asked: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct DismissUnsettled {
    /// The redemptions shown (`unsettled`) that the streamer has dealt with on Twitch.
    ids: Vec<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct FinishRequest {
    /// The request being sung, as the page shows it.
    id: String,
}

#[derive(Deserialize, ToSchema)]
pub struct AcceptReview {
    /// The song to queue (1–100 characters): one on the list, or added to it uncategorised.
    title: String,
    /// At most 100 characters; empty: no artist.
    #[serde(default)]
    artist: String,
}

#[derive(Deserialize, ToSchema)]
pub struct ManualRequest {
    song_id: String,
    /// Who it is for (at most 25 characters); empty or absent: nobody.
    #[serde(default)]
    viewer: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct KeyShift {
    /// The KEY to sing it in (not a step): semitones up (+) or down (−) from the song's own key, 0.
    #[schema(minimum = -6, maximum = 6)]
    key_shift: i8,
}

#[derive(Deserialize, ToSchema)]
pub struct RequestOrder {
    /// Every queued request's ID once, in the new order.
    ids: Vec<String>,
}

#[utoipa::path(
    get,
    path = "/api/admin/song-requests",
    tag = "admin",
    responses((status = 200, body = RequestBoard), (status = 500, body = ErrorBody))
)]
async fn request_board(State(s): State<Arc<Requests>>) -> Response {
    match s.board().await {
        Ok(b) => Json(RequestBoard {
            singing: b.singing.map(RequestView::from),
            queued: b.queued.into_iter().map(RequestView::from).collect(),
            sung: b.sung.into_iter().map(RequestView::from).collect(),
            reviews: b.reviews.into_iter().map(ReviewView::from).collect(),
            unsettled: b
                .unsettled
                .into_iter()
                .map(|u| UnsettledView {
                    id: u.redemption_id,
                    fulfil: u.fulfil,
                    viewer: u.viewer,
                    asked: u.asked,
                })
                .collect(),
        })
        .into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "songs.storage_failed"),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/song-requests",
    tag = "admin",
    request_body = ManualRequest,
    responses(
        (status = 204, description = "Queued; nothing is posted in chat"),
        (status = 400, description = "`songs.invalid`: the name is too long", body = ErrorBody),
        (status = 404, description = "`songs.not_found`", body = ErrorBody),
        (status = 409, description = "`songs.already_queued` or `songs.queue_full`", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn request_song(State(s): State<Arc<Requests>>, Json(body): Json<ManualRequest>) -> Response {
    done(s.request_by_hand(&body.song_id, body.viewer).await)
}

#[utoipa::path(
    post,
    path = "/api/admin/song-requests/{id}/start",
    tag = "admin",
    params(("id" = String, Path, description = "A queued request")),
    responses(
        (status = 204, description = "Being sung"),
        (status = 404, description = "`songs.not_found`", body = ErrorBody),
        (status = 409, description = "`songs.not_allowed`: another song is being sung", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn start_request(State(s): State<Arc<Requests>>, Path(id): Path<String>) -> Response {
    done(s.start(&id).await)
}

#[utoipa::path(
    post,
    path = "/api/admin/song-requests/finish",
    tag = "admin",
    request_body = FinishRequest,
    responses(
        (status = 204, description = "Sung; the next queued one is being sung"),
        (status = 400, description = "`songs.invalid`", body = ErrorBody),
        (status = 409, description = "`songs.not_allowed`: that request is not being sung", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn finish_request(
    State(s): State<Arc<Requests>>,
    body: Result<Json<FinishRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "songs.invalid");
    };
    done(s.finish(&body.id).await)
}

#[utoipa::path(
    post,
    path = "/api/admin/song-requests/unsettled/dismiss",
    tag = "admin",
    request_body = DismissUnsettled,
    responses(
        (status = 204, description = "No longer listed"),
        (status = 400, description = "`songs.invalid`", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn dismiss_unsettled(
    State(s): State<Arc<Requests>>,
    body: Result<Json<DismissUnsettled>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "songs.invalid");
    };
    done(s.dismiss_unsettled(&body.ids).await)
}

#[utoipa::path(
    post,
    path = "/api/admin/song-requests/{id}/redraw",
    tag = "admin",
    params(("id" = String, Path, description = "A queued request picked at random")),
    responses(
        (status = 204, description = "Another song drawn in its place"),
        (status = 404, description = "`songs.not_found`", body = ErrorBody),
        (status = 409, description = "`songs.not_allowed`: not queued or not picked at random; `songs.nothing_to_pick`: no other song to draw", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn redraw_request(State(s): State<Arc<Requests>>, Path(id): Path<String>) -> Response {
    done(s.redraw(&id).await)
}

#[utoipa::path(
    delete,
    path = "/api/admin/song-requests/{id}",
    tag = "admin",
    params(("id" = String, Path, description = "A queued or singing request")),
    responses(
        (status = 204, description = "Removed"),
        (status = 404, description = "`songs.not_found`", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn remove_request(State(s): State<Arc<Requests>>, Path(id): Path<String>) -> Response {
    done(s.remove(&id).await)
}

#[utoipa::path(
    put,
    path = "/api/admin/song-requests/{id}/key",
    tag = "admin",
    params(("id" = String, Path, description = "A queued or singing request")),
    request_body = KeyShift,
    responses(
        (status = 204, description = "Kept on this request; the page is told"),
        (status = 400, description = "`songs.invalid_key`: not a whole number from -6 to 6", body = ErrorBody),
        (status = 404, description = "`songs.not_found`", body = ErrorBody),
        (status = 409, description = "`songs.request_finished`: sung or removed", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn set_key_shift(
    State(s): State<Arc<Requests>>,
    Path(id): Path<String>,
    body: Result<Json<KeyShift>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "songs.invalid_key");
    };
    done(s.set_key_shift(&id, body.key_shift).await)
}

#[utoipa::path(
    put,
    path = "/api/admin/song-requests/order",
    tag = "admin",
    request_body = RequestOrder,
    responses(
        (status = 204, description = "Reordered"),
        (status = 400, description = "`songs.invalid`: not every queued request once", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn reorder_requests(
    State(s): State<Arc<Requests>>,
    Json(body): Json<RequestOrder>,
) -> Response {
    done(s.reorder(&body.ids).await)
}

#[utoipa::path(
    post,
    path = "/api/admin/song-requests/reviews/{id}/accept",
    tag = "admin",
    params(("id" = String, Path, description = "A request waiting for review")),
    request_body = AcceptReview,
    responses(
        (status = 204, description = "Queued for the viewer; a song not on the list was added to it"),
        (status = 400, description = "`songs.invalid`: a bad title or artist, or the list is full", body = ErrorBody),
        (status = 404, description = "`songs.not_found`: no such review", body = ErrorBody),
        (status = 409, description = "`songs.already_queued` or `songs.queue_full`", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn accept_review(
    State(s): State<Arc<Requests>>,
    Path(id): Path<String>,
    Json(body): Json<AcceptReview>,
) -> Response {
    done(s.accept_review(&id, &body.title, &body.artist).await)
}

#[utoipa::path(
    delete,
    path = "/api/admin/song-requests/reviews/{id}",
    tag = "admin",
    params(("id" = String, Path, description = "A request waiting for review")),
    responses(
        (status = 204, description = "Skipped; nothing is queued"),
        (status = 404, description = "`songs.not_found`", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
async fn skip_review(State(s): State<Arc<Requests>>, Path(id): Path<String>) -> Response {
    done(s.skip_review(&id).await)
}

/// 點歌規則 and the chat bot's replies.
#[derive(Serialize, Deserialize, ToSchema)]
pub struct SongRulesBody {
    rules: SongRules,
    replies: SongReplies,
}

#[utoipa::path(
    get,
    path = "/api/admin/song-rules",
    tag = "admin",
    responses((status = 200, body = SongRulesBody))
)]
async fn song_rules(State(s): State<Arc<Requests>>) -> Json<SongRulesBody> {
    let (rules, replies) = s.rules();
    Json(SongRulesBody { rules, replies })
}

#[utoipa::path(
    put,
    path = "/api/admin/song-rules",
    tag = "admin",
    request_body = SongRulesBody,
    responses(
        (status = 200, description = "Saved, as stored; requests from now on follow them", body = SongRulesBody),
        (status = 400, description = "`songs.invalid_rules`: per viewer 1–20, same song and random cooldown 0–365 days, at most 200 blocked names of 1–25 characters, reward IDs of letters, digits and `-` (at most 64, not the same one twice), replies at most 500 characters", body = ErrorBody),
        (status = 500, description = "`settings.save_failed`", body = ErrorBody),
    )
)]
async fn set_song_rules(
    State(s): State<Arc<Requests>>,
    body: Result<Json<SongRulesBody>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "songs.invalid_rules");
    };
    match s.set_rules(body.rules, body.replies) {
        Ok((rules, replies)) => Json(SongRulesBody { rules, replies }).into_response(),
        Err(e) => request_error(e),
    }
}

pub fn request_routes(service: Arc<Requests>) -> Router {
    Router::new()
        .route(
            "/api/admin/song-requests",
            get(request_board).post(request_song),
        )
        .route("/api/admin/song-requests/finish", post(finish_request))
        .route("/api/admin/song-requests/order", put(reorder_requests))
        .route(
            "/api/admin/song-requests/unsettled/dismiss",
            post(dismiss_unsettled),
        )
        .route("/api/admin/song-requests/{id}/start", post(start_request))
        .route("/api/admin/song-requests/{id}/redraw", post(redraw_request))
        .route("/api/admin/song-requests/{id}/key", put(set_key_shift))
        .route("/api/admin/song-requests/{id}", delete(remove_request))
        .route(
            "/api/admin/song-requests/reviews/{id}/accept",
            post(accept_review),
        )
        .route("/api/admin/song-requests/reviews/{id}", delete(skip_review))
        .route("/api/admin/song-rules", get(song_rules).put(set_song_rules))
        .with_state(service)
}

#[derive(OpenApi)]
#[openapi(paths(
    request_board,
    request_song,
    start_request,
    finish_request,
    dismiss_unsettled,
    redraw_request,
    remove_request,
    set_key_shift,
    reorder_requests,
    accept_review,
    skip_review,
    song_rules,
    set_song_rules
))]
pub(super) struct RequestsApi;
