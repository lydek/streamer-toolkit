//! 觀眾清單: the viewer directory's list, with check-in totals put beside it, and the sync of Twitch roles from the channel's moderator, VIP and subscriber lists.

use super::rewards::broadcaster_with;
use super::stream_info::urlencode;
use super::viewer_groups::ViewerGroupTag;
use super::*;
use axum::extract::{Query, rejection::QueryRejection};
use utoipa::IntoParams;

use toolkit_core::{time::Timestamp, twitch::scopes};
const MODERATORS_SCOPE: &str = scopes::MODERATION_READ;
const VIPS_SCOPE: &str = scopes::CHANNEL_READ_VIPS;
const SUBSCRIBERS_SCOPE: &str = scopes::CHANNEL_READ_SUBSCRIPTIONS;
const PAGE_SIZE: u32 = 50;
const PAGE_MAX: u32 = 200;
/// Far more pages (of 100) than any channel's lists need; a cursor that never ends stops here.
const HELIX_PAGES_MAX: usize = 10_000;

pub(crate) fn routes(state: Arc<AdminState>) -> Router {
    Router::new()
        .route("/api/admin/viewers", get(list_viewer_directory))
        .route("/api/admin/viewers/sync", post(sync_viewer_roles))
        .route(
            "/api/admin/viewers/history",
            get(super::viewer_details::viewer_history),
        )
        .route(
            "/api/admin/viewers/{twitch_user_id}",
            get(super::viewer_details::viewer_details),
        )
        .route(
            "/api/admin/viewers/{twitch_user_id}/checkin-viewer",
            post(super::viewer_details::viewer_checkin_id),
        )
        .with_state(state)
}

