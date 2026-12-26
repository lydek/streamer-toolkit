//! Song requests (complex module, docs/modules/songs.md): the song list with its categories and import; requests
//! and their queue.

pub mod application;
mod domain;
mod infrastructure;

pub use application::requests::{
    COMMANDS, Changed, Hint, Hinted, Queue, Requested, Say, Settle, Settled, Shown, Upcoming,
};
pub use infrastructure::{
    Songs,
    db::{MIGRATOR, count_sung_between, requesters_between},
    openapi,
    requests::{Requests, request_routes, start_requests},
    routes, start,
};

/// The input limits the Host hands the pages (`limits.json`).
pub const TITLE_MAX_CHARS: usize = domain::TITLE_MAX_CHARS;
pub const ARTIST_MAX_CHARS: usize = domain::ARTIST_MAX_CHARS;
pub const CATEGORY_MAX_CHARS: usize = domain::CATEGORY_MAX_CHARS;
pub const IMPORT_MAX_BYTES: usize = infrastructure::http::IMPORT_MAX_BYTES;
pub const PER_VIEWER_MAX: u32 = domain::requests::PER_VIEWER_MAX;
pub const SAME_SONG_DAYS_MAX: u32 = domain::requests::SAME_SONG_DAYS_MAX;
pub const KEY_SHIFT_MAX: i8 = domain::requests::KEY_SHIFT_MAX;
pub const SUNG_SHOWN: u32 = application::requests::SUNG_SHOWN;
