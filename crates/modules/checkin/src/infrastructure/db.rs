//! SQLite repository for check-ins. Rows map to the domain here; nothing else sees them.

use sqlx::{SqliteConnection, SqlitePool, migrate::Migrator};
use uuid::Uuid;

use crate::{
    application::{CheckinRepository, CheckinService, Deducted, Outcome, RepositoryError},
    domain::{
        BusinessDay, CheckIn, Deduction, ImportedViewer, Trigger, TwitchUserId, Viewer, available,
    },
};
use std::collections::BTreeSet;
use toolkit_core::time::{self, Timestamp};

/// This module's migrations; the host merges them with the other modules'.
pub static MIGRATOR: Migrator = sqlx::migrate!();

/// How many check-in records there are; the host's backup lists it.
pub async fn record_count(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM checkin_records")
        .fetch_one(pool)
        .await
}

pub(crate) struct SqliteCheckins {
    pool: SqlitePool,
}

impl SqliteCheckins {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

/// A viewer with their totals, for the list.
pub(crate) struct ViewerTotals {
    pub(crate) id: String,
    pub(crate) user_login: String,
    pub(crate) user_name: String,
    pub(crate) total: u64,
    /// Stamps spent so far.
    pub(crate) deducted: u64,
    pub(crate) last_day: Option<String>,
}

/// One deduction for the change log, newest first. `user_name` and `reason` are raw text.
pub(crate) struct DeductionRow {
    pub(crate) id: String,
    pub(crate) viewer_id: String,
    pub(crate) user_name: String,
    pub(crate) amount: u32,
    pub(crate) reason: String,
    pub(crate) deducted_at: String,
}

/// The latest `limit` deductions, newest first.
pub(crate) async fn deductions(
    pool: &SqlitePool,
    limit: u32,
) -> Result<Vec<DeductionRow>, RepositoryError> {
    let rows: Vec<(String, String, String, i64, String, String)> = sqlx::query_as(
        "SELECT d.id, d.viewer_id, v.user_name, d.amount, d.reason, d.deducted_at \
         FROM checkin_deductions d JOIN checkin_viewers v ON v.id = d.viewer_id \
         ORDER BY d.deducted_at DESC, d.id DESC LIMIT ?",
    )
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await
    .map_err(storage)?;
    Ok(rows
        .into_iter()
        .map(
            |(id, viewer_id, user_name, amount, reason, deducted_at)| DeductionRow {
                id,
                viewer_id,
                user_name,
                amount: u32::try_from(amount).unwrap_or(0),
                reason,
                deducted_at: deducted_at
                    .parse::<Timestamp>()
                    .map(time::millis)
                    .unwrap_or(deducted_at),
            },
        )
        .collect())
}

/// The column the viewer list is ordered by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SortBy {
    /// The latest check-in day; viewers without one are last in either direction.
    #[default]
    Last,
    Viewer,
    Total,
    Available,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SortOrder {
    Asc,
    #[default]
    Desc,
}

/// The `ORDER BY` of the list, over its result columns. Only these fixed texts reach the SQL.
fn order_by(sort: SortBy, order: SortOrder) -> String {
    let dir = match order {
        SortOrder::Asc => "ASC",
        SortOrder::Desc => "DESC",
    };
    let column = match sort {
        SortBy::Last => return format!("last_day {dir} NULLS LAST, user_login, user_name, id"),
        SortBy::Viewer => "user_name COLLATE NOCASE",
        SortBy::Total => "total",
        SortBy::Available => "MAX(total - deducted, 0)",
    };
    format!("{column} {dir}, last_day DESC NULLS LAST, user_login, user_name, id")
}

/// One page of the list. Ordered outside the grouped query, where the computed columns have names.
/// Counts `viewer_id`, not `id`, so the unique (viewer, day) index answers alone; reading each row took a second on a
/// long-running channel.
fn list_sql(sort: SortBy, order: SortOrder) -> String {
    format!(
        "SELECT * FROM (SELECT v.id, v.user_login, v.user_name, v.baseline_total + COUNT(r.viewer_id) AS total, \
         (SELECT COALESCE(SUM(d.amount), 0) FROM checkin_deductions d WHERE d.viewer_id = v.id) AS deducted, \
         MAX(COALESCE(MAX(r.business_day), v.baseline_last_day), COALESCE(v.baseline_last_day, MAX(r.business_day))) AS last_day \
         FROM checkin_viewers v LEFT JOIN checkin_records r ON r.viewer_id = v.id \
         WHERE (?1 IS NULL OR v.user_login LIKE ?1 ESCAPE '!' OR v.user_name LIKE ?1 ESCAPE '!') \
         GROUP BY v.id) ORDER BY {} LIMIT ?2 OFFSET ?3",
        order_by(sort, order)
    )
}

/// One page of viewers in the given order, and how many match in total. `search` matches part of the login
/// or display name; `%`, `_` and `!` in it are literal.
pub(crate) async fn list_viewers(
    pool: &SqlitePool,
    search: Option<&str>,
    sort: SortBy,
    order: SortOrder,
    offset: u32,
    limit: u32,
) -> Result<(Vec<ViewerTotals>, u64), RepositoryError> {
    let pattern = search.map(|t| {
        let escaped = t.replace('!', "!!").replace('%', "!%").replace('_', "!_");
        format!("%{escaped}%")
    });
    // Every value is bound; `?1` is the pattern, NULL for no search.
    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM checkin_viewers v \
         WHERE (?1 IS NULL OR v.user_login LIKE ?1 ESCAPE '!' OR v.user_name LIKE ?1 ESCAPE '!')",
    )
    .bind(&pattern)
    .fetch_one(pool)
    .await
    .map_err(storage)?;
    let rows: Vec<(String, String, String, i64, i64, Option<String>)> =
        sqlx::query_as(sqlx::AssertSqlSafe(list_sql(sort, order)))
            .bind(&pattern)
            .bind(i64::from(limit))
            .bind(i64::from(offset))
            .fetch_all(pool)
            .await
            .map_err(storage)?;
    let items = rows
        .into_iter()
        .map(
            |(id, user_login, user_name, total, deducted, last_day)| ViewerTotals {
                id,
                user_login,
                user_name,
                total: u64::try_from(total).unwrap_or(0),
                deducted: u64::try_from(deducted).unwrap_or(0),
                last_day,
            },
        )
        .collect();
    Ok((items, u64::try_from(total).unwrap_or(0)))
}

