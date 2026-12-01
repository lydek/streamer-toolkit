//! Shoutouts in SQLite (`clip_shoutouts`).

use sqlx::{SqlitePool, migrate::Migrator};

use crate::application::shoutouts::{
    Channel, RepositoryError, Shoutout, ShoutoutChannel, ShoutoutClip, ShoutoutRepository,
};

pub static MIGRATOR: Migrator = sqlx::migrate!();

pub struct SqliteShoutouts {
    pool: SqlitePool,
}

impl SqliteShoutouts {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

/// The columns, as a literal so the queries stay static strings.
macro_rules! columns {
    () => {
        "id, session, at, channel_id, channel_login, channel_name, clip_id, clip_title, clip_duration_ms, \
         shoutout_error, raid"
    };
}

// Thin module: the row is the model.
#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    session: Option<String>,
    at: String,
    channel_id: String,
    channel_login: String,
    channel_name: String,
    clip_id: Option<String>,
    clip_title: Option<String>,
    clip_duration_ms: Option<i64>,
    shoutout_error: Option<String>,
    raid: bool,
}

impl From<Row> for Shoutout {
    fn from(r: Row) -> Self {
        let clip = match (r.clip_id, r.clip_title, r.clip_duration_ms) {
            (Some(id), Some(title), Some(ms)) => Some(ShoutoutClip {
                id,
                title,
                duration_ms: ms.max(0) as u64,
            }),
            _ => None,
        };
        Shoutout {
            id: r.id,
            session: r.session,
            at: r.at,
            channel: Channel {
                id: r.channel_id,
                login: r.channel_login,
                display_name: r.channel_name,
            },
            clip,
            shoutout_error: r.shoutout_error,
            raid: r.raid,
        }
    }
}

fn storage(e: sqlx::Error) -> RepositoryError {
    RepositoryError(e.to_string())
}

impl ShoutoutRepository for SqliteShoutouts {
    async fn insert(&self, s: &Shoutout) -> Result<(), RepositoryError> {
        sqlx::query(concat!(
            "INSERT INTO clip_shoutouts (",
            columns!(),
            ") VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        ))
        .bind(&s.id)
        .bind(&s.session)
        .bind(&s.at)
        .bind(&s.channel.id)
        .bind(&s.channel.login)
        .bind(&s.channel.display_name)
        .bind(s.clip.as_ref().map(|c| &c.id))
        .bind(s.clip.as_ref().map(|c| &c.title))
        .bind(s.clip.as_ref().map(|c| c.duration_ms as i64))
        .bind(&s.shoutout_error)
        .bind(s.raid)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn list(&self, session: Option<&str>) -> Result<Vec<Shoutout>, RepositoryError> {
        // `IS` also matches NULL, for shoutouts made before the first stream.
        let rows: Vec<Row> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM clip_shoutouts WHERE session IS ? ORDER BY id DESC"
        ))
        .bind(session)
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    async fn get(&self, id: &str) -> Result<Option<Shoutout>, RepositoryError> {
        let row: Option<Row> = sqlx::query_as(concat!(
            "SELECT ",
            columns!(),
            " FROM clip_shoutouts WHERE id = ?"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?;
        Ok(row.map(Into::into))
    }

    async fn channels(&self, limit: u32) -> Result<Vec<ShoutoutChannel>, RepositoryError> {
        // UUID v7: the largest ID is the latest shoutout, whose login and name are the channel's latest.
        let rows: Vec<(String, String, String, String, i64)> = sqlx::query_as(
            "SELECT s.channel_id, s.channel_login, s.channel_name, s.at, g.n              FROM (SELECT channel_id, MAX(id) AS last_id, COUNT(*) AS n FROM clip_shoutouts                    GROUP BY channel_id ORDER BY last_id DESC LIMIT ?) g              JOIN clip_shoutouts s ON s.id = g.last_id ORDER BY g.last_id DESC",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(storage)?;
        Ok(rows
            .into_iter()
            .map(|(id, login, display_name, last_at, n)| ShoutoutChannel {
                channel: Channel {
                    id,
                    login,
                    display_name,
                },
                count: u32::try_from(n).unwrap_or(u32::MAX),
                last_at,
            })
            .collect())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    pub(crate) async fn pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        pool
    }

    fn shoutout(id: &str, session: Option<&str>, clip: bool) -> Shoutout {
        Shoutout {
            id: id.into(),
            session: session.map(Into::into),
            at: "2026-11-30T12:00:00.000Z".into(),
            channel: Channel {
                id: "12826".into(),
                login: "twitch".into(),
                display_name: "<b>Twitch</b>".into(),
            },
            clip: clip.then(|| ShoutoutClip {
                id: "Clip".into(),
                title: "Title".into(),
                duration_ms: 30_000,
            }),
            shoutout_error: (!clip).then(|| "shoutout.cooldown".into()),
            raid: !clip,
        }
    }

    #[tokio::test]
    async fn shoutouts_are_kept_per_session_newest_first() {
        let repo = SqliteShoutouts::new(pool().await);
        let (a, b, c, d) = (
            shoutout("01a", Some("s1"), true),
            shoutout("01b", Some("s1"), false),
            shoutout("01c", Some("s2"), true),
            shoutout("01d", None, true),
        );
        for s in [&a, &b, &c, &d] {
            repo.insert(s).await.unwrap();
        }
        assert_eq!(
            repo.list(Some("s1")).await.unwrap(),
            vec![b.clone(), a.clone()]
        );
        assert_eq!(repo.list(Some("s2")).await.unwrap(), vec![c]);
        assert_eq!(repo.list(None).await.unwrap(), vec![d]);
        assert_eq!(repo.list(Some("s3")).await.unwrap(), vec![]);
        assert_eq!(repo.get("01b").await.unwrap(), Some(b));
        assert_eq!(repo.get("nope").await.unwrap(), None);
    }

    #[tokio::test]
    async fn channels_are_one_each_with_the_latest_name_latest_first() {
        let repo = SqliteShoutouts::new(pool().await);
        let renamed = |id: &str, login: &str, at: &str| Shoutout {
            at: at.into(),
            channel: Channel {
                id: "12826".into(),
                login: login.into(),
                display_name: login.to_uppercase(),
            },
            ..shoutout(id, Some("s1"), true)
        };
        let other = Shoutout {
            channel: Channel {
                id: "999".into(),
                login: "pianocat".into(),
                display_name: "鋼琴貓".into(),
            },
            ..shoutout("01b", None, false)
        };
        for s in [
            &renamed("01a", "twitch", "2026-11-30T12:00:00.000Z"),
            &other,
            &renamed("01c", "twitch_tw", "2026-12-01T12:00:00.000Z"),
        ] {
            repo.insert(s).await.unwrap();
        }
        let list = repo.channels(50).await.unwrap();
        assert_eq!(
            list,
            vec![
                ShoutoutChannel {
                    channel: Channel {
                        id: "12826".into(),
                        login: "twitch_tw".into(),
                        display_name: "TWITCH_TW".into(),
                    },
                    count: 2,
                    last_at: "2026-12-01T12:00:00.000Z".into(),
                },
                ShoutoutChannel {
                    channel: other.channel.clone(),
                    count: 1,
                    last_at: other.at.clone(),
                },
            ]
        );
        assert_eq!(repo.channels(1).await.unwrap(), list[..1]);
    }
}
