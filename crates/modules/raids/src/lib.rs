//! Raids (thin module): the raids the broadcaster started, so recently raided channels can be left out of the
//! live followed channels. Starting and canceling a raid go through Helix in the Host.

mod application;
mod domain;
mod infrastructure;

pub use domain::{COUNTDOWN, EXCLUDE_DAYS_MAX};
pub use infrastructure::db::{MIGRATOR, forget_latest_raid, raided_within, record_raid};