/// The top `limit` viewers by check-ins, most first: name and count. With `from`, the check-ins from then until
/// `until`; without, the lifetime total (imported baselines included), as the check-in page shows it. Logins in
/// `exclude` (lowercase) and the Twitch users `exclude_ids`, whatever their logins, are left out.
pub async fn top_checkins(
    pool: &SqlitePool,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
    exclude: &[&str],
    exclude_ids: &[String],
    limit: u32,
) -> Result<Vec<(String, u64)>, sqlx::Error> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT LOWER(v.user_login), v.user_name, \
         CASE WHEN ?1 IS NULL THEN v.baseline_total ELSE 0 END + \
         (SELECT COUNT(*) FROM checkin_records r WHERE r.viewer_id = v.id \
          AND (?1 IS NULL OR r.occurred_at >= ?1) AND (?2 IS NULL OR r.occurred_at < ?2)) AS n \
         FROM checkin_viewers v WHERE v.twitch_user_id NOT IN (SELECT value FROM json_each(?3)) ORDER BY n DESC, v.user_login",
    )
    .bind(from.map(time_text))
    .bind(until.map(time_text))
    .bind(serde_json::json!(exclude_ids).to_string())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|(login, _, n)| *n > 0 && !exclude.contains(&login.as_str()))
        .take(limit as usize)
        .map(|(_, name, n)| (name, u64::try_from(n).unwrap_or(0)))
        .collect())
}

/// A viewer's lifetime total, as the check-in list counts it.
macro_rules! lifetime_total {
    () => {
        "v.baseline_total + (SELECT COUNT(*) FROM checkin_records x WHERE x.viewer_id = v.id)"
    };
}

/// The lifetime totals of these Twitch users, as the check-in list counts them; users who never checked in are left
/// out.
pub async fn totals_of(
    pool: &SqlitePool,
    twitch_user_ids: &[String],
) -> Result<std::collections::HashMap<String, u64>, sqlx::Error> {
    if twitch_user_ids.is_empty() {
        return Ok(Default::default());
    }
    let mut q = sqlx::QueryBuilder::<sqlx::Sqlite>::new(concat!(
        "SELECT v.twitch_user_id, ",
        lifetime_total!(),
        " FROM checkin_viewers v WHERE v.twitch_user_id IN ("
    ));
    let mut list = q.separated(", ");
    for id in twitch_user_ids {
        list.push_bind(id);
    }
    q.push(")");
    let rows: Vec<(String, i64)> = q.build_query_as().fetch_all(pool).await?;
    Ok(rows
        .into_iter()
        .map(|(id, total)| (id, u64::try_from(total).unwrap_or(0)))
        .collect())
}

/// What a viewer's details show of their check-ins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    /// This module's viewer ID, for a back-fill or a deduction; `None` before their first check-in.
    pub viewer_id: Option<String>,
    /// Lifetime check-ins.
    pub total: u64,
    /// Stamps that can be spent.
    pub available: u64,
    /// Stamps on the current card, out of `card_slots`.
    pub stamps: u32,
    pub card_slots: u32,
    /// The business day in force now, `YYYY-MM-DD`.
    pub business_day: String,
}

/// The business days (`YYYY-MM-DD`) that take no more check-in of this viewer, oldest first: as in
/// [`check_in_tx`], the day each one was recorded for, and the day its time falls in under `rule` (another one once the
/// reset hour or time zone changed). An imported total has none. `None` for an unknown viewer.
pub(crate) async fn checkin_days(
    pool: &SqlitePool,
    rule: &BusinessDay,
    viewer_id: &str,
) -> Result<Option<BTreeSet<String>>, sqlx::Error> {
    let known: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM checkin_viewers WHERE id = ?)")
            .bind(viewer_id)
            .fetch_one(pool)
            .await?;
    if !known {
        return Ok(None);
    }
    let records: Vec<(String, String)> =
        sqlx::query_as("SELECT business_day, occurred_at FROM checkin_records WHERE viewer_id = ?")
            .bind(viewer_id)
            .fetch_all(pool)
            .await?;
    let days = records.into_iter().flat_map(|(day, at)| {
        let now_in = at.parse().ok().map(|at| rule.day_of(at).to_string());
        std::iter::once(day).chain(now_in)
    });
    Ok(Some(days.collect()))
}

