//! 練唱台: the 雷虎練唱台 program on this machine. Its address lives in `settings.json`; the queued and singing song
//! requests (from the songs module) are matched with its library to show and prepare their accompaniments, and any of
//! them can be opened in it at its KEY.

use super::*;
use axum::{body::Bytes, extract::rejection::JsonRejection};
use integrations::singing_booth::{
    Accompaniment, Booth, BoothError, BoothSong, FIND_MAX, Job, Wanted, accompaniment, find, sure,
};
use toolkit_core::settings::SingingBoothSettings;

/// Requests prepared at once, at most; the page asks for the next 3.
const PREPARE_MAX: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BoothState {
    Ready,
    Preparing,
    Failed,
    /// Not in the booth; it can be prepared from the song's YouTube link.
    Missing,
    /// Not in the booth and the song has no YouTube link.
    NoLink,
}

impl From<Accompaniment> for BoothState {
    fn from(a: Accompaniment) -> Self {
        match a {
            Accompaniment::Ready => Self::Ready,
            Accompaniment::Preparing => Self::Preparing,
            Accompaniment::Failed => Self::Failed,
            Accompaniment::Missing => Self::Missing,
            Accompaniment::NoLink => Self::NoLink,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct BoothRequest {
    /// The song request's ID.
    id: String,
    state: BoothState,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct BoothOverview {
    /// `<host>:<port>` on this machine.
    address: String,
    connected: bool,
    /// The accompaniment of each queued or singing request, the one being sung first; empty while not connected.
    requests: Vec<BoothRequest>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct BoothAddress {
    /// `127.0.0.1:<port>` or `localhost:<port>`.
    address: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct PrepareBody {
    /// Song request IDs, at most 20.
    ids: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct Refused {
    /// The song request's ID.
    id: String,
    /// The booth's own reason, in Chinese; show it as text only.
    reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct Prepared {
    /// The requests the booth said no to; the others are being prepared.
    refused: Vec<Refused>,
}

/// Which request to open: the one the page shows, still with the song it shows.
#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct OpenBody {
    /// A queued or singing song request.
    request_id: String,
    /// The song the page shows for it; `null` once the song was deleted from the list. A request whose song changed
    /// since (drawn again) is not opened.
    #[serde(deserialize_with = "present")]
    #[schema(required)]
    song_id: Option<String>,
}

/// A field that must be there, `null` or not.
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Option::deserialize(d)
}

/// The most a title or artist from the song list holds.
const TEXT_MAX_CHARS: usize = 100;

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct LinkWanted {
    /// The song's ID, sent back as it is.
    #[schema(max_length = 64)]
    id: String,
    #[schema(max_length = 100)]
    title: String,
    /// Empty: no artist.
    #[serde(default)]
    #[schema(max_length = 100)]
    artist: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct FindLinksBody {
    /// At most 5 songs.
    songs: Vec<LinkWanted>,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct FoundVideo {
    /// `https://www.youtube.com/watch?v=<id>`.
    url: String,
    /// The video's title and channel, from YouTube; show them as text only.
    title: String,
    channel: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct FoundLink {
    id: String,
    /// The first video YouTube found; `null` for none.
    #[schema(nullable)]
    video: Option<FoundVideo>,
    /// The video's title holds the whole song title and the artist is in its title or channel: safe to use as it is.
    sure: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct FoundLinks {
    /// One per song, in the order asked.
    found: Vec<FoundLink>,
}

fn booth(s: &AdminState) -> Option<Booth> {
    Booth::new(
        s.http.clone(),
        &settings::load(&s.data_dir).singing_booth.address,
    )
}

/// The upcoming requests with their accompaniment and the booth's song, or the error response.
async fn matched(
    s: &AdminState,
    booth: &Booth,
) -> Result<Vec<(songs::Upcoming, Accompaniment, Option<BoothSong>)>, Response> {
    let (library, jobs): (Vec<BoothSong>, Vec<Job>) =
        booth.library().await.map_err(|_| unreachable())?;
    let upcoming = s
        .songs
        .upcoming()
        .await
        .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "songs.storage_failed"))?;
    Ok(upcoming
        .into_iter()
        .map(|u| {
            let song = find(
                &library,
                Wanted {
                    title: &u.title,
                    artist: &u.artist,
                    youtube_url: u.youtube_url.as_deref(),
                },
            )
            .cloned();
            let state = accompaniment(song.as_ref(), &jobs, u.youtube_url.is_some());
            (u, state, song)
        })
        .collect())
}

fn unreachable() -> Response {
    error(StatusCode::SERVICE_UNAVAILABLE, "singing_booth.unreachable")
}

#[utoipa::path(
    get,
    path = "/api/admin/singing-booth",
    tag = "admin",
    responses((status = 200, body = BoothOverview), (status = 500, body = ErrorBody))
)]
pub(super) async fn booth_overview(State(s): State<Arc<AdminState>>) -> Response {
    let address = settings::load(&s.data_dir).singing_booth.address;
    let disconnected = || {
        Json(BoothOverview {
            address: address.clone(),
            connected: false,
            requests: vec![],
        })
        .into_response()
    };
    let Some(booth) = booth(&s) else {
        return disconnected();
    };
    // shortcut: the page asks every few seconds and each read lists the booth's whole library; keep the library
    // between reads if large libraries make that slow.
    match matched(&s, &booth).await {
        Ok(list) => Json(BoothOverview {
            address,
            connected: true,
            requests: list
                .into_iter()
                .map(|(u, state, _)| BoothRequest {
                    id: u.id,
                    state: state.into(),
                })
                .collect(),
        })
        .into_response(),
        Err(res) if res.status() == StatusCode::SERVICE_UNAVAILABLE => disconnected(),
        Err(res) => res,
    }
}

#[utoipa::path(
    put,
    path = "/api/admin/singing-booth",
    tag = "admin",
    request_body = BoothAddress,
    responses(
        (status = 200, body = BoothAddress),
        (status = 400, description = "`singing_booth.invalid_address`: not `127.0.0.1:<port>` or `localhost:<port>`", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(super) async fn set_booth_address(
    State(s): State<Arc<AdminState>>,
    body: Result<Json<BoothAddress>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "singing_booth.invalid_address");
    };
    let Some(address) = integrations::singing_booth::normalized_address(&body.address) else {
        return error(StatusCode::BAD_REQUEST, "singing_booth.invalid_address");
    };
    match settings::update(&s.data_dir, |set| {
        set.singing_booth = SingingBoothSettings { address }
    }) {
        Ok(saved) => Json(BoothAddress {
            address: saved.singing_booth.address,
        })
        .into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed"),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/singing-booth/prepare",
    tag = "admin",
    request_body = PrepareBody,
    responses(
        (status = 200, body = Prepared),
        (status = 400, description = "`singing_booth.invalid`: over 20 IDs", body = ErrorBody),
        (status = 503, description = "`singing_booth.unreachable`", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(super) async fn prepare(
    State(s): State<Arc<AdminState>>,
    body: Result<Json<PrepareBody>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "singing_booth.invalid");
    };
    if body.ids.len() > PREPARE_MAX {
        return error(StatusCode::BAD_REQUEST, "singing_booth.invalid");
    }
    let Some(booth) = booth(&s) else {
        return unreachable();
    };
    let list = match matched(&s, &booth).await {
        Ok(list) => list,
        Err(res) => return res,
    };
    let mut refused = vec![];
    // Unknown IDs, and requests ready, being prepared or without a link, are left alone.
    for (u, state, song) in list.into_iter().filter(|(u, ..)| body.ids.contains(&u.id)) {
        let done = match (state, song) {
            (Accompaniment::Missing, _) => match &u.youtube_url {
                Some(url) => booth.prepare(url).await,
                None => continue,
            },
            // Downloaded: prepare it again. Not downloaded: download it again from where it came from.
            (Accompaniment::Failed, Some(song)) if song.steps.import => {
                booth.reprocess(&song.id).await
            }
            (Accompaniment::Failed, Some(song)) => {
                match song
                    .source_url
                    .as_deref()
                    .filter(|url| !url.is_empty())
                    .or(u.youtube_url.as_deref())
                {
                    Some(url) => booth.prepare(url).await,
                    None => continue,
                }
            }
            _ => continue,
        };
        match done {
            Ok(()) => {}
            Err(BoothError::Refused(reason)) => refused.push(Refused { id: u.id, reason }),
            Err(BoothError::Unreachable) => return unreachable(),
        }
    }
    Json(Prepared { refused }).into_response()
}

#[utoipa::path(
    post,
    path = "/api/admin/singing-booth/open",
    tag = "admin",
    request_body(content = Option<OpenBody>, description = "Absent (an empty body): the song being sung. JSON `null` is refused like any other body that is not `request_id` and `song_id`."),
    responses(
        (status = 204, description = "The booth opens the song at the request's KEY; the queue does not change"),
        (status = 400, description = "`singing_booth.invalid`: a body that is not `request_id` and `song_id`", body = ErrorBody),
        (status = 409, description = "`singing_booth.nothing_singing`; `singing_booth.request_gone`: the request is not queued or singing, or its song is not `song_id`; or `singing_booth.not_ready`: its accompaniment is not ready", body = ErrorBody),
        (status = 503, description = "`singing_booth.unreachable`", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(super) async fn open_singing(State(s): State<Arc<AdminState>>, body: Bytes) -> Response {
    // Read as bytes: an empty body, with or without a JSON content type, means the song being sung.
    let wanted = if body.is_empty() {
        None
    } else {
        match serde_json::from_slice::<OpenBody>(&body) {
            Ok(b) => Some(b),
            Err(_) => return error(StatusCode::BAD_REQUEST, "singing_booth.invalid"),
        }
    };
    let Some(booth) = booth(&s) else {
        return unreachable();
    };
    let list = match matched(&s, &booth).await {
        Ok(list) => list,
        Err(res) => return res,
    };
    let found = match &wanted {
        None => match list.into_iter().find(|(u, ..)| u.singing) {
            Some(found) => found,
            None => return error(StatusCode::CONFLICT, "singing_booth.nothing_singing"),
        },
        Some(w) => match list
            .into_iter()
            .find(|(u, ..)| u.id == w.request_id && u.song_id == w.song_id)
        {
            Some(found) => found,
            None => return error(StatusCode::CONFLICT, "singing_booth.request_gone"),
        },
    };
    match found {
        (u, Accompaniment::Ready, Some(song)) => match booth.open(&song.id, u.key_shift).await {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(_) => unreachable(),
        },
        _ => error(StatusCode::CONFLICT, "singing_booth.not_ready"),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/singing-booth/window",
    tag = "admin",
    responses(
        (status = 204, description = "The booth opens its own window"),
        (status = 503, description = "`singing_booth.unreachable`", body = ErrorBody),
    )
)]
pub(super) async fn open_window(State(s): State<Arc<AdminState>>) -> Response {
    let Some(booth) = booth(&s) else {
        return unreachable();
    };
    match booth.open_window().await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(_) => unreachable(),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/singing-booth/find-links",
    tag = "admin",
    request_body = FindLinksBody,
    responses(
        (status = 200, body = FoundLinks),
        (status = 400, description = "`singing_booth.invalid`: no songs or over 5, an empty title, or a title, artist or ID over its limit", body = ErrorBody),
        (status = 503, description = "`singing_booth.unreachable`", body = ErrorBody),
    )
)]
/// Searches YouTube through the booth for each song's video. Nothing is saved: the page saves the links it keeps.
pub(super) async fn find_links(
    State(s): State<Arc<AdminState>>,
    body: Result<Json<FindLinksBody>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "singing_booth.invalid");
    };
    let too_long = |t: &str, max: usize| t.chars().count() > max;
    if body.songs.is_empty()
        || body.songs.len() > FIND_MAX
        || body.songs.iter().any(|w| {
            w.title.trim().is_empty()
                || too_long(&w.title, TEXT_MAX_CHARS)
                || too_long(&w.artist, TEXT_MAX_CHARS)
                || too_long(&w.id, 64)
        })
    {
        return error(StatusCode::BAD_REQUEST, "singing_booth.invalid");
    }
    let Some(booth) = booth(&s) else {
        return unreachable();
    };
    let queries: Vec<String> = body
        .songs
        .iter()
        .map(|w| format!("{} {}", w.artist, w.title))
        .collect();
    let videos = match booth.find_videos(&queries).await {
        Ok(videos) => videos,
        Err(_) => return unreachable(),
    };
    let found = body
        .songs
        .into_iter()
        .zip(videos)
        .map(|(w, video)| FoundLink {
            sure: video.as_ref().is_some_and(|v| sure(&w.title, &w.artist, v)),
            video: video.map(|v| FoundVideo {
                url: v.url,
                title: v.title,
                channel: v.channel,
            }),
            id: w.id,
        })
        .collect();
    Json(FoundLinks { found }).into_response()
}
