use super::*;
use crate::application::{RedemptionService, record};
use sqlx::sqlite::SqlitePoolOptions;
use std::time::Duration;
use toolkit_core::{
    events::{ChannelPointsRedemption, RedemptionChange, RedemptionStatus, Source},
    modules::{self, Modules},
};

/// A module registry (every module enabled) loaded from a temporary folder that is removed at once: the switches
/// live in memory, so this is only for tests that never change them.
pub(crate) fn modules() -> std::sync::Arc<Modules> {
    let tmp = tempfile::tempdir().unwrap();
    std::sync::Arc::new(Modules::load(tmp.path().to_path_buf()))
}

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

/// A repository whose outbox has no subscribers; events stay in the table for tests to read.
pub(crate) fn repo(pool: &SqlitePool) -> SqliteRedemptions {
    SqliteRedemptions::new(
        pool.clone(),
        Outbox::new(pool.clone(), modules(), Vec::new()),
    )
}

/// `redemption.recorded` events in the outbox, oldest first.
async fn recorded_events(pool: &SqlitePool) -> Vec<(RedemptionRecorded, String)> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT event_type, payload, occurred_at FROM outbox_events ORDER BY published_at, id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(kind, payload, at)| {
            assert_eq!(kind, REDEMPTION_RECORDED);
            (serde_json::from_str(&payload).unwrap(), at)
        })
        .collect()
}

#[tokio::test]
async fn redemptions_from_the_same_instant_keep_the_order_they_arrived_in() {
    let pool = pool().await;
    // UUIDv7 IDs grow in insert order; the reward titles tell the rows apart.
    for (id, title) in [("01", "Hydrate"), ("02", "Stretch"), ("03", "Dance")] {
        sqlx::query(
            "INSERT INTO redemption_records (id, twitch_redemption_id, user_id, user_login, user_name, reward_id, \
             reward_title, reward_cost, user_input, status, redeemed_at, updated_at, playback_tracked) \
             VALUES (?, ?, 'u', 'u', 'u', 'r', ?, 1, '', 'unfulfilled', ?, ?, 1)",
        )
        .bind(id)
        .bind(format!("t-{id}"))
        .bind(title)
        .bind("2026-11-22T10:00:00.000000Z")
        .bind("2026-11-22T10:00:00.000000Z")
        .execute(&pool)
        .await
        .unwrap();
    }
    let titles = |entries: Vec<RedeemedEntry>| {
        entries
            .into_iter()
            .map(|e| e.reward_title)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        titles(redeemed_between(&pool, None, None, 10).await.unwrap()),
        ["Hydrate", "Stretch", "Dance"]
    );
    assert_eq!(
        titles(redeemed_between(&pool, None, None, 2).await.unwrap()),
        ["Stretch", "Dance"]
    );
}

#[tokio::test]
async fn what_a_redemption_played_is_kept_once_and_old_records_have_no_record() {
    let pool = pool().await;
    // "old" was stored before playback was tracked; "new" after.
    for (id, tracked) in [("old", 0), ("new", 1), ("none", 1)] {
        sqlx::query(
            "INSERT INTO redemption_records (id, twitch_redemption_id, user_id, user_login, user_name, reward_id,                  reward_title, reward_cost, user_input, status, redeemed_at, updated_at, playback_tracked)                  VALUES (?, ?, 'u', 'u', 'u', 'r', 'r', 1, '', 'unfulfilled', ?, ?, ?)",
        )
        .bind(id)
        .bind(format!("t-{id}"))
        .bind("2026-11-22T10:00:00.000000Z")
        .bind("2026-11-22T10:00:00.000000Z")
        .bind(tracked)
        .execute(&pool)
        .await
        .unwrap();
    }
    let card = RedemptionPlayed {
        redemption_id: "t-new".into(),
        what: PlayedKind::Card,
        result: PlayResult::Played,
    };
    let media = RedemptionPlayed {
        redemption_id: "t-new".into(),
        what: PlayedKind::Media,
        result: PlayResult::FileMissing,
    };
    assert!(record_played(&pool, "e1", &card).await.unwrap());
    // A redelivered event is kept once.
    assert!(!record_played(&pool, "e1", &card).await.unwrap());
    assert!(record_played(&pool, "e2", &media).await.unwrap());

    let ids: Vec<String> = ["t-old", "t-new", "t-none"].map(String::from).into();
    let played = played(&pool, &ids).await.unwrap();
    assert_eq!(played["t-old"], None);
    assert_eq!(
        played["t-new"],
        Some(vec![
            (PlayedKind::Card, PlayResult::Played),
            (PlayedKind::Media, PlayResult::FileMissing),
        ])
    );
    assert_eq!(played["t-none"], Some(vec![]));
}