/// This Twitch user's check-ins under the rules in force.
pub async fn standing(
    pool: &SqlitePool,
    service: &CheckinService,
    twitch_user_id: &str,
) -> Result<Standing, sqlx::Error> {
    let row: Option<(String, i64, i64)> = sqlx::query_as(concat!(
        "SELECT v.id, ",
        lifetime_total!(),
        ", (SELECT COALESCE(SUM(d.amount), 0) FROM checkin_deductions d WHERE d.viewer_id = v.id) \
         FROM checkin_viewers v WHERE v.twitch_user_id = ?"
    ))
    .bind(twitch_user_id)
    .fetch_optional(pool)
    .await?;
    let (viewer_id, total, deducted) = row.map_or((None, 0, 0), |(id, total, deducted)| {
        (
            Some(id),
            u64::try_from(total).unwrap_or(0),
            u64::try_from(deducted).unwrap_or(0),
        )
    });
    let rules = service.config().rules();
    Ok(Standing {
        viewer_id,
        total,
        available: available(total, deducted),
        stamps: rules.slots.stamps(total),
        card_slots: rules.slots.get(),
        business_day: rules.day.day_of(Timestamp::now()).to_string(),
    })
}

/// The check-in viewer ID of this Twitch user, adding them with no check-ins when new (to back-fill their first one).
pub async fn ensure_viewer(
    pool: &SqlitePool,
    twitch_user_id: &str,
    login: &str,
    name: &str,
) -> Result<String, sqlx::Error> {
    let now = time_text(Timestamp::now());
    sqlx::query(
        "INSERT INTO checkin_viewers (id, twitch_user_id, user_login, user_name, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (twitch_user_id) DO NOTHING",
    )
    .bind(Uuid::now_v7().to_string())
    .bind(twitch_user_id)
    .bind(login)
    .bind(name)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;
    sqlx::query_scalar("SELECT id FROM checkin_viewers WHERE twitch_user_id = ?")
        .bind(twitch_user_id)
        .fetch_one(pool)
        .await
}

/// A change made by hand to someone's check-ins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandChange {
    /// A check-in added by hand for this business day (`YYYY-MM-DD`); `backfilled` when it was recorded for a
    /// named day rather than as today's.
    CheckIn {
        business_day: String,
        backfilled: bool,
    },
    /// Stamps deducted; `reason` is raw text, empty when none was given.
    Deduction { amount: u32, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandRecord {
    pub twitch_user_id: String,
    /// Latest name seen; raw viewer text.
    pub user_name: String,
    /// When it was done, RFC 3339.
    pub at: String,
    pub change: HandChange,
}

/// The latest `limit` changes made by hand (manual check-ins by when they were recorded, and deductions), newest
/// first; only this Twitch user's when given.
pub async fn hand_records(
    pool: &SqlitePool,
    twitch_user_id: Option<&str>,
    limit: u32,
) -> Result<Vec<HandRecord>, sqlx::Error> {
    // A back-fill is placed at the start of its day; today's check-in happened when it was recorded.
    type Row = (
        String,
        String,
        String,
        Option<String>,
        bool,
        Option<i64>,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT twitch_user_id, user_name, at, business_day, backfilled, amount, reason FROM ( \
         SELECT v.twitch_user_id, v.user_name, r.recorded_at AS at, r.business_day, \
         r.occurred_at <> r.recorded_at AS backfilled, NULL AS amount, '' AS reason, r.id \
         FROM checkin_records r JOIN checkin_viewers v ON v.id = r.viewer_id WHERE r.trigger_kind = 'manual' \
         UNION ALL SELECT v.twitch_user_id, v.user_name, d.deducted_at, NULL, 0, d.amount, d.reason, d.id \
         FROM checkin_deductions d JOIN checkin_viewers v ON v.id = d.viewer_id) \
         WHERE ?1 IS NULL OR twitch_user_id = ?1 ORDER BY at DESC, id DESC LIMIT ?2",
    )
    .bind(twitch_user_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(twitch_user_id, user_name, at, business_day, backfilled, amount, reason)| {
                HandRecord {
                    twitch_user_id,
                    user_name,
                    at: at.parse::<Timestamp>().map(time::millis).unwrap_or(at),
                    change: match business_day {
                        Some(business_day) => HandChange::CheckIn {
                            business_day,
                            backfilled,
                        },
                        None => HandChange::Deduction {
                            amount: amount.and_then(|a| u32::try_from(a).ok()).unwrap_or(0),
                            reason,
                        },
                    },
                }
            },
        )
        .collect())
}

/// One business day's check-ins: how many, the latest `recent` (viewer, name, time, lifetime total) and every
/// lifetime total of the viewers who checked in that day (imported baselines included), for the cards they fill.
pub(crate) struct DaySummary {
    pub(crate) count: u64,
    pub(crate) recent: Vec<(String, String, String, u64)>,
    pub(crate) totals: Vec<u64>,
}