#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ViewerRole {
    Broadcaster,
    Moderator,
    Vip,
    Subscriber,
    /// Test accounts.
    Test,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ViewerSort {
    #[default]
    LastSeen,
    FirstSeen,
    Viewer,
    /// Lifetime check-ins; the default order while check-ins are off.
    Checkins,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ViewerSortOrder {
    Asc,
    #[default]
    Desc,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ViewerListQuery {
    /// Column to order by; default `last_seen`. Viewers equal in it are most recently seen first.
    #[param(inline)]
    sort: Option<ViewerSort>,
    /// Direction of `sort`; default `desc`.
    #[param(inline)]
    order: Option<ViewerSortOrder>,
    /// Part of the login or display name.
    search: Option<String>,
    #[param(inline)]
    role: Option<ViewerRole>,
    /// A custom group's ID; ignored with custom groups off.
    group: Option<String>,
    /// Only viewers first seen at this time (RFC 3339) or later, each with `first_chat`.
    new_since: Option<String>,
    offset: Option<u32>,
    /// Page size, 1 to 200; 50 without one.
    limit: Option<u32>,
}

/// One viewer of the list. Names are viewer text: render them as text.
#[derive(Serialize, ToSchema)]
pub(crate) struct ViewerListItem {
    twitch_user_id: String,
    login: String,
    display_name: String,
    #[schema(nullable)]
    avatar_url: Option<String>,
    broadcaster: bool,
    moderator: bool,
    vip: bool,
    subscriber: bool,
    /// A test account.
    test: bool,
    /// The custom groups they are in; empty with custom groups off.
    group_ids: Vec<String>,
    /// Lifetime check-ins; 0 while check-ins are off.
    checkins: u64,
    /// RFC 3339.
    first_seen_at: String,
    last_seen_at: String,
    /// With `new_since`: they wrote their first message in the channel (第一次聊天) since then.
    first_chat: bool,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ViewerList {
    /// Most recently seen first unless `sort` or `order` says otherwise.
    items: Vec<ViewerListItem>,
    /// How many match the search and filter, over all pages.
    matching: u64,
    /// How many viewers there are at all.
    total: u64,
    /// Every custom group, for the tags and the filter; `null` with custom groups off.
    #[schema(nullable)]
    groups: Option<Vec<ViewerGroupTag>>,
    /// Whether check-ins are on, so their totals are worth a column.
    show_checkins: bool,
}

pub(super) fn storage_error(e: impl std::fmt::Display) -> Response {
    tracing::error!(error = %e, "viewers: storage failed");
    error(StatusCode::INTERNAL_SERVER_ERROR, "viewers.storage_failed")
}

#[utoipa::path(
    get,
    path = "/api/admin/viewers",
    tag = "admin",
    params(ViewerListQuery),
    responses(
        (status = 200, body = ViewerList),
        (status = 400, description = "`viewers.invalid_query`: a bad role, sort, order, time or page size", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
    )
)]
pub(super) async fn list_viewer_directory(
    State(s): State<Arc<AdminState>>,
    query: Result<Query<ViewerListQuery>, QueryRejection>,
) -> Response {
    let invalid = || error(StatusCode::BAD_REQUEST, "viewers.invalid_query");
    let Ok(Query(q)) = query else {
        return invalid();
    };
    let limit = q.limit.unwrap_or(PAGE_SIZE);
    if !(1..=PAGE_MAX).contains(&limit) {
        return invalid();
    }
    let Ok(new_since) = q
        .new_since
        .as_deref()
        .map(str::parse::<Timestamp>)
        .transpose()
    else {
        return invalid();
    };
    let show_groups = s.modules.is_enabled(modules::ROLES);
    let show_checkins = s.modules.is_enabled(modules::CHECKIN);
    // Without check-ins there is nothing to order by: the default order.
    let sort = match q.sort.unwrap_or_default() {
        ViewerSort::Checkins if !show_checkins => ViewerSort::LastSeen,
        sort => sort,
    };
    let ascending = q.order.unwrap_or_default() == ViewerSortOrder::Asc;
    let listing = viewers::Listing {
        sort: match sort {
            ViewerSort::Viewer => viewers::SortBy::Name,
            ViewerSort::FirstSeen => viewers::SortBy::FirstSeen,
            ViewerSort::LastSeen | ViewerSort::Checkins => viewers::SortBy::LastSeen,
        },
        ascending: ascending && sort != ViewerSort::Checkins,
        search: q.search.as_deref().unwrap_or_default(),
        role: q.role.map(|r| match r {
            ViewerRole::Broadcaster => viewers::RoleFilter::Broadcaster,
            ViewerRole::Moderator => viewers::RoleFilter::Moderator,
            ViewerRole::Vip => viewers::RoleFilter::Vip,
            ViewerRole::Subscriber => viewers::RoleFilter::Subscriber,
            ViewerRole::Test => viewers::RoleFilter::Test,
        }),
        group: q.group.as_deref().filter(|_| show_groups),
        new_since,
        offset: q.offset.unwrap_or(0),
        limit,
    };
    let page = match sort {
        ViewerSort::Checkins => by_checkins(&s.db, listing, ascending).await,
        _ => viewers::list(&s.db, &listing).await,
    };
    let page = match page {
        Ok(page) => page,
        Err(e) => return storage_error(e),
    };
    let ids: Vec<String> = page
        .items
        .iter()
        .map(|v| v.twitch_user_id.clone())
        .collect();
    let (groups, mut memberships) = match show_groups {
        true => match tokio::try_join!(viewers::groups(&s.db), viewers::memberships(&s.db, &ids)) {
            Ok((groups, of)) => (
                Some(groups.into_iter().map(ViewerGroupTag::from).collect()),
                of,
            ),
            Err(e) => return storage_error(e),
        },
        false => (None, Default::default()),
    };
    let totals = match show_checkins {
        true => match checkin::totals_of(&s.db, &ids).await {
            Ok(totals) => totals,
            Err(e) => return storage_error(e),
        },
        false => Default::default(),
    };
    let first_chatters = match new_since {
        Some(since) => match chat::first_chatters(&s.db, &ids, since).await {
            Ok(ids) => ids,
            Err(e) => return storage_error(e),
        },
        None => Default::default(),
    };
    let items = page
        .items
        .into_iter()
        .map(|v| ViewerListItem {
            group_ids: memberships.remove(&v.twitch_user_id).unwrap_or_default(),
            checkins: totals.get(&v.twitch_user_id).copied().unwrap_or(0),
            first_chat: first_chatters.contains(&v.twitch_user_id),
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
            last_seen_at: v.last_seen_at,
        })
        .collect();
    Json(ViewerList {
        items,
        matching: page.matching,
        total: page.all,
        groups,
        show_checkins,
    })
    .into_response()
}

/// The page of `listing` with the viewers ordered by their lifetime check-ins, which another module keeps: every
/// match is read, ordered here, then cut to the page.
// shortcut: reads every matching viewer for each page, fine for tens of thousands; keep a total on the directory if a
// channel outgrows that.
async fn by_checkins(
    db: &sqlx::SqlitePool,
    listing: viewers::Listing<'_>,
    ascending: bool,
) -> Result<viewers::ViewerPage, sqlx::Error> {
    let everyone = viewers::Listing {
        offset: 0,
        limit: u32::MAX,
        ..listing.clone()
    };
    let mut page = viewers::list(db, &everyone).await?;
    let ids: Vec<String> = page
        .items
        .iter()
        .map(|v| v.twitch_user_id.clone())
        .collect();
    let mut totals = std::collections::HashMap::new();
    // One bound parameter per ID, and SQLite takes about 32,000.
    for chunk in ids.chunks(10_000) {
        totals.extend(checkin::totals_of(db, chunk).await?);
    }
    let total = |v: &viewers::ViewerRow| totals.get(&v.twitch_user_id).copied().unwrap_or(0);
    // Stable, so equal totals stay most recently seen first.
    match ascending {
        true => page.items.sort_by_key(total),
        false => page.items.sort_by_key(|v| std::cmp::Reverse(total(v))),
    }
    page.items = page
        .items
        .into_iter()
        .skip(listing.offset as usize)
        .take(listing.limit as usize)
        .collect();
    Ok(page)
}

fn invalid_answer() -> HelixError {
    HelixError::Auth(AuthError::InvalidResponse)
}

/// Every user ID of one of the channel's paged lists (`path` without its query).
async fn user_ids(helix: &Helix, path: &str, broadcaster: &str) -> Result<Vec<String>, HelixError> {
    let mut ids = Vec::new();
    let mut after = String::new();
    for _ in 0..HELIX_PAGES_MAX {
        let page = helix
            .get_json(&format!(
                "{path}?broadcaster_id={broadcaster}&first=100{after}"
            ))
            .await?;
        for entry in page["data"].as_array().ok_or_else(invalid_answer)? {
            ids.push(
                entry["user_id"]
                    .as_str()
                    .ok_or_else(invalid_answer)?
                    .to_owned(),
            );
        }
        match page["pagination"]["cursor"].as_str() {
            Some(cursor) if !cursor.is_empty() => after = format!("&after={}", urlencode(cursor)),
            _ => return Ok(ids),
        }
    }
    Err(invalid_answer())
}

/// The moderators, VIPs and subscribers. A channel that is neither affiliate nor partner has no subscribers, so its
/// list is not asked for; any list that cannot be read fails the whole read.
async fn channel_roles(helix: &Helix, broadcaster: &str) -> Result<[Vec<String>; 3], HelixError> {
    let user = helix.get_json(&format!("/users?id={broadcaster}")).await?;
    let kind = user["data"][0]["broadcaster_type"]
        .as_str()
        .ok_or_else(invalid_answer)?;
    let moderators = user_ids(helix, "/moderation/moderators", broadcaster).await?;
    let vips = user_ids(helix, "/channels/vips", broadcaster).await?;
    let subscribers = match kind {
        "" => Vec::new(),
        _ => user_ids(helix, "/subscriptions", broadcaster).await?,
    };
    Ok([moderators, vips, subscribers])
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ViewersSynced {
    /// How many viewers the list holds.
    viewers: u64,
}

/// 從 Twitch 同步: the listed viewers' roles become what the channel's lists say now.
#[utoipa::path(
    post,
    path = "/api/admin/viewers/sync",
    tag = "admin",
    responses(
        (status = 200, body = ViewersSynced),
        (status = 400, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`: a scope for one of the lists is missing", body = ErrorBody),
        (status = 500, description = "`viewers.storage_failed`", body = ErrorBody),
        (status = 502, description = "Twitch could not be read; nothing changed", body = ErrorBody),
    )
)]
pub(super) async fn sync_viewer_roles(State(s): State<Arc<AdminState>>) -> Response {
    let twitch = s.twitch.read().await.clone();
    let mut broadcaster = String::new();
    for scope in [MODERATORS_SCOPE, VIPS_SCOPE, SUBSCRIBERS_SCOPE] {
        broadcaster = match broadcaster_with(&twitch, scope) {
            Ok(id) => id,
            Err(denied) => return denied.response(),
        };
    }
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    let [moderators, vips, subscribers] = match channel_roles(&helix, &broadcaster).await {
        Ok(lists) => lists,
        Err(HelixError::Auth(e)) => return auth_error(e),
        Err(HelixError::Refused(401 | 403)) => {
            return error(StatusCode::FORBIDDEN, "twitch.scope_required");
        }
        Err(e) => return error(StatusCode::BAD_GATEWAY, &e.to_string()),
    };
    if let Err(e) = viewers::replace_roles(&s.db, &moderators, &vips, &subscribers).await {
        return storage_error(e);
    }
    match viewers::list(
        &s.db,
        &viewers::Listing {
            limit: 1,
            ..Default::default()
        },
    )
    .await
    {
        Ok(page) => Json(ViewersSynced { viewers: page.all }).into_response(),
        Err(e) => storage_error(e),
    }
}
