//! Viewers in SQLite (`viewers`).

use sqlx::{SqliteConnection, SqlitePool, migrate::Migrator};

use crate::application::{Pending, Recorded, RepositoryError, ViewerRepository};
use crate::domain::{self, InvalidGroup};
use toolkit_core::time::{self, Timestamp};

pub static MIGRATOR: Migrator = sqlx::migrate!();

pub(crate) struct SqliteViewers {
    pool: SqlitePool,
}

impl SqliteViewers {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

fn storage(e: impl std::fmt::Display) -> RepositoryError {
    RepositoryError(e.to_string())
}

impl ViewerRepository for SqliteViewers {
    async fn record(&self, sightings: &[Pending]) -> Result<Vec<Recorded>, RepositoryError> {
        let mut tx = self.pool.begin().await.map_err(storage)?;
        let mut results = Vec::with_capacity(sightings.len());
        for pending in sightings {
            results.push(record_sighting(&mut tx, pending).await?);
        }
        tx.commit().await.map_err(storage)?;
        Ok(results)
    }

    async fn set_avatar(&self, user_id: &str, url: &str) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE viewers SET avatar_url = ?, next_attempt_at = NULL WHERE twitch_user_id = ?",
        )
        .bind(url)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn due_avatars(
        &self,
        now: Timestamp,
        limit: u32,
    ) -> Result<Vec<String>, RepositoryError> {
        // Never tried first (NULL), then the longest overdue.
        sqlx::query_scalar(
            "SELECT twitch_user_id FROM viewers WHERE avatar_url IS NULL \
             AND (next_attempt_at IS NULL OR next_attempt_at <= ?) \
             ORDER BY next_attempt_at, rowid LIMIT ?",
        )
        .bind(time::micros(now))
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(storage)
    }

    async fn postpone_avatars(
        &self,
        ids: &[String],
        until: Timestamp,
    ) -> Result<(), RepositoryError> {
        let mut q =
            sqlx::QueryBuilder::<sqlx::Sqlite>::new("UPDATE viewers SET next_attempt_at = ");
        q.push_bind(time::micros(until));
        q.push(" WHERE twitch_user_id IN (");
        let mut list = q.separated(", ");
        for id in ids {
            list.push_bind(id);
        }
        q.push(")");
        q.build().execute(&self.pool).await.map_err(storage)?;
        Ok(())
    }

    async fn next_avatar_at(&self) -> Result<Option<Timestamp>, RepositoryError> {
        let next: Option<String> =
            sqlx::query_scalar("SELECT MIN(next_attempt_at) FROM viewers WHERE avatar_url IS NULL")
                .fetch_one(&self.pool)
                .await
                .map_err(storage)?;
        Ok(next.and_then(|t| t.parse().ok()))
    }
}

async fn record_sighting(
    conn: &mut SqliteConnection,
    pending: &Pending,
) -> Result<Recorded, RepositoryError> {
    let s = &pending.sighting;
    let role = |f: fn(&crate::domain::Roles) -> bool| s.roles.as_ref().map(f);
    // A NULL role (not shown by this event) keeps the stored one; a new viewer starts without roles.
    // A new row's first sighting is the entry's earliest; an existing row keeps its earlier first sighting.
    // The caller holds a transaction. Two sightings can have the same timestamp.
    // Read before the update below changes it: the chat bot's 回訪 counts from it.
    let last_seen: Option<String> =
        sqlx::query_scalar("SELECT last_seen_at FROM viewers WHERE twitch_user_id = ?")
            .bind(&s.user_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(storage)?;
    let no_avatar: bool = sqlx::query_scalar(
            "INSERT INTO viewers (twitch_user_id, login, display_name, broadcaster, moderator, vip, subscriber, \
             first_seen_at, last_seen_at) \
             VALUES (?1, ?2, ?3, COALESCE(?4, 0), COALESCE(?5, 0), COALESCE(?6, 0), COALESCE(?7, 0), ?8, ?9) \
             ON CONFLICT (twitch_user_id) DO UPDATE SET login = excluded.login, \
             display_name = excluded.display_name, last_seen_at = excluded.last_seen_at, \
             broadcaster = COALESCE(?4, broadcaster), moderator = COALESCE(?5, moderator), \
             vip = COALESCE(?6, vip), subscriber = COALESCE(?7, subscriber) \
             RETURNING avatar_url IS NULL",
        )
        .bind(&s.user_id)
        .bind(&s.login)
        .bind(&s.name)
        .bind(role(|r| r.broadcaster))
        .bind(role(|r| r.moderator))
        .bind(role(|r| r.vip))
        .bind(role(|r| r.subscriber))
        .bind(time::micros(pending.first))
        .bind(time::micros(pending.last))
        .fetch_one(conn)
        .await
        .map_err(storage)?;
    Ok(Recorded {
        no_avatar,
        new: last_seen.is_none(),
        last_seen_before: last_seen.and_then(|t| t.parse::<Timestamp>().ok()),
    })
}

/// SQLite binds at most 32,766 parameters in one statement, so longer ID lists are asked for in parts.
const IDS_PER_QUERY: usize = 10_000;

/// The rows of `select`, which ends where its list of IDs starts, for all of `ids`.
async fn rows_of<T>(
    pool: &SqlitePool,
    select: &'static str,
    ids: &[String],
) -> Result<Vec<T>, sqlx::Error>
where
    T: for<'r> sqlx::FromRow<'r, sqlx::sqlite::SqliteRow> + Send + Unpin,
{
    let mut found = Vec::new();
    for part in ids.chunks(IDS_PER_QUERY) {
        let mut q = sqlx::QueryBuilder::<sqlx::Sqlite>::new(select);
        let mut list = q.separated(", ");
        for id in part {
            list.push_bind(id);
        }
        q.push(")");
        found.extend(q.build_query_as::<T>().fetch_all(pool).await?);
    }
    Ok(found)
}

/// The stored avatars of `ids` (Twitch user IDs); viewers without one are left out.
pub async fn avatars(
    pool: &SqlitePool,
    ids: &[String],
) -> Result<std::collections::HashMap<String, String>, sqlx::Error> {
    let rows: Vec<(String, String)> = rows_of(
        pool,
        "SELECT twitch_user_id, avatar_url FROM viewers WHERE avatar_url IS NOT NULL AND twitch_user_id IN (",
        ids,
    )
    .await?;
    Ok(rows.into_iter().collect())
}

/// A viewer's names, for other modules to show next to their own records (they never read this table).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerName {
    pub twitch_user_id: String,
    pub login: String,
    pub display_name: String,
}

