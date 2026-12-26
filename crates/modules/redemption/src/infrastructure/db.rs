//! SQLite repository for redemption records. Rows map to the domain here; nothing else sees them.

use std::{collections::HashMap, sync::Arc};

use sqlx::{QueryBuilder, Sqlite, SqliteConnection, SqlitePool, migrate::Migrator};
use toolkit_core::{
    outbox::{Outbox, OutboxEvent},
    presentation::{PlayResult, PlayedKind, RedemptionPlayed},
};
use uuid::Uuid;

use crate::{
    application::{
        ListFilter, RedemptionRepository, RepositoryError, SettleRequest, SortBy, SortOrder,
    },
    domain::{
        Redemption, RedemptionId, Reward, Settlement, Status, TwitchRedemptionId, Viewer,
        settlement,
    },
    infrastructure::{REDEMPTION_RECORDED, RedemptionRecorded},
};
use toolkit_core::time::{self, Timestamp};

/// This module's migrations; the host merges them with the other modules'.
pub static MIGRATOR: Migrator = sqlx::migrate!();

/// How many redemption records there are; the host's backup lists it.
pub async fn record_count(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT COUNT(*) FROM redemption_records")
        .fetch_one(pool)
        .await
}

/// How many redemptions were made from `from` until `until` (still going when `None`); the host's stream summary
/// shows it.
pub async fn count_between(
    pool: &SqlitePool,
    from: Timestamp,
    until: Option<Timestamp>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM redemption_records WHERE redeemed_at >= ?1 AND (?2 IS NULL OR redeemed_at < ?2)",
    )
    .bind(time_text(from))
    .bind(until.map(time_text))
    .fetch_one(pool)
    .await
}

/// One redemption as the chat log and the event feed merge it in.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct RedeemedEntry {
    /// The record's ID, as in `RedemptionRecord.id`.
    pub id: String,
    /// Twitch's redemption ID.
    pub twitch_redemption_id: String,
    pub user_id: String,
    pub user_name: String,
    pub reward_title: String,
    pub reward_cost: u32,
    /// Raw viewer text; empty when the reward takes none.
    pub user_input: String,
    pub redeemed_at: String,
}

/// Redemptions from `from` until `until` (open ends when `None`), oldest first; at most the latest `limit`.
pub async fn redeemed_between(
    pool: &SqlitePool,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
    limit: u32,
) -> Result<Vec<RedeemedEntry>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, twitch_redemption_id, user_id, user_name, reward_title, reward_cost, user_input, redeemed_at FROM \
         (SELECT * FROM redemption_records WHERE (?1 IS NULL OR redeemed_at >= ?1) AND (?2 IS NULL OR redeemed_at < ?2) \
          ORDER BY redeemed_at DESC, id DESC LIMIT ?3) ORDER BY redeemed_at, id",
    )
    .bind(from.map(time_text))
    .bind(until.map(time_text))
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// Records redemptions and publishes `redemption.recorded` in the same transaction as a new record.
pub(crate) struct SqliteRedemptions {
    pool: SqlitePool,
    outbox: Arc<Outbox>,
}

impl SqliteRedemptions {
    pub(crate) fn new(pool: SqlitePool, outbox: Arc<Outbox>) -> Self {
        Self { pool, outbox }
    }
}

/// The `ORDER BY` of the list. Only these fixed texts reach the SQL.
fn order_by(sort: SortBy, order: SortOrder) -> String {
    let dir = match order {
        SortOrder::Asc => "ASC",
        SortOrder::Desc => "DESC",
    };
    let column = match sort {
        SortBy::Time => return format!(" ORDER BY redeemed_at {dir}, id {dir}"),
        SortBy::Viewer => "user_name COLLATE NOCASE",
        SortBy::Reward => "reward_title COLLATE NOCASE",
        SortBy::Cost => "reward_cost",
        SortBy::Status => "status",
    };
    format!(" ORDER BY {column} {dir}, redeemed_at DESC, id DESC")
}

