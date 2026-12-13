//! The viewer directory (thin module): every Twitch user seen in chat, alerts or redemptions, with their name,
//! avatar, roles and when they were first and last seen; a renamed viewer is still the same row.

mod application;
mod domain;
mod infrastructure;

pub use application::{ChatSeen, ViewerService};
pub use infrastructure::{
    db::{
        Listing, MIGRATOR, RoleFilter, ViewerName, ViewerPage, ViewerRow, avatars, find, list,
        names, replace_roles, search,
    },
    start,
};
