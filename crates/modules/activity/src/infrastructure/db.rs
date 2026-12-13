//! Activity records in SQLite (`activity_events`).

use std::sync::Arc;

use sqlx::{SqlitePool, migrate::Migrator};
use toolkit_core::records::RecordTable;

use crate::{
    application::{ActivityRepository, RepositoryError},
    domain::Record,
};
use toolkit_core::time::{self, Timestamp};

pub static MIGRATOR: Migrator = sqlx::migrate!();

/// Other modules' record tables that share the retention (e.g. chat).
pub type OtherRecords = Vec<Arc<dyn RecordTable>>;

/// How many records one clean-up statement deletes at most; the connection is free for other writes in between.
const BATCH: u32 = 5000;

pub(crate) struct SqliteActivity {
    pool: SqlitePool,
    others: OtherRecords,
}

impl SqliteActivity {
    pub(crate) fn new(pool: SqlitePool, others: OtherRecords) -> Self {
        Self { pool, others }
    }

    /// One batch from this module's table, or once it has none left, from the first other table that still has some.
    async fn delete_batch(&self, cutoff: &str) -> Result<u64, sqlx::Error> {
        let mut conn = self.pool.acquire().await?;
        let deleted = sqlx::query(
            "DELETE FROM activity_events WHERE rowid IN (SELECT rowid FROM activity_events WHERE occurred_at < ? LIMIT ?)",
        )
        .bind(cutoff)
        .bind(BATCH)
        .execute(&mut *conn)
        .await?
        .rows_affected();
        if deleted > 0 {
            return Ok(deleted);
        }
        for table in &self.others {
            match table.delete_before(&mut conn, cutoff, BATCH).await? {
                0 => {}
                n => return Ok(n),
            }
        }
        Ok(0)
    }
}

fn storage(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError(e.to_string())
}

/// Fixed width, so text order is time order.
fn time_text(t: Timestamp) -> String {
    time::micros(t)
}

/// What happened in one stream session, as the host's stream summary shows it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SessionCounts {
    pub follows: u32,
    /// New subs and resubs, each sub a gift hands out included (the gift itself is not counted again).
    pub subs: u32,
    pub bits: u32,
    pub raids: u32,
    /// The events that play an alert: follows, subs and resubs, gifts (not each sub a gift hands out, which rides on
    /// the gift's alert), cheers and raids. Each counts whether or not a rule skipped its alert.
    pub alerts: u32,
}

/// One stored follow, sub, resub, gift, cheer or raid, as the chat log and the event feed merge it in.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ActivityEntry {
    /// The alert's ID (Twitch's message ID), as the alerts module knows it.
    pub alert_id: String,
    /// Twitch's user ID; `None` for an anonymous gift or cheer.
    pub user_id: Option<String>,
    /// `follow`, `subscribe`, `resubscribe`, `gift`, `cheer` or `raid`.
    pub kind: String,
    /// `None` for an anonymous gift or cheer.
    pub user_name: Option<String>,
    pub tier: Option<u8>,
    pub months: Option<u32>,
    pub count: Option<u32>,
    pub bits: Option<u32>,
    pub viewers: Option<u32>,
    /// A sub handed out by a gift (the gift itself is its own entry).
    pub gifted: bool,
    pub message: Option<String>,
    pub occurred_at: String,
}

/// What happened from `from` until `until` (open ends when `None`), oldest first; at most the latest `limit`. The subs a
/// gift hands out are left out (the gift stands for them), so a big gift never pushes the rest past the limit.
pub async fn activity_between(
    pool: &SqlitePool,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
    limit: u32,
) -> Result<Vec<ActivityEntry>, sqlx::Error> {
    sqlx::query_as(
        "SELECT twitch_message_id AS alert_id, user_id, kind, user_name, tier, months, count, bits, viewers, gifted, \
         message, occurred_at FROM \
         (SELECT * FROM activity_events WHERE gifted = 0 AND (?1 IS NULL OR occurred_at >= ?1) \
          AND (?2 IS NULL OR occurred_at < ?2) ORDER BY occurred_at DESC, id DESC LIMIT ?3) ORDER BY occurred_at, id",
    )
    .bind(from.map(time_text))
    .bind(until.map(time_text))
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// What a leaderboard ranks from the activity records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ranking {
    /// Bits cheered.
    Bits,
    /// Subs gifted (the gifts, not the subs they hand out).
    Gifts,
}