/// One page of records in the filter's order, and how many match in total.
pub(crate) async fn list(
    pool: &SqlitePool,
    filter: &ListFilter,
) -> Result<(Vec<Redemption>, u64), RepositoryError> {
    let mut count = QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM redemption_records");
    push_filter(&mut count, filter);
    let total: i64 = count
        .build_query_scalar()
        .fetch_one(pool)
        .await
        .map_err(storage)?;

    let mut page = QueryBuilder::<Sqlite>::new("SELECT * FROM redemption_records");
    push_filter(&mut page, filter);
    page.push(order_by(filter.sort, filter.order))
        .push(" LIMIT ")
        .push_bind(i64::from(filter.limit))
        .push(" OFFSET ")
        .push_bind(i64::from(filter.offset));
    let rows: Vec<RedemptionRow> = page
        .build_query_as()
        .fetch_all(pool)
        .await
        .map_err(storage)?;
    let items = rows
        .into_iter()
        .map(Redemption::try_from)
        .collect::<Result<_, _>>()?;
    Ok((items, u64::try_from(total).unwrap_or(0)))
}

/// What each of these Twitch redemptions played, by Twitch redemption ID: `None` for a record from before this was
/// tracked, an empty list when nothing played.
pub(crate) async fn played(
    pool: &SqlitePool,
    twitch_ids: &[String],
) -> Result<HashMap<String, Option<Vec<(PlayedKind, PlayResult)>>>, RepositoryError> {
    let mut out = HashMap::new();
    if twitch_ids.is_empty() {
        return Ok(out);
    }
    let mut tracked = QueryBuilder::<Sqlite>::new(
        "SELECT twitch_redemption_id, playback_tracked FROM redemption_records WHERE twitch_redemption_id IN (",
    );
    let mut ids = tracked.separated(", ");
    for id in twitch_ids {
        ids.push_bind(id);
    }
    tracked.push(")");
    let rows: Vec<(String, i64)> = tracked
        .build_query_as()
        .fetch_all(pool)
        .await
        .map_err(storage)?;
    for (id, on) in rows {
        out.insert(id, (on != 0).then(Vec::new));
    }
    let mut shown = QueryBuilder::<Sqlite>::new(
        "SELECT twitch_redemption_id, what, result FROM redemption_playback WHERE twitch_redemption_id IN (",
    );
    let mut ids = shown.separated(", ");
    for id in twitch_ids {
        ids.push_bind(id);
    }
    shown.push(") ORDER BY recorded_at, event_id");
    let rows: Vec<(String, String, String)> = shown
        .build_query_as()
        .fetch_all(pool)
        .await
        .map_err(storage)?;
    for (id, what, result) in rows {
        let parsed = (
            serde_json::from_value(serde_json::Value::String(what)),
            serde_json::from_value(serde_json::Value::String(result)),
        );
        if let (Ok(what), Ok(result)) = parsed
            && let Some(Some(list)) = out.get_mut(&id)
        {
            list.push((what, result));
        }
    }
    Ok(out)
}

/// Keeps what a redemption played; `false` when this outbox event was kept already.
pub(crate) async fn record_played(
    pool: &SqlitePool,
    event_id: &str,
    played: &RedemptionPlayed,
) -> Result<bool, RepositoryError> {
    let text = |v: serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    let result = sqlx::query(
        "INSERT INTO redemption_playback (event_id, twitch_redemption_id, what, result, recorded_at) \
         VALUES (?, ?, ?, ?, ?) ON CONFLICT (event_id) DO NOTHING",
    )
    .bind(event_id)
    .bind(&played.redemption_id)
    .bind(text(serde_json::to_value(played.what).map_err(storage)?))
    .bind(text(serde_json::to_value(played.result).map_err(storage)?))
    .bind(time_text(Timestamp::now()))
    .execute(pool)
    .await
    .map_err(storage)?;
    Ok(result.rows_affected() == 1)
}

/// The record ID of the Twitch redemption `twitch_id`; `None` when it was not recorded.
pub(crate) async fn record_id(
    pool: &SqlitePool,
    twitch_id: &str,
) -> Result<Option<String>, RepositoryError> {
    sqlx::query_scalar("SELECT id FROM redemption_records WHERE twitch_redemption_id = ?")
        .bind(twitch_id)
        .fetch_optional(pool)
        .await
        .map_err(storage)
}

