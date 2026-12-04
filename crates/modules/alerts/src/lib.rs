//! Follow, subscription, cheer and raid alerts (thin module): plays alerts on overlays one at a time while the
//! module is enabled.

pub mod application;
mod domain;
mod infrastructure;

pub use application::{AlertError, AlertsService, KindSeconds, Timing};
pub use infrastructure::{
    AlertEvent, AlertKindName, AlertOutcomeEvent, AlertReceivedEvent,
    http::{RecentAlertBody, routes},
    openapi,
};
