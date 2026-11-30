//! 感謝名單: who to thank for the latest stream session (live, or the last one until the next starts), by kind. The
//! activity, chat, redemption and song request modules each answer for their own table; nothing joins across them.
//! Simulated events are never stored, so never here. Admin routes; the caller adds the token check.

use std::collections::HashSet;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use utoipa::ToSchema;

use crate::admin::{ErrorBody, error};
use crate::leaderboard::BOTS;
use toolkit_core::time;

/// How many of the most active chatters are thanked.
const TOP_CHATTERS: u32 = 3;

#[derive(Clone)]
pub(crate) struct CreditsState {
    pub(crate) pool: SqlitePool,
}

pub(crate) fn routes(state: CreditsState) -> Router {
    Router::new()
        .route("/api/admin/credits", get(get_credits))
        .with_state(state)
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
pub(crate) async fn credits(pool: &SqlitePool) -> Result<Option<Credits>, sqlx::Error> {
    let Some(session) = stream::latest_session(pool).await? else {
        return Ok(None);
    };
    let (from, until) = (session.started_at, session.ended_at);
    let (mut raids, mut subs, mut bits, mut follows) = (vec![], vec![], vec![], vec![]);
    for e in activity::session_supporters(pool, &session.id).await? {
        let Some(name) = e.user_name.filter(|n| !n.is_empty()) else {
            continue;
        };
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
        add(&mut redemptions, r.user_name, None);
    }
    let mut requesters = vec![];
    for name in songs::requesters_between(pool, from, until).await? {
        add(&mut requesters, name, None);
    }
    let chatters = chat::top_chatters(pool, Some(from), until, &BOTS, TOP_CHATTERS)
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
    match credits(&s.pool).await {
        Ok(c) => Json(c).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "credits not read");
            error(StatusCode::INTERNAL_SERVER_ERROR, "credits.storage_failed")
        }
    }
}

#[cfg(test)]
mod tests;
