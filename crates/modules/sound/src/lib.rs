//! Sound management (thin module): a library of imported sound files with a label and volume each, the slots that
//! choose what alerts, check-ins and channel point rewards play, and the reward sounds for `/overlay/sound/`.

pub mod application;
mod domain;
mod infrastructure;

pub use application::{SoundError, SoundService};
pub use domain::{Cue, CuePoint, MAX_BYTES};
pub use infrastructure::{
    AlertSound, PlaySound, PlayTimeline, SoundCue, SoundPlayEvent, TimelinePoint, console_routes,
    file_routes, openapi, routes,
};

/// The combo limits the Host hands the pages (`limits.json`).
pub const COMBO_STEPS_MAX: usize = domain::combo::MAX_STEPS;
pub const COMBO_POINTS_MAX: usize = domain::combo::MAX_POINTS;
pub const COMBO_LENGTH_MAX_MS: u64 = domain::combo::MAX_LENGTH.as_millis() as u64;
pub const COMBO_UNMEASURED_MS: u64 = domain::combo::UNMEASURED.as_millis() as u64;
pub const COMBO_REPEAT_MAX: u8 = domain::combo::MAX_REPEAT;
pub const COMBO_GAP_MAX_MS: u16 = domain::combo::MAX_GAP_MS;
pub const COMBO_WAIT_MAX_MS: u16 = domain::combo::MAX_WAIT_MS;