pub(crate) async fn day_summary(
    pool: &SqlitePool,
    day: jiff::civil::Date,
    recent: u32,
) -> Result<DaySummary, RepositoryError> {
    let day = day.to_string();
    let rows: Vec<(String, String, String, i64)> = sqlx::query_as(concat!(
        "SELECT v.id, v.user_name, r.occurred_at, ",
        lifetime_total!(),
        " FROM checkin_records r JOIN checkin_viewers v ON v.id = r.viewer_id",
        " WHERE r.business_day = ? ORDER BY r.occurred_at DESC, r.id DESC LIMIT ?"
    ))
    .bind(&day)
    .bind(i64::from(recent))
    .fetch_all(pool)
    .await
    .map_err(storage)?;
    let totals: Vec<i64> = sqlx::query_scalar(concat!(
        "SELECT ",
        lifetime_total!(),
        " FROM checkin_records r JOIN checkin_viewers v ON v.id = r.viewer_id WHERE r.business_day = ?"
    ))
    .bind(&day)
    .fetch_all(pool)
    .await
    .map_err(storage)?;
    let recent = rows
        .into_iter()
        .map(|(id, name, at, total)| {
            let at = at.parse::<Timestamp>().map(time::millis).unwrap_or(at);
            (id, name, at, u64::try_from(total).unwrap_or(0))
        })
        .collect();
    Ok(DaySummary {
        // One total per check-in that day, so the count and the full cards come from the same read.
        count: totals.len() as u64,
        recent,
        totals: totals
            .into_iter()
            .map(|t| u64::try_from(t).unwrap_or(0))
            .collect(),
    })
}

fn storage(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError(e.to_string())
}

/// Fixed width, so text order is time order.
pub(crate) fn time_text(t: Timestamp) -> String {
    time::micros(t)
}

fn trigger_text(t: Trigger) -> &'static str {
    match t {
        Trigger::Chat => "chat",
        Trigger::Redemption => "redemption",
        Trigger::Manual => "manual",
    }
}

/// [`CheckinRepository::check_in`] inside the caller's transaction.
pub(crate) async fn check_in_tx(
    conn: &mut SqliteConnection,
    viewer: &Viewer,
    c: &CheckIn,
) -> Result<Outcome, RepositoryError> {
    let viewer_id: String = sqlx::query_scalar(
        "INSERT INTO checkin_viewers (id, twitch_user_id, user_login, user_name, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (twitch_user_id) DO UPDATE SET \
         user_login = excluded.user_login, user_name = excluded.user_name, updated_at = excluded.updated_at \
         RETURNING id",
    )
    .bind(Uuid::now_v7().to_string())
    .bind(&viewer.twitch_id.0)
    .bind(&viewer.login)
    .bind(&viewer.name)
    .bind(time_text(c.recorded_at))
    .bind(time_text(c.recorded_at))
    .fetch_one(&mut *conn)
    .await
    .map_err(storage)?;

    let repeat: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM checkin_records WHERE viewer_id = ? \
         AND (business_day = ? OR (occurred_at >= ? AND occurred_at < ?)))",
    )
    .bind(&viewer_id)
    .bind(c.day.to_string())
    .bind(time_text(c.window.0))
    .bind(time_text(c.window.1))
    .fetch_one(&mut *conn)
    .await
    .map_err(storage)?;
    if repeat {
        return Ok(Outcome::Repeat);
    }

    let inserted = sqlx::query(
        "INSERT INTO checkin_records (id, viewer_id, business_day, occurred_at, trigger_kind, recorded_at) \
         VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT (viewer_id, business_day) DO NOTHING",
    )
    .bind(c.id.to_string())
    .bind(&viewer_id)
    .bind(c.day.to_string())
    .bind(time_text(c.occurred_at))
    .bind(trigger_text(c.trigger))
    .bind(time_text(c.recorded_at))
    .execute(&mut *conn)
    .await
    .map_err(storage)?
    .rows_affected();
    if inserted == 0 {
        return Ok(Outcome::Repeat);
    }

    let total: i64 = sqlx::query_scalar(
        "SELECT baseline_total + (SELECT COUNT(*) FROM checkin_records WHERE viewer_id = ?1) \
         FROM checkin_viewers WHERE id = ?1",
    )
    .bind(&viewer_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(storage)?;
    Ok(Outcome::CheckedIn {
        record_id: c.id.to_string(),
        viewer_id,
        total: u64::try_from(total).unwrap_or(0),
    })
}

impl CheckinRepository for SqliteCheckins {
    async fn known_viewers(&self) -> Result<std::collections::HashSet<String>, RepositoryError> {
        let ids: Vec<String> = sqlx::query_scalar("SELECT twitch_user_id FROM checkin_viewers")
            .fetch_all(&self.pool)
            .await
            .map_err(storage)?;
        Ok(ids.into_iter().collect())
    }

