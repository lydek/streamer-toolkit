//! What several modules need from Twitch without depending on the integration: looking up a viewer's profile
//! image (the Host implements it with Helix), and which image URLs may be shown.

use std::{collections::HashMap, future::Future, pin::Pin, time::Duration};

pub type ProfileBatch = Result<HashMap<String, String>, Duration>;

/// Looks up a viewer's Twitch profile image URL; the Host implements it with Helix. `None` when it cannot.
pub trait ProfileImages: Send + Sync + 'static {
    fn profile_image<'a>(
        &'a self,
        twitch_user_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>>;

    /// Looks up a group of viewers. An error gives the delay before a retry.
    fn profile_images<'a>(
        &'a self,
        ids: &'a [String],
    ) -> Pin<Box<dyn Future<Output = ProfileBatch> + Send + 'a>> {
        Box::pin(async move {
            let mut images = HashMap::new();
            for id in ids {
                if let Some(url) = self.profile_image(id).await {
                    images.insert(id.clone(), url);
                }
            }
            Ok(images)
        })
    }
}

/// Waits before each retry of a settlement Twitch could not take, given the length of one second in
/// milliseconds (tests pass a shorter one).
pub const fn settle_retry_delays(second_ms: u64) -> [Duration; 5] {
    [
        Duration::from_millis(second_ms),
        Duration::from_millis(2 * second_ms),
        Duration::from_millis(4 * second_ms),
        Duration::from_millis(8 * second_ms),
        Duration::from_millis(16 * second_ms),
    ]
}

/// The longest channel point reward ID kept (Twitch's are 36-character UUIDs).
pub const MAX_REWARD_ID_LEN: usize = 64;

/// Twitch's longest channel point reward title, in characters.
pub const MAX_REWARD_TITLE_LEN: usize = 45;

/// The longest Twitch login.
pub const MAX_LOGIN_LEN: usize = 25;

/// Twitch's limit for one chat message, in characters.
pub const MAX_CHAT_MESSAGE_LEN: usize = 500;

/// The longest chat command name (without its `!`), in characters.
pub const MAX_COMMAND_NAME_LEN: usize = 25;

/// Only Twitch's image CDN is shown on overlays and stored.
pub fn is_twitch_image(url: &str) -> bool {
    url.len() <= 512
        && url.starts_with("https://static-cdn.jtvnw.net/")
        && !url.contains(|c: char| {
            c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>' | '\\')
        })
}

/// Twitch OAuth scope strings, each written once. Integrations lists them for sign-in and EventSub; the Host
/// checks them before a Helix call.
pub mod scopes {
    pub const USER_READ_CHAT: &str = "user:read:chat";
    pub const MODERATOR_READ_FOLLOWERS: &str = "moderator:read:followers";
    pub const CHANNEL_READ_SUBSCRIPTIONS: &str = "channel:read:subscriptions";
    pub const CHANNEL_READ_REDEMPTIONS: &str = "channel:read:redemptions";
    pub const BITS_READ: &str = "bits:read";
    pub const CHANNEL_MANAGE_BROADCAST: &str = "channel:manage:broadcast";
    pub const CHANNEL_MANAGE_REDEMPTIONS: &str = "channel:manage:redemptions";
    pub const CHANNEL_MANAGE_POLLS: &str = "channel:manage:polls";
    pub const CHANNEL_MANAGE_PREDICTIONS: &str = "channel:manage:predictions";
    pub const USER_WRITE_CHAT: &str = "user:write:chat";
    pub const MODERATOR_MANAGE_CHAT_MESSAGES: &str = "moderator:manage:chat_messages";
    pub const MODERATOR_MANAGE_BANNED_USERS: &str = "moderator:manage:banned_users";
    pub const MODERATION_READ: &str = "moderation:read";
    pub const CHANNEL_READ_VIPS: &str = "channel:read:vips";
    pub const MODERATOR_MANAGE_SHOUTOUTS: &str = "moderator:manage:shoutouts";
    pub const CHANNEL_MANAGE_RAIDS: &str = "channel:manage:raids";
    pub const USER_READ_FOLLOWS: &str = "user:read:follows";
}
