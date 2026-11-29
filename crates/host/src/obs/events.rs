//! `obs.status` and `obs.state` on the bus, both kept in the WebSocket snapshot.

use integrations::obs::{ObsState, ObsStatus};
use serde::{Deserialize, Serialize};
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    streaming::StreamingState,
};
use utoipa::ToSchema;

use toolkit_core::time::{self, Timestamp};

pub(crate) const STATUS_EVENT: &str = "obs.status";
const STATUS_VERSION: u32 = 1;
pub(crate) const STATE_EVENT: &str = "obs.state";
const STATE_VERSION: u32 = 1;

/// The `payload` of an `obs.status` event, and the `status` of `GET /api/admin/obs`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct ObsStatusPayload {
    state: ObsState,
    /// Stable code such as `obs.auth_failed`; `null` when connected or right after startup.
    #[schema(required)]
    reason: Option<String>,
}

impl From<ObsStatus> for ObsStatusPayload {
    fn from(status: ObsStatus) -> Self {
        Self {
            state: status.state,
            reason: status.reason.map(Into::into),
        }
    }
}

/// An `obs.status` event exactly as `/ws/overlay` sends it; the snapshot keeps only the latest one.
// The bus serializes its own envelope; the snapshot test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ObsStatusEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ObsStatusType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: ObsStatusPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum ObsStatusType {
    #[serde(rename = "obs.status")]
    ObsStatus,
}

/// An `obs.state` event exactly as `/ws/overlay` sends it; the snapshot keeps only the latest one.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ObsStateEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ObsStateType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: StreamingState,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum ObsStateType {
    #[serde(rename = "obs.state")]
    ObsState,
}

/// Keeps the latest `obs.status` and `obs.state` for snapshots.
pub(crate) fn retain(bus: &EventBus) {
    bus.retain(STATUS_EVENT, 1);
    bus.retain(STATE_EVENT, 1);
}

pub(crate) fn publish_state(bus: &EventBus, state: &StreamingState) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: STATE_EVENT,
        version: STATE_VERSION,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::Obs,
        payload: serde_json::to_value(state).expect("state serializes"),
    });
}

pub(crate) fn publish(bus: &EventBus, status: ObsStatus) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: STATUS_EVENT,
        version: STATUS_VERSION,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::Obs,
        payload: serde_json::to_value(ObsStatusPayload::from(status)).expect("status serializes"),
    });
}