/// A LIKE pattern finding `query` anywhere, matched literally: `%`, `_` and the escape character `!` lose their
/// LIKE meaning.
fn like_pattern(query: &str) -> String {
    format!(
        "%{}%",
        query
            .replace('!', "!!")
            .replace('%', "!%")
            .replace('_', "!_")
    )
}

/// A Twitch role the viewer list can be narrowed to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleFilter {
    Broadcaster,
    Moderator,
    Vip,
    Subscriber,
    /// Marked as a test account.
    Test,
}

/// The column the viewer list is ordered by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortBy {
    #[default]
    LastSeen,
    FirstSeen,
    /// The display name, ASCII letters ignoring case.
    Name,
}

/// Which page of the viewer list to read.
#[derive(Debug, Clone, Default)]
pub struct Listing<'a> {
    pub sort: SortBy,
    /// `false`: descending, so the default is most recently seen first.
    pub ascending: bool,
    /// Part of the login or display name (ASCII letters ignoring case); blank lists everyone.
    pub search: &'a str,
    pub role: Option<RoleFilter>,
    /// Only the members of this custom group.
    pub group: Option<&'a str>,
    /// Only viewers first seen at this time or later.
    pub new_since: Option<Timestamp>,
    pub offset: u32,
    pub limit: u32,
}

/// One viewer of the directory; `None` for someone never seen.
pub async fn find(
    pool: &SqlitePool,
    twitch_user_id: &str,
) -> Result<Option<ViewerRow>, sqlx::Error> {
    let mut row: Option<ViewerRow> = sqlx::query_as(
        "SELECT twitch_user_id, login, display_name, avatar_url, broadcaster, moderator, vip, subscriber, is_test, first_seen_at, \
         last_seen_at FROM viewers WHERE twitch_user_id = ?",
    )
    .bind(twitch_user_id)
    .fetch_optional(pool)
    .await?;
    row.iter_mut().for_each(millis_times);
    Ok(row)
}

/// The Twitch user IDs of the test accounts.
pub async fn test_ids(pool: &SqlitePool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT twitch_user_id FROM viewers WHERE is_test")
        .fetch_all(pool)
        .await
}

/// Marks or unmarks a test account, noting it in the history when that changes anything; `false` for someone not
/// in the directory.
pub async fn set_test(
    pool: &SqlitePool,
    twitch_user_id: &str,
    test: bool,
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let changed =
        sqlx::query("UPDATE viewers SET is_test = ?1 WHERE twitch_user_id = ?2 AND is_test <> ?1")
            .bind(test)
            .bind(twitch_user_id)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            == 1;
    if changed {
        let kind = if test {
            ChangeKind::MarkedTest
        } else {
            ChangeKind::UnmarkedTest
        };
        note(&mut tx, twitch_user_id, kind, None).await?;
        tx.commit().await?;
        return Ok(true);
    }
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM viewers WHERE twitch_user_id = ?)")
        .bind(twitch_user_id)
        .fetch_one(&mut *tx)
        .await
}