/// Keeps what the Twitch redemption `twitch_id` waits for, once.
pub(crate) async fn expect_settlement(
    db: impl sqlx::SqliteExecutor<'_>,
    twitch_id: &str,
    reward_id: &str,
    parts: u8,
    now: Timestamp,
) -> Result<(), RepositoryError> {
    sqlx::query(
        "INSERT INTO redemption_settlements (twitch_redemption_id, reward_id, expected_parts, arrived_at) \
         VALUES (?, ?, ?, ?) ON CONFLICT (twitch_redemption_id) DO NOTHING",
    )
    .bind(twitch_id)
    .bind(reward_id)
    .bind(i64::from(parts))
    .bind(time_text(now))
    .execute(db)
    .await
    .map_err(storage)?;
    Ok(())
}

/// Gives the record of `twitch_id` the status Twitch says it ended with, while it is still open (a canceled one
/// never comes back): `Redemption::change_status` in SQL, so change both. The record ID when it changed.
async fn close_record(
    tx: &mut SqliteConnection,
    twitch_id: &str,
    status: Status,
) -> Result<Option<String>, RepositoryError> {
    sqlx::query_scalar(
        "UPDATE redemption_records SET status = ?, updated_at = ? \
         WHERE twitch_redemption_id = ? AND status IN ('unfulfilled', 'unknown') RETURNING id",
    )
    .bind(status_text(status))
    .bind(time_text(Timestamp::now()))
    .bind(twitch_id)
    .fetch_optional(tx)
    .await
    .map_err(storage)
}

/// Decides a waiting redemption by the sound and media results kept for it, and marks it decided in the same
/// transaction, so it is sent once. `gave_up`: decide now, parts that never reported did not play. `None` when it
/// is not waiting or its results are not all in.
pub(crate) async fn decide(
    pool: &SqlitePool,
    twitch_id: &str,
    gave_up: bool,
) -> Result<Option<SettleRequest>, RepositoryError> {
    let mut tx = pool.begin().await.map_err(storage)?;
    let waiting: Option<(String, i64)> = sqlx::query_as(
        "SELECT reward_id, expected_parts FROM redemption_settlements \
         WHERE twitch_redemption_id = ? AND state = 'waiting'",
    )
    .bind(twitch_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(storage)?;
    let Some((reward_id, expected)) = waiting else {
        return Ok(None);
    };
    let played: Vec<bool> = sqlx::query_scalar(
        "SELECT result = 'played' FROM redemption_playback \
         WHERE twitch_redemption_id = ? AND what IN ('sound', 'media')",
    )
    .bind(twitch_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(storage)?;
    let Some(decided) = settlement(usize::try_from(expected).unwrap_or(1), &played, gave_up) else {
        return Ok(None);
    };
    let fulfil = decided == Settlement::Fulfill;
    let marked = sqlx::query(
        "UPDATE redemption_settlements SET state = 'decided', decision = ? \
         WHERE twitch_redemption_id = ? AND state = 'waiting'",
    )
    .bind(if fulfil { "fulfill" } else { "refund" })
    .bind(twitch_id)
    .execute(&mut *tx)
    .await
    .map_err(storage)?;
    tx.commit().await.map_err(storage)?;
    // Someone else marked it first: only the one that marks it sends, whatever the pool's connections.
    if marked.rows_affected() == 0 {
        return Ok(None);
    }
    Ok(Some(SettleRequest {
        twitch_redemption_id: twitch_id.to_owned(),
        reward_id,
        fulfil,
    }))
}

/// Redemptions that arrived before `before` and were decided but not sent (the app closed while sending).
pub(crate) async fn decided_before(
    pool: &SqlitePool,
    before: Timestamp,
) -> Result<Vec<SettleRequest>, RepositoryError> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT twitch_redemption_id, reward_id, decision FROM redemption_settlements \
         WHERE state = 'decided' AND arrived_at < ? ORDER BY arrived_at",
    )
    .bind(time_text(before))
    .fetch_all(pool)
    .await
    .map_err(storage)?;
    Ok(rows
        .into_iter()
        .map(
            |(twitch_redemption_id, reward_id, decision)| SettleRequest {
                twitch_redemption_id,
                reward_id,
                fulfil: decision == "fulfill",
            },
        )
        .collect())
}

/// Twitch redemption IDs that arrived before `before` and still wait for results.
pub(crate) async fn waiting_before(
    pool: &SqlitePool,
    before: Timestamp,
) -> Result<Vec<String>, RepositoryError> {
    sqlx::query_scalar(
        "SELECT twitch_redemption_id FROM redemption_settlements \
         WHERE state = 'waiting' AND arrived_at < ? ORDER BY arrived_at",
    )
    .bind(time_text(before))
    .fetch_all(pool)
    .await
    .map_err(storage)
}

