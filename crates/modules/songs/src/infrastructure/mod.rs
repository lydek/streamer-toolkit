//! Admin API for the song list; the Host puts these routes behind the admin token.

pub mod db;
pub(crate) mod http;
mod import;
pub mod requests;

use std::sync::Arc;

use sqlx::SqlitePool;
use utoipa::OpenApi;

use crate::application::SongsService;
use db::SqliteSongs;

pub use http::routes;

pub type Songs = SongsService<SqliteSongs>;

/// The song list on `pool` (migrated by the Host).
pub fn start(pool: SqlitePool) -> Arc<Songs> {
    Arc::new(SongsService::new(SqliteSongs::new(pool)))
}

#[derive(OpenApi)]
#[openapi(paths(
    http::song_library,
    http::create_song,
    http::update_song,
    http::delete_song,
    http::create_song_category,
    http::update_song_category,
    http::delete_song_category,
    http::preview_song_import,
    http::apply_song_import
))]
struct SongsApi;

pub fn openapi() -> utoipa::openapi::OpenApi {
    let mut doc = SongsApi::openapi();
    doc.merge(requests::RequestsApi::openapi());
    doc
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod request_tests;
