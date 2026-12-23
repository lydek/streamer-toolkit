//! 觀眾詳細: one viewer's roles, check-ins, counters and the changes made by hand. Each part comes from its module's
//! public query; nothing here keeps a second copy.

use super::viewer_groups::ViewerGroupTag;
use super::*;

/// Published when the viewer list is changed by hand (a test flag, a deletion, a group or a membership); what is
/// worked out from it (the leaderboard, chat's group tags) is read again.
pub(crate) const CHANGED: &str = "viewers.changed";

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
    broadcaster: bool,
    moderator: bool,
    vip: bool,
    subscriber: bool,
    /// A test account: left out of the leaderboard and the credits.
    test: bool,
    /// RFC 3339.
    first_seen_at: String,
    /// `null` with check-ins off.
    #[schema(nullable)]
    checkin: Option<ViewerCheckin>,
    /// Every custom group, with whether this viewer is in it; `null` with custom groups off.
    #[schema(nullable)]
    groups: Option<Vec<ViewerGroupChoice>>,
    /// Every per-viewer counter; empty with counters off.
    counters: Vec<ViewerCounterCount>,
    /// This viewer's latest changes, newest first.
    history: Vec<ViewerHistoryEntry>,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ViewerGroupChoice {
    #[serde(flatten)]
    group: ViewerGroupTag,
    member: bool,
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
    /// Marked as a test account.
    MarkedTest,
    UnmarkedTest,
    /// Added to the custom group `group`.
    Joined,
    /// Taken out of it.
    Left,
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
    /// For a check-in: recorded for a named day, not as that day's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    backfilled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    amount: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    /// The group's name when it was joined or left.
    #[serde(skip_serializing_if = "Option::is_none")]
    group: Option<String>,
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
    let mut history: Vec<ViewerHistoryEntry> = records
        .into_iter()
        .map(|r| {
            let (kind, business_day, backfilled, amount, reason) = match r.change {
                checkin::HandChange::CheckIn {
                    business_day,
                    backfilled,
                } => (
                    ViewerChangeKind::CheckIn,
                    Some(business_day),
                    Some(backfilled),
                    None,
                    None,
                ),
                checkin::HandChange::Deduction { amount, reason } => (
                    ViewerChangeKind::Deduction,
                    None,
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
                backfilled,
                amount,
                reason,
                group: None,
            }
        })
        .collect();
    let listed = viewers::changes(db, twitch_user_id, HISTORY_LISTED).await?;
    history.extend(listed.into_iter().map(|c| ViewerHistoryEntry {
        kind: match c.kind {
            viewers::ChangeKind::MarkedTest => ViewerChangeKind::MarkedTest,
            viewers::ChangeKind::UnmarkedTest => ViewerChangeKind::UnmarkedTest,
            viewers::ChangeKind::Joined => ViewerChangeKind::Joined,
            viewers::ChangeKind::Left => ViewerChangeKind::Left,
        },
        at: c.at,
        twitch_user_id: c.twitch_user_id,
        user_name: c.display_name,
        business_day: None,
        backfilled: None,
        amount: None,
        reason: None,
        group: c.group_name,
    }));
    // Both times are RFC 3339 UTC to the millisecond, so text order is time order.
    history.sort_by(|a, b| b.at.cmp(&a.at));
    history.truncate(HISTORY_LISTED as usize);
    Ok(history)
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
    let groups = match s.modules.is_enabled(modules::ROLES) {
        true => {
            let of = viewers::memberships(&s.db, std::slice::from_ref(&v.twitch_user_id)).await?;
            let mine = of.get(&v.twitch_user_id);
            Some(
                viewers::groups(&s.db)
                    .await?
                    .into_iter()
                    .map(|g| ViewerGroupChoice {
                        member: mine.is_some_and(|m| m.contains(&g.id)),
                        group: g.into(),
                    })
                    .collect(),
            )
        }
        false => None,
    };
    Ok(Some(ViewerDetails {
        twitch_user_id: v.twitch_user_id,
        login: v.login,
        display_name: v.display_name,
        avatar_url: v.avatar_url,
        broadcaster: v.broadcaster,
        moderator: v.moderator,
        vip: v.vip,
        subscriber: v.subscriber,
        test: v.is_test,
        first_seen_at: v.first_seen_at,
        checkin,
        groups,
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

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct ViewerTestBody {
    test: bool,
}

/// What the routes that change the directory and its groups need.
#[derive(Clone)]
pub(super) struct Changing {
    pub(super) db: sqlx::SqlitePool,
    pub(super) bus: Arc<toolkit_core::bus::EventBus>,
    pub(super) chat_roles: crate::chat_roles::ChatRoles,
}

impl Changing {
    /// Chat's group tags are read again before the change is answered, so the next message wears the new ones.
    pub(super) async fn announce(&self) {
        self.chat_roles.reload().await;
        self.bus.publish(toolkit_core::bus::Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: CHANGED,
            version: 1,
            occurred_at: toolkit_core::time::millis(toolkit_core::time::Timestamp::now()),
            source: Source::System,
            payload: serde_json::json!({}),
        });
    }

    /// The answer to a change of one viewer; `found` is `false` for someone not in the directory.
    async fn done(&self, found: Result<bool, sqlx::Error>) -> Response {
        match found {
            Ok(true) => {
                self.announce().await;
                StatusCode::NO_CONTENT.into_response()
            }
            Ok(false) => not_found(),
            Err(e) => viewer_list::storage_error(e),
        }
    }
}

/// The routes that change who is in the directory, or how they count. Admin only: the console listener has none.
pub(crate) fn change_routes(
    db: sqlx::SqlitePool,
    bus: Arc<toolkit_core::bus::EventBus>,
    chat_roles: crate::chat_roles::ChatRoles,
) -> Router {
    Router::new()
        .route("/api/admin/viewers/{twitch_user_id}", delete(delete_viewer))
        .route(
            "/api/admin/viewers/{twitch_user_id}/test",
            put(set_viewer_test),
        )
        .with_state(Changing {
            db,
            bus,
            chat_roles,
        })
}

#[utoipa::path(
    put,
    path = "/api/admin/viewers/{twitch_user_id}/test",
    tag = "admin",
    params(("twitch_user_id" = String, Path)),
    request_body = ViewerTestBody,
    responses(
        (status = 204),
        (status = 404, description = "`viewers.not_found`", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
async fn set_viewer_test(
    State(s): State<Changing>,
    Path(id): Path<String>,
    Json(body): Json<ViewerTestBody>,
) -> Response {
    s.done(viewers::set_test(&s.db, &id, body.test).await).await
}

/// Takes a viewer out of the directory, with their test flag and history here. Check-ins, deductions, counters and
/// chat logs stay.
#[utoipa::path(
    delete,
    path = "/api/admin/viewers/{twitch_user_id}",
    tag = "admin",
    params(("twitch_user_id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`viewers.not_found`", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
async fn delete_viewer(State(s): State<Changing>, Path(id): Path<String>) -> Response {
    s.done(viewers::delete(&s.db, &id).await).await
}