/// Adds a line to the history of the viewer list.
async fn note(
    tx: &mut SqliteConnection,
    twitch_user_id: &str,
    kind: ChangeKind,
    group_name: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO viewer_changes (id, twitch_user_id, kind, group_name, changed_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(uuid::Uuid::now_v7().to_string())
    .bind(twitch_user_id)
    .bind(kind.as_str())
    .bind(group_name)
    .bind(time::micros(Timestamp::now()))
    .execute(tx)
    .await?;
    Ok(())
}

/// How long a line of the viewer list's history is kept.
pub(crate) const CHANGES_KEPT: time::SignedDuration = time::days(180);

/// Deletes the history lines from before `cutoff`; returns how many.
pub(crate) async fn delete_changes_before(
    pool: &SqlitePool,
    cutoff: Timestamp,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query("DELETE FROM viewer_changes WHERE changed_at < ?")
        .bind(time::micros(cutoff))
        .execute(pool)
        .await?;
    Ok(done.rows_affected())
}

/// Takes someone out of the directory, with their groups, test flag and history here; `false` when they are not in it. Seen
/// again, they come back as a new viewer. Other modules' records of them stay.
pub async fn delete(pool: &SqlitePool, twitch_user_id: &str) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    for sql in [
        "DELETE FROM viewer_changes WHERE twitch_user_id = ?",
        "DELETE FROM viewer_group_members WHERE twitch_user_id = ?",
    ] {
        sqlx::query(sql)
            .bind(twitch_user_id)
            .execute(&mut *tx)
            .await?;
    }
    let found = sqlx::query("DELETE FROM viewers WHERE twitch_user_id = ?")
        .bind(twitch_user_id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 1;
    tx.commit().await?;
    Ok(found)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    MarkedTest,
    UnmarkedTest,
    /// Added to a custom group.
    Joined,
    /// Taken out of one.
    Left,
}

impl ChangeKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::MarkedTest => "marked_test",
            Self::UnmarkedTest => "unmarked_test",
            Self::Joined => "joined",
            Self::Left => "left",
        }
    }
}

/// One change made in the viewer list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub twitch_user_id: String,
    /// Raw viewer text.
    pub display_name: String,
    pub kind: ChangeKind,
    /// The group joined or left, as it was called then.
    pub group_name: Option<String>,
    /// UTC, RFC 3339.
    pub at: String,
}

/// The latest `limit` changes, newest first; only this viewer's when given.
pub async fn changes(
    pool: &SqlitePool,
    twitch_user_id: Option<&str>,
    limit: u32,
) -> Result<Vec<Change>, sqlx::Error> {
    let rows: Vec<(String, String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT c.twitch_user_id, v.display_name, c.kind, c.group_name, c.changed_at FROM viewer_changes c \
         JOIN viewers v ON v.twitch_user_id = c.twitch_user_id WHERE ?1 IS NULL OR c.twitch_user_id = ?1 \
         ORDER BY c.changed_at DESC, c.id DESC LIMIT ?2",
    )
    .bind(twitch_user_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(twitch_user_id, display_name, kind, group_name, at)| {
            use ChangeKind::{Joined, Left, MarkedTest, UnmarkedTest};
            let kind = [MarkedTest, UnmarkedTest, Joined, Left]
                .into_iter()
                .find(|k| k.as_str() == kind)?;
            Some(Change {
                twitch_user_id,
                display_name,
                kind,
                group_name,
                at: at.parse::<Timestamp>().map(time::millis).unwrap_or(at),
            })
        })
        .collect())
}

/// A custom group. `name` is the streamer's text: render it as text.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Group {
    pub id: String,
    pub name: String,
    /// `#rrggbb`.
    pub color: String,
    pub show_in_chat: bool,
    pub members: i64,
}

/// Every custom group with how many viewers are in it, oldest first.
pub async fn groups(pool: &SqlitePool) -> Result<Vec<Group>, sqlx::Error> {
    sqlx::query_as(
        "SELECT g.id, g.name, g.color, g.show_in_chat, \
         (SELECT COUNT(*) FROM viewer_group_members m WHERE m.group_id = g.id) AS members \
         FROM viewer_groups g ORDER BY g.id",
    )
    .fetch_all(pool)
    .await
}

/// The group IDs of each of these viewers who is in one.
pub async fn memberships(
    pool: &SqlitePool,
    twitch_user_ids: &[String],
) -> Result<std::collections::HashMap<String, Vec<String>>, sqlx::Error> {
    let mut of = std::collections::HashMap::<String, Vec<String>>::new();
    if twitch_user_ids.is_empty() {
        return Ok(of);
    }
    let mut q = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT twitch_user_id, group_id FROM viewer_group_members WHERE twitch_user_id IN (",
    );
    let mut list = q.separated(", ");
    for id in twitch_user_ids {
        list.push_bind(id);
    }
    q.push(") ORDER BY group_id");
    let rows: Vec<(String, String)> = q.build_query_as().fetch_all(pool).await?;
    for (viewer, group) in rows {
        of.entry(viewer).or_default().push(group);
    }
    Ok(of)
}

#[derive(Debug, thiserror::Error)]
pub enum GroupError {
    #[error("group rule broken: {0:?}")]
    Invalid(InvalidGroup),
    #[error("no such group")]
    NotFound,
    #[error(transparent)]
    Storage(#[from] sqlx::Error),
}

impl From<InvalidGroup> for GroupError {
    fn from(e: InvalidGroup) -> Self {
        Self::Invalid(e)
    }
}

/// Every group's ID and name, inside a write.
async fn group_names(tx: &mut SqliteConnection) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT id, name FROM viewer_groups")
        .fetch_all(tx)
        .await
}

/// Adds a group, shown in chat.
pub async fn create_group(pool: &SqlitePool, name: &str, color: &str) -> Result<Group, GroupError> {
    let mut tx = pool.begin().await?;
    let taken: Vec<String> = group_names(&mut tx)
        .await?
        .into_iter()
        .map(|g| g.1)
        .collect();
    let (name, color) = domain::group(name, color, &taken)?;
    domain::room_for_group(taken.len())?;
    let id = uuid::Uuid::now_v7().to_string();
    sqlx::query("INSERT INTO viewer_groups (id, name, color) VALUES (?, ?, ?)")
        .bind(&id)
        .bind(&name)
        .bind(&color)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Group {
        id,
        name,
        color,
        show_in_chat: true,
        members: 0,
    })
}

