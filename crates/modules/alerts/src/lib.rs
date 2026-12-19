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

/// The display seconds the Host hands the pages (`limits.json`).
pub const DISPLAY_SECONDS: [u8; 7] = domain::DISPLAY_SECONDS;