    async fn import(
        &self,
        viewers: &[ImportedViewer],
        now: Timestamp,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let now = time_text(now);
        for v in viewers {
            // A new viewer's login is unknown until they check in; the display name stands in.
            let name = v.name.clone().unwrap_or_else(|| v.twitch_id.0.clone());
            let image = v
                .profile_image
                .as_deref()
                .filter(|u| crate::application::is_twitch_image(u));
            sqlx::query(
                "INSERT INTO checkin_viewers (id, twitch_user_id, user_login, user_name, created_at, updated_at, \
                 profile_image_url, baseline_total, baseline_last_day) VALUES (?, ?, '', ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (twitch_user_id) DO UPDATE SET baseline_total = excluded.baseline_total, \
                 baseline_last_day = excluded.baseline_last_day, updated_at = excluded.updated_at, \
                 profile_image_url = COALESCE(checkin_viewers.profile_image_url, excluded.profile_image_url)",
            )
            .bind(Uuid::now_v7().to_string())
            .bind(&v.twitch_id.0)
            .bind(name)
            .bind(&now)
            .bind(&now)
            .bind(image)
            .bind(i64::try_from(v.total).unwrap_or(i64::MAX))
            .bind(v.last_day.map(|d| d.to_string()))
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        }
        tx.commit().await.map_err(storage)
    }

    async fn profile_image(&self, viewer_id: &str) -> Result<Option<String>, RepositoryError> {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT profile_image_url FROM checkin_viewers WHERE id = ?",
        )
        .bind(viewer_id)
        .fetch_optional(&self.pool)
        .await
        .map(Option::flatten)
        .map_err(storage)
    }

    async fn set_profile_image(&self, viewer_id: &str, url: &str) -> Result<(), RepositoryError> {
        sqlx::query("UPDATE checkin_viewers SET profile_image_url = ? WHERE id = ?")
            .bind(url)
            .bind(viewer_id)
            .execute(&self.pool)
            .await
            .map(|_| ())
            .map_err(storage)
    }

    async fn find_viewer(&self, id: &str) -> Result<Option<Viewer>, RepositoryError> {
        let row: Option<(String, String, String)> = sqlx::query_as(
            "SELECT twitch_user_id, user_login, user_name FROM checkin_viewers WHERE id = ?",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?;
        Ok(row.map(|(twitch_id, login, name)| Viewer {
            twitch_id: TwitchUserId(twitch_id),
            login,
            name,
        }))
    }

    async fn check_in(&self, viewer: &Viewer, c: &CheckIn) -> Result<Outcome, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let outcome = check_in_tx(&mut tx, viewer, c).await?;
        tx.commit().await.map_err(storage)?;
        Ok(outcome)
    }

    async fn check_in_days(
        &self,
        viewer: &Viewer,
        days: &[CheckIn],
    ) -> Result<Vec<Outcome>, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let mut outcomes = Vec::with_capacity(days.len());
        for c in days {
            outcomes.push(check_in_tx(&mut tx, viewer, c).await?);
        }
        tx.commit().await.map_err(storage)?;
        Ok(outcomes)
    }

    async fn check_in_once(
        &self,
        event_id: &str,
        viewer: &Viewer,
        c: &CheckIn,
    ) -> Result<Outcome, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let new = sqlx::query(
            "INSERT INTO checkin_inbox (event_id, processed_at) VALUES (?, ?) ON CONFLICT DO NOTHING",
        )
        .bind(event_id)
        .bind(time_text(c.recorded_at))
        .execute(&mut *tx)
        .await
        .map_err(storage)?
        .rows_affected()
            == 1;
        let outcome = if new {
            check_in_tx(&mut tx, viewer, c).await?
        } else {
            Outcome::Redelivered
        };
        tx.commit().await.map_err(storage)?;
        Ok(outcome)
    }
    async fn viewer_id(&self, twitch_id: &TwitchUserId) -> Result<Option<String>, RepositoryError> {
        sqlx::query_scalar("SELECT id FROM checkin_viewers WHERE twitch_user_id = ?")
            .bind(&twitch_id.0)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage)
    }

    async fn total(&self, viewer_id: &str) -> Result<Option<u64>, RepositoryError> {
        let total: Option<i64> = sqlx::query_scalar(
            "SELECT v.baseline_total + (SELECT COUNT(*) FROM checkin_records r WHERE r.viewer_id = v.id) \
             FROM checkin_viewers v WHERE v.id = ?",
        )
        .bind(viewer_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?;
        Ok(total.map(|t| u64::try_from(t).unwrap_or(0)))
    }

    async fn deduct(
        &self,
        viewer_id: &str,
        d: &Deduction,
        now: Timestamp,
    ) -> Result<Deducted, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let totals: Option<(i64, i64)> = sqlx::query_as(
            "SELECT v.baseline_total + (SELECT COUNT(*) FROM checkin_records r WHERE r.viewer_id = v.id),              (SELECT COALESCE(SUM(d.amount), 0) FROM checkin_deductions d WHERE d.viewer_id = v.id)              FROM checkin_viewers v WHERE v.id = ?",
        )
        .bind(viewer_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(storage)?;
        let Some((total, deducted)) = totals else {
            return Ok(Deducted::UnknownViewer);
        };
        let now_available = available(
            u64::try_from(total).unwrap_or(0),
            u64::try_from(deducted).unwrap_or(0),
        );
        if !d.fits(now_available) {
            return Ok(Deducted::NotEnough {
                available: now_available,
            });
        }
        sqlx::query(
            "INSERT INTO checkin_deductions (id, viewer_id, amount, reason, deducted_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(Uuid::now_v7().to_string())
        .bind(viewer_id)
        .bind(i64::from(d.amount()))
        .bind(d.reason())
        .bind(time_text(now))
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        Ok(Deducted::Done {
            available: now_available - u64::from(d.amount()),
        })
    }
}

/// One check-in as the event feed merges it in.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct CheckedInEntry {
    /// The record's ID, as the module's stamp card outcomes know it.
    pub record_id: String,
    /// Latest name seen; raw viewer text.
    pub user_name: String,
    /// `chat`, `redemption` or `manual`.
    pub trigger: String,
    pub occurred_at: String,
}

