//! Chat messages in SQLite (`chat_messages`).

use std::collections::HashSet;

use sqlx::{QueryBuilder, Sqlite, SqliteConnection, SqlitePool, migrate::Migrator};
use toolkit_core::{
    events::ChatRemoval,
    records::{RecordFuture, RecordTable},
};

use super::{ChatMessagePayload, chat_payload};
use crate::application::{ChatRepository, Gap, Removal, RepositoryError, ToStore};
use toolkit_core::time::{self, SignedDuration, Timestamp};

pub static MIGRATOR: Migrator = sqlx::migrate!();

/// Empties the text and fragments of the not yet deleted messages `$filter` picks, and marks them deleted.
macro_rules! clear_where {
    ($filter:literal) => {
        concat!(
            "UPDATE chat_messages SET payload = json_set(payload, '$.text', '', '$.fragments', json('[]')), ",
            "deleted = 1 WHERE deleted = 0 AND ",
            $filter
        )
    };
}

pub(crate) struct SqliteChat {
    pool: SqlitePool,
}

impl SqliteChat {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn storage(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError(e.to_string())
}

/// Fixed width, so text order is time order.
fn time_text(t: Timestamp) -> String {
    time::micros(t)
}

impl ChatRepository for SqliteChat {
    async fn begin_run(&self, now: Timestamp) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        sqlx::query(
            "INSERT INTO chat_gaps (started_at, ended_at, estimated) \
             SELECT saved_through, ?, 1 FROM chat_run",
        )
        .bind(time_text(now))
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        sqlx::query("INSERT OR REPLACE INTO chat_run (id, saved_through) VALUES (1, ?)")
            .bind(time_text(now))
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        tx.commit().await.map_err(storage)
    }

    async fn checkpoint(
        &self,
        gap: Option<Gap>,
        through: Timestamp,
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        if let Some(gap) = gap {
            add_gap(&mut tx, gap).await.map_err(storage)?;
        }
        // Only updated: a finished run stays finished.
        sqlx::query("UPDATE chat_run SET saved_through = ?")
            .bind(time_text(through))
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        tx.commit().await.map_err(storage)
    }

    async fn finish_run(&self, gap: Option<Gap>) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        if let Some(gap) = gap {
            add_gap(&mut tx, gap).await.map_err(storage)?;
        }
        sqlx::query("DELETE FROM chat_run")
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        tx.commit().await.map_err(storage)
    }

    async fn store(&self, messages: &[ToStore]) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        for (m, session, first) in messages {
            // Twitch's time; a message without a readable one counts as arriving now.
            let sent_at = m
                .sent_at
                .parse::<Timestamp>()
                .unwrap_or_else(|_| Timestamp::now());
            let payload = serde_json::to_string(&ChatMessagePayload {
                first_chat: *first,
                ..chat_payload(m.clone())
            })
            .map_err(storage)?;
            sqlx::query(
                "INSERT INTO chat_messages \
                 (id, twitch_message_id, broadcaster_id, session_id, user_id, payload, first_chat, sent_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (twitch_message_id) DO NOTHING",
            )
            .bind(uuid::Uuid::now_v7().to_string())
            .bind(&m.id)
            .bind(&m.broadcaster_id)
            .bind(session)
            .bind(&m.user_id)
            .bind(payload)
            .bind(first)
            .bind(time_text(sent_at))
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        }
        tx.commit().await.map_err(storage)
    }

    async fn remove(&self, removal: &Removal) -> Result<u64, RepositoryError> {
        // A Twitch message ID names one message wherever it was sent; a viewer or the whole chat only in its channel.
        let since = removal.since.map(time_text).unwrap_or_default();
        let channel = removal.channel.clone();
        let query = match &removal.removal {
            ChatRemoval::Message { id } => {
                sqlx::query(clear_where!("twitch_message_id = ?")).bind(id.clone())
            }
            ChatRemoval::User { user_id } => sqlx::query(clear_where!(
                "broadcaster_id = ? AND user_id = ? AND sent_at >= ?"
            ))
            .bind(channel)
            .bind(user_id.clone())
            .bind(since),
            ChatRemoval::All => sqlx::query(clear_where!("broadcaster_id = ? AND sent_at >= ?"))
                .bind(channel)
                .bind(since),
        };
        Ok(query
            .execute(&self.pool)
            .await
            .map_err(storage)?
            .rows_affected())
    }

    async fn mark_first(&self, id: &str) -> Result<(), RepositoryError> {
        self.mark(id).await.map_err(storage)
    }
}

