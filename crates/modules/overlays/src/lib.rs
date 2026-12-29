//! Screen tools (thin module): the break / starting-soon card on `/overlay/break/`, whose countdown end is stored so
//! a restart or an overlay reload shows the same time, and small on-stream warnings on `/overlay/warnings/` when the
//! chat overlay or Twitch is down or the mic stays muted. The built-in overlays share a theme and text size. GIFs and
//! videos imported into `media/` can show on a redemption.

pub mod application;
mod domain;
mod infrastructure;

pub use domain::{Countdown, warnings::Conditions};
pub use infrastructure::{
    AppearanceEvent, BreakEvent, Deps, MediaPlayEvent, Overlays, WarningsEvent, console_routes,
    db::MIGRATOR, media_file_routes, openapi, routes, start,
};

/// The input limits the Host hands the pages (`limits.json`).
pub const MEDIA_MAX_BYTES: usize = domain::media::MAX_BYTES;
pub const MEDIA_GIF_MS: u32 = domain::media::GIF_MS;
pub const MEDIA_DURATION_MAX_MS: u32 = domain::media::DURATION_MAX_MS;
pub const BREAK_TEXT_MAX: usize = domain::TEXT_MAX;
pub const BREAK_MINUTES_MAX: u32 = domain::MINUTES_MAX;
pub const WARNING_MIC_SECONDS_MAX: u32 = domain::warnings::MIC_SECONDS_MAX;
pub const TEXT_SIZE: std::ops::RangeInclusive<u16> = domain::appearance::TEXT_SIZE;
pub const TEXT_SIZE_STEP: u16 = domain::appearance::TEXT_SIZE_STEP;