/// Ends a decided settlement as `done`, or `failed` with its error code. `ended`: Twitch had it end this way already,
/// which its record takes in the same transaction; the record ID when it changed.
pub(crate) async fn finish_settlement(
    pool: &SqlitePool,
    twitch_id: &str,
    failed: Option<&str>,
    ended: Option<Status>,
) -> Result<Option<String>, RepositoryError> {
    let mut tx = pool.begin().await.map_err(storage)?;
    sqlx::query(
        "UPDATE redemption_settlements SET state = ?, error = ? \
         WHERE twitch_redemption_id = ? AND state = 'decided'",
    )
    .bind(if failed.is_some() { "failed" } else { "done" })
    .bind(failed)
    .bind(twitch_id)
    .execute(&mut *tx)
    .await
    .map_err(storage)?;
    let changed = match ended {
        Some(status) => close_record(&mut tx, twitch_id, status).await?,
        None => None,
    };
    tx.commit().await.map_err(storage)?;
    Ok(changed)
}

/// Why settling each of these Twitch redemptions failed for good, by Twitch redemption ID.
pub(crate) async fn settle_errors(
    pool: &SqlitePool,
    twitch_ids: &[String],
) -> Result<HashMap<String, String>, RepositoryError> {
    if twitch_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut q = QueryBuilder::<Sqlite>::new(
        "SELECT twitch_redemption_id, error FROM redemption_settlements \
         WHERE state = 'failed' AND error IS NOT NULL AND twitch_redemption_id IN (",
    );
    let mut ids = q.separated(", ");
    for id in twitch_ids {
        ids.push_bind(id);
    }
    q.push(")");
    let rows: Vec<(String, String)> = q.build_query_as().fetch_all(pool).await.map_err(storage)?;
    Ok(rows.into_iter().collect())
}

/// `WHERE` for [`ListFilter`]; every value is bound, none is spliced into the SQL.
fn push_filter(q: &mut QueryBuilder<Sqlite>, f: &ListFilter) {
    q.push(" WHERE 1 = 1");
    if let Some(from) = f.from {
        q.push(" AND redeemed_at >= ").push_bind(time_text(from));
    }
    if let Some(to) = f.to {
        q.push(" AND redeemed_at < ").push_bind(time_text(to));
    }
    if let Some(viewer) = &f.viewer {
        let pattern = like_pattern(viewer);
        q.push(" AND (user_login LIKE ")
            .push_bind(pattern.clone())
            .push(" ESCAPE '!' OR user_name LIKE ")
            .push_bind(pattern)
            .push(" ESCAPE '!')");
    }
    if let Some(reward) = &f.reward {
        q.push(" AND reward_title LIKE ")
            .push_bind(like_pattern(reward))
            .push(" ESCAPE '!'");
    }
    if let Some(status) = f.status {
        q.push(" AND status = ").push_bind(status_text(status));
    }
    match &f.rewards {
        None => {}
        Some(ids) if ids.is_empty() => {
            q.push(" AND 0 = 1");
        }
        Some(ids) => {
            q.push(" AND reward_id IN (");
            let mut list = q.separated(", ");
            for id in ids {
                list.push_bind(id.clone());
            }
            q.push(")");
        }
    }
}

/// Matches `text` anywhere; `%`, `_` and `!` (the escape character) in it are literal. SQLite's LIKE ignores ASCII case only.
fn like_pattern(text: &str) -> String {
    let escaped = text
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_");
    format!("%{escaped}%")
}

fn recorded(r: &Redemption) -> OutboxEvent {
    let payload = RedemptionRecorded {
        redemption_id: r.id.0.to_string(),
        twitch_redemption_id: r.twitch_id.0.clone(),
        user_id: r.viewer.id.clone(),
        user_login: r.viewer.login.clone(),
        user_name: r.viewer.name.clone(),
        reward_id: r.reward.id.clone(),
        reward_title: r.reward.title.clone(),
    };
    OutboxEvent {
        id: Uuid::now_v7().to_string(),
        event_type: REDEMPTION_RECORDED.into(),
        payload: serde_json::to_value(payload).expect("serializable"),
        occurred_at: r.redeemed_at,
    }
}

