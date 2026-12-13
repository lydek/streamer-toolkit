//! 觀眾詳細: one viewer's roles, check-ins, counters and the changes made by hand. Each part comes from its module's
//! public query; nothing here keeps a second copy.

use super::*;

/// How many changes a history lists.
const HISTORY_LISTED: u32 = 100;

/// Names are raw viewer text: escape them when rendering.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ViewerDetails {
    twitch_user_id: String,
    login: String,
    display_name: String,
    #[schema(nullable)]
    avatar_url: Option<String>,
    moderator: bool,
    vip: bool,
    subscriber: bool,
    /// RFC 3339.
    first_seen_at: String,
    /// `null` with check-ins off.
    #[schema(nullable)]
    checkin: Option<ViewerCheckin>,
    /// Every per-viewer counter; empty with counters off.
    counters: Vec<ViewerCounterCount>,
    /// This viewer's latest changes, newest first.
    history: Vec<ViewerHistoryEntry>,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ViewerCheckin {
    /// The check-in module's viewer ID, for a back-fill or a deduction; `null` before their first check-in (get one
    /// from `POST /api/admin/viewers/{twitch_user_id}/checkin-viewer`).
    #[schema(nullable)]
    viewer_id: Option<String>,
    total: u64,
    /// Stamps that can be spent.
    available: u64,
    /// Stamps on the current card, out of `card_slots`.
    stamps: u32,
    card_slots: u32,
    /// The business day in force now, `YYYY-MM-DD`.
    business_day: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ViewerCounterCount {
    name: String,
    count: i64,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ViewerChangeKind {
    /// A check-in added by hand for `business_day`.
    CheckIn,
    /// `amount` stamps deducted, with `reason`.
    Deduction,
}

/// One change made by hand. `user_name` and `reason` are raw text: escape them when rendering.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ViewerHistoryEntry {
    kind: ViewerChangeKind,
    /// RFC 3339.
    at: String,
    twitch_user_id: String,
    user_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    business_day: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    amount: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

/// The check-in module's viewer ID.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ViewerCheckinId {
    id: String,
}

async fn history_of(
    db: &sqlx::SqlitePool,
    twitch_user_id: Option<&str>,
) -> Result<Vec<ViewerHistoryEntry>, sqlx::Error> {
    let records = checkin::hand_records(db, twitch_user_id, HISTORY_LISTED).await?;
    Ok(records
        .into_iter()
        .map(|r| {
            let (kind, business_day, amount, reason) = match r.change {
                checkin::HandChange::CheckIn { business_day } => {
                    (ViewerChangeKind::CheckIn, Some(business_day), None, None)
                }
                checkin::HandChange::Deduction { amount, reason } => (
                    ViewerChangeKind::Deduction,
                    None,
                    Some(amount),
                    Some(reason),
                ),
            };
            ViewerHistoryEntry {
                kind,
                at: r.at,
                twitch_user_id: r.twitch_user_id,
                user_name: r.user_name,
                business_day,
                amount,
                reason,
            }
        })
        .collect())
}

fn not_found() -> Response {
    error(StatusCode::NOT_FOUND, "viewers.not_found")
}

/// The latest changes made by hand, everyone's.
#[utoipa::path(
    get,
    path = "/api/admin/viewers/history",
    tag = "admin",
    responses(
        (status = 200, body = Vec<ViewerHistoryEntry>),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
pub(super) async fn viewer_history(State(s): State<Arc<AdminState>>) -> Response {
    match history_of(&s.db, None).await {
        Ok(history) => Json(history).into_response(),
        Err(e) => viewer_list::storage_error(e),
    }
}

#[utoipa::path(
    get,
    path = "/api/admin/viewers/{twitch_user_id}",
    tag = "admin",
    params(("twitch_user_id" = String, Path)),
    responses(
        (status = 200, body = ViewerDetails),
        (status = 404, description = "`viewers.not_found`", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
pub(super) async fn viewer_details(
    State(s): State<Arc<AdminState>>,
    Path(id): Path<String>,
) -> Response {
    match details(&s, &id).await {
        Ok(Some(details)) => Json(details).into_response(),
        Ok(None) => not_found(),
        Err(e) => viewer_list::storage_error(e),
    }
}

async fn details(s: &AdminState, id: &str) -> Result<Option<ViewerDetails>, sqlx::Error> {
    let Some(v) = viewers::find(&s.db, id).await? else {
        return Ok(None);
    };
    let checkin = match s.modules.is_enabled(modules::CHECKIN) {
        true => {
            let c = checkin::standing(&s.db, &s.checkin, id).await?;
            Some(ViewerCheckin {
                viewer_id: c.viewer_id,
                total: c.total,
                available: c.available,
                stamps: c.stamps,
                card_slots: c.card_slots,
                business_day: c.business_day,
            })
        }
        false => None,
    };
    let counters = match s.modules.is_enabled(modules::COUNTER) {
        true => counter::viewer_counters(&s.db, id).await?,
        false => Vec::new(),
    };
    Ok(Some(ViewerDetails {
        twitch_user_id: v.twitch_user_id,
        login: v.login,
        display_name: v.display_name,
        avatar_url: v.avatar_url,
        moderator: v.moderator,
        vip: v.vip,
        subscriber: v.subscriber,
        first_seen_at: v.first_seen_at,
        checkin,
        counters: counters
            .into_iter()
            .map(|(name, count)| ViewerCounterCount { name, count })
            .collect(),
        history: history_of(&s.db, Some(id)).await?,
    }))
}

/// The check-in module's ID for this viewer, adding them there first if they never checked in: a back-fill and a
/// deduction go by that ID.
#[utoipa::path(
    post,
    path = "/api/admin/viewers/{twitch_user_id}/checkin-viewer",
    tag = "admin",
    params(("twitch_user_id" = String, Path)),
    responses(
        (status = 200, body = ViewerCheckinId),
        (status = 404, description = "`viewers.not_found`", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
pub(super) async fn viewer_checkin_id(
    State(s): State<Arc<AdminState>>,
    Path(id): Path<String>,
) -> Response {
    let viewer = match viewers::find(&s.db, &id).await {
        Ok(Some(viewer)) => viewer,
        Ok(None) => return not_found(),
        Err(e) => return viewer_list::storage_error(e),
    };
    match checkin::ensure_viewer(&s.db, &id, &viewer.login, &viewer.display_name).await {
        Ok(id) => Json(ViewerCheckinId { id }).into_response(),
        Err(e) => viewer_list::storage_error(e),
    }
}
