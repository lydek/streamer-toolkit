//! The song list in SQLite (`songs_songs`, `songs_categories`).

use std::collections::HashMap;

use sqlx::{SqlitePool, migrate::Migrator};

use crate::{
    application::{
        RepositoryError, SongRepository,
        requests::{RequestRepository, Unsettled},
    },
    domain::{
        Category, ImportPlan, Song, normalize,
        random::History,
        requests::{Redemption, Request, RequestState, Review, Settlement},
        song_key,
    },
};
use toolkit_core::time::{self, Timestamp};

pub static MIGRATOR: Migrator = sqlx::migrate!();

#[derive(Clone)]
pub struct SqliteSongs {
    pool: SqlitePool,
}

impl SqliteSongs {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn storage(e: sqlx::Error) -> RepositoryError {
    RepositoryError(e.to_string())
}

/// A unique key broke: the caller answers `false` instead of failing.
fn duplicate(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .is_some_and(|d| d.is_unique_violation())
}

pub(crate) fn time(t: Timestamp) -> String {
    time::micros(t)
}

#[derive(sqlx::FromRow)]
struct SongRow {
    id: String,
    title: String,
    artist: String,
    category_id: Option<String>,
    youtube_url: Option<String>,
    last_sung_at: Option<String>,
    request_count: i64,
}

impl From<SongRow> for Song {
    fn from(r: SongRow) -> Self {
        Song {
            id: r.id,
            title: r.title,
            artist: r.artist,
            category_id: r.category_id,
            youtube_url: r.youtube_url,
            last_sung_at: r.last_sung_at.and_then(|t| t.parse::<Timestamp>().ok()),
            request_count: u32::try_from(r.request_count).unwrap_or(0),
        }
    }
}

impl SongRepository for SqliteSongs {
    async fn songs(&self) -> Result<Vec<Song>, RepositoryError> {
        let rows: Vec<SongRow> = sqlx::query_as(
            "SELECT id, title, artist, category_id, youtube_url, last_sung_at, request_count \
             FROM songs_songs ORDER BY title COLLATE NOCASE, artist COLLATE NOCASE",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        Ok(rows.into_iter().map(Song::from).collect())
    }

    async fn categories(&self) -> Result<Vec<Category>, RepositoryError> {
        let rows: Vec<(String, String, bool)> =
            sqlx::query_as("SELECT id, name, requestable FROM songs_categories ORDER BY id")
                .fetch_all(&self.pool)
                .await
                .map_err(storage)?;
        Ok(rows
            .into_iter()
            .map(|(id, name, requestable)| Category {
                id,
                name,
                requestable,
            })
            .collect())
    }

    async fn save_song(&self, s: &Song) -> Result<bool, RepositoryError> {
        let result = upsert_song(s).execute(&self.pool).await;
        match result {
            Ok(_) => Ok(true),
            Err(e) if duplicate(&e) => Ok(false),
            Err(e) => Err(storage(e)),
        }
    }

    async fn delete_song(&self, id: &str) -> Result<bool, RepositoryError> {
        let done = sqlx::query("DELETE FROM songs_songs WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(storage)?;
        Ok(done.rows_affected() > 0)
    }

    async fn save_category(&self, c: &Category) -> Result<bool, RepositoryError> {
        let result = sqlx::query(
            "INSERT INTO songs_categories (id, name, name_key, requestable) VALUES (?, ?, ?, ?) \
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, name_key = excluded.name_key, \
             requestable = excluded.requestable",
        )
        .bind(&c.id)
        .bind(&c.name)
        .bind(normalize(&c.name))
        .bind(c.requestable)
        .execute(&self.pool)
        .await;
        match result {
            Ok(_) => Ok(true),
            Err(e) if duplicate(&e) => Ok(false),
            Err(e) => Err(storage(e)),
        }
    }

    async fn delete_category(&self, id: &str) -> Result<bool, RepositoryError> {
        // The foreign key leaves its songs uncategorised (ON DELETE SET NULL).
        let done = sqlx::query("DELETE FROM songs_categories WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(storage)?;
        Ok(done.rows_affected() > 0)
    }

    async fn apply_import(&self, plan: &ImportPlan) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        for name in &plan.new_categories {
            sqlx::query("INSERT INTO songs_categories (id, name, name_key, requestable) VALUES (?, ?, ?, 1)")
                .bind(uuid::Uuid::now_v7().to_string())
                .bind(name)
                .bind(normalize(name))
                .execute(&mut *tx)
                .await
                .map_err(storage)?;
        }
        let ids: HashMap<String, String> =
            sqlx::query_as::<_, (String, String)>("SELECT name_key, id FROM songs_categories")
                .fetch_all(&mut *tx)
                .await
                .map_err(storage)?
                .into_iter()
                .collect();
        let category =
            |name: &Option<String>| name.as_ref().and_then(|n| ids.get(&normalize(n)).cloned());
        for s in &plan.add {
            sqlx::query(
                "INSERT INTO songs_songs (id, title, artist, song_key, category_id, youtube_url) VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(uuid::Uuid::now_v7().to_string())
            .bind(&s.title)
            .bind(&s.artist)
            .bind(song_key(&s.title, &s.artist))
            .bind(category(&s.category))
            .bind(&s.youtube_url)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        }
        for u in &plan.update {
            // Only what the file filled in changes.
            sqlx::query(
                "UPDATE songs_songs SET category_id = COALESCE(?, category_id), youtube_url = COALESCE(?, youtube_url) \
                 WHERE id = ?",
            )
            .bind(category(&u.category))
            .bind(&u.youtube_url)
            .bind(&u.id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        }
        tx.commit().await.map_err(storage)
    }
}

#[derive(sqlx::FromRow)]
struct RequestRow {
    id: String,
    song_id: Option<String>,
    title: String,
    artist: String,
    viewer_id: Option<String>,
    viewer_name: Option<String>,
    by_hand: bool,
    state: String,
    position: i64,
    requested_at: String,
    started_at: Option<String>,
    finished_at: Option<String>,
    random: bool,
    redemption_id: Option<String>,
    reward_id: Option<String>,
    redemption_cost: Option<u32>,
    key_shift: i8,
}

/// The redemption stored as its two IDs and what it cost.
fn redemption(
    id: Option<String>,
    reward_id: Option<String>,
    cost: Option<u32>,
) -> Option<Redemption> {
    Some(Redemption {
        id: id?,
        reward_id: reward_id?,
        cost,
    })
}

fn parse_time(t: &str) -> Option<Timestamp> {
    t.parse::<Timestamp>().ok()
}

impl TryFrom<RequestRow> for Request {
    type Error = RepositoryError;
    fn try_from(r: RequestRow) -> Result<Self, RepositoryError> {
        let bad = || RepositoryError(format!("songs_requests row {} is malformed", r.id));
        Ok(Request {
            state: RequestState::parse(&r.state).ok_or_else(bad)?,
            requested_at: parse_time(&r.requested_at).ok_or_else(bad)?,
            started_at: r.started_at.as_deref().and_then(parse_time),
            finished_at: r.finished_at.as_deref().and_then(parse_time),
            id: r.id,
            song_id: r.song_id,
            title: r.title,
            artist: r.artist,
            viewer_id: r.viewer_id,
            viewer_name: r.viewer_name,
            by_hand: r.by_hand,
            position: r.position,
            random: r.random,
            redemption: redemption(r.redemption_id, r.reward_id, r.redemption_cost),
            key_shift: r.key_shift,
        })
    }
}

/// The columns of `songs_requests`, in `RequestRow` order (a macro, so queries stay static strings).
macro_rules! request_columns {
    () => {
        "id, song_id, title, artist, viewer_id, viewer_name, by_hand, state, position, requested_at, started_at, \
         finished_at, random, redemption_id, reward_id, redemption_cost, key_shift"
    };
}

impl RequestRepository for SqliteSongs {
    async fn active_requests(&self) -> Result<Vec<Request>, RepositoryError> {
        let rows: Vec<RequestRow> = sqlx::query_as(concat!(
            "SELECT ",
            request_columns!(),
            " FROM songs_requests WHERE state IN ('queued', 'singing') ORDER BY position"
        ))
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        rows.into_iter().map(Request::try_from).collect()
    }

    async fn sung_requests(&self, limit: u32) -> Result<Vec<Request>, RepositoryError> {
        let rows: Vec<RequestRow> = sqlx::query_as(concat!(
            "SELECT ",
            request_columns!(),
            " FROM songs_requests WHERE state = 'sung' ORDER BY finished_at DESC LIMIT ?"
        ))
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        rows.into_iter().map(Request::try_from).collect()
    }

    async fn add_request(&self, r: &Request, fulfilled: bool) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        insert_request(&mut tx, r).await?;
        if fulfilled && let Some(redemption) = &r.redemption {
            insert_settlement(&mut tx, &fulfilled_on_arrival(redemption), true).await?;
        }
        tx.commit().await.map_err(storage)
    }

    async fn redraw(&self, id: &str, song: &Song) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let old: Option<Option<String>> = sqlx::query_scalar(
            "SELECT song_id FROM songs_requests WHERE id = ? AND state = 'queued'",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(storage)?;
        let Some(old) = old else {
            return Ok(false);
        };
        // The request time stays: the credits find each stream's requesters by it. The KEY was for the song drawn away.
        sqlx::query(
            "UPDATE songs_requests SET song_id = ?, title = ?, artist = ?, key_shift = 0 WHERE id = ?",
        )
            .bind(&song.id)
            .bind(&song.title)
            .bind(&song.artist)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        sqlx::query("UPDATE songs_songs SET request_count = request_count - 1 WHERE id = ? AND request_count > 0")
            .bind(old)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        sqlx::query("UPDATE songs_songs SET request_count = request_count + 1 WHERE id = ?")
            .bind(&song.id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        Ok(true)
    }

    async fn set_key_shift(
        &self,
        id: &str,
        key_shift: i8,
    ) -> Result<Option<bool>, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let state: Option<String> =
            sqlx::query_scalar("SELECT state FROM songs_requests WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(storage)?;
        let Some(state) = state else {
            return Ok(None);
        };
        if !matches!(
            RequestState::parse(&state),
            Some(RequestState::Queued | RequestState::Singing)
        ) {
            return Ok(Some(false));
        }
        sqlx::query("UPDATE songs_requests SET key_shift = ? WHERE id = ?")
            .bind(key_shift)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        Ok(Some(true))
    }

    async fn save_requests(
        &self,
        rs: &[Request],
        settle: &[Settlement],
    ) -> Result<Vec<Settlement>, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let mut kept = Vec::new();
        for s in settle {
            if insert_settlement(&mut tx, s, false).await? {
                kept.push(s.clone());
            }
        }
        for r in rs {
            sqlx::query(
                "UPDATE songs_requests SET state = ?, position = ?, started_at = ?, finished_at = ? WHERE id = ?",
            )
            .bind(r.state.as_str())
            .bind(r.position)
            .bind(r.started_at.map(time))
            .bind(r.finished_at.map(time))
            .bind(&r.id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
            if r.state == RequestState::Sung {
                sqlx::query("UPDATE songs_songs SET last_sung_at = ? WHERE id = ?")
                    .bind(r.finished_at.map(time))
                    .bind(&r.song_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(storage)?;
            }
        }
        tx.commit().await.map_err(storage)?;
        Ok(kept)
    }

    async fn reviews(&self) -> Result<Vec<Review>, RepositoryError> {
        let rows: Vec<ReviewRow> = sqlx::query_as(
            "SELECT id, words, viewer_id, viewer_name, song_id, score, requested_at, redemption_id, reward_id, \
             redemption_cost FROM songs_reviews ORDER BY requested_at, id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        rows.into_iter().map(Review::try_from).collect()
    }

    async fn add_review(&self, r: &Review, fulfilled: bool) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        sqlx::query(
            "INSERT INTO songs_reviews \
             (id, words, viewer_id, viewer_name, song_id, score, requested_at, redemption_id, reward_id, \
             redemption_cost) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&r.id)
        .bind(&r.words)
        .bind(&r.viewer_id)
        .bind(&r.viewer_name)
        .bind(&r.song_id)
        .bind(i64::from(r.score))
        .bind(time(r.requested_at))
        .bind(r.redemption.as_ref().map(|x| &x.id))
        .bind(r.redemption.as_ref().map(|x| &x.reward_id))
        .bind(r.redemption.as_ref().and_then(|x| x.cost))
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        if fulfilled && let Some(redemption) = &r.redemption {
            insert_settlement(&mut tx, &fulfilled_on_arrival(redemption), true).await?;
        }
        tx.commit().await.map_err(storage)
    }

    async fn accept_review(
        &self,
        review_id: &str,
        r: &Request,
        new_song: Option<&Song>,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let gone = sqlx::query("DELETE FROM songs_reviews WHERE id = ?")
            .bind(review_id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?
            .rows_affected()
            == 0;
        if gone {
            return Ok(false);
        }
        if let Some(song) = new_song {
            upsert_song(song).execute(&mut *tx).await.map_err(storage)?;
        }
        insert_request(&mut tx, r).await?;
        tx.commit().await.map_err(storage)?;
        Ok(true)
    }

    async fn delete_review(
        &self,
        id: &str,
        settle: Option<&Settlement>,
    ) -> Result<Option<bool>, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let done = sqlx::query("DELETE FROM songs_reviews WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        if done.rows_affected() == 0 {
            return Ok(None);
        }
        let kept = match settle {
            Some(s) => insert_settlement(&mut tx, s, false).await?,
            None => false,
        };
        tx.commit().await.map_err(storage)?;
        Ok(Some(kept))
    }

    async fn history(&self) -> Result<History, RepositoryError> {
        let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT song_id, MAX(requested_at), MAX(CASE WHEN random THEN requested_at END) \
             FROM songs_requests WHERE song_id IS NOT NULL GROUP BY song_id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        let mut history = History::default();
        for (song, any, random) in rows {
            if let Some(t) = parse_time(&any) {
                history.last_requested.insert(song.clone(), t);
            }
            if let Some(t) = random.as_deref().and_then(parse_time) {
                history.last_random.insert(song, t);
            }
        }
        Ok(history)
    }

    async fn known_redemption(&self, id: &str) -> Result<bool, RepositoryError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM songs_requests WHERE redemption_id = ?1) \
             OR EXISTS (SELECT 1 FROM songs_reviews WHERE redemption_id = ?1) \
             OR EXISTS (SELECT 1 FROM songs_settlements WHERE redemption_id = ?1)",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(storage)
    }

    async fn add_settlement(&self, s: &Settlement, done: bool) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let added = insert_settlement(&mut tx, s, done).await?;
        tx.commit().await.map_err(storage)?;
        Ok(added)
    }

    async fn pending_settlements(&self) -> Result<Vec<Settlement>, RepositoryError> {
        let rows: Vec<SettlementRow> = sqlx::query_as(
            "SELECT redemption_id, reward_id, fulfil, viewer_name, asked FROM songs_settlements \
             WHERE state = 'pending' ORDER BY decided_at",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        Ok(rows
            .into_iter()
            .map(|(id, reward_id, fulfil, viewer, asked)| Settlement {
                redemption: Redemption {
                    id,
                    reward_id,
                    cost: None,
                },
                fulfil,
                viewer,
                asked,
            })
            .collect())
    }

    async fn finish_settlement(
        &self,
        redemption_id: &str,
        error: Option<&str>,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE songs_settlements SET state = CASE WHEN ?2 IS NULL THEN 'done' ELSE 'failed' END, error = ?2 \
             WHERE redemption_id = ?1 AND state = 'pending'",
        )
        .bind(redemption_id)
        .bind(error)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn settled_elsewhere(&self, s: &Settlement) -> Result<bool, RepositoryError> {
        let id = &s.redemption.id;
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let requests = sqlx::query(
            "UPDATE songs_requests SET redemption_id = NULL, reward_id = NULL \
             WHERE redemption_id = ? AND state IN ('queued', 'singing')",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        let reviews = sqlx::query(
            "UPDATE songs_reviews SET redemption_id = NULL, reward_id = NULL WHERE redemption_id = ?",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        let let_go = requests.rows_affected() + reviews.rows_affected() > 0;
        if let_go {
            // Still known once nothing holds it, so Twitch sending it again never queues it again.
            insert_settlement(&mut tx, s, true).await?;
        }
        let done = sqlx::query(
            "UPDATE songs_settlements SET state = 'done', error = NULL \
             WHERE redemption_id = ? AND state IN ('pending', 'failed')",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        Ok(let_go || done.rows_affected() > 0)
    }

    async fn refused_settlements(&self, limit: u32) -> Result<Vec<Unsettled>, RepositoryError> {
        let rows: Vec<(String, bool, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT redemption_id, fulfil, viewer_name, asked FROM songs_settlements \
             WHERE state = 'failed' ORDER BY decided_at DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        Ok(rows
            .into_iter()
            .map(|(redemption_id, fulfil, viewer, asked)| Unsettled {
                redemption_id,
                fulfil,
                viewer,
                asked,
            })
            .collect())
    }

    async fn dismiss_refused_settlements(
        &self,
        redemption_ids: &[String],
    ) -> Result<(), RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        for id in redemption_ids {
            sqlx::query(
                "UPDATE songs_settlements SET state = 'done' WHERE redemption_id = ? AND state = 'failed'",
            )
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        }
        tx.commit().await.map_err(storage)
    }
}

/// `redemption_id, reward_id, fulfil, viewer_name, asked`.
type SettlementRow = (String, String, bool, Option<String>, Option<String>);

/// The settlement of a redemption whose reward skips the queue.
fn fulfilled_on_arrival(redemption: &Redemption) -> Settlement {
    Settlement {
        redemption: redemption.clone(),
        fulfil: true,
        viewer: None,
        asked: None,
    }
}

/// Keeps what a redemption came to, to send to Twitch unless Twitch has it `done`; `false` when it was decided already
/// (nothing changes).
async fn insert_settlement(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    s: &Settlement,
    done: bool,
) -> Result<bool, RepositoryError> {
    let added = sqlx::query(
        "INSERT INTO songs_settlements (redemption_id, reward_id, fulfil, state, viewer_name, asked, decided_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT (redemption_id) DO NOTHING",
    )
    .bind(&s.redemption.id)
    .bind(&s.redemption.reward_id)
    .bind(s.fulfil)
    .bind(if done { "done" } else { "pending" })
    .bind(&s.viewer)
    .bind(&s.asked)
    .bind(time(Timestamp::now()))
    .execute(&mut **tx)
    .await
    .map_err(storage)?;
    Ok(added.rows_affected() > 0)
}

#[derive(sqlx::FromRow)]
struct ReviewRow {
    id: String,
    words: String,
    viewer_id: Option<String>,
    viewer_name: Option<String>,
    song_id: Option<String>,
    score: i64,
    requested_at: String,
    redemption_id: Option<String>,
    reward_id: Option<String>,
    redemption_cost: Option<u32>,
}

impl TryFrom<ReviewRow> for Review {
    type Error = RepositoryError;
    fn try_from(r: ReviewRow) -> Result<Self, RepositoryError> {
        let bad = || RepositoryError(format!("songs_reviews row {} is malformed", r.id));
        Ok(Review {
            score: u8::try_from(r.score).map_err(|_| bad())?,
            requested_at: parse_time(&r.requested_at).ok_or_else(bad)?,
            id: r.id,
            words: r.words,
            viewer_id: r.viewer_id,
            viewer_name: r.viewer_name,
            song_id: r.song_id,
            redemption: redemption(r.redemption_id, r.reward_id, r.redemption_cost),
        })
    }
}

/// Adds a song, or changes the one with its ID.
fn upsert_song(
    s: &Song,
) -> sqlx::query::Query<'_, sqlx::Sqlite, <sqlx::Sqlite as sqlx::Database>::Arguments> {
    sqlx::query(
        "INSERT INTO songs_songs (id, title, artist, song_key, category_id, youtube_url, last_sung_at, request_count) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT (id) DO UPDATE SET title = excluded.title, artist = excluded.artist, \
         song_key = excluded.song_key, category_id = excluded.category_id, youtube_url = excluded.youtube_url",
    )
    .bind(&s.id)
    .bind(&s.title)
    .bind(&s.artist)
    .bind(song_key(&s.title, &s.artist))
    .bind(&s.category_id)
    .bind(&s.youtube_url)
    .bind(s.last_sung_at.map(time))
    .bind(i64::from(s.request_count))
}

/// Inserts a queued request and counts it on its song.
async fn insert_request(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    r: &Request,
) -> Result<(), RepositoryError> {
    sqlx::query(concat!(
        "INSERT INTO songs_requests (",
        request_columns!(),
        ") VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
    ))
    .bind(&r.id)
    .bind(&r.song_id)
    .bind(&r.title)
    .bind(&r.artist)
    .bind(&r.viewer_id)
    .bind(&r.viewer_name)
    .bind(r.by_hand)
    .bind(r.state.as_str())
    .bind(r.position)
    .bind(time(r.requested_at))
    .bind(r.started_at.map(time))
    .bind(r.finished_at.map(time))
    .bind(r.random)
    .bind(r.redemption.as_ref().map(|x| &x.id))
    .bind(r.redemption.as_ref().map(|x| &x.reward_id))
    .bind(r.redemption.as_ref().and_then(|x| x.cost))
    .bind(r.key_shift)
    .execute(&mut **tx)
    .await
    .map_err(storage)?;
    sqlx::query("UPDATE songs_songs SET request_count = request_count + 1 WHERE id = ?")
        .bind(&r.song_id)
        .execute(&mut **tx)
        .await
        .map_err(storage)?;
    Ok(())
}

/// How many songs were finished (唱完了) from `from` until `until` (open end when `None`).
pub async fn count_sung_between(
    pool: &SqlitePool,
    from: Timestamp,
    until: Option<Timestamp>,
) -> Result<u32, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM songs_requests WHERE state = 'sung' \
         AND finished_at >= ?1 AND (?2 IS NULL OR finished_at < ?2)",
    )
    .bind(time(from))
    .bind(until.map(time))
    .fetch_one(pool)
    .await
}

/// The viewers who requested songs from chat from `from` until `until` (open end when `None`), each once as Twitch user
/// ID and the name of their first request, first request first. The streamer's own picks (`by_hand`) and removed requests are left out;
/// simulated chat never queues.
pub async fn requesters_between(
    pool: &SqlitePool,
    from: Timestamp,
    until: Option<Timestamp>,
) -> Result<Vec<(String, String)>, sqlx::Error> {
    // SQLite takes the bare `viewer_name` from the row `MIN` picks.
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT viewer_id, viewer_name, MIN(requested_at) FROM songs_requests WHERE NOT by_hand AND state <> 'removed' \
         AND viewer_id IS NOT NULL AND viewer_name IS NOT NULL \
         AND requested_at >= ?1 AND (?2 IS NULL OR requested_at < ?2) \
         GROUP BY viewer_id ORDER BY MIN(requested_at)",
    )
    .bind(time(from))
    .bind(until.map(time))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id, name, _)| (id, name)).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use std::str::FromStr;

    #[tokio::test]
    async fn requesters_are_viewers_from_chat_whose_requests_were_not_removed() {
        let pool = pool().await;
        // (viewer_id, name, by_hand, state, minute)
        for (i, (viewer, name, by_hand, state, minute)) in [
            (Some("1"), "小魚", false, "sung", 5),
            (Some("2"), "橘子", false, "queued", 3),
            (Some("1"), "小魚改名", false, "queued", 7),
            (Some("3"), "阿凱", true, "sung", 4),
            (None, "手動", true, "sung", 4),
            (Some("4"), "取消", false, "removed", 6),
            (Some("5"), "太早", false, "sung", 0),
            (Some("6"), "太晚", false, "queued", 30),
        ]
        .into_iter()
        .enumerate()
        {
            sqlx::query(
                "INSERT INTO songs_requests (id, title, viewer_id, viewer_name, by_hand, state, position, requested_at) \
                 VALUES (?, 'song', ?, ?, ?, ?, ?, ?)",
            )
            .bind(i.to_string())
            .bind(viewer)
            .bind(name)
            .bind(by_hand)
            .bind(state)
            .bind(i as i64)
            .bind(format!("2026-11-21T10:{minute:02}:00.000000Z"))
            .execute(&pool)
            .await
            .unwrap();
        }
        let at = |minute: u32| {
            format!("2026-11-21T10:{minute:02}:00Z")
                .parse::<Timestamp>()
                .unwrap()
        };
        let names = |found: Vec<(String, String)>| {
            found.into_iter().map(|(_, name)| name).collect::<Vec<_>>()
        };
        assert_eq!(
            names(
                requesters_between(&pool, at(1), Some(at(20)))
                    .await
                    .unwrap()
            ),
            ["橘子", "小魚"]
        );
        assert_eq!(
            names(requesters_between(&pool, at(1), None).await.unwrap()),
            ["橘子", "小魚", "太晚"],
            "a live stream has no end yet"
        );
    }

    #[tokio::test]
    async fn a_requests_key_starts_at_0_after_the_upgrade_and_outlives_a_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let options = SqliteConnectOptions::new()
            .filename(tmp.path().join("songs.db"))
            .create_if_missing(true)
            .foreign_keys(true);
        let open = async || {
            SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(options.clone())
                .await
                .unwrap()
        };
        // A database from before the KEY: every migration before it, and a request written then.
        let pool = open().await;
        let migrations: Vec<_> = MIGRATOR.iter().collect();
        let at = migrations
            .iter()
            .position(|m| m.sql.as_str().contains("key_shift"))
            .expect("a migration adds the KEY");
        let (earlier, later) = migrations.split_at(at);
        for m in earlier {
            sqlx::raw_sql(m.sql.clone()).execute(&pool).await.unwrap();
        }
        sqlx::query(
            "INSERT INTO songs_requests (id, title, state, position, requested_at) \
             VALUES ('old', '晴天', 'queued', 1, '2026-12-01T10:00:00.000000Z')",
        )
        .execute(&pool)
        .await
        .unwrap();
        for m in later {
            sqlx::raw_sql(m.sql.clone()).execute(&pool).await.unwrap();
        }
        let songs = SqliteSongs::new(pool.clone());
        assert_eq!(songs.active_requests().await.unwrap()[0].key_shift, 0);

        assert_eq!(songs.set_key_shift("old", -4).await.unwrap(), Some(true));
        pool.close().await;
        let songs = SqliteSongs::new(open().await);
        assert_eq!(songs.active_requests().await.unwrap()[0].key_shift, -4);
        assert_eq!(songs.set_key_shift("gone", 1).await.unwrap(), None);
    }

    /// A migrated database in memory, with foreign keys on as the Host opens it.
    pub(crate) async fn pool() -> SqlitePool {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .unwrap()
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        pool
    }
}
