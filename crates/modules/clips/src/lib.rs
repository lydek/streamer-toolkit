//! SO clips (thin module): a queue of Twitch clips looked up on Helix, played from the video file or through the
//! official clip embed, and shoutouts that queue the channel's clip, kept per stream session.

pub mod application;
mod domain;
mod infrastructure;

pub use application::{
    BUFFER_MAX, ClipError, ClipLookup, ClipsService, LookupError,
    shoutouts::{CLIP_DAYS, CLIP_SECONDS, COMMANDS, Channel, ShoutoutChannel, ShoutoutTwitch},
};
pub use domain::{Clip, ClipId};
pub use infrastructure::{
    ClipStateEvent, Shoutouts, ShoutoutsChangedEvent, db::MIGRATOR, openapi, routes,
    shoutout_routes, start_shoutouts,
};
