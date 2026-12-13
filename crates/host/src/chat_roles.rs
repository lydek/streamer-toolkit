//! The custom groups chat shows beside a chatter's name. Chat asks with every message, so they are held in memory and
//! read again when the viewer list's groups or members change.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use sqlx::SqlitePool;
use toolkit_core::modules::{self, Modules};

type Shown = HashMap<String, Vec<chat::ChatCustomRole>>;

#[derive(Clone)]
pub(crate) struct ChatRoles {
    db: SqlitePool,
    modules: Arc<Modules>,
    /// By Twitch user ID; only groups shown in chat.
    shown: Arc<RwLock<Shown>>,
    /// One read at a time, so an earlier one never overwrites a later one.
    reading: Arc<tokio::sync::Mutex<()>>,
}

impl ChatRoles {
    /// Reads them at once; needs a Tokio runtime.
    pub(crate) fn start(db: SqlitePool, modules: Arc<Modules>) -> Self {
        let roles = Self {
            db,
            modules,
            shown: Default::default(),
            reading: Default::default(),
        };
        let first = roles.clone();
        tokio::spawn(async move { first.reload().await });
        roles
    }

    /// What the chat module asks: nothing while custom groups are off.
    pub(crate) fn lookup(&self) -> chat::RoleLookup {
        let (modules, shown) = (self.modules.clone(), self.shown.clone());
        Arc::new(move |user_id| {
            if !modules.is_enabled(modules::ROLES) {
                return Vec::new();
            }
            let shown = shown.read().unwrap_or_else(|e| e.into_inner());
            shown.get(user_id).cloned().unwrap_or_default()
        })
    }

    /// Reads them again; a failed read keeps what was held.
    pub(crate) async fn reload(&self) {
        let _reading = self.reading.lock().await;
        match viewers::shown_groups(&self.db).await {
            Ok(rows) => {
                let mut next = Shown::new();
                for (user_id, id, name, color) in rows {
                    next.entry(user_id)
                        .or_default()
                        .push(chat::ChatCustomRole { id, name, color });
                }
                *self.shown.write().unwrap_or_else(|e| e.into_inner()) = next;
            }
            Err(e) => tracing::warn!(error = %e, "custom groups not read for chat"),
        }
    }
}