#[tokio::test]
async fn count_between_counts_only_the_range() {
    let pool = pool().await;
    for (i, at) in ["09:59", "10:00", "11:30", "12:00"].into_iter().enumerate() {
        sqlx::query(
            "INSERT INTO redemption_records (id, twitch_redemption_id, user_id, user_login, user_name, reward_id, \
             reward_title, reward_cost, user_input, status, redeemed_at, updated_at) \
             VALUES (?, ?, 'u', 'u', 'u', 'r', 'r', 1, '', 'unfulfilled', ?, ?)",
        )
        .bind(i.to_string())
        .bind(format!("t{i}"))
        .bind(format!("2026-11-19T{at}:00.000000Z"))
        .bind(format!("2026-11-19T{at}:00.000000Z"))
        .execute(&pool)
        .await
        .unwrap();
    }
    let at = |s: &str| s.parse::<Timestamp>().unwrap();
    let from = at("2026-11-19T10:00:00Z");
    assert_eq!(count_between(&pool, from, None).await.unwrap(), 3);
    assert_eq!(
        count_between(&pool, from, Some(at("2026-11-19T12:00:00Z")))
            .await
            .unwrap(),
        2
    );
}

#[tokio::test]
async fn a_new_record_publishes_redemption_recorded_once() {
    let pool = pool().await;
    let repo = repo(&pool);
    use RedemptionChange::*;
    use RedemptionStatus::*;
    // The update arrives first and creates the record; the late add and later updates publish nothing.
    record(&repo, event("r-1", Updated, Fulfilled), at(1), 0)
        .await
        .unwrap();
    record(&repo, event("r-1", Added, Unfulfilled), at(2), 0)
        .await
        .unwrap();
    record(&repo, event("r-2", Added, Unfulfilled), at(3), 0)
        .await
        .unwrap();
    record(&repo, event("r-2", Updated, Canceled), at(4), 0)
        .await
        .unwrap();
    let events = recorded_events(&pool).await;
    assert_eq!(events.len(), 2);
    let (first, occurred_at) = &events[0];
    let id: String =
        sqlx::query_scalar("SELECT id FROM redemption_records WHERE twitch_redemption_id = 'r-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        first,
        &RedemptionRecorded {
            redemption_id: id,
            twitch_redemption_id: "r-1".into(),
            user_id: "7".into(),
            user_login: "viewer".into(),
            user_name: "Viewer".into(),
            reward_id: "w-1".into(),
            reward_title: "Hydrate".into(),
        }
    );
    assert_eq!(
        occurred_at, "2026-11-16T10:00:00.123456Z",
        "the Twitch redemption time"
    );
    assert_eq!(events[1].0.twitch_redemption_id, "r-2");
}

#[tokio::test]
async fn the_event_and_the_record_are_written_together() {
    let pool = pool().await;
    let repo = repo(&pool);
    // Without the outbox table the event cannot be written, so the record is not kept either.
    sqlx::query("DROP TABLE outbox_deliveries")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DROP TABLE outbox_events")
        .execute(&pool)
        .await
        .unwrap();
    let result = record(
        &repo,
        event(
            "r-1",
            RedemptionChange::Added,
            RedemptionStatus::Unfulfilled,
        ),
        at(1),
        0,
    )
    .await;
    assert!(result.is_err());
    assert_eq!(count(&pool).await, 0);
}

pub(crate) fn event(
    id: &str,
    change: RedemptionChange,
    status: RedemptionStatus,
) -> ChannelPointsRedemption {
    ChannelPointsRedemption {
        id: id.into(),
        change,
        user_id: "7".into(),
        user_login: "viewer".into(),
        user_name: "Viewer".into(),
        reward_id: "w-1".into(),
        reward_title: "Hydrate".into(),
        reward_cost: 100,
        user_input: "<b>drink</b>".into(),
        status,
        redeemed_at: "2026-11-16T10:00:00.1234567Z".into(),
    }
}

