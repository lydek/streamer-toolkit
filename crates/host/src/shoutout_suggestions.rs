//! SO page suggestions: the latest stream session's raiders not shouted out in it yet, then the channels shouted out
//! before. The activity and clips modules each answer for their own table; nothing joins across them. Simulated raids
//! are never stored, so never here. Admin route; the caller adds the token check.

use std::{collections::HashSet, sync::Arc};

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use sqlx::SqlitePool;
use utoipa::ToSchema;

use crate::admin::{ErrorBody, error};

/// How many channels shouted out before are suggested.
const PAST_MAX: usize = 50;

#[derive(Clone)]
pub(crate) struct SuggestionsState {
    pub(crate) pool: SqlitePool,
    pub(crate) shoutouts: Arc<clips::Shoutouts>,
}

/// A channel that raided this stream and is not shouted out in it yet. `name` is Twitch text: render it as text.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct SuggestedRaider {
    pub(crate) login: String,
    pub(crate) name: String,
    /// This stream's raids from the channel added up.
    pub(crate) viewers: u32,
}

/// A channel shouted out before, with its latest login and name. `name` is Twitch text: render it as text.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SuggestedChannel {
    pub(crate) login: String,
    pub(crate) name: String,
    /// Every shoutout kept, including ones Twitch refused.
    pub(crate) count: u32,
    /// RFC 3339 with milliseconds.
    pub(crate) last_at: String,
}

/// Raiders first, latest raid first; then channels shouted out before (not among the raiders), latest first.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ShoutoutSuggestions {
    pub(crate) raiders: Vec<SuggestedRaider>,
    pub(crate) past: Vec<SuggestedChannel>,
}

pub(crate) fn routes(state: SuggestionsState) -> Router {
    Router::new()
        .route("/api/admin/shoutouts/suggestions", get(get_suggestions))
        .with_state(state)
}

async fn suggestions(s: &SuggestionsState) -> Result<ShoutoutSuggestions, String> {
    // "This stream" is the latest session, live or ended until the next starts, as for the shoutouts listed.
    let session = stream::latest_session(&s.pool)
        .await
        .map_err(|e| e.to_string())?;
    let raiders = match session {
        Some(session) => {
            let shouted: HashSet<String> = s
                .shoutouts
                .list()
                .await
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|o| o.channel.id)
                .collect();
            activity::session_raiders(&s.pool, &session.id)
                .await
                .map_err(|e| e.to_string())?
                .into_iter()
                .filter(|r| !shouted.contains(&r.user_id))
                .collect()
        }
        None => Vec::new(),
    };
    let ids: HashSet<&str> = raiders.iter().map(|r| r.user_id.as_str()).collect();
    let limit = u32::try_from(PAST_MAX + ids.len()).unwrap_or(u32::MAX);
    let past = s
        .shoutouts
        .channels(limit)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|c| !ids.contains(c.channel.id.as_str()))
        .take(PAST_MAX)
        .map(|c| SuggestedChannel {
            login: c.channel.login,
            name: c.channel.display_name,
            count: c.count,
            last_at: c.last_at,
        })
        .collect();
    Ok(ShoutoutSuggestions {
        raiders: raiders
            .into_iter()
            .map(|r| SuggestedRaider {
                login: r.user_login,
                name: r.user_name,
                viewers: r.viewers,
            })
            .collect(),
        past,
    })
}

/// Channels to suggest on the SO page: the latest stream's raiders not shouted out in it yet, then up to 50 channels
/// shouted out before.
#[utoipa::path(
    get,
    path = "/api/admin/shoutouts/suggestions",
    tag = "admin",
    responses(
        (status = 200, body = ShoutoutSuggestions),
        (status = 500, description = "`shoutout.storage_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn get_suggestions(State(s): State<SuggestionsState>) -> Response {
    match suggestions(&s).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => {
            tracing::error!(code = "shoutout.storage_failed", error = %e, "shoutout suggestions not read");
            error(StatusCode::INTERNAL_SERVER_ERROR, "shoutout.storage_failed")
        }
    }
}
