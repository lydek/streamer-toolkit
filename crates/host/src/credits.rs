//! 感謝名單: who to thank for the latest stream session (live, or the last one until the next starts), by kind. The
//! activity, chat, redemption and song request modules each answer for their own table; nothing joins across them.
//! Simulated events are never stored, so never here. Playing the list once on `/overlay/credits/` publishes
//! `credits.play` with the list and a random background; it is not kept in snapshots, so a page opened later does not
//! replay it. Admin routes; the caller adds the token check (the background files are [`file_routes`]).

pub(crate) mod backgrounds;

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    presentation::Presenter,
};
use utoipa::ToSchema;

use crate::admin::{BotUser, ErrorBody, bot_id, error};
use crate::leaderboard::BOTS;
use toolkit_core::time::{self, Timestamp};

/// How many of the most active chatters are thanked.
const TOP_CHATTERS: u32 = 3;
const PLAY: &str = "credits.play";
const PLAY_VERSION: u32 = 1;

#[derive(Clone)]
pub(crate) struct CreditsState {
    pub(crate) pool: SqlitePool,
    /// Its emergency stop also drops a play still reading the list.
    pub(crate) presenter: Arc<Presenter>,
    pub(crate) bus: Arc<EventBus>,
    pub(crate) data_dir: PathBuf,
    /// The signed-in broadcaster's Twitch user ID, left out of the chatters: nobody thanks themselves.
    pub(crate) broadcaster: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// The bot account, thanked for nothing.
    pub(crate) bot: BotUser,
}

pub(crate) fn routes(state: CreditsState) -> Router {
    Router::new()
        .route("/api/admin/credits", get(get_credits))
        .route("/api/admin/credits/play", post(play_credits))
        .route(
            "/api/admin/credits/backgrounds",
            get(backgrounds::list_backgrounds)
                .post(backgrounds::import_background)
                .layer(DefaultBodyLimit::max(backgrounds::MAX_BYTES)),
        )
        .route(
            "/api/admin/credits/backgrounds/{name}",
            delete(backgrounds::delete_background),
        )
        .with_state(state)
}

/// The read-only background files the overlay shows: `GET /media/credits/{name}`, no token.
pub(crate) fn file_routes(data_dir: PathBuf) -> Router {
    Router::new()
        .route("/media/credits/{name}", get(backgrounds::background_file))
        .with_state(data_dir)
}

/// How the overlay plays the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CreditsMode {
    /// 感謝名單: the list rolls up a panel at the side.
    Rolling,
    /// 片尾名單: the list rolls up the whole screen.
    End,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct CreditsPlay {
    mode: CreditsMode,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct CreditsPlayPayload {
    pub(crate) mode: CreditsMode,
    pub(crate) credits: Credits,
    /// A background picked at random, as `/media/credits/{name}`; `null` when there is none (a plain color then).
    #[schema(required)]
    pub(crate) background: Option<String>,
}

/// A `credits.play` event exactly as `/ws/overlay` sends it: the credits overlay plays the list once. Not kept in
/// snapshots.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CreditsPlayEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: CreditsPlayType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: CreditsPlayPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum CreditsPlayType {
    #[serde(rename = "credits.play")]
    CreditsPlay,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum PlayError {
    /// There has been no stream to thank anyone for.
    #[error("credits.no_stream")]
    NoStream,
    /// An emergency stop came while the list or background was read; nothing played.
    #[error("credits.stopped")]
    Stopped,
    #[error("credits.storage_failed")]
    Storage(#[from] sqlx::Error),
}

impl CreditsState {
    /// Plays the latest stream's list once on the credits overlay and returns it, so the raid page can wait for it
    /// to roll before raiding. An emergency stop while the list or background is read drops the play.
    pub(crate) async fn play(&self, mode: CreditsMode) -> Result<Credits, PlayError> {
        let stops = self.presenter.stops();
        let credits = credits(
            &self.pool,
            (self.broadcaster)().as_deref(),
            bot_id(&self.bot).as_deref(),
        )
        .await?
        .ok_or(PlayError::NoStream)?;
        let data_dir = self.data_dir.clone();
        let background = tokio::task::spawn_blocking(move || backgrounds::pick(&data_dir))
            .await
            .unwrap_or(None);
        let event = Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: PLAY,
            version: PLAY_VERSION,
            occurred_at: time::millis(Timestamp::now()),
            source: Source::System,
            payload: serde_json::to_value(CreditsPlayPayload {
                mode,
                credits: credits.clone(),
                background,
            })
            .expect("credits serialize"),
        };
        if !self.presenter.unless_stopped_since(stops, || {
            self.bus.publish(event);
        }) {
            tracing::info!("credits not played: emergency stop while reading them");
            return Err(PlayError::Stopped);
        }
        Ok(credits)
    }
}

/// One viewer to thank. `name` is viewer text: render it as text.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct CreditName {
    pub(crate) name: String,
    /// Raiders for a raid, bits for a cheer, messages for a chatter; `null` for the other kinds.
    #[schema(required)]
    pub(crate) value: Option<u64>,
}

