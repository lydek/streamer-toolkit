//! Activity records (thin module): follows, subs, resubs, gifts, cheers and raids, stored with the stream session
//! they happened in and kept for the record retention the broadcaster chose.

mod application;
mod domain;
mod infrastructure;

pub use application::ActivityService;
pub use infrastructure::{
    db::{
        ActivityEntry, MIGRATOR, OtherRecords, Raider, Ranking, SessionCounts, activity_between,
        ranking, session_counts, session_entries, session_raiders, session_supporters,
    },
    http::routes,
    openapi, start,
};
