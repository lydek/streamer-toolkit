//! 聊天過濾 (complex module, docs/modules/chat-filter.md): rules over the channel's own chat that take messages down.

mod application;
mod domain;
mod infrastructure;

pub use application::{BoxFuture, ChatFilter, Moderation, ModerationError};
pub use infrastructure::http::{openapi, routes};