/// Each kind lists a viewer once, in the order they first showed up (chatters: most messages first).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Credits {
    /// RFC 3339, UTC.
    pub(crate) started_at: String,
    /// `null` while live.
    #[schema(required)]
    pub(crate) ended_at: Option<String>,
    /// Different names across every kind.
    pub(crate) total: u32,
    /// Raiders, with the viewers they brought.
    pub(crate) raids: Vec<CreditName>,
    /// New subs, resubs and gifters (not the viewers a gift handed subs to; anonymous gifts are left out).
    pub(crate) subs: Vec<CreditName>,
    /// Cheerers, with their bits (anonymous cheers are left out).
    pub(crate) bits: Vec<CreditName>,
    pub(crate) follows: Vec<CreditName>,
    /// Viewers who redeemed a channel points reward.
    pub(crate) redemptions: Vec<CreditName>,
    /// Viewers who requested songs from chat; the streamer's own picks and removed requests are left out.
    pub(crate) songs: Vec<CreditName>,
    /// The 3 most active chatters (known chat bots left out), with their messages.
    pub(crate) chatters: Vec<CreditName>,
}

/// Adds `name` to `list` once, summing `value` into the first entry.
fn add(list: &mut Vec<CreditName>, name: String, value: Option<u64>) {
    match list.iter_mut().find(|c| c.name == name) {
        Some(c) => {
            if let (Some(sum), Some(v)) = (c.value.as_mut(), value) {
                *sum += v;
            }
        }
        None => list.push(CreditName { name, value }),
    }
}