#[derive(sqlx::FromRow)]
struct RedemptionRow {
    id: String,
    twitch_redemption_id: String,
    user_id: String,
    user_login: String,
    user_name: String,
    reward_id: String,
    reward_title: String,
    reward_cost: i64,
    user_input: String,
    status: String,
    redeemed_at: String,
    updated_at: String,
}

fn storage(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError(e.to_string())
}

/// Fixed width, so text order is time order.
fn time_text(t: Timestamp) -> String {
    time::micros(t)
}

fn parse_time(s: &str) -> Result<Timestamp, RepositoryError> {
    s.parse::<Timestamp>().map_err(storage)
}

fn status_text(s: Status) -> &'static str {
    match s {
        Status::Unfulfilled => "unfulfilled",
        Status::Fulfilled => "fulfilled",
        Status::Canceled => "canceled",
        Status::Unknown => "unknown",
    }
}

fn parse_status(s: &str) -> Result<Status, RepositoryError> {
    Ok(match s {
        "unfulfilled" => Status::Unfulfilled,
        "fulfilled" => Status::Fulfilled,
        "canceled" => Status::Canceled,
        "unknown" => Status::Unknown,
        other => return Err(storage(format!("unknown status {other:?}"))),
    })
}

impl TryFrom<RedemptionRow> for Redemption {
    type Error = RepositoryError;

    fn try_from(row: RedemptionRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: RedemptionId(Uuid::parse_str(&row.id).map_err(storage)?),
            twitch_id: TwitchRedemptionId(row.twitch_redemption_id),
            viewer: Viewer {
                id: row.user_id,
                login: row.user_login,
                name: row.user_name,
            },
            reward: Reward {
                id: row.reward_id,
                title: row.reward_title,
                cost: u32::try_from(row.reward_cost).map_err(storage)?,
            },
            user_input: row.user_input,
            status: parse_status(&row.status)?,
            redeemed_at: parse_time(&row.redeemed_at)?,
            updated_at: parse_time(&row.updated_at)?,
        })
    }
}

impl RedemptionRepository for SqliteRedemptions {
    async fn insert(&self, r: &Redemption, parts: u8) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let result = sqlx::query(
            "INSERT INTO redemption_records (id, twitch_redemption_id, user_id, user_login, user_name, reward_id, \
             reward_title, reward_cost, user_input, status, redeemed_at, updated_at, playback_tracked) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1) ON CONFLICT (twitch_redemption_id) DO NOTHING",
        )
        .bind(r.id.0.to_string())
        .bind(&r.twitch_id.0)
        .bind(&r.viewer.id)
        .bind(&r.viewer.login)
        .bind(&r.viewer.name)
        .bind(&r.reward.id)
        .bind(&r.reward.title)
        .bind(i64::from(r.reward.cost))
        .bind(&r.user_input)
        .bind(status_text(r.status))
        .bind(time_text(r.redeemed_at))
        .bind(time_text(r.updated_at))
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        let created = result.rows_affected() == 1;
        if created {
            self.outbox
                .publish(&mut tx, &recorded(r))
                .await
                .map_err(storage)?;
            if parts > 0 {
                expect_settlement(
                    &mut *tx,
                    &r.twitch_id.0,
                    &r.reward.id,
                    parts,
                    Timestamp::now(),
                )
                .await?;
            }
        }
        tx.commit().await.map_err(storage)?;
        if created {
            self.outbox.wake();
        }
        Ok(created)
    }

    async fn find_by_twitch_id(
        &self,
        id: &TwitchRedemptionId,
    ) -> Result<Option<Redemption>, RepositoryError> {
        sqlx::query_as::<_, RedemptionRow>(
            "SELECT * FROM redemption_records WHERE twitch_redemption_id = ?",
        )
        .bind(&id.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?
        .map(Redemption::try_from)
        .transpose()
    }

    async fn save_status(&self, r: &Redemption) -> Result<(), RepositoryError> {
        sqlx::query("UPDATE redemption_records SET status = ?, updated_at = ? WHERE id = ?")
            .bind(status_text(r.status))
            .bind(time_text(r.updated_at))
            .bind(r.id.0.to_string())
            .execute(&self.pool)
            .await
            .map_err(storage)?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests;
