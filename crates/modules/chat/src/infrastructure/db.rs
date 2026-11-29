//! Chat messages in SQLite (`chat_messages`).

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
/// message first on a tie: name and count. Logins in `exclude` (lowercase) are left out; simulated messages are never
/// stored. A viewer goes by the login and name of their latest message in that time, so a rename shows.
pub async fn top_chatters(
    pool: &SqlitePool,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
    exclude: &[&str],
    limit: u32,
) -> Result<Vec<(String, u64)>, sqlx::Error> {
    // Counted per viewer on the `(user_id, sent_at)` index; only the ranked rows read a payload. `exclude` goes by the
    // latest login, so as many extra rows as it names keep `limit` left after it.
    let ranked = i64::from(limit).saturating_add(exclude.len().try_into().unwrap_or(i64::MAX));
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "WITH counted AS (SELECT user_id, COUNT(*) AS n, MIN(sent_at) AS first FROM chat_messages \
         WHERE (?1 IS NULL OR sent_at >= ?1) AND (?2 IS NULL OR sent_at < ?2) \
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
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|(login, _, _)| !exclude.contains(&login.as_str()))
        .take(limit as usize)
        .map(|(_, name, n)| (name, u64::try_from(n).unwrap_or(0)))
        .collect())
}

/// How many messages were sent from `from` until `until` (open ends when `None`), and when the first was.
pub async fn count_between(
    pool: &SqlitePool,
    from: Option<Timestamp>,
    until: Option<Timestamp>,
) -> Result<(u32, Option<Timestamp>), sqlx::Error> {
    let mut query = QueryBuilder::<Sqlite>::new("SELECT COUNT(*), MIN(sent_at) FROM chat_messages");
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

/// How many messages and first chats are stored for the session, from the same read.
pub async fn session_chat_counts(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<(u32, u32), sqlx::Error> {
    let (messages, first): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE first_chat = 1) FROM chat_messages WHERE session_id = ?",
    )
        .bind(session_id)
        .fetch_one(pool)
        .await?;
    Ok((
        messages.try_into().unwrap_or(u32::MAX),
        first.try_into().unwrap_or(u32::MAX),
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::application::{ChatService, SessionAsk};
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use std::{
        path::{Path, PathBuf},
        sync::Arc,
        time::Duration,
    };
    use toolkit_core::{
        events::{ChatMessage, Fragment, Source},
        modules::Modules,
    };

    /// A removal in channel `42`, a viewer or the whole chat reaching back a day.
    fn removal(removal: ChatRemoval) -> Removal {
        Removal {
            channel: "42".into(),
            since: (!matches!(removal, ChatRemoval::Message { .. }))
                .then(|| Timestamp::now() - SignedDuration::from_hours(24)),
            removal,
        }
    }

    pub(crate) async fn pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        pool
    }

    pub(crate) fn message(id: &str, user_id: &str, text: &str, sent_at: &str) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            broadcaster_id: "42".into(),
            user_id: user_id.into(),
            user_login: format!("u{user_id}"),
            user_name: format!("U{user_id}"),
            color: None,
            text: text.into(),
            fragments: vec![Fragment::Text(text.into())],
            badges: Vec::new(),
            highlighted: false,
            bits: 0,
            reply: None,
            twitch_badges: Vec::new(),
            shared_from: None,
            sent_at: sent_at.into(),
        }
    }

    #[tokio::test]
    async fn stores_once_counts_per_session_and_reads_back_oldest_first() {
        let pool = pool().await;
        let repo = SqliteChat::new(pool.clone());
        let now = Timestamp::now();
        let at = |mins: i64| time_text(now - SignedDuration::from_mins(mins));
        repo.store(&[
            (message("m1", "7", "hi", &at(3)), Some("s1".into()), false),
            (
                message("m2", "8", "<b>yo</b>", &at(2)),
                Some("s1".into()),
                false,
            ),
        ])
        .await
        .unwrap();
        repo.store(&[
            (
                message("m1", "7", "hi again", &at(1)),
                Some("s1".into()),
                false,
            ),
            (message("m3", "7", "later", &at(1)), None, false),
        ])
        .await
        .unwrap();
        assert_eq!(session_chat_counts(&pool, "s1").await.unwrap().0, 2);
        let recent = recent_messages(&pool, 2).await.unwrap();
        let ids: Vec<&str> = recent.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["m2", "m3"], "the latest two, oldest first");
        assert_eq!(recent[0].payload.text, "<b>yo</b>", "viewer text stays raw");
        assert_eq!(
            recent_messages(&pool, 10).await.unwrap()[0].payload.text,
            "hi",
            "a repeat is not stored twice"
        );
    }

    #[tokio::test]
    async fn removals_clear_the_text_and_keep_the_message() {
        let pool = pool().await;
        let repo = SqliteChat::new(pool.clone());
        let now = Timestamp::now();
        let at = |mins: i64| time_text(now - SignedDuration::from_mins(mins));
        let old = time_text(now - time::days(3));
        repo.store(&[
            (message("m1", "7", "one", &at(5)), None, false),
            (message("m2", "7", "two", &at(4)), None, false),
            (message("m3", "8", "three", &at(3)), None, false),
            (message("m4", "7", "old", &old), None, false),
        ])
        .await
        .unwrap();
        let texts = |pool: SqlitePool| async move {
            recent_messages(&pool, 10)
                .await
                .unwrap()
                .into_iter()
                .map(|m| (m.id, m.payload.text, m.payload.fragments.len(), m.deleted))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            repo.remove(&removal(ChatRemoval::Message { id: "m3".into() }))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            repo.remove(&removal(ChatRemoval::User {
                user_id: "7".into()
            }))
            .await
            .unwrap(),
            2
        );
        assert_eq!(
            texts(pool.clone()).await,
            [
                ("m4".to_owned(), "old".to_owned(), 1, false),
                ("m1".to_owned(), String::new(), 0, true),
                ("m2".to_owned(), String::new(), 0, true),
                ("m3".to_owned(), String::new(), 0, true),
            ],
            "older than a day stays"
        );
        assert_eq!(
            repo.remove(&removal(ChatRemoval::All)).await.unwrap(),
            0,
            "already cleared"
        );
    }

    #[tokio::test]
    async fn a_message_after_a_clear_stays_until_the_next_clear() {
        let pool = pool().await;
        let repo = SqliteChat::new(pool.clone());
        let at = |mins: i64| time_text(Timestamp::now() - SignedDuration::from_mins(mins));
        let deleted = |pool: SqlitePool| async move {
            recent_messages(&pool, 10)
                .await
                .unwrap()
                .into_iter()
                .map(|m| (m.id, m.deleted))
                .collect::<Vec<_>>()
        };
        repo.store(&[(message("m1", "7", "before", &at(2)), None, false)])
            .await
            .unwrap();
        repo.remove(&removal(ChatRemoval::All)).await.unwrap();
        repo.store(&[(message("m2", "7", "after", &at(1)), None, false)])
            .await
            .unwrap();
        assert_eq!(
            deleted(pool.clone()).await,
            [("m1".to_owned(), true), ("m2".to_owned(), false)],
            "a clear never reaches a message stored after it"
        );
        repo.remove(&removal(ChatRemoval::All)).await.unwrap();
        assert_eq!(
            deleted(pool.clone()).await,
            [("m1".to_owned(), true), ("m2".to_owned(), true)]
        );
    }

    #[tokio::test]
    async fn clearing_a_viewer_or_the_chat_stays_in_its_channel() {
        let pool = pool().await;
        let repo = SqliteChat::new(pool.clone());
        let at = time_text(Timestamp::now() - SignedDuration::from_mins(5));
        let other = |id: &str| ChatMessage {
            broadcaster_id: "99".into(),
            ..message(id, "7", "elsewhere", &at)
        };
        repo.store(&[
            (message("a1", "7", "here", &at), None, false),
            (other("b1"), None, false),
            (message("a2", "8", "here too", &at), None, false),
            (other("b2"), None, false),
        ])
        .await
        .unwrap();
        // Stored before the channel was kept: no clear can tell whose it is, so none reaches it.
        sqlx::query(
            "UPDATE chat_messages SET broadcaster_id = NULL WHERE twitch_message_id = 'b2'",
        )
        .execute(&pool)
        .await
        .unwrap();
        let user = ChatRemoval::User {
            user_id: "7".into(),
        };
        assert_eq!(repo.remove(&removal(user)).await.unwrap(), 1);
        assert_eq!(repo.remove(&removal(ChatRemoval::All)).await.unwrap(), 1);
        let mut deleted: Vec<(String, bool)> = recent_messages(&pool, 10)
            .await
            .unwrap()
            .into_iter()
            .map(|m| (m.id, m.deleted))
            .collect();
        deleted.sort();
        assert_eq!(
            deleted,
            [
                ("a1".to_owned(), true),
                ("a2".to_owned(), true),
                ("b1".to_owned(), false),
                ("b2".to_owned(), false)
            ]
        );
    }

    #[tokio::test]
    async fn messages_and_counts_between_two_times() {
        let pool = pool().await;
        let repo = SqliteChat::new(pool.clone());
        repo.store(&[
            (message("m1", "7", "a", "2026-11-19T09:00:00Z"), None, false),
            (message("m2", "7", "b", "2026-11-19T10:00:00Z"), None, false),
            (message("m3", "7", "c", "2026-11-19T11:00:00Z"), None, false),
        ])
        .await
        .unwrap();
        let at = |s: &str| s.parse::<Timestamp>().unwrap();
        let ids = |v: Vec<StoredMessage>| v.into_iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(
            ids(
                messages_between(&pool, Some(at("2026-11-19T10:00:00Z")), None, 10)
                    .await
                    .unwrap()
            ),
            ["m2", "m3"]
        );
        assert_eq!(
            ids(
                messages_between(&pool, None, Some(at("2026-11-19T10:00:00Z")), 10)
                    .await
                    .unwrap()
            ),
            ["m1"]
        );
        assert_eq!(
            ids(messages_between(&pool, None, None, 2).await.unwrap()),
            ["m2", "m3"],
            "the latest, oldest first"
        );
        assert_eq!(
            count_between(&pool, Some(at("2026-11-19T09:30:00Z")), None)
                .await
                .unwrap(),
            (2, Some(at("2026-11-19T10:00:00Z")))
        );
        assert_eq!(
            count_between(&pool, Some(at("2026-11-20T00:00:00Z")), None)
                .await
                .unwrap(),
            (0, None)
        );
        let from = Some(at("2026-11-19T09:00:00Z"));
        let until = Some(at("2026-11-19T11:00:00Z"));
        assert_eq!(
            ids(messages_between(&pool, from, until, 10).await.unwrap()),
            ["m1", "m2"]
        );
        assert_eq!(count_between(&pool, from, until).await.unwrap(), (2, from));
    }

    #[tokio::test]
    async fn messages_from_the_same_instant_keep_the_order_they_arrived_in() {
        let pool = pool().await;
        let repo = SqliteChat::new(pool.clone());
        let same = "2026-11-19T10:00:00Z";
        for id in ["c", "a", "b"] {
            repo.store(&[(message(id, "7", id, same), None, false)])
                .await
                .unwrap();
        }
        let ids = |v: Vec<StoredMessage>| v.into_iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(
            ids(recent_messages(&pool, 10).await.unwrap()),
            ["c", "a", "b"]
        );
        assert_eq!(ids(recent_messages(&pool, 2).await.unwrap()), ["a", "b"]);
        assert_eq!(
            ids(messages_between(&pool, None, None, 10).await.unwrap()),
            ["c", "a", "b"]
        );
        assert_eq!(
            ids(messages_between(&pool, None, None, 2).await.unwrap()),
            ["a", "b"]
        );
    }

    #[tokio::test]
    async fn the_retention_deletes_and_counts_old_messages() {
        let pool = pool().await;
        let repo = SqliteChat::new(pool.clone());
        repo.store(&[
            (
                message("m1", "7", "old", "2026-11-01T10:00:00Z"),
                None,
                false,
            ),
            (
                message("m2", "7", "new", "2026-11-19T10:00:00Z"),
                None,
                false,
            ),
            (
                message("m3", "8", "old too", "2026-11-02T10:00:00Z"),
                None,
                false,
            ),
        ])
        .await
        .unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let cutoff = "2026-11-10T00:00:00.000000Z";
        assert_eq!(
            ChatRecords.count_before(&mut conn, cutoff).await.unwrap(),
            2
        );
        assert_eq!(
            ChatRecords
                .delete_before(&mut conn, cutoff, 1)
                .await
                .unwrap(),
            1,
            "one batch at most"
        );
        assert_eq!(
            ChatRecords.count_before(&mut conn, cutoff).await.unwrap(),
            1
        );
        assert_eq!(
            ChatRecords
                .delete_before(&mut conn, cutoff, 10)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            ChatRecords
                .delete_before(&mut conn, cutoff, 10)
                .await
                .unwrap(),
            0
        );
        drop(conn);
        assert_eq!(recent_messages(&pool, 10).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn chatters_go_by_their_latest_login_and_name_in_the_time_asked() {
        let pool = pool().await;
        // u1: an older name that sorts last, then two in the same instant (the later stored wins), then one after the
        // time asked; u2 says more.
        let rows = [
            ("01", "u1", "zoe", "Zoe", "2026-11-19T10:00:00.000000Z"),
            ("02", "u1", "amy", "Amy", "2026-11-19T10:05:00.000000Z"),
            ("03", "u1", "ann", "Ann", "2026-11-19T10:05:00.000000Z"),
            ("04", "u1", "bea", "Bea", "2026-11-19T11:00:00.000000Z"),
            ("05", "u2", "kai", "Kai", "2026-11-19T10:01:00.000000Z"),
            ("06", "u2", "kai", "Kai", "2026-11-19T10:02:00.000000Z"),
            ("07", "u2", "kai", "Kai", "2026-11-19T10:03:00.000000Z"),
            ("08", "u2", "kai", "Kai", "2026-11-19T10:04:00.000000Z"),
        ];
        for (id, user, login, name, at) in rows {
            sqlx::query(
                "INSERT INTO chat_messages (id, twitch_message_id, user_id, payload, sent_at) VALUES (?, ?, ?, ?, ?)",
            )
            .bind(id)
            .bind(id)
            .bind(user)
            .bind(json_payload(login, name))
            .bind(at)
            .execute(&pool)
            .await
            .unwrap();
        }
        let at = |t: &str| t.parse::<Timestamp>().unwrap();
        let (from, until) = (
            Some(at("2026-11-19T09:00:00Z")),
            Some(at("2026-11-19T10:30:00Z")),
        );
        assert_eq!(
            top_chatters(&pool, from, until, &[], 10).await.unwrap(),
            [("Kai".to_owned(), 4), ("Ann".to_owned(), 3)]
        );
        assert_eq!(
            top_chatters(&pool, from, until, &["ann"], 10)
                .await
                .unwrap(),
            [("Kai".to_owned(), 4)]
        );
    }

    /// The ranking before it counted per viewer first: every message in the time, latest per viewer by window.
    async fn top_chatters_by_window(
        pool: &SqlitePool,
        from: Option<Timestamp>,
        until: Option<Timestamp>,
        exclude: &[&str],
        limit: u32,
    ) -> Vec<(String, u64)> {
        let rows: Vec<(String, String, i64)> = sqlx::query_as(
            "WITH ranked AS (SELECT user_id, payload, sent_at, \
             ROW_NUMBER() OVER (PARTITION BY user_id ORDER BY sent_at DESC, id DESC) AS latest \
             FROM chat_messages WHERE (?1 IS NULL OR sent_at >= ?1) AND (?2 IS NULL OR sent_at < ?2)) \
             SELECT LOWER(COALESCE(json_extract(MAX(CASE WHEN latest = 1 THEN payload END), '$.userLogin'), '')), \
             COALESCE(json_extract(MAX(CASE WHEN latest = 1 THEN payload END), '$.userName'), ''), COUNT(*) AS n \
             FROM ranked GROUP BY user_id ORDER BY n DESC, MIN(sent_at)",
        )
        .bind(from.map(time_text))
        .bind(until.map(time_text))
        .fetch_all(pool)
        .await
        .unwrap();
        rows.into_iter()
            .filter(|(login, _, _)| !exclude.contains(&login.as_str()))
            .take(limit as usize)
            .map(|(_, name, n)| (name, u64::try_from(n).unwrap_or(0)))
            .collect()
    }

    #[tokio::test]
    async fn counting_per_viewer_first_ranks_like_the_window_did() {
        let pool = pool().await;
        let base = "2026-11-19T00:00:00Z".parse::<Timestamp>().unwrap();
        let mut seed: u64 = 7;
        for i in 0..3000_i64 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            // Uneven, so counts both differ and tie; viewers 5 and 6 are bots, viewer 3 is renamed into one later.
            let user = (seed >> 33) % 7 * ((seed >> 40) % 6) + (seed >> 50) % 3;
            let login = match user {
                5 => "nightbot".to_owned(),
                6 => "StreamElements".to_owned(),
                3 if i >= 2000 => "moobot".to_owned(),
                u if u % 4 == 0 => format!("v{u}_{}", i / 700),
                u => format!("v{u}"),
            };
            // Every tenth message shares the previous one's instant.
            let at = base + SignedDuration::from_secs(i - i64::from(i % 10 == 9));
            sqlx::query(
                "INSERT INTO chat_messages (id, twitch_message_id, user_id, payload, sent_at) VALUES (?, ?, ?, ?, ?)",
            )
            .bind(format!("{:05}", (i * 7919) % 3001))
            .bind(i.to_string())
            .bind(user.to_string())
            .bind(json_payload(&login, &login.to_uppercase()))
            .bind(time_text(at))
            .execute(&pool)
            .await
            .unwrap();
        }
        let at = |secs: i64| Some(base + SignedDuration::from_secs(secs));
        let bots = ["nightbot", "streamelements", "moobot"];
        for (from, until) in [
            (None, None),
            (at(900), None),
            (None, at(2100)),
            (at(650), at(2400)),
        ] {
            for (exclude, limit) in [(&[][..], 10), (&bots[..], 10), (&bots[..], 3)] {
                let ranked = top_chatters(&pool, from, until, exclude, limit)
                    .await
                    .unwrap();
                assert_eq!(ranked.len(), limit as usize);
                assert_eq!(
                    ranked,
                    top_chatters_by_window(&pool, from, until, exclude, limit).await,
                    "{from:?}..{until:?} without {exclude:?}, top {limit}"
                );
            }
        }
    }

    fn json_payload(login: &str, name: &str) -> String {
        serde_json::json!({ "userLogin": login, "userName": name, "text": "hi" }).to_string()
    }

    fn service(pool: &SqlitePool, name: &str) -> Arc<ChatService> {
        let dir = std::env::temp_dir().join(format!("chat-gap-{name}-{}", std::process::id()));
        let service =
            ChatService::with_publisher(Arc::new(Modules::load(dir)), |_, _, _| {}, |_| {}, |_| {});
        let ask: SessionAsk = Arc::new(|| Box::pin(async { None }));
        Arc::new(service.storing(SqliteChat::new(pool.clone()), ask))
    }

    fn live(id: &str, text: &str) -> ChatMessage {
        message(id, "7", text, "2026-11-29T10:00:00Z")
    }

    async fn stored(pool: &SqlitePool) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM chat_messages")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    /// Waits until the worker has saved everything received up to `at`.
    async fn saved_through(pool: &SqlitePool, at: Timestamp) {
        for _ in 0..500 {
            let through: Option<String> = sqlx::query_scalar("SELECT saved_through FROM chat_run")
                .fetch_optional(pool)
                .await
                .unwrap();
            if through.is_some_and(|t| t >= time_text(at)) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never saved");
    }

    /// Stored times are cut to microseconds.
    const SLACK: Duration = Duration::from_millis(1);

    #[tokio::test]
    async fn what_a_full_queue_or_a_quit_refuses_is_recorded_as_a_gap() {
        let pool = pool().await;
        let before = Timestamp::now();
        let chat = service(&pool, "full");
        saved_through(&pool, before).await;
        // The only connection is held, as by a database that does not answer.
        let held = pool.acquire().await.unwrap();
        // Nothing is awaited here, so the worker takes none of them meanwhile.
        for n in 0..2048 {
            chat.receive(live(&format!("m{n}"), "hi"), Source::Twitch);
        }
        assert_eq!(chat.missed_writes(), 64);
        assert_eq!(chat.unsaved_gap().map(|g| g.messages), Some(64));
        let draining = tokio::spawn({
            let chat = chat.clone();
            async move { chat.drain(Duration::from_secs(20)).await }
        });
        tokio::task::yield_now().await;
        // Arriving while the program quits: counted, by kind.
        chat.receive(live("late", "hi"), Source::Twitch);
        chat.first_chat("m2047".into());
        chat.remove("42".into(), ChatRemoval::All).await;
        drop(held);
        assert!(draining.await.unwrap());

        assert_eq!(stored(&pool).await, 1984);
        let saved = gaps(&pool).await.unwrap();
        assert_eq!(saved.len(), 1);
        let gap = saved[0];
        assert_eq!(
            (gap.messages, gap.removals, gap.first_marks, gap.estimated),
            (65, 1, 1, false)
        );
        assert!(before - SLACK <= gap.from && gap.from <= gap.to && gap.to <= Timestamp::now());
        assert_eq!(chat.unsaved_gap(), None);

        // The next start still has it and adds nothing: the run ended cleanly.
        let restarted = Timestamp::now();
        let next = service(&pool, "full");
        saved_through(&pool, restarted).await;
        assert_eq!(gaps(&pool).await.unwrap(), saved);
        drop(next);
    }

    async fn open(path: &Path) -> SqlitePool {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        pool
    }

    fn database(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("chat-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    /// Ends a run without draining, by closing its database under it. The next one must report an estimated gap
    /// from the last save to its own start, and keep reporting it after a clean restart.
    async fn restart_after_kill(pool: SqlitePool, path: &Path, saved_at: Timestamp) -> SqlitePool {
        pool.close().await;
        let killed = Timestamp::now();
        let pool = open(path).await;
        let next = service(&pool, "killed");
        saved_through(&pool, killed).await;
        let found = gaps(&pool).await.unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].estimated);
        assert!(saved_at - SLACK <= found[0].from && found[0].from <= killed);
        assert!(found[0].to >= killed - SLACK);
        assert!(next.drain(Duration::from_secs(5)).await);
        let restarted = Timestamp::now();
        let last = service(&pool, "killed");
        saved_through(&pool, restarted).await;
        assert_eq!(gaps(&pool).await.unwrap(), found);
        drop(last);
        pool
    }

    #[tokio::test]
    async fn a_full_disk_then_a_quit_that_times_out_leaves_an_estimated_gap() {
        let path = database("disk-full");
        let pool = open(&path).await;
        let chat = service(&pool, "disk");
        let before = Timestamp::now();
        chat.receive(live("kept", "hi"), Source::Twitch);
        saved_through(&pool, before).await;
        let pages: i64 = sqlx::query_scalar("PRAGMA page_count")
            .fetch_one(&pool)
            .await
            .unwrap();
        let full = format!("PRAGMA max_page_count = {pages}");
        sqlx::query(sqlx::AssertSqlSafe(full))
            .execute(&pool)
            .await
            .unwrap();
        chat.receive(live("big", &"x".repeat(100_000)), Source::Twitch);
        for _ in 0..500 {
            if chat.write_delayed() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(chat.write_delayed(), "the disk is full");
        assert!(!chat.drain(Duration::from_millis(200)).await);
        let pool = restart_after_kill(pool, &path, before).await;
        assert_eq!(stored(&pool).await, 1, "what was saved stays");
        pool.close().await;
        let _ = std::fs::remove_file(path);
    }

    #[tokio::test]
    async fn a_killed_run_leaves_an_estimated_gap() {
        let path = database("killed");
        let pool = open(&path).await;
        let chat = service(&pool, "killed");
        let before = Timestamp::now();
        chat.receive(live("kept", "hi"), Source::Twitch);
        saved_through(&pool, before).await;
        chat.receive(live("queued", "hi"), Source::Twitch);
        let pool = restart_after_kill(pool, &path, before).await;
        pool.close().await;
        let _ = std::fs::remove_file(path);
    }

    #[tokio::test]
    async fn close_misses_are_one_gap_and_gaps_follow_the_retention() {
        let pool = pool().await;
        let at = |t: &str| t.parse::<Timestamp>().unwrap();
        let gap = |from: &str, to: &str| Gap {
            from: at(from),
            to: at(to),
            messages: 2,
            removals: 1,
            first_marks: 0,
            estimated: false,
        };
        let mut conn = pool.acquire().await.unwrap();
        for (from, to) in [
            ("2026-11-01T10:00:00Z", "2026-11-01T10:00:10Z"),
            ("2026-11-01T10:00:50Z", "2026-11-01T10:01:00Z"),
            ("2026-11-02T10:00:00Z", "2026-11-02T10:00:00Z"),
        ] {
            add_gap(&mut conn, gap(from, to)).await.unwrap();
        }
        drop(conn);
        let found = gaps(&pool).await.unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].messages, found[0].removals, found[0].to),
            (4, 2, at("2026-11-01T10:01:00Z"))
        );
        let mut conn = pool.acquire().await.unwrap();
        ChatRecords
            .delete_before(&mut conn, &time_text(at("2026-11-02T00:00:00Z")), 100)
            .await
            .unwrap();
        drop(conn);
        assert_eq!(gaps(&pool).await.unwrap(), found[1..]);
    }
}