/// Who to thank for the latest stream session; `None` before the first stream.
/// `broadcaster`: the streamer's Twitch user ID, never among the chatters thanked under any login it went by.
/// `bot`: the bot account's, thanked for nothing.
pub(crate) async fn credits(
    pool: &SqlitePool,
    broadcaster: Option<&str>,
    bot: Option<&str>,
) -> Result<Option<Credits>, sqlx::Error> {
    let Some(session) = stream::latest_session(pool).await? else {
        return Ok(None);
    };
    let (from, until) = (session.started_at, session.ended_at);
    // Test accounts and the bot account are thanked for nothing.
    let mut left_out = viewers::test_ids(pool).await?;
    // An old backup can mark the broadcaster as the bot; that mark is ignored.
    left_out.extend(bot.filter(|b| Some(*b) != broadcaster).map(str::to_owned));
    let test = |id: Option<&str>| id.is_some_and(|id| left_out.iter().any(|t| t == id));
    let (mut raids, mut subs, mut bits, mut follows) = (vec![], vec![], vec![], vec![]);
    for e in activity::session_supporters(pool, &session.id).await? {
        let Some(name) = e.user_name.filter(|n| !n.is_empty()) else {
            continue;
        };
        if test(e.user_id.as_deref()) {
            continue;
        }
        match e.kind.as_str() {
            "raid" => add(&mut raids, name, Some(e.viewers.unwrap_or(0).into())),
            "subscribe" | "resubscribe" | "gift" => add(&mut subs, name, None),
            "cheer" => add(&mut bits, name, Some(e.bits.unwrap_or(0).into())),
            "follow" => add(&mut follows, name, None),
            _ => {}
        }
    }
    let mut redemptions = vec![];
    for r in redemption::redeemed_between(pool, Some(from), until, u32::MAX).await? {
        if !test(Some(&r.user_id)) {
            add(&mut redemptions, r.user_name, None);
        }
    }
    let mut requesters = vec![];
    for (id, name) in songs::requesters_between(pool, from, until).await? {
        if !test(Some(&id)) {
            add(&mut requesters, name, None);
        }
    }
    left_out.extend(broadcaster.map(str::to_owned));
    let chatters = chat::top_chatters(pool, Some(from), until, &BOTS, &left_out, TOP_CHATTERS)
        .await?
        .into_iter()
        .map(|(name, n)| CreditName {
            name,
            value: Some(n),
        })
        .collect::<Vec<_>>();
    let total = [
        &raids,
        &subs,
        &bits,
        &follows,
        &redemptions,
        &requesters,
        &chatters,
    ]
    .into_iter()
    .flatten()
    .map(|c| c.name.as_str())
    .collect::<HashSet<_>>()
    .len();
    Ok(Some(Credits {
        started_at: time::millis(from),
        ended_at: until.map(time::millis),
        total: u32::try_from(total).unwrap_or(u32::MAX),
        raids,
        subs,
        bits,
        follows,
        redemptions,
        songs: requesters,
        chatters,
    }))
}

/// Who to thank for the latest stream session, by kind; `null` before the first stream.
#[utoipa::path(
    get,
    path = "/api/admin/credits",
    tag = "admin",
    responses(
        (status = 200, body = Option<Credits>),
        (status = 500, description = "`credits.storage_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn get_credits(State(s): State<CreditsState>) -> Response {
    let bot = bot_id(&s.bot);
    match credits(&s.pool, (s.broadcaster)().as_deref(), bot.as_deref()).await {
        Ok(c) => Json(c).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "credits not read");
            error(StatusCode::INTERNAL_SERVER_ERROR, "credits.storage_failed")
        }
    }
}

/// Plays the latest stream's list once on `/overlay/credits/` (`credits.play`): rolling up a side panel, or the whole
/// screen as end credits. Answers with the list played; how long it rolls follows from it (the overlay's own rule).
#[utoipa::path(
    post,
    path = "/api/admin/credits/play",
    tag = "admin",
    request_body = CreditsPlay,
    responses(
        (status = 200, description = "The list played", body = Credits),
        (status = 400, description = "`credits.invalid_mode`", body = ErrorBody),
        (status = 409, description = "`credits.no_stream`: there has been no stream yet; `credits.stopped`: an emergency stop came first", body = ErrorBody),
        (status = 500, description = "`credits.storage_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn play_credits(
    State(s): State<CreditsState>,
    body: Result<Json<CreditsPlay>, JsonRejection>,
) -> Response {
    let Ok(Json(CreditsPlay { mode })) = body else {
        return error(StatusCode::BAD_REQUEST, "credits.invalid_mode");
    };
    match s.play(mode).await {
        Ok(credits) => Json(credits).into_response(),
        Err(PlayError::NoStream) => error(StatusCode::CONFLICT, "credits.no_stream"),
        Err(PlayError::Stopped) => error(StatusCode::CONFLICT, "credits.stopped"),
        Err(PlayError::Storage(e)) => {
            tracing::error!(error = %e, "credits not played");
            error(StatusCode::INTERNAL_SERVER_ERROR, "credits.storage_failed")
        }
    }
}

#[cfg(test)]
mod tests;