pub async fn update_group(
    pool: &SqlitePool,
    id: &str,
    name: &str,
    color: &str,
    show_in_chat: bool,
) -> Result<(), GroupError> {
    let mut tx = pool.begin().await?;
    let groups = group_names(&mut tx).await?;
    if !groups.iter().any(|g| g.0 == id) {
        return Err(GroupError::NotFound);
    }
    let others: Vec<String> = groups
        .into_iter()
        .filter(|g| g.0 != id)
        .map(|g| g.1)
        .collect();
    let (name, color) = domain::group(name, color, &others)?;
    sqlx::query("UPDATE viewer_groups SET name = ?, color = ?, show_in_chat = ? WHERE id = ?")
        .bind(name)
        .bind(color)
        .bind(show_in_chat)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Removes a group and its memberships; the viewers stay. `false` when there is none.
pub async fn delete_group(pool: &SqlitePool, id: &str) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM viewer_group_members WHERE group_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let found = sqlx::query("DELETE FROM viewer_groups WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 1;
    tx.commit().await?;
    Ok(found)
}

/// Puts a viewer of the directory into a group or takes them out, noting it in the history when that changes
/// anything; `false` when there is no such viewer or group.
pub async fn set_member(
    pool: &SqlitePool,
    group_id: &str,
    twitch_user_id: &str,
    member: bool,
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let name: Option<String> = sqlx::query_scalar(
        "SELECT g.name FROM viewer_groups g, viewers v WHERE g.id = ? AND v.twitch_user_id = ?",
    )
    .bind(group_id)
    .bind(twitch_user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(name) = name else {
        return Ok(false);
    };
    let sql = if member {
        "INSERT INTO viewer_group_members (group_id, twitch_user_id) VALUES (?, ?) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM viewer_group_members WHERE group_id = ? AND twitch_user_id = ?"
    };
    let changed = sqlx::query(sql)
        .bind(group_id)
        .bind(twitch_user_id)
        .execute(&mut *tx)
        .await?
        .rows_affected()
        == 1;
    if changed {
        let kind = if member {
            ChangeKind::Joined
        } else {
            ChangeKind::Left
        };
        note(&mut tx, twitch_user_id, kind, Some(&name)).await?;
        tx.commit().await?;
    }
    Ok(true)
}

/// Who is in which group shown in chat: Twitch user ID, group ID, name and colour, groups oldest first.
pub async fn shown_groups(
    pool: &SqlitePool,
) -> Result<Vec<(String, String, String, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT m.twitch_user_id, g.id, g.name, g.color FROM viewer_group_members m \
         JOIN viewer_groups g ON g.id = m.group_id WHERE g.show_in_chat ORDER BY g.id",
    )
    .fetch_all(pool)
    .await
}

/// The stored times as the API gives them: to the millisecond.
fn millis_times(row: &mut ViewerRow) {
    for at in [&mut row.first_seen_at, &mut row.last_seen_at] {
        if let Ok(parsed) = at.parse::<Timestamp>() {
            *at = time::millis(parsed);
        }
    }
}

/// One viewer of the list. Names are raw viewer text.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ViewerRow {
    pub twitch_user_id: String,
    pub login: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub broadcaster: bool,
    pub moderator: bool,
    pub vip: bool,
    pub subscriber: bool,
    /// A test account: left out of the leaderboard and the credits.
    pub is_test: bool,
    /// UTC, RFC 3339.
    pub first_seen_at: String,
    pub last_seen_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerPage {
    /// In the listing's order.
    pub items: Vec<ViewerRow>,
    /// How many match the search and filter, over all pages.
    pub matching: u64,
    /// How many viewers there are at all.
    pub all: u64,
}

pub async fn list(pool: &SqlitePool, listing: &Listing<'_>) -> Result<ViewerPage, sqlx::Error> {
    fn narrow(q: &mut sqlx::QueryBuilder<sqlx::Sqlite>, listing: &Listing<'_>) {
        q.push(" WHERE 1");
        let search = listing.search.trim();
        if !search.is_empty() {
            let pattern = like_pattern(search);
            q.push(" AND (login LIKE ");
            q.push_bind(pattern.clone());
            q.push(" ESCAPE '!' OR display_name LIKE ");
            q.push_bind(pattern);
            q.push(" ESCAPE '!')");
        }
        match listing.role {
            Some(RoleFilter::Broadcaster) => q.push(" AND broadcaster"),
            Some(RoleFilter::Moderator) => q.push(" AND moderator"),
            Some(RoleFilter::Vip) => q.push(" AND vip"),
            Some(RoleFilter::Subscriber) => q.push(" AND subscriber"),
            Some(RoleFilter::Test) => q.push(" AND is_test"),
            None => q,
        };
        if let Some(group) = listing.group {
            q.push(" AND twitch_user_id IN (SELECT twitch_user_id FROM viewer_group_members WHERE group_id = ");
            q.push_bind(group.to_owned());
            q.push(")");
        }
        if let Some(since) = listing.new_since {
            q.push(" AND first_seen_at >= ");
            q.push_bind(time::micros(since));
        }
    }
    let mut count = sqlx::QueryBuilder::new("SELECT COUNT(*) FROM viewers");
    narrow(&mut count, listing);
    let matching: i64 = count.build_query_scalar().fetch_one(pool).await?;
    let mut q = sqlx::QueryBuilder::new(
        "SELECT twitch_user_id, login, display_name, avatar_url, broadcaster, moderator, vip, subscriber, is_test, first_seen_at, \
         last_seen_at FROM viewers",
    );
    narrow(&mut q, listing);
    // Only these fixed texts reach the SQL.
    q.push(match (listing.sort, listing.ascending) {
        (SortBy::LastSeen, false) => " ORDER BY last_seen_at DESC, twitch_user_id",
        (SortBy::LastSeen, true) => " ORDER BY last_seen_at ASC, twitch_user_id",
        (SortBy::FirstSeen, false) => " ORDER BY first_seen_at DESC, twitch_user_id",
        (SortBy::FirstSeen, true) => " ORDER BY first_seen_at ASC, twitch_user_id",
        (SortBy::Name, false) => {
            " ORDER BY display_name COLLATE NOCASE DESC, last_seen_at DESC, twitch_user_id"
        }
        (SortBy::Name, true) => {
            " ORDER BY display_name COLLATE NOCASE ASC, last_seen_at DESC, twitch_user_id"
        }
    });
    q.push(" LIMIT ");
    q.push_bind(listing.limit);
    q.push(" OFFSET ");
    q.push_bind(listing.offset);
    let mut items: Vec<ViewerRow> = q.build_query_as().fetch_all(pool).await?;
    items.iter_mut().for_each(millis_times);
    let all: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM viewers")
        .fetch_one(pool)
        .await?;
    Ok(ViewerPage {
        items,
        matching: u64::try_from(matching).unwrap_or(0),
        all: u64::try_from(all).unwrap_or(0),
    })
}

/// Sets every viewer's Twitch roles to what these lists (Twitch user IDs) say, all or nothing; an ID not in the
/// directory adds nobody.
pub async fn replace_roles(
    pool: &SqlitePool,
    moderators: &[String],
    vips: &[String],
    subscribers: &[String],
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE viewers SET moderator = 0, vip = 0, subscriber = 0")
        .execute(&mut *tx)
        .await?;
    for (sql, ids) in [
        (
            "UPDATE viewers SET moderator = 1 WHERE twitch_user_id = ?",
            moderators,
        ),
        ("UPDATE viewers SET vip = 1 WHERE twitch_user_id = ?", vips),
        (
            "UPDATE viewers SET subscriber = 1 WHERE twitch_user_id = ?",
            subscribers,
        ),
    ] {
        for id in ids {
            sqlx::query(sql).bind(id).execute(&mut *tx).await?;
        }
    }
    tx.commit().await
}

/// At most `limit` viewers whose login or display name contains `query` (ASCII letters ignoring case), most
/// recently seen first; nothing for a blank query.
pub async fn search(
    pool: &SqlitePool,
    query: &str,
    limit: u32,
) -> Result<Vec<ViewerName>, sqlx::Error> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let pattern = like_pattern(query);
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT twitch_user_id, login, display_name FROM viewers \
         WHERE login LIKE ?1 ESCAPE '!' OR display_name LIKE ?1 ESCAPE '!' \
         ORDER BY last_seen_at DESC LIMIT ?2",
    )
    .bind(pattern)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(name).collect())
}