/// The top `limit` viewers from `from` until `until` (open ends when `None`), most first: name and amount. Logins in
/// `exclude` (lowercase), the Twitch users `exclude_ids` under any login they ever had, and anonymous gifts or cheers
/// are left out; simulated events are never stored. A viewer goes by the login and name of their latest entry counted, so
/// a rename shows.
pub async fn ranking(
    pool: &SqlitePool,
    by: Ranking,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
    exclude: &[&str],
    exclude_ids: &[String],
    limit: u32,
) -> Result<Vec<(String, u64)>, sqlx::Error> {
    // Static queries: one per ranking.
    let sql = match by {
        Ranking::Bits => {
            "WITH ranked AS (SELECT user_id, user_login, user_name, bits AS amount, occurred_at, \
             ROW_NUMBER() OVER (PARTITION BY user_id ORDER BY occurred_at DESC, id DESC) AS latest \
             FROM activity_events WHERE kind = 'cheer' AND user_id IS NOT NULL \
             AND (?1 IS NULL OR occurred_at >= ?1) AND (?2 IS NULL OR occurred_at < ?2) \
             AND user_id NOT IN (SELECT value FROM json_each(?3))) \
             SELECT LOWER(COALESCE(MAX(CASE WHEN latest = 1 THEN user_login END), '')), \
             COALESCE(MAX(CASE WHEN latest = 1 THEN user_name END), ''), SUM(COALESCE(amount, 0)) AS total \
             FROM ranked GROUP BY user_id ORDER BY total DESC, MIN(occurred_at)"
        }
        Ranking::Gifts => {
            "WITH ranked AS (SELECT user_id, user_login, user_name, count AS amount, occurred_at, \
             ROW_NUMBER() OVER (PARTITION BY user_id ORDER BY occurred_at DESC, id DESC) AS latest \
             FROM activity_events WHERE kind = 'gift' AND user_id IS NOT NULL \
             AND (?1 IS NULL OR occurred_at >= ?1) AND (?2 IS NULL OR occurred_at < ?2) \
             AND user_id NOT IN (SELECT value FROM json_each(?3))) \
             SELECT LOWER(COALESCE(MAX(CASE WHEN latest = 1 THEN user_login END), '')), \
             COALESCE(MAX(CASE WHEN latest = 1 THEN user_name END), ''), SUM(COALESCE(amount, 0)) AS total \
             FROM ranked GROUP BY user_id ORDER BY total DESC, MIN(occurred_at)"
        }
    };
    let rows: Vec<(String, String, i64)> = sqlx::query_as(sql)
        .bind(from.map(time_text))
        .bind(until.map(time_text))
        .bind(serde_json::json!(exclude_ids).to_string())
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .filter(|(login, _, total)| *total > 0 && !exclude.contains(&login.as_str()))
        .take(limit as usize)
        .map(|(_, name, total)| (name, u64::try_from(total).unwrap_or(0)))
        .collect())
}

