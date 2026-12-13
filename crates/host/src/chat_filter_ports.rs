//! The chat filter's Twitch side (docs/modules/chat-filter.md): deleting a message as the broadcaster through Helix.

use std::sync::Arc;

use chat_filter::{BoxFuture, Moderation, ModerationError};
use integrations::{
    tls::HttpsClient,
    twitch::{
        auth::TwitchAuth,
        helix::{Helix, HelixError},
    },
};
use tokio::sync::RwLock;

const DELETE_SCOPE: &str = "moderator:manage:chat_messages";

pub(crate) struct HelixModeration {
    pub(crate) twitch: Arc<RwLock<TwitchAuth>>,
    pub(crate) helix: String,
    pub(crate) http: HttpsClient,
}

impl HelixModeration {
    /// The signed-in broadcaster's user ID, when the sign-in has `scope`.
    fn broadcaster_with(twitch: &TwitchAuth, scope: &str) -> Option<String> {
        twitch
            .token()
            .filter(|t| t.scopes.iter().any(|s| s == scope))
            .map(|t| t.user_id)
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    }
}

impl Moderation for HelixModeration {
    fn exempt_ids(&self) -> Vec<String> {
        // Busy only while a Client ID change holds the lock; the channel's own messages are exempt either way.
        let token = self.twitch.try_read().ok().and_then(|t| t.token());
        token.map(|t| t.user_id).into_iter().collect()
    }

    fn can_delete(&self) -> bool {
        self.twitch
            .try_read()
            .is_ok_and(|t| Self::broadcaster_with(&t, DELETE_SCOPE).is_some())
    }

    fn delete(&self, message_id: String) -> BoxFuture<Result<(), ModerationError>> {
        let (twitch, base, http) = (self.twitch.clone(), self.helix.clone(), self.http.clone());
        Box::pin(async move {
            let refused = |why: &str| ModerationError::Refused(why.into());
            if !message_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err(refused("chat.invalid_message_id"));
            }
            let twitch = twitch.read().await.clone();
            let id = Self::broadcaster_with(&twitch, DELETE_SCOPE)
                .ok_or_else(|| refused("twitch.scope_required"))?;
            Helix::new(&base, twitch, http)
                .delete(&format!(
                    "/moderation/chat?broadcaster_id={id}&moderator_id={id}&message_id={message_id}"
                ))
                .await
                .map_err(|e| match e {
                    HelixError::RateLimited(wait) => ModerationError::RateLimited(wait),
                    e => ModerationError::Refused(e.to_string()),
                })
        })
    }
}