async fn count(pool: &SqlitePool) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM redemption_records")
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn stored(repo: &SqliteRedemptions, id: &str) -> Option<Redemption> {
    repo.find_by_twitch_id(&TwitchRedemptionId(id.into()))
        .await
        .unwrap()
}

fn at(secs: i64) -> Timestamp {
    Timestamp::from_second(secs).unwrap()
}

#[tokio::test]
async fn stores_every_field_and_reads_it_back() {
    let pool = pool().await;
    let repo = repo(&pool);
    record(
        &repo,
        event(
            "r-1",
            RedemptionChange::Added,
            RedemptionStatus::Unfulfilled,
        ),
        at(100),
        0,
    )
    .await
    .unwrap();
    let r = stored(&repo, "r-1").await.unwrap();
    assert_eq!(r.id.0.get_version_num(), 7);
    assert_eq!(
        (
            r.viewer.id.as_str(),
            r.viewer.login.as_str(),
            r.viewer.name.as_str()
        ),
        ("7", "viewer", "Viewer")
    );
    assert_eq!(
        (r.reward.id.as_str(), r.reward.title.as_str(), r.reward.cost),
        ("w-1", "Hydrate", 100)
    );
    assert_eq!(
        r.user_input, "<b>drink</b>",
        "stored raw; escaped when shown"
    );
    assert_eq!(r.status, Status::Unfulfilled);
    assert_eq!(time_text(r.redeemed_at), "2026-11-16T10:00:00.123456Z");
    assert_eq!(r.updated_at, at(100));
}

#[tokio::test]
async fn same_redemption_id_is_stored_once() {
    let pool = pool().await;
    let repo = repo(&pool);
    let add = || {
        event(
            "r-1",
            RedemptionChange::Added,
            RedemptionStatus::Unfulfilled,
        )
    };
    record(&repo, add(), at(1), 0).await.unwrap();
    record(&repo, add(), at(2), 0).await.unwrap();
    assert_eq!(count(&pool).await, 1);
    assert_eq!(stored(&repo, "r-1").await.unwrap().updated_at, at(1));

    // The database refuses a second row on its own too.
    let mut twin = stored(&repo, "r-1").await.unwrap();
    twin.id = RedemptionId::new();
    assert!(!repo.insert(&twin, 0).await.unwrap());
    let raw = sqlx::query(
        "INSERT INTO redemption_records SELECT 'other-id', twitch_redemption_id, user_id, user_login, user_name, \
         reward_id, reward_title, reward_cost, user_input, status, redeemed_at, updated_at FROM redemption_records",
    )
    .execute(&pool)
    .await;
    assert!(raw.is_err(), "unique constraint on the Twitch ID");
    assert_eq!(count(&pool).await, 1);
}

#[tokio::test]
async fn status_follows_twitch_and_rejects_invalid_changes() {
    let pool = pool().await;
    let repo = repo(&pool);
    use RedemptionChange::*;
    use RedemptionStatus::*;
    record(&repo, event("r-1", Added, Unfulfilled), at(1), 0)
        .await
        .unwrap();
    record(&repo, event("r-1", Updated, Canceled), at(2), 0)
        .await
        .unwrap();
    let r = stored(&repo, "r-1").await.unwrap();
    assert_eq!((r.status, r.updated_at), (Status::Canceled, at(2)));

    // Canceled (refunded) never becomes valid again; the rejection is logged, the record kept.
    record(&repo, event("r-1", Updated, Unfulfilled), at(3), 0)
        .await
        .unwrap();
    record(&repo, event("r-1", Updated, Fulfilled), at(4), 0)
        .await
        .unwrap();
    let r = stored(&repo, "r-1").await.unwrap();
    assert_eq!((r.status, r.updated_at), (Status::Canceled, at(2)));

    record(&repo, event("r-2", Added, Unfulfilled), at(5), 0)
        .await
        .unwrap();
    record(&repo, event("r-2", Updated, Fulfilled), at(6), 0)
        .await
        .unwrap();
    assert_eq!(
        stored(&repo, "r-2").await.unwrap().status,
        Status::Fulfilled
    );
    assert_eq!(count(&pool).await, 2);
}

