//! 聊天過濾 (complex module, docs/modules/chat-filter.md): rules over the channel's own chat that delete, time out or
//! ban, and the record of what was done.

use std::{path::PathBuf, sync::Arc};

use sqlx::SqlitePool;
use toolkit_core::modules::Modules;

mod application;
mod domain;
mod infrastructure;

pub use application::{Ban, BoxFuture, ChatFilter, Moderation, ModerationError};
pub use domain::{
    CAPS_COUNT, CHARS_COUNT, EMOTES_COUNT, REPEATS_SECONDS, REPEATS_TIMES, TERM_MAX_CHARS,
    TIMEOUT_MAX_SECONDS,
};
pub use infrastructure::db::{ChatFilterRecords, MIGRATOR};
pub use infrastructure::http::{openapi, routes};

/// Starts the filter over `pool`; `changed` is told whenever its record changes. Needs a Tokio runtime.
pub fn start(
    data_dir: PathBuf,
    modules: Arc<Modules>,
    pool: SqlitePool,
    moderation: Arc<dyn Moderation>,
    changed: impl Fn() + Send + Sync + 'static,
) -> Arc<ChatFilter> {
    ChatFilter::start(
        data_dir,
        modules,
        moderation,
        Arc::new(infrastructure::db::SqliteActions(pool)),
        Box::new(changed),
    )
}