/// The names of `ids` (Twitch user IDs) by ID; IDs not in the directory are left out.
pub async fn names(
    pool: &SqlitePool,
    ids: &[String],
) -> Result<std::collections::HashMap<String, ViewerName>, sqlx::Error> {
    let rows: Vec<(String, String, String)> = rows_of(
        pool,
        "SELECT twitch_user_id, login, display_name FROM viewers WHERE twitch_user_id IN (",
        ids,
    )
    .await?;
    Ok(rows.into_iter().map(|r| (r.0.clone(), name(r))).collect())
}

fn name((twitch_user_id, login, display_name): (String, String, String)) -> ViewerName {
    ViewerName {
        twitch_user_id,
        login,
        display_name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{application::ViewerService, domain::Sighting, infrastructure::start};
    use sqlx::sqlite::SqlitePoolOptions;
    use std::{
        future::Future,
        pin::Pin,
        sync::{
            Arc, Mutex,
            atomic::{AtomicBool, Ordering},
        },
        time::Duration,
    };
    use toolkit_core::{
        events::{Alert, AlertKind, ChatBadge, ChatMessage, Source},
        twitch::{ProfileBatch, ProfileImages},
    };

    async fn pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        MIGRATOR.run(&pool).await.unwrap();
        pool
    }

    /// Answers every lookup with `url` and counts them.
    struct Fixed {
        url: &'static str,
        asked: Mutex<Vec<String>>,
    }

    impl ProfileImages for Fixed {
        fn profile_image<'a>(
            &'a self,
            id: &'a str,
        ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
            self.asked.lock().unwrap().push(id.to_owned());
            Box::pin(async move { Some(self.url.to_owned()) })
        }
    }

    #[tokio::test]
    async fn more_ids_than_one_statement_binds_are_still_looked_up() {
        let pool = pool().await;
        sqlx::query(
            "INSERT INTO viewers (twitch_user_id, login, display_name, avatar_url, first_seen_at, last_seen_at) \
             VALUES ('39999', 'a', 'A', 'u', '', '')",
        )
        .execute(&pool)
        .await
        .unwrap();
        let ids: Vec<String> = (0..40_000).map(|i| i.to_string()).collect();
        assert_eq!(names(&pool, &ids).await.unwrap()["39999"].login, "a");
        assert_eq!(avatars(&pool, &ids).await.unwrap()["39999"], "u");
    }

    #[tokio::test]
    async fn viewers_are_found_by_login_or_display_name_and_named_by_id() {
        let pool = pool().await;
        for (id, login, name, seen) in [
            ("1", "fish", "小魚", "2026-11-21T01:00:00.000000Z"),
            ("2", "berry", "莓莓", "2026-11-21T03:00:00.000000Z"),
            ("3", "fisher_kai", "阿凱", "2026-11-21T02:00:00.000000Z"),
            ("4", "a%b", "100%", "2026-11-21T00:00:00.000000Z"),
        ] {
            sqlx::query(
                "INSERT INTO viewers (twitch_user_id, login, display_name, first_seen_at, last_seen_at) \
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(id)
            .bind(login)
            .bind(name)
            .bind(seen)
            .bind(seen)
            .execute(&pool)
            .await
            .unwrap();
        }
        let ids = |found: Vec<ViewerName>| {
            found
                .into_iter()
                .map(|v| v.twitch_user_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(search(&pool, " FISH ", 20).await.unwrap()),
            ["3", "1"],
            "latest seen first"
        );
        assert_eq!(ids(search(&pool, "莓", 20).await.unwrap()), ["2"]);
        assert_eq!(ids(search(&pool, "fish", 1).await.unwrap()), ["3"]);
        assert_eq!(
            ids(search(&pool, "%", 20).await.unwrap()),
            ["4"],
            "matched literally"
        );
        assert_eq!(ids(search(&pool, "_", 20).await.unwrap()), ["3"]);
        assert!(search(&pool, "  ", 20).await.unwrap().is_empty());

        let found = names(&pool, &["2".into(), "9".into()]).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found["2"].login.as_str(), found["2"].display_name.as_str()),
            ("berry", "莓莓")
        );
    }

    type Row = (String, String, Option<String>, bool, bool, String, String);

    async fn rows(pool: &SqlitePool) -> Vec<Row> {
        sqlx::query_as(
            "SELECT login, display_name, avatar_url, moderator, subscriber, first_seen_at, last_seen_at \
             FROM viewers ORDER BY twitch_user_id",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    async fn settle(pool: &SqlitePool, done: impl Fn(&[Row]) -> bool) -> Vec<Row> {
        for _ in 0..100 {
            let now = rows(pool).await;
            if done(&now) {
                return now;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("never settled: {:?}", rows(pool).await);
    }

    fn chat(login: &str, name: &str, badges: Vec<ChatBadge>) -> ChatMessage {
        ChatMessage {
            id: "c".into(),
            broadcaster_id: String::new(),
            user_id: "7".into(),
            user_login: login.into(),
            user_name: name.into(),
            color: None,
            text: "hi".into(),
            fragments: vec![],
            badges,
            highlighted: false,
            bits: 0,
            reply: None,
            twitch_badges: Vec::new(),
            shared_from: None,
            sent_at: "2026-11-19T10:00:00Z".into(),
        }
    }

    const AVATAR: &str =
        "https://static-cdn.jtvnw.net/jtv_user_pictures/x-profile_image-300x300.png";

    #[derive(Default)]
    struct BatchProfiles(Mutex<Vec<Vec<String>>>);

    impl ProfileImages for BatchProfiles {
        fn profile_image<'a>(
            &'a self,
            _: &'a str,
        ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
            panic!("viewer lookups must be batched")
        }

        fn profile_images<'a>(
            &'a self,
            ids: &'a [String],
        ) -> Pin<Box<dyn Future<Output = ProfileBatch> + Send + 'a>> {
            Box::pin(async move {
                let mut calls = self.0.lock().unwrap();
                calls.push(ids.to_vec());
                if calls.len() == 1 {
                    return Err(Duration::from_millis(10));
                }
                Ok(ids.iter().map(|id| (id.clone(), AVATAR.into())).collect())
            })
        }
    }

    #[tokio::test]
    async fn avatar_lookups_batch_distinct_viewers_and_retry_after_a_temporary_failure() {
        let pool = pool().await;
        let profiles = Arc::new(BatchProfiles::default());
        let viewers = start(pool.clone(), profiles.clone());
        for id in ["7", "7", "8"] {
            let mut message = chat("viewer", "Viewer", vec![]);
            message.user_id = id.into();
            viewers.receive_chat(&message, Source::Twitch);
        }
        settle(&pool, |rows| {
            rows.len() == 2 && rows.iter().all(|r| r.2.is_some())
        })
        .await;
        assert_eq!(*profiles.0.lock().unwrap(), [["7", "8"], ["7", "8"]]);
    }

    #[tokio::test]
    async fn identical_timestamps_only_mark_one_sighting_new() {
        let repo = SqliteViewers::new(pool().await);
        let at = Timestamp::now();
        let pending = Pending {
            sighting: Sighting::from_chat(&chat("fan", "Fan", vec![])),
            first: at,
            last: at,
        };
        let results = repo.record(&[pending.clone(), pending]).await.unwrap();
        assert!(results[0].new);
        assert!(!results[1].new);
    }

    #[tokio::test]
    async fn only_a_viewers_first_sighting_counts_as_new() {
        let pool = pool().await;
        let profiles = Arc::new(Fixed {
            url: AVATAR,
            asked: Mutex::default(),
        });
        let viewers = start(pool.clone(), profiles);
        let m = chat("fan", "Fan", vec![]);
        let first = viewers.receive_chat_seen(&m, Source::Twitch).await;
        assert!(first.new && first.last_seen_before.is_none());
        let again = viewers.receive_chat_seen(&m, Source::Twitch).await;
        // Seen before: when, as it was before this message.
        assert!(!again.new && again.last_seen_before.is_some());
        let other = chat("sim", "Sim", vec![]);
        assert_eq!(
            viewers.receive_chat_seen(&other, Source::Simulation).await,
            crate::ChatSeen::default(),
            "simulations never count"
        );
    }

    #[tokio::test]
    async fn a_renamed_viewer_stays_one_row_with_roles_from_chat_and_one_avatar_lookup() {
        let pool = pool().await;
        let profiles = Arc::new(Fixed {
            url: AVATAR,
            asked: Mutex::default(),
        });
        let viewers = start(pool.clone(), profiles.clone());

        viewers.receive_chat(
            &chat("fan", "Fan", vec![ChatBadge::Moderator]),
            Source::Twitch,
        );
        let first = settle(&pool, |r| r.len() == 1 && r[0].2.is_some()).await;
        assert_eq!(
            (&first[0].0, &first[0].1, first[0].2.as_deref(), first[0].3),
            (&"fan".into(), &"Fan".into(), Some(AVATAR), true)
        );

        // Renamed; an alert shows no roles, so the moderator role stays.
        viewers.receive_alert(
            &Alert {
                id: "a".into(),
                user_id: Some("7".into()),
                user_login: Some("newfan".into()),
                user_name: Some("NewFan".into()),
                kind: AlertKind::Follow,
                occurred_at: "2026-11-19T10:00:00Z".into(),
            },
            Source::Twitch,
        );
        let renamed = settle(&pool, |r| r[0].0 == "newfan").await;
        assert_eq!(
            (renamed.len(), renamed[0].1.as_str(), renamed[0].3),
            (1, "NewFan", true)
        );
        assert_eq!(renamed[0].5, first[0].5, "first seen stays");

        // Chat again without the badge: the role follows the latest chat.
        viewers.receive_chat(
            &chat("newfan", "NewFan", vec![ChatBadge::Subscriber]),
            Source::Twitch,
        );
        let now = settle(&pool, |r| r[0].4).await;
        assert!(!now[0].3);
        assert_eq!(
            profiles.asked.lock().unwrap().len(),
            1,
            "the avatar is cached"
        );
    }

    /// Never answers, like a Helix that keeps timing out.
    struct Stuck;

    impl ProfileImages for Stuck {
        fn profile_image<'a>(
            &'a self,
            _: &'a str,
        ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
            Box::pin(std::future::pending())
        }
    }

    #[tokio::test]
    async fn slow_avatar_lookups_never_hold_up_the_records() {
        let pool = pool().await;
        let viewers = start(pool.clone(), Arc::new(Stuck));
        for n in 0..20 {
            let mut m = chat(&format!("v{n}"), &format!("V{n}"), vec![]);
            m.user_id = format!("{n}");
            viewers.receive_chat(&m, Source::Twitch);
        }
        // Twenty lookups that each take 3 s would need a minute if they ran in the worker.
        let started = std::time::Instant::now();
        settle(&pool, |r| r.len() == 20).await;
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn only_twitch_cdn_avatars_are_stored_and_simulations_change_nothing() {
        let pool = pool().await;
        let profiles = Arc::new(Fixed {
            url: "https://evil.example/x.png",
            asked: Mutex::default(),
        });
        let viewers = start(pool.clone(), profiles.clone());
        viewers.receive_chat(&chat("sim", "Sim", vec![]), Source::Simulation);
        viewers.receive_chat(&chat("fan", "Fan", vec![]), Source::Twitch);
        let now = settle(&pool, |r| r.len() == 1).await;
        tokio::time::timeout(Duration::from_secs(1), async {
            while profiles.asked.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            rows(&pool).await[0].2,
            None,
            "a URL off Twitch's CDN is never stored"
        );
        assert_eq!(now[0].0, "fan", "the simulated viewer was never recorded");

        // A redemption records its viewer too.
        viewers.receive_redemption(
            &toolkit_core::events::ChannelPointsRedemption {
                id: "r".into(),
                change: toolkit_core::events::RedemptionChange::Added,
                user_id: "8".into(),
                user_login: "redeemer".into(),
                user_name: "Redeemer".into(),
                reward_id: "w".into(),
                reward_title: "Hydrate".into(),
                reward_cost: 100,
                user_input: String::new(),
                status: toolkit_core::events::RedemptionStatus::Unfulfilled,
                redeemed_at: "2026-11-19T10:00:00Z".into(),
            },
            Source::Twitch,
        );
        let now = settle(&pool, |r| r.len() == 2).await;
        assert_eq!(now[1].0, "redeemer");
    }

    /// The real repository, failing every write while `down`.
    struct Flaky {
        inner: SqliteViewers,
        down: Arc<AtomicBool>,
    }

    impl ViewerRepository for Flaky {
        async fn record(&self, sightings: &[Pending]) -> Result<Vec<Recorded>, RepositoryError> {
            if self.down.load(Ordering::SeqCst) {
                return Err(RepositoryError("locked".into()));
            }
            self.inner.record(sightings).await
        }
        async fn set_avatar(&self, id: &str, url: &str) -> Result<(), RepositoryError> {
            self.inner.set_avatar(id, url).await
        }
        async fn due_avatars(
            &self,
            now: Timestamp,
            limit: u32,
        ) -> Result<Vec<String>, RepositoryError> {
            self.inner.due_avatars(now, limit).await
        }
        async fn postpone_avatars(
            &self,
            ids: &[String],
            until: Timestamp,
        ) -> Result<(), RepositoryError> {
            self.inner.postpone_avatars(ids, until).await
        }
        async fn next_avatar_at(&self) -> Result<Option<Timestamp>, RepositoryError> {
            self.inner.next_avatar_at().await
        }
    }

    #[tokio::test]
    async fn sightings_during_a_failing_database_are_kept_and_merged() {
        let pool = pool().await;
        let down = Arc::new(AtomicBool::new(true));
        let viewers = ViewerService::start(
            Flaky {
                inner: SqliteViewers::new(pool.clone()),
                down: down.clone(),
            },
            Arc::new(Stuck),
        );
        let before = time::micros(Timestamp::now());
        // Answered with nothing as soon as the write fails, not after the database is back.
        let m = chat("fan", "Fan", vec![ChatBadge::Moderator]);
        let seen = viewers.receive_chat_seen(&m, Source::Twitch).await;
        assert_eq!(seen, crate::ChatSeen::default());
        let between = time::micros(Timestamp::now());
        tokio::time::sleep(Duration::from_millis(5)).await;
        viewers.receive_chat(&chat("newfan", "NewFan", vec![]), Source::Twitch);
        down.store(false, Ordering::SeqCst);

        let mut now = rows(&pool).await;
        for _ in 0..300 {
            if now.first().is_some_and(|r| r.0 == "newfan") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
            now = rows(&pool).await;
        }
        assert_eq!(
            (now.len(), now[0].1.as_str(), now[0].3),
            (1, "NewFan", false)
        );
        let (first, last): (String, String) =
            sqlx::query_as("SELECT first_seen_at, last_seen_at FROM viewers")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert!(before <= first && first <= between, "the earliest sighting");
        assert!(last > between, "the latest sighting");
    }

    #[tokio::test]
    async fn a_scheduled_lookup_survives_a_restart_and_chatting_does_not_bring_it_forward() {
        let pool = pool().await;
        let repo = SqliteViewers::new(pool.clone());
        let at = Timestamp::now();
        let seen = |id: &str| {
            let mut m = chat(id, id, vec![]);
            m.user_id = id.into();
            Pending {
                sighting: Sighting::from_chat(&m),
                first: at,
                last: at,
            }
        };
        repo.record(&[seen("1"), seen("2")]).await.unwrap();
        let later = at + Duration::from_secs(3600);
        repo.postpone_avatars(&["1".into()], later).await.unwrap();
        repo.record(&[seen("1")]).await.unwrap();
        // A new repository over the same database, as after a restart.
        let repo = SqliteViewers::new(pool.clone());
        assert_eq!(repo.due_avatars(at, 100).await.unwrap(), ["2"]);
        assert_eq!(repo.due_avatars(later, 100).await.unwrap(), ["2", "1"]);
        repo.set_avatar("2", AVATAR).await.unwrap();
        assert_eq!(
            repo.next_avatar_at().await.unwrap().map(time::micros),
            Some(time::micros(later))
        );

        let profiles = Arc::new(Fixed {
            url: AVATAR,
            asked: Mutex::default(),
        });
        let _viewers = start(pool.clone(), profiles.clone());
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(profiles.asked.lock().unwrap().is_empty(), "not due yet");
    }

    #[tokio::test]
    async fn history_lines_past_the_kept_days_are_deleted_and_newer_ones_stay() {
        let pool = pool().await;
        let now = Timestamp::now();
        for (id, at) in [
            ("old", now - CHANGES_KEPT - time::days(1)),
            ("edge", now - CHANGES_KEPT + time::days(1)),
            ("new", now),
        ] {
            sqlx::query(
                "INSERT INTO viewer_changes (id, twitch_user_id, kind, changed_at) VALUES (?, '1', 'marked_test', ?)",
            )
            .bind(id)
            .bind(time::micros(at))
            .execute(&pool)
            .await
            .unwrap();
        }
        assert_eq!(
            delete_changes_before(&pool, now - CHANGES_KEPT)
                .await
                .unwrap(),
            1
        );
        let left: Vec<String> =
            sqlx::query_scalar("SELECT id FROM viewer_changes ORDER BY changed_at")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(left, ["edge", "new"]);
    }
}
