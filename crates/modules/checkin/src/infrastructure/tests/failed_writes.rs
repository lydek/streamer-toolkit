use super::*;
use std::time::Duration;

/// Makes every check-in record fail to insert until `DROP TRIGGER failing`.
async fn fail_writes(pool: &SqlitePool) {
    sqlx::query(
        "CREATE TRIGGER failing BEFORE INSERT ON checkin_records \
         BEGIN SELECT RAISE(ABORT, 'database is locked'); END",
    )
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_failed_check_in_is_retried_recorded_once_and_its_card_shown() {
    let pool = pool().await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let bus = Arc::new(EventBus::default());
    let (_, mut rx) = bus.subscribe();
    let service = start_quiet(
        pool.clone(),
        bus,
        Arc::new(Modules::load(dir.clone())),
        dir.clone(),
    );
    fail_writes(&pool).await;
    service.receive_chat(&chat("1", "!打卡", "2026-11-16T01:00:00Z"), Source::Twitch);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(count(&pool).await, 0, "the first try failed");
    sqlx::query("DROP TRIGGER failing")
        .execute(&pool)
        .await
        .unwrap();
    let (card, _) = card_overlay::next_card(&mut rx).await;
    assert_eq!(card["payload"]["total"], 1);
    assert_eq!(count(&pool).await, 1);
    assert_eq!(service.failed_writes(), 0);
}

#[tokio::test]
async fn a_check_in_still_failing_after_the_retries_is_counted() {
    let pool = pool().await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let service = Arc::new(start_quiet(
        pool.clone(),
        Arc::new(EventBus::default()),
        Arc::new(Modules::load(dir.clone())),
        dir.clone(),
    ));
    fail_writes(&pool).await;
    // Paused once the pool is open (opening it would time out): skips the retry delays, while the database still
    // works in real time.
    tokio::time::pause();
    for user in ["1", "2"] {
        service.receive_chat(&chat(user, "!打卡", "2026-11-16T01:00:00Z"), Source::Twitch);
    }
    let real = std::time::Instant::now();
    while service.failed_writes() < 2 && real.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(service.failed_writes(), 2);
    // Real time again: the connection may still be on its way back to the pool, and a paused clock would jump to the
    // acquire timeout while waiting for it (as in activity's `a_write_still_failing_after_the_retries_is_counted`).
    tokio::time::resume();
    assert_eq!(count(&pool).await, 0);
    let app = http::routes(pool.clone(), service.clone());
    let (_, page) = admin_routes::call(&app, "GET", "/api/admin/checkin/viewers", None).await;
    assert_eq!(page["failed_writes"], 2, "the admin UI sees them");
}