impl SqliteChat {
    async fn mark(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE chat_messages SET first_chat = 1, payload = json_set(payload, '$.firstChat', json('true')) \
             WHERE twitch_message_id = ?",
        )
        .bind(id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

/// Misses this close to each other are one gap.
const SAME_GAP: SignedDuration = SignedDuration::from_secs(60);
/// How many gaps the admin window loads.
const GAPS: u32 = 200;

/// Extends the latest counted gap when `gap` follows it closely, otherwise adds one.
async fn add_gap(conn: &mut SqliteConnection, gap: Gap) -> Result<(), sqlx::Error> {
    let count = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
    let extended = sqlx::query(
        "UPDATE chat_gaps SET ended_at = MAX(ended_at, ?1), messages = messages + ?2, \
         removals = removals + ?3, first_marks = first_marks + ?4 \
         WHERE id = (SELECT MAX(id) FROM chat_gaps WHERE estimated = 0 AND ended_at >= ?5)",
    )
    .bind(time_text(gap.to))
    .bind(count(gap.messages))
    .bind(count(gap.removals))
    .bind(count(gap.first_marks))
    .bind(time_text(gap.from - SAME_GAP))
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if extended == 0 {
        sqlx::query(
            "INSERT INTO chat_gaps (started_at, ended_at, messages, removals, first_marks) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(time_text(gap.from))
        .bind(time_text(gap.to))
        .bind(count(gap.messages))
        .bind(count(gap.removals))
        .bind(count(gap.first_marks))
        .execute(conn)
        .await?;
    }
    Ok(())
}

/// The latest saved gaps, oldest first.
pub async fn gaps(pool: &SqlitePool) -> Result<Vec<Gap>, sqlx::Error> {
    let rows: Vec<(String, String, i64, i64, i64, bool)> = sqlx::query_as(
        "SELECT started_at, ended_at, messages, removals, first_marks, estimated FROM chat_gaps \
         ORDER BY id DESC LIMIT ?",
    )
    .bind(GAPS)
    .fetch_all(pool)
    .await?;
    let time = |t: &str| {
        t.parse::<Timestamp>()
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))
    };
    let count = |n: i64| u64::try_from(n).unwrap_or(0);
    rows.into_iter()
        .rev()
        .map(|(from, to, messages, removals, first_marks, estimated)| {
            Ok(Gap {
                from: time(&from)?,
                to: time(&to)?,
                messages: count(messages),
                removals: count(removals),
                first_marks: count(first_marks),
                estimated,
            })
        })
        .collect()
}

/// The chat table for the shared record retention.
pub struct ChatRecords;

impl RecordTable for ChatRecords {
    fn delete_before<'c>(
        &'c self,
        conn: &'c mut SqliteConnection,
        cutoff: &'c str,
        limit: u32,
    ) -> RecordFuture<'c> {
        Box::pin(async move {
            // Gaps go with the chat they are about; there are few of them.
            sqlx::query("DELETE FROM chat_gaps WHERE ended_at < ?")
                .bind(cutoff)
                .execute(&mut *conn)
                .await?;
            Ok(sqlx::query(
                "DELETE FROM chat_messages WHERE rowid IN (SELECT rowid FROM chat_messages WHERE sent_at < ? LIMIT ?)",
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
            let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chat_messages WHERE sent_at < ?")
                .bind(cutoff)
                .fetch_one(conn)
                .await?;
            Ok(n.try_into().unwrap_or(0))
        })
    }
}

/// A stored message as the admin window reads it back.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredMessage {
    /// Twitch's message ID (the `chat.message` event's `id`).
    pub id: String,
    pub sent_at: Timestamp,
    pub deleted: bool,
    pub payload: ChatMessagePayload,
}

/// The latest `limit` stored messages, oldest first.
pub async fn recent_messages(
    pool: &SqlitePool,
    limit: u32,
) -> Result<Vec<StoredMessage>, sqlx::Error> {
    let rows: Vec<(String, String, bool, String)> = sqlx::query_as(
        "SELECT twitch_message_id, sent_at, deleted, payload FROM \
         (SELECT * FROM chat_messages ORDER BY sent_at DESC, id DESC LIMIT ?) ORDER BY sent_at, id",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(stored).collect()
}

/// Stored messages from `from` until `until` (open ends when `None`), oldest first; at most the latest `limit`.
pub async fn messages_between(
    pool: &SqlitePool,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
    limit: u32,
) -> Result<Vec<StoredMessage>, sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new(
        "SELECT twitch_message_id, sent_at, deleted, payload FROM \
         (SELECT * FROM chat_messages",
    );
    push_time_range(&mut query, from, until);
    query
        .push(" ORDER BY sent_at DESC, id DESC LIMIT ")
        .push_bind(limit)
        .push(") ORDER BY sent_at, id");
    let rows: Vec<(String, String, bool, String)> = query.build_query_as().fetch_all(pool).await?;
    rows.into_iter().map(stored).collect()
}

fn push_time_range(
    query: &mut QueryBuilder<Sqlite>,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
) {
    if let Some(from) = from {
        query.push(" WHERE sent_at >= ").push_bind(time_text(from));
    }
    if let Some(until) = until {
        query
            .push(if from.is_some() { " AND " } else { " WHERE " })
            .push("sent_at < ")
            .push_bind(time_text(until));
    }
}