#[tokio::test]
async fn unknown_status_is_stored_and_later_resolved() {
    let pool = pool().await;
    let repo = repo(&pool);
    use RedemptionChange::*;
    use RedemptionStatus::*;
    record(&repo, event("r-1", Added, Unknown), at(1), 0)
        .await
        .unwrap();
    assert_eq!(stored(&repo, "r-1").await.unwrap().status, Status::Unknown);
    record(&repo, event("r-1", Updated, Fulfilled), at(2), 0)
        .await
        .unwrap();
    assert_eq!(
        stored(&repo, "r-1").await.unwrap().status,
        Status::Fulfilled
    );
    // An unknown status never overwrites a known one.
    record(&repo, event("r-1", Updated, Unknown), at(3), 0)
        .await
        .unwrap();
    assert_eq!(
        stored(&repo, "r-1").await.unwrap().status,
        Status::Fulfilled
    );
}

#[tokio::test]
async fn update_before_the_redemption_keeps_the_data() {
    let pool = pool().await;
    let repo = repo(&pool);
    use RedemptionChange::*;
    use RedemptionStatus::*;
    record(&repo, event("r-1", Updated, Fulfilled), at(1), 0)
        .await
        .unwrap();
    record(&repo, event("r-1", Added, Unfulfilled), at(2), 0)
        .await
        .unwrap();
    let r = stored(&repo, "r-1").await.unwrap();
    assert_eq!(r.status, Status::Fulfilled, "the late add does not undo it");
    assert_eq!(r.user_input, "<b>drink</b>");
    assert_eq!(count(&pool).await, 1);
}

#[tokio::test]
async fn unreadable_time_falls_back_to_the_time_received() {
    let pool = pool().await;
    let repo = repo(&pool);
    let mut e = event(
        "r-1",
        RedemptionChange::Added,
        RedemptionStatus::Unfulfilled,
    );
    e.redeemed_at = "yesterday".into();
    record(&repo, e, at(9), 0).await.unwrap();
    assert_eq!(stored(&repo, "r-1").await.unwrap().redeemed_at, at(9));
}

async fn wait_for(repo: &SqliteRedemptions, id: &str) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while stored(repo, id).await.is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn only_redemptions_from_twitch_are_stored() {
    let pool = pool().await;
    let service = RedemptionService::start(repo(&pool), modules(), |_| {});
    use RedemptionChange::*;
    use RedemptionStatus::*;
    let others = [
        ("sim", Source::Simulation),
        ("obs", Source::Obs),
        ("system", Source::System),
    ];
    for (id, source) in others {
        service.receive(event(id, Added, Unfulfilled), source);
        service.receive_settling(
            event(&format!("{id}-settling"), Added, Unfulfilled),
            1,
            source,
        );
    }
    service.receive(event("real", Added, Unfulfilled), Source::Twitch);
    let repo = repo(&pool);
    // The others never enter the queue; the real one shows the worker ran.
    wait_for(&repo, "real").await;
    for (id, _) in others {
        assert!(stored(&repo, id).await.is_none(), "{id}");
        assert!(
            stored(&repo, &format!("{id}-settling")).await.is_none(),
            "{id}"
        );
    }
    assert_eq!(count(&pool).await, 1);
}

#[tokio::test]
async fn disabled_module_drops_redemptions_and_keeps_the_records() {
    let pool = pool().await;
    // This one is switched, which saves to its folder.
    let tmp = tempfile::tempdir().unwrap();
    let switch = std::sync::Arc::new(Modules::load(tmp.path().to_path_buf()));
    let service = RedemptionService::start(repo(&pool), switch.clone(), |_| {});
    let repo = repo(&pool);
    use RedemptionChange::*;
    use RedemptionStatus::*;
    service.receive(event("before", Added, Unfulfilled), Source::Twitch);
    wait_for(&repo, "before").await;

    switch.set_enabled(modules::REDEMPTION, false).unwrap();
    service.receive(event("while-off", Added, Unfulfilled), Source::Twitch);
    switch.set_enabled(modules::REDEMPTION, true).unwrap();
    service.receive(event("after", Added, Unfulfilled), Source::Twitch);
    wait_for(&repo, "after").await;
    assert!(stored(&repo, "while-off").await.is_none());
    assert!(
        stored(&repo, "before").await.is_some(),
        "disabling keeps the data"
    );
}
