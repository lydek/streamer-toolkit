//! Started raids in SQLite (`raids_started`).

use std::collections::HashSet;

use sqlx::{SqlitePool, migrate::Migrator};
use toolkit_core::time::{self, Timestamp};

use crate::domain::cutoff;

pub static MIGRATOR: Migrator = sqlx::migrate!();

/// Notes a raid the broadcaster started to channel `target_id` at `at`.
pub async fn record_raid(
    pool: &SqlitePool,
    target_id: &str,
    at: Timestamp,
) -> Result<(), sqlx::Error> {
    // Fixed-width text, so text order is time order.
    sqlx::query("INSERT INTO raids_started (target_id, started_at) VALUES (?, ?)")
        .bind(target_id)
        .bind(time::micros(at))
        .execute(pool)
        .await
        .map(|_| ())
}

/// Forgets the latest raid started at or after `since` (the one just canceled); none is fine.
// shortcut: Twitch's cancel does not say which raid it canceled, so a raid started elsewhere (Twitch's own page) and
// canceled here forgets the latest one noted within `since`; match the target if Twitch ever reports it.
pub async fn forget_latest_raid(pool: &SqlitePool, since: Timestamp) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM raids_started WHERE id =          (SELECT id FROM raids_started WHERE started_at >= ? ORDER BY started_at DESC, id DESC LIMIT 1)",
    )
    .bind(time::micros(since))
    .execute(pool)
    .await
    .map(|_| ())
}

/// The channels raided within `days` before `now`; none for 0 days.
pub async fn raided_within(
    pool: &SqlitePool,
    days: u16,
    now: Timestamp,
) -> Result<HashSet<String>, sqlx::Error> {
    let Some(since) = cutoff(now, days) else {
        return Ok(HashSet::new());
    };
    let ids: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT target_id FROM raids_started WHERE started_at >= ?")
            .bind(time::micros(since))
            .fetch_all(pool)
            .await?;
    Ok(ids.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    #[tokio::test]
    async fn recent_raids_are_read_back_within_the_days() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        let now: Timestamp = "2026-11-30T12:00:00Z".parse().unwrap();
        let at = |s: &str| s.parse::<Timestamp>().unwrap();
        record_raid(&pool, "77", at("2026-11-29T12:00:00Z"))
            .await
            .unwrap();
        record_raid(&pool, "77", at("2026-11-28T12:00:00Z"))
            .await
            .unwrap();
        record_raid(&pool, "88", at("2026-11-20T12:00:00Z"))
            .await
            .unwrap();

        assert_eq!(
            raided_within(&pool, 7, now).await.unwrap(),
            HashSet::from(["77".to_owned()])
        );
        assert_eq!(raided_within(&pool, 30, now).await.unwrap().len(), 2);
        assert!(raided_within(&pool, 0, now).await.unwrap().is_empty());

        record_raid(&pool, "99", at("2026-11-30T11:59:30Z"))
            .await
            .unwrap();
        forget_latest_raid(&pool, at("2026-11-30T11:58:00Z"))
            .await
            .unwrap();
        assert_eq!(
            raided_within(&pool, 7, now).await.unwrap(),
            HashSet::from(["77".to_owned()]),
            "the canceled one is forgotten, older ones kept"
        );
        forget_latest_raid(&pool, at("2026-11-30T11:58:00Z"))
            .await
            .unwrap();
        assert_eq!(
            raided_within(&pool, 7, now).await.unwrap().len(),
            1,
            "nothing that recent left: nothing forgotten"
        );
    }
}
