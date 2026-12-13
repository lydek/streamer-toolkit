//! What the filter did, in SQLite (`chat_filter_actions`).

use sqlx::{Row, SqliteConnection, SqlitePool, migrate::Migrator, sqlite::SqliteRow};
use toolkit_core::{
    records::{RecordFuture, RecordTable},
    time::{self, Timestamp},
};

use crate::application::{Action, Ban, BoxFuture, Records, StorageError};

pub static MIGRATOR: Migrator = sqlx::migrate!();

macro_rules! select {
    ($rest:literal) => {
        concat!(
            "SELECT id, at, user_id, user_name, message, rule, action, timeout_seconds, failed, ban_created_at, ",
            "ban_end_time, undone FROM chat_filter_actions ",
            $rest
        )
    };
}

pub(crate) struct SqliteActions(pub(crate) SqlitePool);

fn storage(error: impl std::fmt::Display) -> StorageError {
    tracing::warn!(%error, "chat filter records");
    StorageError
}

fn action(row: &SqliteRow) -> Result<Action, sqlx::Error> {
    let ban_created_at: Option<String> = row.try_get("ban_created_at")?;
    let ends_at: Option<String> = row.try_get("ban_end_time")?;
    let at: String = row.try_get("at")?;
    Ok(Action {
        id: row.try_get("id")?,
        at: at.parse().map_err(|e| sqlx::Error::Decode(Box::new(e)))?,
        user_id: row.try_get("user_id")?,
        user_name: row.try_get("user_name")?,
        message: row.try_get("message")?,
        rule: row.try_get("rule")?,
        action: row.try_get("action")?,
        timeout_seconds: row.try_get("timeout_seconds")?,
        failed: row.try_get("failed")?,
        ban: ban_created_at.map(|created_at| Ban {
            created_at,
            ends_at,
        }),
        undone: row.try_get("undone")?,
    })
}

impl Records for SqliteActions {
    fn add(&self, a: Action) -> BoxFuture<Result<(), StorageError>> {
        let pool = self.0.clone();
        Box::pin(async move {
            let (created, end) = a
                .ban
                .map_or((None, None), |b| (Some(b.created_at), b.ends_at));
            sqlx::query(
                "INSERT INTO chat_filter_actions (id, at, user_id, user_name, message, rule, action, \
                 timeout_seconds, failed, ban_created_at, ban_end_time, undone) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(uuid::Uuid::now_v7().to_string())
            .bind(time::micros(a.at))
            .bind(a.user_id)
            .bind(a.user_name)
            .bind(a.message)
            .bind(a.rule)
            .bind(a.action)
            .bind(a.timeout_seconds)
            .bind(a.failed)
            .bind(created)
            .bind(end)
            .bind(a.undone)
            .execute(&pool)
            .await
            .map_err(storage)?;
            Ok(())
        })
    }

    fn get(&self, id: String) -> BoxFuture<Result<Option<Action>, StorageError>> {
        let pool = self.0.clone();
        Box::pin(async move {
            sqlx::query(select!("WHERE id = ?"))
                .bind(id)
                .fetch_optional(&pool)
                .await
                .and_then(|row| row.as_ref().map(action).transpose())
                .map_err(storage)
        })
    }

    fn latest(&self, limit: u32) -> BoxFuture<Result<Vec<Action>, StorageError>> {
        let pool = self.0.clone();
        Box::pin(async move {
            sqlx::query(select!("ORDER BY at DESC, id DESC LIMIT ?"))
                .bind(limit)
                .fetch_all(&pool)
                .await
                .and_then(|rows| rows.iter().map(action).collect())
                .map_err(storage)
        })
    }

    fn done_since(&self, since: Timestamp) -> BoxFuture<Result<u32, StorageError>> {
        let pool = self.0.clone();
        Box::pin(async move {
            sqlx::query_scalar(
                "SELECT COUNT(*) FROM chat_filter_actions WHERE failed = 0 AND at >= ?",
            )
            .bind(time::micros(since))
            .fetch_one(&pool)
            .await
            .map_err(storage)
        })
    }

    fn set_undone(&self, id: String) -> BoxFuture<Result<(), StorageError>> {
        let pool = self.0.clone();
        Box::pin(async move {
            sqlx::query("UPDATE chat_filter_actions SET undone = 1 WHERE id = ?")
                .bind(id)
                .execute(&pool)
                .await
                .map_err(storage)?;
            Ok(())
        })
    }
}

/// The record shares the broadcaster's record retention with chat.
pub struct ChatFilterRecords;

impl RecordTable for ChatFilterRecords {
    fn delete_before<'c>(
        &'c self,
        conn: &'c mut SqliteConnection,
        cutoff: &'c str,
        limit: u32,
    ) -> RecordFuture<'c> {
        Box::pin(async move {
            Ok(sqlx::query(
                "DELETE FROM chat_filter_actions WHERE rowid IN \
                 (SELECT rowid FROM chat_filter_actions WHERE at < ? LIMIT ?)",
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
    ) -> RecordFuture<'c> {
        Box::pin(async move {
            let count: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM chat_filter_actions WHERE at < ?")
                    .bind(cutoff)
                    .fetch_one(conn)
                    .await?;
            Ok(count as u64)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_row_is_kept_whole_and_goes_with_the_record_retention() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        let records = SqliteActions(pool.clone());
        let row = Action {
            id: String::new(),
            at: "2026-12-01T10:00:00Z".parse().unwrap(),
            user_id: "7".into(),
            user_name: "Viewer".into(),
            message: "abc.com".into(),
            rule: "links".into(),
            action: "timeout".into(),
            timeout_seconds: Some(60),
            failed: false,
            ban: Some(Ban {
                created_at: "2026-12-01T10:00:00Z".into(),
                ends_at: Some("2026-12-01T10:01:00Z".into()),
            }),
            undone: false,
        };
        records.add(row.clone()).await.unwrap();
        let kept = records.latest(10).await.unwrap().remove(0);
        assert_eq!(
            kept,
            Action {
                id: kept.id.clone(),
                ..row
            }
        );

        let mut conn = pool.acquire().await.unwrap();
        let table = ChatFilterRecords;
        for (cutoff, old) in [
            ("2026-12-01T00:00:00.000000Z", 0),
            ("2026-12-02T00:00:00.000000Z", 1),
        ] {
            assert_eq!(table.count_before(&mut conn, cutoff).await.unwrap(), old);
            assert_eq!(
                table.delete_before(&mut conn, cutoff, 500).await.unwrap(),
                old
            );
        }
    }
}
