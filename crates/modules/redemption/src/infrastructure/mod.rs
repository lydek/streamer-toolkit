//! Adapters: the SQLite repository, the admin API and the `redemption.changed` screen event.

pub(crate) mod db;
pub(crate) mod http;
mod settle;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use toolkit_core::{
    bus::{Event, EventBus},
    events::{RedemptionStatus, Source},
    modules::{self, Modules},
    outbox::{Handled, Outbox, OutboxEvent, Subscriber, Subscription},
    presentation::{REDEMPTION_PLAYED, RedemptionPlayed},
};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::{
    application::{RedemptionService, Settle},
    domain::Redemption,
};
use settle::Settling;
use toolkit_core::time::{self, Timestamp};

/// Outbox event type of [`RedemptionRecorded`].
pub const REDEMPTION_RECORDED: &str = "redemption.recorded";

/// `redemption.recorded` in the outbox: a redemption was stored for the first time (whichever Twitch event created
/// it). The outbox event's `occurred_at` is the Twitch redemption time. Fields are raw Twitch text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedemptionRecorded {
    /// The record's internal ID.
    pub redemption_id: String,
    pub twitch_redemption_id: String,
    pub user_id: String,
    pub user_login: String,
    pub user_name: String,
    pub reward_id: String,
    pub reward_title: String,
}

const CHANGED: &str = "redemption.changed";
const CHANGED_VERSION: u32 = 1;

/// A `redemption.changed` event exactly as `/ws/overlay` sends it: a record was created or changed status. It
/// carries only the record ID, so viewer text stays off the overlay channel; the admin UI reloads the list.
/// Not kept in snapshots.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RedemptionChangedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: RedemptionChangedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: RedemptionChangedPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum RedemptionChangedType {
    #[serde(rename = "redemption.changed")]
    RedemptionChanged,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RedemptionChangedPayload {
    /// The record's ID, as in `RedemptionRecord.id`.
    id: String,
}

fn publish_changed(bus: &EventBus, r: &Redemption) {
    publish_changed_id(bus, r.id.0.to_string());
}

pub(crate) fn publish_changed_id(bus: &EventBus, id: String) {
    let payload = RedemptionChangedPayload { id };
    bus.publish(Event {
        id: Uuid::now_v7().to_string(),
        event_type: CHANGED,
        version: CHANGED_VERSION,
        occurred_at: time::millis(Timestamp::now()),
        // Simulated redemptions are never stored, so every change comes from Twitch.
        source: Source::Twitch,
        payload: serde_json::to_value(payload).expect("serializable"),
    });
}

/// Starts recording into `pool`, which must already have [`db::MIGRATOR`] and the outbox's migrations applied,
/// announces changes on `bus`, publishes new records to `outbox` and settles redemptions through `settle`
/// (resuming those the last run left); needs a Tokio runtime.
pub fn start(
    pool: SqlitePool,
    bus: Arc<EventBus>,
    modules: Arc<Modules>,
    outbox: Arc<Outbox>,
    settle: Settle,
) -> RedemptionService {
    let settling = Settling {
        pool: pool.clone(),
        bus: bus.clone(),
        settle,
    };
    settling.resume(Timestamp::now(), modules.clone());
    RedemptionService::start(
        db::SqliteRedemptions::new(pool, outbox),
        modules,
        move |r| {
            publish_changed(&bus, r);
            // Its results may be in already; nothing happens when it waits for none.
            let (settling, id) = (settling.clone(), r.twitch_id.0.clone());
            tokio::spawn(async move {
                if let Err(e) = settling.check(&id).await {
                    tracing::error!(code = %e, redemption = %id, "redemption not settled");
                }
            });
        },
    )
}

/// Twitch says a redemption another feature settles (a song request's) already ended as `status`: no update is coming,
/// so its record takes it here, announced on `bus`.
pub async fn settled_elsewhere(
    pool: &SqlitePool,
    bus: &EventBus,
    twitch_redemption_id: &str,
    status: RedemptionStatus,
) {
    let ended = settle::ended(status);
    match db::finish_settlement(pool, twitch_redemption_id, None, ended).await {
        Ok(Some(record)) => publish_changed_id(bus, record),
        Ok(None) => {}
        Err(e) => {
            tracing::error!(code = %e, redemption = %twitch_redemption_id, "redemption status not kept")
        }
    }
}

