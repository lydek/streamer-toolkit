//! Wires the viewer directory to SQLite.

use std::{sync::Arc, time::Duration};

use sqlx::SqlitePool;
use toolkit_core::{time::Timestamp, twitch::ProfileImages};

use crate::application::ViewerService;

pub mod db;

const PRUNE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Starts the viewer directory in `pool`, which must already have [`db::MIGRATOR`] applied, looking up avatars
/// with `profiles`, and deletes history lines older than [`db::CHANGES_KEPT`] on start and once a day; needs a Tokio
/// runtime.
pub fn start(pool: SqlitePool, profiles: Arc<dyn ProfileImages>) -> ViewerService {
    tokio::spawn(prune_changes(pool.clone()));
    ViewerService::start(db::SqliteViewers::new(pool), profiles)
}

async fn prune_changes(pool: SqlitePool) {
    // Stops with the database instead of waking once a day only to fail.
    while !pool.is_closed() {
        // A failed clean-up keeps the lines until the next one.
        match db::delete_changes_before(&pool, Timestamp::now() - db::CHANGES_KEPT).await {
            Ok(0) => {}
            Ok(n) => tracing::info!(lines = n, "old viewer history deleted"),
            Err(e) => tracing::error!(error = %e, "old viewer history not deleted"),
        }
        tokio::time::sleep(PRUNE_EVERY).await;
    }
}
