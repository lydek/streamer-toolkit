//! Chat (thin module): forwards chat messages to overlays while the module is enabled, stores the ones from Twitch
//! for the record retention, and clears what moderators take down.

pub mod application;
mod domain;
mod infrastructure;

pub use application::{ChatService, Gap};
pub use infrastructure::{
    ChatFirstEvent, ChatMessageEvent, ChatMessagePayload, ChatRemovedEvent,
    db::{
        ChatRecords, MIGRATOR, StoredMessage, count_between, gaps, messages_between,
        recent_messages, session_chat_counts, top_chatters,
    },
    http::{ChatGap, StoredChatMessage, routes},
    openapi, start,
};
