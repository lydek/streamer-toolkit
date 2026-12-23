//! The presentation queue for the admin UI: its status as the `presentation.queue` event (kept in the WebSocket
//! snapshot), and skipping the item playing, clearing it or stopping everything. Admin routes; the caller adds the
//! token check.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Query, State, rejection::QueryRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
};
use clips::ClipsService;
use serde::{Deserialize, Serialize};
use toolkit_core::time::{self, Timestamp};
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    presentation::{Presenter, QueueStatus, Stage},
};
use utoipa::{IntoParams, ToSchema};

use crate::admin::{ErrorBody, error};

const QUEUE_EVENT: &str = "presentation.queue";
const STOPPED_EVENT: &str = "presentation.stopped";
const SKIPPED_EVENT: &str = "presentation.skipped";
const VERSION: u32 = 1;

/// A `presentation.queue` event exactly as `/ws/overlay` sends it; the snapshot keeps the latest one per stage.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PresentationQueueEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: PresentationQueueType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: QueueStatus,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum PresentationQueueType {
    #[serde(rename = "presentation.queue")]
    PresentationQueue,
}

/// A `presentation.stopped` event exactly as `/ws/overlay` sends it: every overlay stops its picture and sound at
/// once. Not kept in snapshots.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PresentationStoppedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: PresentationStoppedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: Stopped,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum PresentationStoppedType {
    #[serde(rename = "presentation.stopped")]
    PresentationStopped,
}

/// A `presentation.skipped` event exactly as `/ws/overlay` sends it: the overlay of `stage` stops its picture and
/// sound at once. Not kept in snapshots.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PresentationSkippedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: PresentationSkippedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: SkippedPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum PresentationSkippedType {
    #[serde(rename = "presentation.skipped")]
    PresentationSkipped,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct SkippedPayload {
    /// The overlay whose item was skipped.
    stage: Stage,
}

fn publish(bus: &EventBus, event_type: &'static str, payload: serde_json::Value) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type,
        version: VERSION,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::System,
        payload,
    });
}

/// Keeps the latest queue status of each stage in snapshots.
pub(crate) fn retain(bus: &EventBus) {
    bus.retain(QUEUE_EVENT, Stage::ALL.len());
}

/// Publishes one stage's queue status; a snapshot keeps only the latest one of each stage.
pub(crate) fn publish_status(bus: &EventBus, status: &QueueStatus) {
    let stage = status.stage;
    bus.publish_changing(
        Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: QUEUE_EVENT,
            version: VERSION,
            occurred_at: time::millis(Timestamp::now()),
            source: Source::System,
            payload: serde_json::to_value(status).expect("status serializes"),
        },
        QUEUE_EVENT,
        |recent| recent.retain(|e| e.payload["stage"] != serde_json::json!(stage)),
    );
}

/// Keeps the latest queue status of each stage in snapshots and publishes every change.
pub(crate) fn follow(presenter: &Presenter, bus: Arc<EventBus>) {
    retain(&bus);
    for stage in Stage::ALL {
        let mut status = presenter.subscribe(stage);
        let bus = bus.clone();
        tokio::spawn(async move {
            loop {
                let current = status.borrow_and_update().clone();
                publish_status(&bus, &current);
                if status.changed().await.is_err() {
                    return;
                }
            }
        });
    }
}

#[derive(Clone)]
pub(crate) struct QueueState {
    presenter: Arc<Presenter>,
    bus: Arc<EventBus>,
    clips: Arc<ClipsService>,
}

/// The remote console's part (docs/design/pairing.md §7): skip and the emergency stop, not clearing what waits; both
/// act on every overlay's queue. The console listener adds its own checks.
pub(crate) fn console_routes(
    presenter: Arc<Presenter>,
    bus: Arc<EventBus>,
    clips: Arc<ClipsService>,
) -> Router {
    Router::new()
        .route("/api/console/queue/skip", post(skip_all))
        .route("/api/console/queue/stop", post(stop_queue))
        .with_state(QueueState {
            presenter,
            bus,
            clips,
        })
}

pub(crate) fn routes(
    presenter: Arc<Presenter>,
    bus: Arc<EventBus>,
    clips: Arc<ClipsService>,
) -> Router {
    Router::new()
        .route("/api/admin/queue/skip", post(skip_queue))
        .route("/api/admin/queue/clear", post(clear_queue))
        .route("/api/admin/queue/stop", post(stop_queue))
        .with_state(QueueState {
            presenter,
            bus,
            clips,
        })
}

#[derive(Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct Skipped {
    /// Whether an item was playing.
    skipped: bool,
}

#[derive(Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct Cleared {
    /// Waiting items that will not play.
    cancelled: usize,
}

#[derive(Debug, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub(crate) struct Stopped {
    /// Whether an item was playing.
    stopped: bool,
    /// Waiting items that will not play.
    cancelled: usize,
}

/// Which overlay's queue a request is about; every queue when absent.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct StageFilter {
    stage: Option<Stage>,
}

