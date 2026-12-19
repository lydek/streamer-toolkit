//! The viewer directory (thin module): every Twitch user seen in chat, alerts or redemptions, with their name,
//! avatar, roles and when they were first and last seen; a renamed viewer is still the same row.

mod application;
mod domain;
mod infrastructure;

pub use application::{ChatSeen, ViewerService};
pub use domain::{GROUP_NAME_MAX, InvalidGroup};
pub use infrastructure::{
    db::{
        Change, ChangeKind, Group, GroupError, Listing, MIGRATOR, RoleFilter, SortBy, ViewerName,
        ViewerPage, ViewerRow, avatars, changes, create_group, delete, delete_group, find, groups,
        list, memberships, names, replace_roles, search, set_member, set_test, shown_groups,
        test_ids, update_group,
    },
    start,
};