/// What this module takes from the outbox: what each redemption played, kept with its record, announced on `bus`
/// so the redemption list shows it, and used to settle the redemption through `settle`.
pub fn subscriptions(pool: SqlitePool, bus: Arc<EventBus>, settle: Settle) -> Vec<Subscription> {
    let settling = Settling {
        pool: pool.clone(),
        bus: bus.clone(),
        settle,
    };
    vec![Subscription {
        module: modules::REDEMPTION,
        event_type: REDEMPTION_PLAYED,
        handler: Arc::new(PlaybackRecords {
            pool,
            bus,
            settling,
        }),
    }]
}

struct PlaybackRecords {
    pool: SqlitePool,
    bus: Arc<EventBus>,
    settling: Settling,
}

impl Subscriber for PlaybackRecords {
    /// The event ID keeps a redelivered event from being kept twice.
    fn handle<'a>(&'a self, event: &'a OutboxEvent) -> Handled<'a> {
        Box::pin(async move {
            let played: RedemptionPlayed =
                serde_json::from_value(event.payload.clone()).map_err(|e| e.to_string())?;
            let kept = db::record_played(&self.pool, &event.id, &played)
                .await
                .map_err(|e| e.to_string())?;
            // Announced once, when first kept; a redelivered event changes nothing.
            if kept
                && let Some(id) = db::record_id(&self.pool, &played.redemption_id)
                    .await
                    .map_err(|e| e.to_string())?
            {
                publish_changed_id(&self.bus, id);
            }
            // Also on a redelivery: a check that failed before is tried again.
            self.settling
                .check(&played.redemption_id)
                .await
                .map_err(|e| e.to_string())
        })
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(http::list_redemptions),
    components(schemas(RedemptionChangedEvent))
)]
struct RedemptionApi;