/// Ends the item playing on one overlay (`stage`) or on every overlay; the overlay stops picture and sound at once,
/// and the waiting items follow after the gap. Records (redemptions, check-ins) are not touched.
#[utoipa::path(
    post,
    path = "/api/admin/queue/skip",
    tag = "admin",
    params(StageFilter),
    responses(
        (status = 200, body = Skipped),
        (status = 400, description = "`queue.invalid_stage`: `stage` names no overlay", body = ErrorBody),
    )
)]
pub(crate) async fn skip_queue(
    State(s): State<QueueState>,
    filter: Result<Query<StageFilter>, QueryRejection>,
) -> Response {
    let Ok(Query(filter)) = filter else {
        return invalid_stage();
    };
    Json(skip(&s, filter.stage)).into_response()
}

fn invalid_stage() -> Response {
    error(StatusCode::BAD_REQUEST, "queue.invalid_stage")
}

/// The console's skip: every overlay's queue, whatever the request says.
async fn skip_all(State(s): State<QueueState>) -> Json<Skipped> {
    Json(skip(&s, None))
}

fn skip(s: &QueueState, only: Option<Stage>) -> Skipped {
    // Published by skip() itself, under the queue's lock, like the emergency stop.
    let skipped = s
        .presenter
        .skip(only, |stage| publish_skipped(&s.bus, stage));
    Skipped { skipped }
}

fn publish_skipped(bus: &EventBus, stage: Stage) {
    publish(
        bus,
        SKIPPED_EVENT,
        serde_json::to_value(SkippedPayload { stage }).expect("serializes"),
    );
}

/// Cancels every waiting item of one overlay's queue (`stage`) or of every queue; the ones playing finish. Records
/// (redemptions, check-ins) are not touched.
#[utoipa::path(
    post,
    path = "/api/admin/queue/clear",
    tag = "admin",
    params(StageFilter),
    responses(
        (status = 200, body = Cleared),
        (status = 400, description = "`queue.invalid_stage`: `stage` names no overlay", body = ErrorBody),
    )
)]
pub(crate) async fn clear_queue(
    State(s): State<QueueState>,
    filter: Result<Query<StageFilter>, QueryRejection>,
) -> Response {
    let Ok(Query(filter)) = filter else {
        return invalid_stage();
    };
    Json(Cleared {
        cancelled: s.presenter.clear(filter.stage),
    })
    .into_response()
}

/// Emergency stop: ends the items playing and cancels the waiting ones on every overlay; overlays stop picture and sound at once.
/// The SO clip player stops too and keeps its queue. Records (redemptions, check-ins) are not touched.
#[utoipa::path(
    post,
    path = "/api/admin/queue/stop",
    tag = "admin",
    responses((status = 200, body = Stopped))
)]
pub(crate) async fn stop_queue(State(s): State<QueueState>) -> Json<Stopped> {
    // Clips are timed by their own player, not the presentation queue.
    s.clips.stop();
    Json(stop_all(&s.presenter, &s.bus))
}

/// The emergency stop: ends the item playing and drops the waiting ones; every overlay hears it at once.
pub(crate) fn stop_all(presenter: &Presenter, bus: &Arc<EventBus>) -> Stopped {
    // Published by stop() itself, under the queue's lock, so nothing queued after it plays before overlays hear it.
    let bus = bus.clone();
    let (stopped, cancelled) = presenter.stop(move |stopped, cancelled| {
        publish(
            &bus,
            STOPPED_EVENT,
            serde_json::to_value(Stopped { stopped, cancelled }).expect("serializes"),
        )
    });
    Stopped { stopped, cancelled }
}

/// A rehearsal's stop: ends and drops only what the simulator queued.
pub(crate) fn stop_simulated(presenter: &Presenter, bus: &EventBus) {
    presenter.stop_simulated(|stage| publish_skipped(bus, stage));
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn status(stage: Stage, waiting: usize) -> QueueStatus {
        let mut status = QueueStatus::empty(stage, Duration::from_secs(1));
        status.waiting = (0..waiting)
            .map(|n| toolkit_core::presentation::Waiting {
                stage,
                subject: toolkit_core::presentation::Subject::Sound {
                    sound: format!("s{n}"),
                    viewer: "v".into(),
                },
                show_ms: 1000,
                on_air: true,
            })
            .collect();
        status
    }

    #[test]
    fn a_snapshot_keeps_the_latest_status_of_each_stage() {
        let bus = EventBus::default();
        retain(&bus);
        publish_status(&bus, &status(Stage::Alerts, 1));
        publish_status(&bus, &status(Stage::Sound, 3));
        publish_status(&bus, &status(Stage::Alerts, 2));
        publish_status(&bus, &status(Stage::Alerts, 0));

        let snapshot: serde_json::Value = serde_json::from_str(&bus.subscribe().0).unwrap();
        let kept: Vec<(String, usize)> = snapshot["payload"][QUEUE_EVENT]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["payload"]["stage"].as_str().unwrap().to_owned(),
                    e["payload"]["waiting"].as_array().unwrap().len(),
                )
            })
            .collect();
        assert_eq!(
            kept,
            [("sound".to_owned(), 3), ("alerts".to_owned(), 0)],
            "one per stage, the newest of each"
        );
    }
}