/// The top `limit` chatters from `from` until `until` (open ends when `None`), most messages first, the earlier first
/// message first on a tie: name and count. Logins in `exclude` (lowercase) and the Twitch users `exclude_ids` under
/// any login they ever had are left out, as are messages from a partner channel in Shared Chat; simulated messages are never
/// stored. A viewer goes by the login and name of their latest message in that time, so a rename shows.
pub async fn top_chatters(
    pool: &SqlitePool,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
    exclude: &[&str],
    exclude_ids: &[String],
    limit: u32,
) -> Result<Vec<(String, u64)>, sqlx::Error> {
    // Counted per viewer on the `chat_messages_own_user` index alone (the `sharedFrom` term must match it exactly); only
    // the ranked rows read a payload. `exclude` goes by the latest login, so as many extra rows as it names keep `limit`
    // left after it.
    let ranked = i64::from(limit).saturating_add(exclude.len().try_into().unwrap_or(i64::MAX));
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "WITH counted AS (SELECT user_id, COUNT(*) AS n, MIN(sent_at) AS first FROM chat_messages \
         WHERE (?1 IS NULL OR sent_at >= ?1) AND (?2 IS NULL OR sent_at < ?2) \
         AND json_extract(payload, '$.sharedFrom') IS NULL AND user_id NOT IN (SELECT value FROM json_each(?4)) \
         GROUP BY user_id ORDER BY n DESC, first LIMIT ?3) \
         SELECT LOWER(COALESCE(json_extract(m.payload, '$.userLogin'), '')), \
         COALESCE(json_extract(m.payload, '$.userName'), ''), c.n \
         FROM counted c JOIN chat_messages m ON m.id = (SELECT id FROM chat_messages \
         WHERE user_id = c.user_id AND (?1 IS NULL OR sent_at >= ?1) AND (?2 IS NULL OR sent_at < ?2) \
         ORDER BY sent_at DESC, id DESC LIMIT 1) \
         ORDER BY c.n DESC, c.first",
    )
    .bind(from.map(time_text))
    .bind(until.map(time_text))
    .bind(ranked)
    .bind(serde_json::json!(exclude_ids).to_string())
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|(login, _, _)| !exclude.contains(&login.as_str()))
        .take(limit as usize)
        .map(|(_, name, n)| (name, u64::try_from(n).unwrap_or(0)))
        .collect())
}

/// The `sharedFrom` term must match the `chat_messages_counting` index exactly, which then answers alone.
const COUNT_BETWEEN: &str = "SELECT COUNT(*) FILTER (WHERE json_extract(payload, '$.sharedFrom') IS NULL), \
     MIN(sent_at) FROM chat_messages";

/// How many messages were sent from `from` until `until` (open ends when `None`), not counting a partner channel's in
/// Shared Chat, and when the first stored one (theirs too) was.
pub async fn count_between(
    pool: &SqlitePool,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
) -> Result<(u32, Option<Timestamp>), sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new(COUNT_BETWEEN);
    push_time_range(&mut query, from, until);
    let (n, first): (i64, Option<String>) = query.build_query_as().fetch_one(pool).await?;
    let first = first
        .map(|s| s.parse::<Timestamp>())
        .transpose()
        .map_err(|e| sqlx::Error::Decode(e.into()))?;
    Ok((n.try_into().unwrap_or(u32::MAX), first))
}

fn stored(
    (id, sent_at, deleted, payload): (String, String, bool, String),
) -> Result<StoredMessage, sqlx::Error> {
    Ok(StoredMessage {
        id,
        sent_at: sent_at
            .parse::<Timestamp>()
            .map_err(|e| sqlx::Error::Decode(e.into()))?,
        deleted,
        payload: serde_json::from_str(&payload).map_err(|e| sqlx::Error::Decode(e.into()))?,
    })
}

/// How many messages and first chats are stored for the session, from the same read; a partner channel's messages in
/// Shared Chat are not counted, nor are the bot account's (`bot`, its user ID).
pub async fn session_chat_counts(
    pool: &SqlitePool,
    session_id: &str,
    bot: Option<&str>,
) -> Result<(u32, u32), sqlx::Error> {
    let (messages, first): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE first_chat = 1) FROM chat_messages \
         WHERE session_id = ? AND json_extract(payload, '$.sharedFrom') IS NULL \
         AND (user_id IS NOT ? OR user_id = broadcaster_id)",
    )
    .bind(session_id)
    .bind(bot.unwrap_or_default())
    .fetch_one(pool)
    .await?;
    Ok((
        messages.try_into().unwrap_or(u32::MAX),
        first.try_into().unwrap_or(u32::MAX),
    ))
}

/// Which of `user_ids` wrote their first message in the channel (第一次聊天) from `since` on; a partner channel's
/// messages from Shared Chat are not counted.
pub async fn first_chatters(
    pool: &SqlitePool,
    user_ids: &[String],
    since: Timestamp,
) -> Result<HashSet<String>, sqlx::Error> {
    let ids = serde_json::to_string(user_ids).expect("strings serialize");
    let found: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT user_id FROM chat_messages \
         WHERE first_chat = 1 AND json_extract(payload, '$.sharedFrom') IS NULL \
         AND user_id IN (SELECT value FROM json_each(?)) AND sent_at >= ?",
    )
    .bind(ids)
    .bind(time::micros(since))
    .fetch_all(pool)
    .await?;
    Ok(found.into_iter().collect())
}

#[cfg(test)]
pub(crate) mod tests;