/// This module's part of the Host's OpenAPI document.
pub fn openapi() -> utoipa::openapi::OpenApi {
    RedemptionApi::openapi()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::db::tests::{event, modules, pool, repo};
    use axum::{body::Body, http::Request};
    use std::time::Duration;
    use toolkit_core::events::RedemptionChange;
    use tower::ServiceExt;

    use crate::application::{SettleOutcome, SettleRequest};
    use std::sync::Mutex;
    use toolkit_core::presentation::{PlayResult, PlayedKind};

    fn no_settle() -> Settle {
        Arc::new(|_| Box::pin(async { panic!("nothing is settled here") }))
    }

    /// Records every request and answers each with `outcome`.
    fn settle_with(outcome: SettleOutcome) -> (Settle, Arc<Mutex<Vec<SettleRequest>>>) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let settle: Settle = Arc::new(move |r| {
            log.lock().unwrap().push(r);
            let outcome = outcome.clone();
            Box::pin(async move { outcome })
        });
        (settle, sent)
    }

    fn played_event(
        event_id: &str,
        redemption: &str,
        what: PlayedKind,
        result: PlayResult,
    ) -> OutboxEvent {
        OutboxEvent {
            id: event_id.into(),
            event_type: REDEMPTION_PLAYED.into(),
            payload: serde_json::to_value(RedemptionPlayed {
                redemption_id: redemption.into(),
                what,
                result,
            })
            .unwrap(),
            occurred_at: Timestamp::now(),
        }
    }

    type Row = (String, Option<String>, Option<String>);

    async fn settlement_row(pool: &SqlitePool, id: &str) -> Option<Row> {
        sqlx::query_as(
            "SELECT state, decision, error FROM redemption_settlements WHERE twitch_redemption_id = ?",
        )
        .bind(id)
        .fetch_optional(pool)
        .await
        .unwrap()
    }

    /// Lets spawned work (storing, settling) run.
    async fn settle_down() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    /// Waits until `sent` holds `n` requests (5 s at most), then a little more for what follows them.
    async fn sent_count(sent: &Mutex<Vec<SettleRequest>>, n: usize) {
        for _ in 0..500 {
            if sent.lock().unwrap().len() >= n {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        settle_down().await;
        assert_eq!(sent.lock().unwrap().len(), n);
    }

    struct Settled {
        pool: SqlitePool,
        service: RedemptionService,
        handler: Arc<dyn Subscriber>,
        sent: Arc<Mutex<Vec<SettleRequest>>>,
    }

    async fn settled(outcome: SettleOutcome) -> Settled {
        let pool = pool().await;
        let bus = Arc::new(EventBus::default());
        let (settle, sent) = settle_with(outcome);
        let service = start(
            pool.clone(),
            bus.clone(),
            modules(),
            Outbox::new(pool.clone(), modules(), Vec::new()),
            settle.clone(),
        );
        let handler = subscriptions(pool.clone(), bus, settle).remove(0).handler;
        Settled {
            pool,
            service,
            handler,
            sent,
        }
    }

    fn new_redemption(id: &str) -> toolkit_core::events::ChannelPointsRedemption {
        event(id, RedemptionChange::Added, RedemptionStatus::Unfulfilled)
    }

    #[tokio::test]
    async fn a_redemption_is_fulfilled_once_everything_it_queued_played() {
        let s = settled(SettleOutcome::Done).await;
        s.service
            .receive_settling(new_redemption("t-1"), 2, Source::Twitch);
        // Not settled: it queued nothing.
        s.service.receive(new_redemption("t-2"), Source::Twitch);
        settle_down().await;
        s.handler
            .handle(&played_event(
                "e-1",
                "t-1",
                PlayedKind::Sound,
                PlayResult::Played,
            ))
            .await
            .unwrap();
        // A check-in card is not one of its parts.
        s.handler
            .handle(&played_event(
                "e-2",
                "t-1",
                PlayedKind::Card,
                PlayResult::Skipped,
            ))
            .await
            .unwrap();
        s.handler
            .handle(&played_event(
                "e-3",
                "t-2",
                PlayedKind::Sound,
                PlayResult::Played,
            ))
            .await
            .unwrap();
        settle_down().await;
        assert!(
            s.sent.lock().unwrap().is_empty(),
            "the media has not played yet"
        );
        let media = played_event("e-4", "t-1", PlayedKind::Media, PlayResult::Played);
        s.handler.handle(&media).await.unwrap();
        // A redelivered result sends nothing again.
        s.handler.handle(&media).await.unwrap();
        sent_count(&s.sent, 1).await;
        assert_eq!(
            *s.sent.lock().unwrap(),
            [SettleRequest {
                twitch_redemption_id: "t-1".into(),
                reward_id: "w-1".into(),
                fulfil: true,
            }]
        );
        assert_eq!(
            settlement_row(&s.pool, "t-1").await,
            Some(("done".into(), Some("fulfill".into()), None))
        );
        assert_eq!(settlement_row(&s.pool, "t-2").await, None);
    }

    #[tokio::test]
    async fn a_part_not_played_refunds_even_when_its_result_came_first() {
        let s = settled(SettleOutcome::Done).await;
        // The sound was turned down before the record was stored.
        s.handler
            .handle(&played_event(
                "e-1",
                "t-1",
                PlayedKind::Sound,
                PlayResult::Declined,
            ))
            .await
            .unwrap();
        s.service
            .receive_settling(new_redemption("t-1"), 2, Source::Twitch);
        sent_count(&s.sent, 1).await;
        let sent = s.sent.lock().unwrap().clone();
        assert!(!sent[0].fulfil, "refunded without waiting for the media");
    }

    #[tokio::test]
    async fn a_redemption_already_handled_is_not_settled() {
        let s = settled(SettleOutcome::Done).await;
        s.service.receive_settling(
            event("t-1", RedemptionChange::Added, RedemptionStatus::Fulfilled),
            1,
            Source::Twitch,
        );
        settle_down().await;
        assert_eq!(settlement_row(&s.pool, "t-1").await, None);
    }

    #[tokio::test]
    async fn twitch_failures_are_retried_and_a_refusal_is_not() {
        let s = settled(SettleOutcome::Failed("twitch.unreachable".into())).await;
        s.service
            .receive_settling(new_redemption("t-1"), 1, Source::Twitch);
        settle_down().await;
        s.handler
            .handle(&played_event(
                "e-1",
                "t-1",
                PlayedKind::Sound,
                PlayResult::Played,
            ))
            .await
            .unwrap();
        sent_count(&s.sent, 1 + settle::RETRY_DELAYS.len()).await;
        assert_eq!(
            settlement_row(&s.pool, "t-1").await,
            Some((
                "failed".into(),
                Some("fulfill".into()),
                Some("twitch.unreachable".into())
            ))
        );
        let (_, list) = get(&s.pool, "").await;
        assert_eq!(list["items"][0]["settle_error"], "twitch.unreachable");

        let s = settled(SettleOutcome::Refused("rewards.not_ours".into())).await;
        s.service
            .receive_settling(new_redemption("t-1"), 1, Source::Twitch);
        settle_down().await;
        s.handler
            .handle(&played_event(
                "e-1",
                "t-1",
                PlayedKind::Sound,
                PlayResult::Played,
            ))
            .await
            .unwrap();
        sent_count(&s.sent, 1).await;
        tokio::time::sleep(settle::RETRY_DELAYS[0] * 2).await;
        assert_eq!(s.sent.lock().unwrap().len(), 1, "not tried again");
        assert_eq!(
            settlement_row(&s.pool, "t-1").await.unwrap().2.as_deref(),
            Some("rewards.not_ours")
        );
    }

    #[tokio::test]
    async fn a_restart_settles_what_the_last_run_left() {
        let pool = pool().await;
        let earlier = Timestamp::now() - Duration::from_secs(60);
        let played = |id: &str| RedemptionPlayed {
            redemption_id: id.into(),
            what: PlayedKind::Sound,
            result: PlayResult::Played,
        };
        // Left by the last run: one part of two played and the other was lost; and one decided but not sent.
        db::expect_settlement(&pool, "t-lost", "w-1", 2, earlier)
            .await
            .unwrap();
        db::record_played(&pool, "e-1", &played("t-lost"))
            .await
            .unwrap();
        db::expect_settlement(&pool, "t-unsent", "w-1", 1, earlier)
            .await
            .unwrap();
        db::record_played(&pool, "e-2", &played("t-unsent"))
            .await
            .unwrap();
        db::decide(&pool, "t-unsent", false).await.unwrap().unwrap();

        let (settle, sent) = settle_with(SettleOutcome::Done);
        let _service = start(
            pool.clone(),
            Arc::new(EventBus::default()),
            modules(),
            Outbox::new(pool.clone(), modules(), Vec::new()),
            settle,
        );
        sent_count(&sent, 1).await;
        let ids = |sent: &[SettleRequest]| -> Vec<(String, bool)> {
            sent.iter()
                .map(|r| (r.twitch_redemption_id.clone(), r.fulfil))
                .collect()
        };
        assert_eq!(ids(&sent.lock().unwrap()), [("t-unsent".to_owned(), true)]);
        tokio::time::sleep(settle::RESUME_AFTER).await;
        sent_count(&sent, 2).await;
        assert_eq!(
            ids(&sent.lock().unwrap()),
            [("t-unsent".to_owned(), true), ("t-lost".to_owned(), false)]
        );
    }

    #[tokio::test]
    async fn a_settlement_twitch_already_did_brings_the_record_along() {
        let s = settled(SettleOutcome::Elsewhere(RedemptionStatus::Canceled)).await;
        s.service
            .receive_settling(new_redemption("t-1"), 1, Source::Twitch);
        settle_down().await;
        s.handler
            .handle(&played_event(
                "e-1",
                "t-1",
                PlayedKind::Sound,
                PlayResult::Played,
            ))
            .await
            .unwrap();
        sent_count(&s.sent, 1).await;
        let status: String = sqlx::query_scalar("SELECT status FROM redemption_records")
            .fetch_one(&s.pool)
            .await
            .unwrap();
        assert_eq!(status, "canceled");
    }

    #[tokio::test]
    async fn a_redemption_another_feature_found_settled_takes_that_status() {
        let s = settled(SettleOutcome::Done).await;
        s.service.receive(new_redemption("t-1"), Source::Twitch);
        settle_down().await;
        let bus = EventBus::default();
        let (_, mut events) = bus.subscribe();
        settled_elsewhere(&s.pool, &bus, "t-1", RedemptionStatus::Canceled).await;
        assert_eq!(wire(&mut events).await["type"], CHANGED);
        // Canceled is the end of it.
        settled_elsewhere(&s.pool, &bus, "t-1", RedemptionStatus::Fulfilled).await;
        let status: String = sqlx::query_scalar("SELECT status FROM redemption_records")
            .fetch_one(&s.pool)
            .await
            .unwrap();
        assert_eq!(status, "canceled");
        assert!(events.try_recv().is_err(), "announced once");
    }

    #[tokio::test]
    async fn a_settlement_twitch_already_did_is_not_kept_without_its_record() {
        let s = settled(SettleOutcome::Elsewhere(RedemptionStatus::Canceled)).await;
        s.service
            .receive_settling(new_redemption("t-1"), 1, Source::Twitch);
        settle_down().await;
        sqlx::query(
            "CREATE TRIGGER full BEFORE UPDATE ON redemption_records BEGIN SELECT RAISE(ABORT, 'full disk'); END",
        )
        .execute(&s.pool)
        .await
        .unwrap();
        s.handler
            .handle(&played_event(
                "e-1",
                "t-1",
                PlayedKind::Sound,
                PlayResult::Played,
            ))
            .await
            .unwrap();
        sent_count(&s.sent, 1).await;
        settle_down().await;
        let state: String = sqlx::query_scalar("SELECT state FROM redemption_settlements")
            .fetch_one(&s.pool)
            .await
            .unwrap();
        assert_eq!(state, "decided", "sent again at the next start");
    }

    #[tokio::test]
    async fn nothing_waiting_is_judged_while_the_module_is_off() {
        let pool = pool().await;
        let earlier = Timestamp::now() - Duration::from_secs(60);
        db::expect_settlement(&pool, "t-1", "w-1", 1, earlier)
            .await
            .unwrap();
        let switches = modules();
        switches.set_enabled(modules::REDEMPTION, false).unwrap();
        let (settle, sent) = settle_with(SettleOutcome::Done);
        let _service = start(
            pool.clone(),
            Arc::new(EventBus::default()),
            switches.clone(),
            Outbox::new(pool.clone(), switches.clone(), Vec::new()),
            settle,
        );
        tokio::time::sleep(settle::RESUME_AFTER * 2).await;
        assert!(sent.lock().unwrap().is_empty());
        // On for less than the wait, then off again: still nothing. The clock is held, so a busy machine cannot
        // stretch the first of these waits past the limit.
        tokio::time::pause();
        switches.set_enabled(modules::REDEMPTION, true).unwrap();
        tokio::time::sleep(settle::RESUME_AFTER / 3).await;
        switches.set_enabled(modules::REDEMPTION, false).unwrap();
        tokio::time::sleep(settle::RESUME_AFTER * 2).await;
        tokio::time::resume();
        settle_down().await;
        assert!(sent.lock().unwrap().is_empty());
        // Its result comes through once the module is on again, before anything is given up on.
        switches.set_enabled(modules::REDEMPTION, true).unwrap();
        db::record_played(
            &pool,
            "e-1",
            &RedemptionPlayed {
                redemption_id: "t-1".into(),
                what: PlayedKind::Sound,
                result: PlayResult::Played,
            },
        )
        .await
        .unwrap();
        sent_count(&sent, 1).await;
        assert!(sent.lock().unwrap()[0].fulfil);
    }

    #[tokio::test]
    async fn another_modules_switch_does_not_start_the_wait_over() {
        let pool = pool().await;
        let earlier = Timestamp::now() - Duration::from_secs(60);
        db::expect_settlement(&pool, "t-1", "w-1", 1, earlier)
            .await
            .unwrap();
        let switches = modules();
        let (settle, sent) = settle_with(SettleOutcome::Done);
        let _service = start(
            pool.clone(),
            Arc::new(EventBus::default()),
            switches.clone(),
            Outbox::new(pool.clone(), switches.clone(), Vec::new()),
            settle,
        );
        // Switched more often than the wait is long, for twice as long as it is.
        for n in 0..8 {
            switches.set_enabled(modules::SOUND, n % 2 == 0).unwrap();
            tokio::time::sleep(settle::RESUME_AFTER / 4).await;
        }
        assert_eq!(sent.lock().unwrap().len(), 1);
    }

    async fn wire(
        rx: &mut tokio::sync::broadcast::Receiver<toolkit_core::bus::Published>,
    ) -> serde_json::Value {
        let text = tokio::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .unwrap()
            .unwrap();
        serde_json::from_str(&text).unwrap()
    }

    #[tokio::test]
    async fn changes_are_announced_with_the_record_id_only() {
        let pool = pool().await;
        let bus = Arc::new(EventBus::default());
        let (_, mut rx) = bus.subscribe();
        let service = start(
            pool.clone(),
            bus.clone(),
            modules(),
            Outbox::new(pool.clone(), modules(), Vec::new()),
            no_settle(),
        );
        use RedemptionChange::*;
        use RedemptionStatus::*;
        service.receive(event("r-1", Added, Unfulfilled), Source::Twitch);
        let created = wire(&mut rx).await;
        // A repeat changes nothing and announces nothing; the status change does.
        service.receive(event("r-1", Added, Unfulfilled), Source::Twitch);
        service.receive(event("r-1", Updated, Fulfilled), Source::Twitch);
        let changed = wire(&mut rx).await;

        let id: String = sqlx::query_scalar("SELECT id FROM redemption_records")
            .fetch_one(&pool)
            .await
            .unwrap();
        for wire in [&created, &changed] {
            assert_eq!(wire["type"], CHANGED);
            assert_eq!(wire["source"], "twitch");
            assert_eq!(wire["payload"], serde_json::json!({ "id": id }));
        }
        assert!(changed["seq"].as_u64() > created["seq"].as_u64());
        assert!(rx.try_recv().is_err(), "nothing else was announced");
        drop(service);
    }

    #[tokio::test]
    async fn playback_kept_is_announced_once_for_its_record() {
        use toolkit_core::presentation::{PlayResult, PlayedKind};
        let pool = pool().await;
        let bus = Arc::new(EventBus::default());
        let (_, mut rx) = bus.subscribe();
        let service = start(
            pool.clone(),
            bus.clone(),
            modules(),
            Outbox::new(pool.clone(), modules(), Vec::new()),
            no_settle(),
        );
        service.receive(
            event(
                "r-1",
                RedemptionChange::Added,
                RedemptionStatus::Unfulfilled,
            ),
            Source::Twitch,
        );
        wire(&mut rx).await;
        let handler = subscriptions(pool.clone(), bus, no_settle())
            .remove(0)
            .handler;
        let played = |redemption: &str| OutboxEvent {
            id: format!("e-{redemption}"),
            event_type: REDEMPTION_PLAYED.into(),
            payload: serde_json::to_value(RedemptionPlayed {
                redemption_id: redemption.into(),
                what: PlayedKind::Sound,
                result: PlayResult::Played,
            })
            .unwrap(),
            occurred_at: Timestamp::now(),
        };
        let twitch_id: String =
            sqlx::query_scalar("SELECT twitch_redemption_id FROM redemption_records")
                .fetch_one(&pool)
                .await
                .unwrap();
        handler.handle(&played(&twitch_id)).await.unwrap();
        let id: String = sqlx::query_scalar("SELECT id FROM redemption_records")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            wire(&mut rx).await["payload"],
            serde_json::json!({ "id": id })
        );
        // A redelivery, and a redemption that was never recorded, announce nothing.
        handler.handle(&played(&twitch_id)).await.unwrap();
        handler.handle(&played("t-unknown")).await.unwrap();
        tokio::task::yield_now().await;
        assert!(rx.try_recv().is_err());
        drop(service);
    }

    #[tokio::test]
    async fn changed_event_type_matches_the_bus() {
        let pool = pool().await;
        let bus = Arc::new(EventBus::default());
        let (_, mut rx) = bus.subscribe();
        let service = start(
            pool.clone(),
            bus,
            modules(),
            Outbox::new(pool, modules(), Vec::new()),
            no_settle(),
        );
        service.receive(
            event(
                "r-1",
                RedemptionChange::Added,
                RedemptionStatus::Unfulfilled,
            ),
            Source::Twitch,
        );
        let wire = wire(&mut rx).await;
        // No missing, extra or renamed fields.
        let typed: RedemptionChangedEvent = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(typed).unwrap(), wire);
        let doc = serde_json::to_value(openapi()).unwrap();
        for (schema, value) in [
            ("RedemptionChangedEvent", &wire),
            ("RedemptionChangedPayload", &wire["payload"]),
        ] {
            for key in doc["components"]["schemas"][schema]["required"]
                .as_array()
                .unwrap_or_else(|| panic!("{schema} has a required list"))
            {
                let key = key.as_str().unwrap();
                assert!(
                    value.get(key).is_some(),
                    "{schema}.{key} is required but not sent"
                );
            }
        }
    }

    async fn get(pool: &SqlitePool, query: &str) -> (u16, serde_json::Value) {
        get_managed(pool, query, None).await
    }

    /// [`get`] with the port answering `managed` for the toolkit's rewards.
    async fn get_managed(
        pool: &SqlitePool,
        query: &str,
        managed: Option<&[&str]>,
    ) -> (u16, serde_json::Value) {
        let service = RedemptionService::start(db::tests::repo(pool), db::tests::modules(), |_| {});
        let ids: Option<std::collections::HashSet<String>> =
            managed.map(|m| m.iter().map(|s| (*s).to_owned()).collect());
        let port: crate::application::ManagedRewards = Arc::new(move || {
            let ids = ids.clone();
            Box::pin(async move { ids })
        });
        let res = http::routes(pool.clone(), Arc::new(service), port)
            .oneshot(
                Request::get(format!("/api/admin/redemptions{query}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = res.status().as_u16();
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    fn names(page: &serde_json::Value) -> Vec<String> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["user_name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Five records an hour apart; the newest is listed first.
    async fn seeded() -> SqlitePool {
        let pool = pool().await;
        let repo = repo(&pool);
        let rows = [
            (
                "r-1",
                "Alice",
                "alice",
                "Hydrate",
                RedemptionStatus::Unfulfilled,
            ),
            ("r-2", "Bob", "bob", "Hydrate", RedemptionStatus::Fulfilled),
            (
                "r-3",
                "小明",
                "xiaoming",
                "Song request",
                RedemptionStatus::Canceled,
            ),
            (
                "r-4",
                "Al_ice",
                "al_ice",
                "100% Song",
                RedemptionStatus::Unfulfilled,
            ),
            (
                "r-5",
                "Carol",
                "carol",
                "Hydrate",
                RedemptionStatus::Unknown,
            ),
        ];
        for (n, (id, name, login, reward, status)) in rows.into_iter().enumerate() {
            let mut e = event(id, RedemptionChange::Added, status);
            e.user_name = name.into();
            e.user_login = login.into();
            e.reward_title = reward.into();
            e.redeemed_at = format!("2026-11-16T{:02}:00:00Z", 10 + n);
            crate::application::record(&repo, e, Timestamp::now(), 0)
                .await
                .unwrap();
        }
        pool
    }

    #[tokio::test]
    async fn lists_newest_first_with_filters_and_pages() {
        let pool = seeded().await;
        let (status, all) = get(&pool, "").await;
        assert_eq!(status, 200);
        assert_eq!(all["total"], 5);
        assert_eq!(names(&all), ["Carol", "Al_ice", "小明", "Bob", "Alice"]);
        let first = &all["items"][4];
        assert_eq!(first["user_login"], "alice");
        assert_eq!(first["reward_title"], "Hydrate");
        assert_eq!(first["reward_cost"], 100);
        assert_eq!(
            first["user_input"], "<b>drink</b>",
            "raw; the UI escapes it"
        );
        assert_eq!(first["status"], "unfulfilled");
        assert_eq!(first["redeemed_at"], "2026-11-16T10:00:00.000Z");

        let cases = [
            // `to` is exclusive.
            (
                "?from=2026-11-16T11:00:00Z&to=2026-11-16T13:00:00Z",
                vec!["小明", "Bob"],
            ),
            // Offsets are honoured: 21:00 in UTC+8 is 13:00 UTC.
            ("?from=2026-11-16T21:00:00%2B08:00", vec!["Carol", "Al_ice"]),
            ("?viewer=ALI", vec!["Alice"]),
            ("?viewer=al_", vec!["Al_ice"]),
            ("?viewer=xiao", vec!["小明"]),
            ("?viewer=明", vec!["小明"]),
            ("?reward=song", vec!["Al_ice", "小明"]),
            ("?reward=100%25", vec!["Al_ice"]),
            ("?status=canceled", vec!["小明"]),
            ("?status=unknown", vec!["Carol"]),
            ("?reward=hydrate&status=fulfilled", vec!["Bob"]),
            (
                "?viewer=%20%20&reward=",
                vec!["Carol", "Al_ice", "小明", "Bob", "Alice"],
            ),
            ("?viewer=nobody", vec![]),
        ];
        for (query, expected) in cases {
            let (status, page) = get(&pool, query).await;
            assert_eq!(status, 200, "{query}");
            assert_eq!(names(&page), expected, "{query}");
            assert_eq!(page["total"], expected.len(), "{query}");
        }

        let (_, page) = get(&pool, "?limit=2&offset=2").await;
        assert_eq!(names(&page), ["小明", "Bob"]);
        assert_eq!(page["total"], 5, "total counts every page");
        let (_, page) = get(&pool, "?limit=2&offset=4").await;
        assert_eq!(names(&page), ["Alice"]);
        let (_, page) = get(&pool, "?reward=hydrate&limit=1&offset=1").await;
        assert_eq!(
            (names(&page), page["total"].as_u64()),
            (vec!["Bob".to_owned()], Some(3))
        );
    }

    #[tokio::test]
    async fn managed_keeps_to_the_toolkits_rewards_once_they_are_known() {
        let pool = pool().await;
        let repo = repo(&pool);
        for (id, reward, status) in [
            ("r-1", "own", RedemptionStatus::Unfulfilled),
            ("r-2", "own", RedemptionStatus::Unfulfilled),
            ("r-3", "dashboard", RedemptionStatus::Unfulfilled),
            ("r-4", "own", RedemptionStatus::Fulfilled),
        ] {
            let mut e = event(id, RedemptionChange::Added, status);
            e.reward_id = reward.into();
            crate::application::record(&repo, e, Timestamp::now(), 0)
                .await
                .unwrap();
        }
        let waiting = "?status=unfulfilled&limit=1";
        let managed = "?status=unfulfilled&managed=true&limit=1";
        for (query, port, total) in [
            (managed, Some(&["own"][..]), 2),
            // Unknown (signed out, no scope, Twitch failing): every reward, as without the filter.
            (managed, None, 3),
            // Known to be none: nothing waits for the toolkit.
            (managed, Some(&[][..]), 0),
            (waiting, Some(&["own"][..]), 3),
            ("?managed=false", Some(&["own"][..]), 4),
        ] {
            let (status, page) = get_managed(&pool, query, port).await;
            assert_eq!(status, 200, "{query} {port:?}");
            assert_eq!(page["total"], total, "{query} {port:?}");
        }
    }

    #[tokio::test]
    async fn sorts_by_each_column_in_both_directions() {
        let pool = seeded().await;
        for (id, cost) in [
            ("r-1", 300),
            ("r-2", 100),
            ("r-3", 500),
            ("r-4", 200),
            ("r-5", 400),
        ] {
            sqlx::query(
                "UPDATE redemption_records SET reward_cost = ? WHERE twitch_redemption_id = ?",
            )
            .bind(cost)
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        }
        let cases = [
            // Without parameters, and with the defaults spelled out: the order the list always had.
            ("", ["Carol", "Al_ice", "小明", "Bob", "Alice"]),
            (
                "?sort=time&order=desc",
                ["Carol", "Al_ice", "小明", "Bob", "Alice"],
            ),
            ("?order=asc", ["Alice", "Bob", "小明", "Al_ice", "Carol"]),
            // Names ignore ASCII case.
            (
                "?sort=viewer&order=asc",
                ["Al_ice", "Alice", "Bob", "Carol", "小明"],
            ),
            (
                "?sort=viewer&order=desc",
                ["小明", "Carol", "Bob", "Alice", "Al_ice"],
            ),
            // Equal values are newest first, in either direction.
            (
                "?sort=reward&order=asc",
                ["Al_ice", "Carol", "Bob", "Alice", "小明"],
            ),
            (
                "?sort=reward&order=desc",
                ["小明", "Carol", "Bob", "Alice", "Al_ice"],
            ),
            (
                "?sort=cost&order=asc",
                ["Bob", "Al_ice", "Alice", "Carol", "小明"],
            ),
            ("?sort=cost", ["小明", "Carol", "Alice", "Al_ice", "Bob"]),
            (
                "?sort=status&order=asc",
                ["小明", "Bob", "Al_ice", "Alice", "Carol"],
            ),
            (
                "?sort=status&order=desc",
                ["Carol", "Al_ice", "Alice", "Bob", "小明"],
            ),
        ];
        for (query, expected) in cases {
            let (status, page) = get(&pool, query).await;
            assert_eq!(status, 200, "{query}");
            assert_eq!(names(&page), expected, "{query}");
        }
        // The order is over all records, not within a page.
        let (_, page) = get(&pool, "?sort=cost&order=asc&limit=2&offset=2").await;
        assert_eq!(names(&page), ["Alice", "Carol"]);
    }

    #[tokio::test]
    async fn the_largest_page_is_100() {
        let (status, _) = get(&pool().await, "?limit=100").await;
        assert_eq!(status, 200);
    }

    #[tokio::test]
    async fn empty_database_lists_nothing() {
        let (status, page) = get(&pool().await, "").await;
        assert_eq!(status, 200);
        assert_eq!(
            page,
            serde_json::json!({ "items": [], "total": 0, "failed_writes": 0 })
        );
    }

    #[tokio::test]
    async fn bad_filters_are_rejected_with_a_code() {
        let pool = pool().await;
        for query in [
            "?from=yesterday",
            "?to=2026-11-16",
            "?status=refunded",
            "?limit=0",
            "?limit=101",
            "?offset=-1",
            "?sort=user_input",
            "?sort=redeemed_at;DROP",
            "?order=sideways",
        ] {
            let (status, body) = get(&pool, query).await;
            assert_eq!(status, 400, "{query}");
            assert_eq!(body["code"], "redemption.invalid_filter", "{query}");
        }
    }
}
