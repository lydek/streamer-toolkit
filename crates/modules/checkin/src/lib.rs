//! Check-ins (complex module): one per viewer per business day, judged in the broadcaster's time zone, with a
//! stamp card derived from the total (docs/modules/checkin.md).

pub mod application;
mod domain;
mod infrastructure;

pub use application::{CheckinService, FIRST_DAY, IMAGE_MAX_BYTES, ProfileImages, Timing};
pub use infrastructure::{
    COMMANDS, CheckinChangedEvent, CheckinChangedPayload, CheckinStampedEvent,
    CheckinStampedPayload,
    card_style::image_routes,
    db::{
        CheckedInEntry, HandChange, HandRecord, MIGRATOR, Standing, checked_in_between,
        ensure_viewer, hand_records, record_count, standing, top_checkins, totals_of,
    },
    http::{CheckinSettingsBody, IMPORT_MAX_BYTES, routes},
    openapi, start, subscriptions,
};

/// The input limits the Host hands the pages (`limits.json`).
pub const CARD_SLOTS_MAX: u32 = domain::CardSlots::MAX;
pub const CARD_TEXT_MAX: usize = domain::style::TEXT_MAX;
pub const CARD_PER_ROW_MAX: u32 = domain::style::PER_ROW_MAX;
pub const DEDUCT_REASON_MAX: usize = domain::Deduction::REASON_MAX;
