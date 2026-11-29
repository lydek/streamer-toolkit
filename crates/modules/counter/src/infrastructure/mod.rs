//! Adapters: the admin API (behind the admin token, added by the host), the remote console's part, the
//! `counter.values` event and storage.

pub mod db;
pub(crate) mod http;

use std::{future::Future, sync::Arc};

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use toolkit_core::{
    bus::{Event, EventBus},
    commands::CommandTable,
    events::Source,
    modules::Modules,
};
use utoipa::{OpenApi, ToSchema};

use crate::application::{CounterService, MarathonStatus};
use toolkit_core::time::{self, Timestamp};

pub use http::{console_routes, routes};

/// The counter service the host runs.
pub type Counters = CounterService<db::SqliteCounters>;

const VALUES: &str = "counter.values";
const VALUES_VERSION: u32 = 1;
const MARATHON: &str = "counter.marathon";
const MARATHON_VERSION: u32 = 1;

/// The sub marathon timer. The remaining time is as of the event's `occurredAt` and goes on counting down from
/// there only while `running`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MarathonPayload {
    pub remaining_ms: i64,
    /// Counting down: live, not paused and time left.
    pub running: bool,
    /// Paused by hand; a stream starting does not resume it.
    pub paused: bool,
    /// The toolkit has seen the stream live.
    pub live: bool,
    pub sub_minutes: u32,
    pub bits_minutes: u32,
    pub max_hours: u32,
}

impl From<&MarathonStatus> for MarathonPayload {
    fn from(s: &MarathonStatus) -> Self {
        let m = &s.marathon;
        Self {
            remaining_ms: m.remaining_ms,
            running: s.running,
            paused: m.paused,
            live: s.live,
            sub_minutes: m.options.sub_minutes,
            bits_minutes: m.options.bits_minutes,
            max_hours: m.options.max_hours,
        }
    }
}

/// A `counter.marathon` event exactly as `/ws/overlay` sends it after any change and at each live status; the
/// snapshot keeps only the latest one.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MarathonEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: MarathonType,
    pub version: u32,
    pub seq: u64,
    pub occurred_at: String,
    pub source: Source,
    pub payload: MarathonPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub enum MarathonType {
    #[serde(rename = "counter.marathon")]
    CounterMarathon,
}

/// One counter on the overlay. `name` is broadcaster text: render it as text.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CounterValue {
    pub id: String,
    pub name: String,
    pub value: i64,
}

/// The `payload` of a `counter.values` event: every counter, in creation order.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CounterValuesPayload {
    pub counters: Vec<CounterValue>,
}

/// A `counter.values` event exactly as `/ws/overlay` sends it after any change; the snapshot keeps only the
/// latest one.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CounterValuesEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: CounterValuesType,
    pub version: u32,
    pub seq: u64,
    pub occurred_at: String,
    pub source: Source,
    pub payload: CounterValuesPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub enum CounterValuesType {
    #[serde(rename = "counter.values")]
    CounterValues,
}

/// Starts counters in `pool`, which must already have [`db::MIGRATOR`] applied, announcing every change as
/// `counter.values` on `bus`; `session` gives the stream session now. Needs a Tokio runtime.
pub fn start<F>(
    pool: SqlitePool,
    bus: Arc<EventBus>,
    modules: Arc<Modules>,
    commands: Arc<CommandTable>,
    session: impl Fn() -> F + Send + Sync + 'static,
) -> Arc<Counters>
where
    F: Future<Output = Option<String>> + Send + 'static,
{
    bus.retain(VALUES, 1);
    bus.retain(MARATHON, 1);
    let marathon_bus = bus.clone();
    CounterService::start(
        db::SqliteCounters::new(pool),
        commands,
        modules,
        Box::new(move || Box::pin(session())),
        Box::new(move |all| {
            let payload = CounterValuesPayload {
                counters: all
                    .iter()
                    .map(|c| CounterValue {
                        id: c.id.clone(),
                        name: c.name.clone(),
                        value: c.value,
                    })
                    .collect(),
            };
            bus.publish(Event {
                id: uuid::Uuid::now_v7().to_string(),
                event_type: VALUES,
                version: VALUES_VERSION,
                occurred_at: time::millis(Timestamp::now()),
                source: Source::System,
                payload: serde_json::to_value(payload).expect("counter values serialize"),
            });
        }),
        Box::new(move |status| {
            // Its anchor is the time its remaining time was worked out.
            marathon_bus.publish(Event {
                id: uuid::Uuid::now_v7().to_string(),
                event_type: MARATHON,
                version: MARATHON_VERSION,
                occurred_at: time::millis(status.marathon.anchor),
                source: Source::System,
                payload: serde_json::to_value(MarathonPayload::from(status))
                    .expect("marathon serializes"),
            });
        }),
    )
}

#[derive(OpenApi)]
#[openapi(
    paths(
        http::get_marathon,
        http::set_marathon_options,
        http::pause_marathon,
        http::add_to_marathon,
        http::list_viewer_counters,
        http::create_viewer_counter,
        http::rename_viewer_counter,
        http::delete_viewer_counter,
        http::viewer_counts,
        http::search_viewers,
        http::add_for_viewer,
        http::list_counters,
        http::create_counter,
        http::update_counter,
        http::delete_counter,
        http::add_to_counter,
        http::reset_counter
    ),
    components(schemas(CounterValuesEvent, MarathonEvent))
)]
struct CounterApi;

/// This module's part of the Host's OpenAPI document.
pub fn openapi() -> utoipa::openapi::OpenApi {
    CounterApi::openapi()
}

#[cfg(test)]
mod tests;
