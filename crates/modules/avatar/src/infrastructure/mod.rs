//! Wires the interactions to SQLite and the admin API.

use std::sync::Arc;

use sqlx::SqlitePool;
use utoipa::OpenApi;

use crate::application::{Avatar, Link};

pub mod db;
mod http;

pub use http::routes;

/// The interactions as the Host holds them.
pub type Interactions = Avatar<db::SqliteInteractions>;

/// Starts the interactions in `pool`, which must already have [`db::MIGRATOR`] applied, running them on `link`;
/// `on_running` hears the key of the run that starts (`None` once none is running). Needs a Tokio runtime.
pub fn start(
    pool: SqlitePool,
    link: impl Link,
    on_running: impl Fn(Option<&str>) + Send + Sync + 'static,
) -> Arc<Interactions> {
    Avatar::start(db::SqliteInteractions::new(pool), link, on_running)
}

#[derive(OpenApi)]
#[openapi(paths(
    http::list_interactions,
    http::create_interaction,
    http::update_interaction,
    http::delete_interaction,
    http::test_interaction,
    http::stop_interaction,
))]
struct AvatarApi;

/// This module's part of the Host's OpenAPI document.
pub fn openapi() -> utoipa::openapi::OpenApi {
    AvatarApi::openapi()
}

#[cfg(test)]
mod tests;
