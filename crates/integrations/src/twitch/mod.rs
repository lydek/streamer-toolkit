//! Twitch adapter. Types are hand-written serde structs covering only the fields we use.

pub mod auth;
pub mod contests;
pub mod eventsub;
pub mod helix;
pub mod irc;
pub mod streams;

use toolkit_core::twitch::scopes::*;

/// Scopes requested at login. A stored token missing any of them (issued before one was added) asks the user
/// to sign in again.
pub const MVP_SCOPES: &[&str] = &[
    USER_READ_CHAT,
    MODERATOR_READ_FOLLOWERS,
    CHANNEL_READ_SUBSCRIPTIONS,
    CHANNEL_READ_REDEMPTIONS,
    BITS_READ,
];

/// Scopes a feature may add when it is first turned on (docs/decisions.md Twitch scope); anything else is refused.
pub const FEATURE_SCOPES: &[&str] = &[
    CHANNEL_MANAGE_BROADCAST,
    CHANNEL_MANAGE_REDEMPTIONS,
    CHANNEL_MANAGE_POLLS,
    CHANNEL_MANAGE_PREDICTIONS,
    USER_WRITE_CHAT,
    MODERATOR_MANAGE_CHAT_MESSAGES,
    MODERATOR_MANAGE_BANNED_USERS,
    MODERATION_READ,
    CHANNEL_READ_VIPS,
    MODERATOR_MANAGE_SHOUTOUTS,
    CHANNEL_MANAGE_RAIDS,
    USER_READ_FOLLOWS,
];