/// Check-ins from `from` until `until` (open ends when `None`), oldest first; at most the latest `limit`.
pub async fn checked_in_between(
    pool: &SqlitePool,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
    limit: u32,
) -> Result<Vec<CheckedInEntry>, sqlx::Error> {
    sqlx::query_as(
        "SELECT record_id, user_name, trigger, occurred_at FROM \
         (SELECT r.id AS record_id, v.user_name, r.trigger_kind AS trigger, r.occurred_at FROM checkin_records r \
          JOIN checkin_viewers v ON v.id = r.viewer_id \
          WHERE (?1 IS NULL OR r.occurred_at >= ?1) AND (?2 IS NULL OR r.occurred_at < ?2) \
          ORDER BY r.occurred_at DESC, r.id DESC LIMIT ?3) ORDER BY occurred_at, record_id",
    )
    .bind(from.map(time_text))
    .bind(until.map(time_text))
    .bind(limit)
    .fetch_all(pool)
    .await
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        application::{CheckinService, Config},
        domain::BusinessDay,
    };
    use sqlx::sqlite::SqlitePoolOptions;
    use std::{sync::Arc, time::Duration};
    use toolkit_core::{
        events::{ChatMessage, Source},
        modules::{self, Modules},
    };

    pub(crate) async fn pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        let mut all: Vec<_> = MIGRATOR
            .iter()
            .chain(toolkit_core::outbox::MIGRATOR.iter())
            .cloned()
            .collect();
        all.sort_by_key(|m| m.version);
        Migrator::with_migrations(all).run(&pool).await.unwrap();
        pool
    }

    #[tokio::test]
    async fn the_viewer_list_counts_check_ins_without_reading_them() {
        let pool = pool().await;
        let sql = list_sql(SortBy::Total, SortOrder::Desc);
        let plan: Vec<(i64, i64, i64, String)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
                .fetch_all(&pool)
                .await
                .unwrap();
        assert!(
            plan.iter()
                .any(|step| step.3.starts_with("SEARCH r USING COVERING INDEX")),
            "{plan:?}"
        );
    }

    #[tokio::test]
    async fn check_ins_from_the_same_instant_keep_the_order_they_arrived_in() {
        let pool = pool().await;
        // UUIDv7 IDs grow in insert order; one viewer each, as a viewer checks in once a day.
        for (id, name) in [("01", "Cara"), ("02", "Abe"), ("03", "Bo")] {
            sqlx::query(
                "INSERT INTO checkin_viewers (id, twitch_user_id, user_login, user_name, created_at, updated_at) \
                 VALUES (?, ?, ?, ?, '2026-11-19T10:00:00.000000Z', '2026-11-19T10:00:00.000000Z')",
            )
            .bind(format!("v{id}"))
            .bind(format!("t{id}"))
            .bind(name.to_lowercase())
            .bind(name)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO checkin_records (id, viewer_id, business_day, occurred_at, trigger_kind, recorded_at) \
                 VALUES (?, ?, '2026-11-19', '2026-11-19T10:00:00.000000Z', 'chat', '2026-11-19T10:00:00.000000Z')",
            )
            .bind(id)
            .bind(format!("v{id}"))
            .execute(&pool)
            .await
            .unwrap();
        }
        let names = |entries: Vec<CheckedInEntry>| {
            entries.into_iter().map(|e| e.user_name).collect::<Vec<_>>()
        };
        assert_eq!(
            names(checked_in_between(&pool, None, None, 10).await.unwrap()),
            ["Cara", "Abe", "Bo"]
        );
        assert_eq!(
            names(checked_in_between(&pool, None, None, 2).await.unwrap()),
            ["Abe", "Bo"]
        );
    }

    #[tokio::test]
    async fn top_checkins_leave_out_listed_logins_and_one_user_id_whatever_its_login() {
        let pool = pool().await;
        // (viewer, Twitch user ID, login, check-ins)
        for (id, user, login, n) in [
            ("v1", "42", "renamed", 3),
            ("v2", "7", "fish", 2),
            ("v3", "8", "nightbot", 5),
        ] {
            sqlx::query(
                "INSERT INTO checkin_viewers (id, twitch_user_id, user_login, user_name, created_at, updated_at) \
                 VALUES (?, ?, ?, ?, '2026-11-19T10:00:00.000000Z', '2026-11-19T10:00:00.000000Z')",
            )
            .bind(id)
            .bind(user)
            .bind(login)
            .bind(login.to_uppercase())
            .execute(&pool)
            .await
            .unwrap();
            for day in 0..n {
                sqlx::query(
                    "INSERT INTO checkin_records (id, viewer_id, business_day, occurred_at, trigger_kind, recorded_at) \
                     VALUES (?, ?, ?, '2026-11-19T10:00:00.000000Z', 'chat', '2026-11-19T10:00:00.000000Z')",
                )
                .bind(format!("{id}-{day}"))
                .bind(id)
                .bind(format!("2026-11-{:02}", 10 + day))
                .execute(&pool)
                .await
                .unwrap();
            }
        }
        assert_eq!(
            top_checkins(&pool, None, None, &["nightbot"], &[], 10)
                .await
                .unwrap(),
            [("RENAMED".to_owned(), 3), ("FISH".to_owned(), 2)]
        );
        assert_eq!(
            top_checkins(&pool, None, None, &["nightbot"], &["42".to_owned()], 10)
                .await
                .unwrap(),
            [("FISH".to_owned(), 2)]
        );
    }

    pub(crate) fn utc(s: &str) -> Timestamp {
        s.parse::<Timestamp>().unwrap()
    }

    pub(crate) fn viewer(id: &str) -> Viewer {
        Viewer {
            twitch_id: TwitchUserId(id.into()),
            login: format!("login{id}"),
            name: format!("Viewer {id}"),
        }
    }

    pub(crate) fn chat(user_id: &str, text: &str, sent_at: &str) -> ChatMessage {
        ChatMessage {
            id: Uuid::now_v7().to_string(),
            broadcaster_id: String::new(),
            user_id: user_id.into(),
            user_login: format!("login{user_id}"),
            user_name: format!("<b>Viewer {user_id}</b>"),
            color: None,
            text: text.into(),
            fragments: Vec::new(),
            badges: Vec::new(),
            highlighted: false,
            bits: 0,
            reply: None,
            twitch_badges: Vec::new(),
            shared_from: None,
            sent_at: sent_at.into(),
        }
    }

    pub(crate) async fn count(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM checkin_records")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// The viewer's new total, or `None` for a repeat.
    async fn check(repo: &SqliteCheckins, rule: &BusinessDay, id: &str, at: &str) -> Option<u64> {
        let c = CheckIn::at(rule, utc(at), Trigger::Chat, utc(at));
        match repo.check_in(&viewer(id), &c).await.unwrap() {
            Outcome::CheckedIn { total, .. } => Some(total),
            Outcome::Repeat | Outcome::Redelivered => None,
        }
    }

    #[tokio::test]
    async fn one_check_in_per_viewer_per_business_day() {
        let pool = pool().await;
        let repo = SqliteCheckins::new(pool.clone());
        let taipei = BusinessDay::new("Asia/Taipei", 0).unwrap();
        // 08:00 and 23:59 in Taipei on 11-16, then 00:01 on 11-17.
        assert_eq!(
            check(&repo, &taipei, "1", "2026-11-16T00:00:00Z").await,
            Some(1)
        );
        assert_eq!(
            check(&repo, &taipei, "1", "2026-11-16T15:59:00Z").await,
            None
        );
        assert_eq!(
            check(&repo, &taipei, "2", "2026-11-16T15:59:00Z").await,
            Some(1)
        );
        assert_eq!(
            check(&repo, &taipei, "1", "2026-11-16T16:01:00Z").await,
            Some(2)
        );
        assert_eq!(count(&pool).await, 3);

        // The database refuses a second row for the same day on its own too.
        let raw = sqlx::query(
            "INSERT INTO checkin_records SELECT 'other', viewer_id, business_day, occurred_at, trigger_kind, \
             recorded_at FROM checkin_records LIMIT 1",
        )
        .execute(&pool)
        .await;
        assert!(raw.is_err(), "unique viewer + business day");
    }

    #[tokio::test]
    async fn changing_zone_or_reset_hour_never_counts_today_twice() {
        let pool = pool().await;
        let repo = SqliteCheckins::new(pool.clone());
        // Checked in at 01:00 on 11-17 in Taipei (a 11-17 check-in with a midnight reset).
        let midnight = BusinessDay::new("Asia/Taipei", 0).unwrap();
        assert!(
            check(&repo, &midnight, "1", "2026-11-16T17:00:00Z")
                .await
                .is_some()
        );
        // The day now starts at 06:00, so 05:00 is still 11-16 – the day the 01:00 check-in falls in.
        let six = BusinessDay::new("Asia/Taipei", 6).unwrap();
        assert_eq!(check(&repo, &six, "1", "2026-11-16T21:00:00Z").await, None);
        // Moving to UTC makes 01:00 Taipei 17:00 on 11-16 UTC: the same day by its window.
        let utc_zone = BusinessDay::new("UTC", 0).unwrap();
        assert_eq!(
            check(&repo, &utc_zone, "1", "2026-11-16T20:00:00Z").await,
            None
        );
        assert_eq!(count(&pool).await, 1);
        // UTC's 11-17 carries the same label as the first check-in, so it stays refused: never one too many.
        assert_eq!(
            check(&repo, &utc_zone, "1", "2026-11-17T01:00:00Z").await,
            None
        );
        assert_eq!(
            check(&repo, &utc_zone, "1", "2026-11-18T01:00:00Z").await,
            Some(2)
        );
    }

    #[tokio::test]
    async fn viewer_keeps_the_latest_names() {
        let pool = pool().await;
        let repo = SqliteCheckins::new(pool.clone());
        let rule = BusinessDay::new("UTC", 0).unwrap();
        check(&repo, &rule, "1", "2026-11-16T00:00:00Z").await;
        let mut renamed = viewer("1");
        renamed.name = "New name".into();
        let c = CheckIn::at(
            &rule,
            utc("2026-11-16T01:00:00Z"),
            Trigger::Chat,
            utc("2026-11-16T01:00:00Z"),
        );
        assert_eq!(repo.check_in(&renamed, &c).await.unwrap(), Outcome::Repeat);
        let (name, rows): (String, i64) = sqlx::query_as(
            "SELECT user_name, (SELECT COUNT(*) FROM checkin_viewers) FROM checkin_viewers",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!((name.as_str(), rows), ("New name", 1));
    }

    pub(crate) fn service(pool: &SqlitePool) -> (CheckinService, Arc<Modules>, tempfile::TempDir) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let modules = Arc::new(Modules::load(dir.clone()));
        let commands = crate::infrastructure::tests::zoned_commands(&dir);
        let config = Arc::new(Config::load(dir.clone(), commands));
        let service = CheckinService::start(
            SqliteCheckins::new(pool.clone()),
            modules.clone(),
            config,
            crate::infrastructure::tests::quiet_screen(),
        );
        (service, modules, tmp)
    }

    pub(crate) async fn wait_for_count(pool: &SqlitePool, n: i64) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while count(pool).await != n {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn only_those_allowed_check_in_and_the_broadcaster_always_may() {
        use toolkit_core::{commands::Allowed, events::ChatBadge};
        let pool = pool().await;
        let (service, _, _tmp) = service(&pool);
        service
            .config()
            .update(
                &crate::infrastructure::tests::zoned_settings(),
                Allowed::Vip,
            )
            .unwrap();
        let with = |id: &str, badges: &[ChatBadge]| ChatMessage {
            broadcaster_id: "100".into(),
            badges: badges.to_vec(),
            ..chat(id, "!打卡", "2026-11-16T01:00:00Z")
        };
        for m in [
            with("1", &[]),
            with("2", &[ChatBadge::Subscriber]),
            with("3", &[ChatBadge::Vip]),
            with("4", &[ChatBadge::Moderator]),
            with("100", &[]),
        ] {
            service.receive_chat(&m, Source::Twitch);
        }
        wait_for_count(&pool, 3).await;
        let ids: Vec<String> = sqlx::query_scalar(
            "SELECT twitch_user_id FROM checkin_viewers ORDER BY twitch_user_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(ids, ["100", "3", "4"]);
    }

    #[tokio::test]
    async fn chat_command_checks_in_and_only_from_twitch() {
        let pool = pool().await;
        let (service, _, _tmp) = service(&pool);
        for source in [Source::Simulation, Source::Obs, Source::System] {
            service.receive_chat(&chat("1", "!打卡", "2026-11-16T01:00:00Z"), source);
        }
        service.receive_chat(&chat("2", "打卡", "2026-11-16T01:00:00Z"), Source::Twitch);
        service.receive_chat(
            &chat("3", "hi !打卡", "2026-11-16T01:00:00Z"),
            Source::Twitch,
        );
        service.receive_chat(
            &chat("4", "!打卡 早安", "2026-11-16T01:00:00Z"),
            Source::Twitch,
        );
        service.receive_chat(&chat("4", "!打卡", "2026-11-16T02:00:00Z"), Source::Twitch);
        service.receive_chat(&chat("5", "!打卡", "2026-11-16T02:00:00Z"), Source::Twitch);
        wait_for_count(&pool, 2).await;
        let ids: Vec<String> = sqlx::query_scalar(
            "SELECT v.twitch_user_id FROM checkin_viewers v ORDER BY v.twitch_user_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            ids,
            ["4", "5"],
            "only real messages starting with the command"
        );
        let (day, at, kind): (String, String, String) = sqlx::query_as(
            "SELECT business_day, occurred_at, trigger_kind FROM checkin_records ORDER BY occurred_at LIMIT 1",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(day, "2026-11-16");
        assert_eq!(
            at, "2026-11-16T01:00:00.000000Z",
            "the time the message was sent"
        );
        assert_eq!(kind, "chat");
    }

    #[tokio::test]
    async fn disabled_module_drops_chat_commands() {
        let pool = pool().await;
        let (service, switch, _tmp) = service(&pool);
        switch.set_enabled(modules::CHECKIN, false).unwrap();
        service.receive_chat(&chat("1", "!打卡", "2026-11-16T01:00:00Z"), Source::Twitch);
        switch.set_enabled(modules::CHECKIN, true).unwrap();
        service.receive_chat(&chat("2", "!打卡", "2026-11-16T01:00:00Z"), Source::Twitch);
        wait_for_count(&pool, 1).await;
        let id: String = sqlx::query_scalar("SELECT twitch_user_id FROM checkin_viewers")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(id, "2");
    }
}