/// What `session_id`'s stats count, one entry each, oldest first: follows, subs and resubs (each sub a gift hands
/// out included; the gift itself is left out, as the stats do), cheers and raids.
pub async fn session_entries(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<Vec<ActivityEntry>, sqlx::Error> {
    sqlx::query_as(
        "SELECT twitch_message_id AS alert_id, user_id, kind, user_name, tier, months, count, bits, viewers, gifted, \
         message, occurred_at FROM activity_events WHERE session_id = ? AND kind <> 'gift' ORDER BY occurred_at, id",
    )
    .bind(session_id)
    .fetch_all(pool)
    .await
}

/// Who supported `session_id`, one entry each, oldest first: follows, subs and resubs, gifts (not the subs they hand
/// out), cheers and raids. Simulated events are never stored.
pub async fn session_supporters(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<Vec<ActivityEntry>, sqlx::Error> {
    sqlx::query_as(
        "SELECT twitch_message_id AS alert_id, user_id, kind, user_name, tier, months, count, bits, viewers, gifted, \
         message, occurred_at FROM activity_events WHERE session_id = ? AND NOT gifted ORDER BY occurred_at, id",
    )
    .bind(session_id)
    .fetch_all(pool)
    .await
}

/// A channel that raided in a session. `user_name` is Twitch text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raider {
    pub user_id: String,
    pub user_login: String,
    pub user_name: String,
    /// Every raid of the session added up.
    pub viewers: u32,
}

/// The channels that raided in `session_id`, one each (by user ID, with the latest login and name), latest raid
/// first. Simulated events are never stored, so never here; rows without a user ID or login are skipped.
pub async fn session_raiders(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<Vec<Raider>, sqlx::Error> {
    let rows: Vec<(String, String, Option<String>, Option<u32>)> = sqlx::query_as(
        "SELECT user_id, user_login, user_name, viewers FROM activity_events          WHERE session_id = ? AND kind = 'raid' AND user_id IS NOT NULL AND user_login IS NOT NULL          ORDER BY occurred_at, id",
    )
    .bind(session_id)
    .fetch_all(pool)
    .await?;
    let mut raiders: Vec<Raider> = Vec::new();
    for (user_id, user_login, user_name, viewers) in rows {
        let viewers = viewers.unwrap_or(0);
        let user_name = user_name
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| user_login.clone());
        let total = match raiders.iter().position(|r| r.user_id == user_id) {
            Some(i) => raiders.remove(i).viewers.saturating_add(viewers),
            None => viewers,
        };
        // The latest raid goes to the front, with that raid's login and name.
        raiders.insert(
            0,
            Raider {
                user_id,
                user_login,
                user_name,
                viewers: total,
            },
        );
    }
    Ok(raiders)
}

/// Counts what is stored for `session_id` (simulated events never are).
pub async fn session_counts(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<SessionCounts, sqlx::Error> {
    let (follows, subs, bits, raids, alerts): (u32, u32, u32, u32, u32) = sqlx::query_as(
        "SELECT COALESCE(SUM(kind = 'follow'), 0), \
         COALESCE(SUM(kind IN ('subscribe', 'resubscribe')), 0), \
         COALESCE(SUM(CASE WHEN kind = 'cheer' THEN bits END), 0), \
         COALESCE(SUM(kind = 'raid'), 0), \
         COALESCE(SUM(kind IN ('follow', 'resubscribe', 'gift', 'cheer', 'raid') \
                      OR (kind = 'subscribe' AND NOT gifted)), 0) \
         FROM activity_events WHERE session_id = ?",
    )
    .bind(session_id)
    .fetch_one(pool)
    .await?;
    Ok(SessionCounts {
        follows,
        subs,
        bits,
        raids,
        alerts,
    })
}

impl ActivityRepository for SqliteActivity {
    async fn insert(&self, r: &Record) -> Result<bool, RepositoryError> {
        let result = sqlx::query(
            "INSERT INTO activity_events (id, twitch_message_id, kind, user_id, user_login, user_name, tier, \
             months, count, bits, viewers, gifted, message, session_id, occurred_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (twitch_message_id) DO NOTHING",
        )
        .bind(uuid::Uuid::now_v7().to_string())
        .bind(&r.twitch_message_id)
        .bind(r.kind)
        .bind(&r.user_id)
        .bind(&r.user_login)
        .bind(&r.user_name)
        .bind(r.tier)
        .bind(r.months)
        .bind(r.count)
        .bind(r.bits)
        .bind(r.viewers)
        .bind(r.gifted)
        .bind(&r.message)
        .bind(&r.session_id)
        .bind(time_text(r.occurred_at))
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(result.rows_affected() == 1)
    }

    async fn delete_batch_before(&self, cutoff: Timestamp) -> Result<u64, RepositoryError> {
        self.delete_batch(&time_text(cutoff)).await.map_err(storage)
    }

    async fn count_before(&self, cutoff: Timestamp) -> Result<u64, RepositoryError> {
        let cutoff = time_text(cutoff);
        let mut conn = self.pool.acquire().await.map_err(storage)?;
        let n: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM activity_events WHERE occurred_at < ?")
                .bind(&cutoff)
                .fetch_one(&mut *conn)
                .await
                .map_err(storage)?;
        let mut count: u64 = n.try_into().unwrap_or(0);
        for table in &self.others {
            count += table
                .count_before(&mut conn, &cutoff)
                .await
                .map_err(storage)?;
        }
        Ok(count)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sqlx::{SqliteConnection, sqlite::SqlitePoolOptions};

    pub(crate) async fn pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        pool
    }

    #[tokio::test]
    async fn session_counts_add_up_one_session_only() {
        let pool = pool().await;
        assert_eq!(
            session_counts(&pool, "s1").await.unwrap(),
            SessionCounts::default()
        );
        let rows: [(&str, Option<u32>, i64, &str); 8] = [
            ("follow", None, 0, "s1"),
            ("follow", None, 0, "s1"),
            ("subscribe", None, 0, "s1"),
            ("resubscribe", None, 0, "s1"),
            ("gift", None, 0, "s1"),
            ("subscribe", None, 1, "s1"),
            ("cheer", Some(150), 0, "s1"),
            ("raid", None, 0, "s2"),
        ];
        for (i, (kind, bits, gifted, session)) in rows.into_iter().enumerate() {
            sqlx::query(
                "INSERT INTO activity_events (id, twitch_message_id, kind, bits, gifted, session_id, occurred_at) \
                 VALUES (?, ?, ?, ?, ?, ?, '2026-11-19T10:00:00.000000Z')",
            )
            .bind(i.to_string())
            .bind(format!("m{i}"))
            .bind(kind)
            .bind(bits)
            .bind(gifted)
            .bind(session)
            .execute(&pool)
            .await
            .unwrap();
        }
        assert_eq!(
            session_counts(&pool, "s1").await.unwrap(),
            SessionCounts {
                follows: 2,
                subs: 3,
                bits: 150,
                raids: 0,
                // 2 follows, the sub, the resub, the gift and the cheer; the gifted sub rides on the gift.
                alerts: 6,
            }
        );
        assert_eq!(session_counts(&pool, "s2").await.unwrap().raids, 1);
        assert_eq!(session_counts(&pool, "s2").await.unwrap().alerts, 1);
    }

    #[tokio::test]
    async fn session_raiders_are_one_each_latest_first_with_the_viewers_added_up() {
        let pool = pool().await;
        // (user ID, login, name, viewers, session, time); the same channel raids twice under a new name.
        type Raid<'a> = (
            Option<&'a str>,
            Option<&'a str>,
            Option<&'a str>,
            Option<u32>,
            &'a str,
            &'a str,
        );
        let rows: [Raid; 6] = [
            (
                Some("1"),
                Some("nightowl"),
                Some("夜貓"),
                Some(12),
                "s1",
                "10:00",
            ),
            (Some("2"), Some("pianocat"), None, Some(3), "s1", "10:05"),
            (
                Some("1"),
                Some("nightowl_tw"),
                Some("夜貓TW"),
                Some(8),
                "s1",
                "10:10",
            ),
            (None, Some("ghost"), Some("Ghost"), Some(1), "s1", "10:15"),
            (Some("4"), None, Some("NoLogin"), Some(1), "s1", "10:20"),
            (
                Some("5"),
                Some("other"),
                Some("Other"),
                Some(1),
                "s2",
                "10:25",
            ),
        ];
        for (i, (id, login, name, viewers, session, at)) in rows.into_iter().enumerate() {
            sqlx::query(
                "INSERT INTO activity_events (id, twitch_message_id, kind, user_id, user_login, user_name, viewers,                  gifted, session_id, occurred_at) VALUES (?, ?, 'raid', ?, ?, ?, ?, 0, ?, ?)",
            )
            .bind(i.to_string())
            .bind(format!("m{i}"))
            .bind(id)
            .bind(login)
            .bind(name)
            .bind(viewers)
            .bind(session)
            .bind(format!("2026-12-01T{at}:00.000000Z"))
            .execute(&pool)
            .await
            .unwrap();
        }
        let raider = |id: &str, login: &str, name: &str, viewers| Raider {
            user_id: id.into(),
            user_login: login.into(),
            user_name: name.into(),
            viewers,
        };
        assert_eq!(
            session_raiders(&pool, "s1").await.unwrap(),
            vec![
                raider("1", "nightowl_tw", "夜貓TW", 20),
                raider("2", "pianocat", "pianocat", 3),
            ]
        );
        assert_eq!(session_raiders(&pool, "s3").await.unwrap(), vec![]);
    }

    #[tokio::test]
    async fn the_session_index_keeps_old_records_and_the_session_summary() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        // A database from before the index.
        Migrator::with_migrations(MIGRATOR.iter().take(1).cloned().collect())
            .run(&pool)
            .await
            .unwrap();
        for (i, (kind, session)) in [("follow", "s1"), ("raid", "s2"), ("cheer", "s1")]
            .into_iter()
            .enumerate()
        {
            sqlx::query(
                "INSERT INTO activity_events (id, twitch_message_id, kind, bits, session_id, occurred_at) \
                 VALUES (?, ?, ?, 100, ?, ?)",
            )
            .bind(i.to_string())
            .bind(format!("m{i}"))
            .bind(kind)
            .bind(session)
            .bind(format!("2026-11-19T10:0{i}:00.000000Z"))
            .execute(&pool)
            .await
            .unwrap();
        }
        let before = (
            session_entries(&pool, "s1").await.unwrap(),
            session_counts(&pool, "s1").await.unwrap(),
        );
        MIGRATOR.run(&pool).await.unwrap();
        assert_eq!(
            (
                session_entries(&pool, "s1").await.unwrap(),
                session_counts(&pool, "s1").await.unwrap()
            ),
            before
        );
        assert_eq!(before.0.len(), 2);
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
            "EXPLAIN QUERY PLAN SELECT COUNT(*) FROM activity_events WHERE session_id = 's1'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(
            plan.iter()
                .any(|(.., step)| step.contains("activity_events_session")),
            "{plan:?}"
        );
    }

    #[tokio::test]
    async fn a_big_gift_never_pushes_older_activity_past_the_limit() {
        let pool = pool().await;
        // A follow, then a gift of 50 and the 50 subs it hands out.
        sqlx::query(
            "WITH RECURSIVE i(n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM i WHERE n < 51) \
             INSERT INTO activity_events (id, twitch_message_id, kind, count, gifted, occurred_at) \
             SELECT n, 'm' || n, CASE n WHEN 0 THEN 'follow' WHEN 1 THEN 'gift' ELSE 'subscribe' END, \
             CASE n WHEN 1 THEN 50 END, n > 1, strftime('%Y-%m-%dT%H:%M:%S.000000Z', '2026-11-19', '+' || n || ' seconds') \
             FROM i",
        )
        .execute(&pool)
        .await
        .unwrap();
        let kinds: Vec<String> = activity_between(&pool, None, None, 50)
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.kind)
            .collect();
        assert_eq!(kinds, ["follow", "gift"]);
    }

    #[tokio::test]
    async fn activity_from_the_same_instant_keeps_the_order_it_arrived_in() {
        let pool = pool().await;
        // UUIDv7 IDs grow in insert order; the kinds tell the rows apart.
        for (id, kind) in [("01", "raid"), ("02", "follow"), ("03", "cheer")] {
            sqlx::query(
                "INSERT INTO activity_events (id, twitch_message_id, kind, session_id, occurred_at) \
                 VALUES (?, ?, ?, 's1', '2026-11-19T10:00:00.000000Z')",
            )
            .bind(id)
            .bind(format!("m{id}"))
            .bind(kind)
            .execute(&pool)
            .await
            .unwrap();
        }
        let kinds =
            |entries: Vec<ActivityEntry>| entries.into_iter().map(|e| e.kind).collect::<Vec<_>>();
        assert_eq!(
            kinds(activity_between(&pool, None, None, 10).await.unwrap()),
            ["raid", "follow", "cheer"]
        );
        assert_eq!(
            kinds(activity_between(&pool, None, None, 2).await.unwrap()),
            ["follow", "cheer"]
        );
        assert_eq!(
            kinds(session_entries(&pool, "s1").await.unwrap()),
            ["raid", "follow", "cheer"]
        );
    }

    /// Another module's table, as a test stand-in.
    struct Other;

    impl RecordTable for Other {
        fn delete_before<'c>(
            &'c self,
            conn: &'c mut SqliteConnection,
            cutoff: &'c str,
            limit: u32,
        ) -> toolkit_core::records::RecordFuture<'c> {
            Box::pin(async move {
                Ok(sqlx::query(
                    "DELETE FROM other WHERE rowid IN (SELECT rowid FROM other WHERE at < ? LIMIT ?)",
                )
                .bind(cutoff)
                .bind(limit)
                .execute(conn)
                .await?
                .rows_affected())
            })
        }

        fn count_before<'c>(
            &'c self,
            conn: &'c mut SqliteConnection,
            cutoff: &'c str,
        ) -> toolkit_core::records::RecordFuture<'c> {
            Box::pin(async move {
                let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM other WHERE at < ?")
                    .bind(cutoff)
                    .fetch_one(conn)
                    .await?;
                Ok(n as u64)
            })
        }
    }

    #[tokio::test]
    async fn the_retention_deletes_in_batches_from_this_and_other_modules_tables() {
        let pool = pool().await;
        sqlx::query("CREATE TABLE other (at TEXT NOT NULL)")
            .execute(&pool)
            .await
            .unwrap();
        for at in [
            "2026-11-01T00:00:00.000000Z",
            "2026-11-02T00:00:00.000000Z",
            "2026-11-19T00:00:00.000000Z",
        ] {
            sqlx::query("INSERT INTO other (at) VALUES (?)")
                .bind(at)
                .execute(&pool)
                .await
                .unwrap();
        }
        // A batch and two more before the cutoff, one after it.
        sqlx::query(
            "WITH RECURSIVE i(n) AS (SELECT 0 UNION ALL SELECT n + 1 FROM i WHERE n < ?1 + 2)              INSERT INTO activity_events (id, twitch_message_id, kind, occurred_at)              SELECT n, 'm' || n, 'follow', CASE WHEN n < ?1 + 2 THEN '2026-11-01T00:00:00.000000Z'              ELSE '2026-11-19T00:00:00.000000Z' END FROM i",
        )
        .bind(BATCH)
        .execute(&pool)
        .await
        .unwrap();
        let repo = SqliteActivity::new(pool.clone(), vec![Arc::new(Other)]);
        let cutoff = "2026-11-10T00:00:00Z".parse::<Timestamp>().unwrap();
        assert_eq!(
            repo.count_before(cutoff).await.unwrap(),
            u64::from(BATCH) + 4
        );
        let mut batches = Vec::new();
        loop {
            match repo.delete_batch_before(cutoff).await.unwrap() {
                0 => break,
                n => batches.push(n),
            }
        }
        assert_eq!(
            batches,
            [u64::from(BATCH), 2, 2],
            "this table first, then the others"
        );
        assert_eq!(repo.count_before(cutoff).await.unwrap(), 0);
        let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM activity_events")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 1);
    }

    #[tokio::test]
    async fn a_retention_that_fails_to_save_deletes_nothing_anywhere() {
        let pool = pool().await;
        sqlx::query("CREATE TABLE other (at TEXT NOT NULL)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO other (at) VALUES ('2026-11-01T00:00:00.000000Z')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO activity_events (id, twitch_message_id, kind, occurred_at)              VALUES ('1', 'm1', 'follow', '2026-11-01T00:00:00.000000Z')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let repo = SqliteActivity::new(pool.clone(), vec![Arc::new(Other)]);
        // settings.json cannot be written: a folder in its place.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(dir.join("settings.json")).unwrap();
        let set = crate::application::set_retention(
            &repo,
            &dir,
            toolkit_core::settings::RecordRetention::Days(1),
        )
        .await;
        assert!(
            matches!(set, Err(crate::application::SetError::SaveFailed)),
            "{set:?}"
        );
        let cutoff = Timestamp::now();
        assert_eq!(repo.count_before(cutoff).await.unwrap(), 2);
    }

    /// Makes every insert into the activity table fail until `DROP TRIGGER failing`.
    async fn fail_writes(pool: &SqlitePool) {
        sqlx::query(
            "CREATE TRIGGER failing BEFORE INSERT ON activity_events \
             BEGIN SELECT RAISE(ABORT, 'database is locked'); END",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    async fn stored(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM activity_events")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// The service and the folder it keeps its settings in, which lives as long as the test holds it.
    fn service(pool: &SqlitePool) -> (crate::application::ActivityService, tempfile::TempDir) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        // Records are kept forever, so the clean-up on start never takes the only connection from the test.
        toolkit_core::settings::update(&dir, |s| {
            s.record_retention = Some(toolkit_core::settings::RecordRetention::Forever)
        })
        .unwrap();
        let ask: crate::application::SessionAsk = Arc::new(|| Box::pin(async { None }));
        let service = crate::application::ActivityService::start(
            SqliteActivity::new(pool.clone(), Vec::new()),
            dir,
            ask,
        );
        (service, tmp)
    }

    fn follow() -> toolkit_core::events::Alert {
        toolkit_core::events::Alert {
            id: "m1".into(),
            user_id: Some("7".into()),
            user_login: Some("kai".into()),
            user_name: Some("Kai".into()),
            kind: toolkit_core::events::AlertKind::Follow,
            occurred_at: "2026-11-19T10:00:00Z".into(),
        }
    }

    #[tokio::test]
    async fn a_failed_write_is_retried_and_stored_once() {
        let pool = pool().await;
        fail_writes(&pool).await;
        let (service, _tmp) = service(&pool);
        service.receive(follow(), toolkit_core::events::Source::Twitch);
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        assert_eq!(stored(&pool).await, 0, "the first try failed");
        sqlx::query("DROP TRIGGER failing")
            .execute(&pool)
            .await
            .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while stored(&pool).await == 0 {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(stored(&pool).await, 1);
        assert_eq!(service.failed_writes(), 0);
    }

    #[tokio::test]
    async fn a_write_still_failing_after_the_retries_is_counted() {
        let pool = pool().await;
        fail_writes(&pool).await;
        // Paused once the pool is open (opening it would time out): skips the retry delays, while the database still
        // works in real time.
        tokio::time::pause();
        let (service, _tmp) = service(&pool);
        service.receive(follow(), toolkit_core::events::Source::Twitch);
        service.receive(
            toolkit_core::events::Alert {
                id: "m2".into(),
                ..follow()
            },
            toolkit_core::events::Source::Twitch,
        );
        let real = std::time::Instant::now();
        while service.failed_writes() < 2 && real.elapsed() < std::time::Duration::from_secs(5) {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(service.failed_writes(), 2);
        // Real time again: the connection may still be on its way back to the pool, and a paused clock would jump to
        // the acquire timeout while waiting for it.
        tokio::time::resume();
        assert_eq!(stored(&pool).await, 0);
    }

    #[tokio::test]
    async fn rankings_go_by_the_latest_login_and_name_in_the_time_asked() {
        let pool = pool().await;
        // u1: an older name that sorts last, then two in the same instant (the later stored wins), then one after the
        // time asked; u2 gave more.
        let rows = [
            ("01", "u1", "zoe", "Zoe", 100, "2026-11-19T10:00:00.000000Z"),
            ("02", "u1", "amy", "Amy", 50, "2026-11-19T10:05:00.000000Z"),
            ("03", "u1", "ann", "Ann", 10, "2026-11-19T10:05:00.000000Z"),
            ("04", "u1", "bea", "Bea", 999, "2026-11-19T11:00:00.000000Z"),
            ("05", "u2", "kai", "Kai", 500, "2026-11-19T10:01:00.000000Z"),
        ];
        for (id, user, login, name, amount, at) in rows {
            for (kind, bits, count) in [("cheer", Some(amount), None), ("gift", None, Some(amount))]
            {
                sqlx::query(
                    "INSERT INTO activity_events (id, twitch_message_id, kind, user_id, user_login, user_name, bits, \
                     count, occurred_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(format!("{id}{kind}"))
                .bind(format!("m{id}{kind}"))
                .bind(kind)
                .bind(user)
                .bind(login)
                .bind(name)
                .bind(bits)
                .bind(count)
                .bind(at)
                .execute(&pool)
                .await
                .unwrap();
            }
        }
        let at = |t: &str| t.parse::<Timestamp>().unwrap();
        let (from, until) = (
            Some(at("2026-11-19T09:00:00Z")),
            Some(at("2026-11-19T10:30:00Z")),
        );
        for by in [Ranking::Bits, Ranking::Gifts] {
            assert_eq!(
                ranking(&pool, by, from, until, &[], &[], 10).await.unwrap(),
                [("Kai".to_owned(), 500), ("Ann".to_owned(), 160)],
                "{by:?}"
            );
            assert_eq!(
                ranking(&pool, by, from, until, &["ann"], &[], 10)
                    .await
                    .unwrap(),
                [("Kai".to_owned(), 500)],
                "{by:?}"
            );
            // The user ID leaves out every login it went by, the ones before a rename too.
            assert_eq!(
                ranking(&pool, by, None, None, &[], &["u1".to_owned()], 10)
                    .await
                    .unwrap(),
                [("Kai".to_owned(), 500)],
                "{by:?}"
            );
        }
    }
}
