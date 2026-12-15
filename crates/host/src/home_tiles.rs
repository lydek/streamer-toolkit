//! Admin home tile order, one per stream stage (開播前, 直播中, 下播後), kept in `settings.json`. The Host checks the
//! format only; which IDs exist is the admin UI's business (it skips unknown ones). Admin routes; the caller adds the
//! token check.

use std::path::PathBuf;

use axum::{
    Json, Router,
    extract::{
        Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use toolkit_core::settings::{self, Settings};
use utoipa::{IntoParams, ToSchema};

use crate::admin::{ErrorBody, error};

const MAX_TILES: usize = 50;
const MAX_ID_LEN: usize = 32;

/// Which stage's home.
#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum HomeStage {
    Before,
    #[default]
    Live,
    After,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct StageQuery {
    /// `before`, `live` (the default) or `after`.
    #[param(inline)]
    stage: Option<HomeStage>,
}

fn stage_of(query: Result<Query<StageQuery>, QueryRejection>) -> Option<HomeStage> {
    query.ok().map(|Query(q)| q.stage.unwrap_or_default())
}

fn saved_for(s: &mut Settings, stage: HomeStage) -> &mut Option<Vec<String>> {
    match stage {
        HomeStage::Before => &mut s.home_tiles_before,
        HomeStage::Live => &mut s.home_tiles,
        HomeStage::After => &mut s.home_tiles_after,
    }
}

pub(crate) fn routes(data_dir: PathBuf) -> Router {
    Router::new()
        .route("/api/admin/home-tiles", get(home_tiles).put(set_home_tiles))
        .with_state(data_dir)
}

/// A stage's tile IDs in display order; `null` when never arranged (the admin UI shows that stage's defaults).
#[utoipa::path(
    get,
    path = "/api/admin/home-tiles",
    tag = "admin",
    params(StageQuery),
    responses(
        (status = 200, body = Option<Vec<String>>),
        (status = 400, description = "`home.invalid_tiles`: unknown stage", body = ErrorBody),
    )
)]
pub(crate) async fn home_tiles(
    State(data_dir): State<PathBuf>,
    query: Result<Query<StageQuery>, QueryRejection>,
) -> Response {
    let Some(stage) = stage_of(query) else {
        return error(StatusCode::BAD_REQUEST, "home.invalid_tiles");
    };
    let mut saved = settings::load(&data_dir);
    Json(saved_for(&mut saved, stage).take()).into_response()
}

/// Saves a stage's tile order: up to 50 IDs of 1-32 characters `[a-z0-9-]`; duplicates keep their first position.
/// `null` restores that stage's defaults; `[]` keeps it empty. The other stages are left as they are.
#[utoipa::path(
    put,
    path = "/api/admin/home-tiles",
    tag = "admin",
    params(StageQuery),
    request_body = Option<Vec<String>>,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn set_home_tiles(
    State(data_dir): State<PathBuf>,
    query: Result<Query<StageQuery>, QueryRejection>,
    body: Result<Json<Option<Vec<String>>>, JsonRejection>,
) -> Response {
    // Malformed bodies and stages get the same error code as bad IDs instead of axum's plain-text rejection.
    let (Some(stage), Ok(Json(body))) = (stage_of(query), body) else {
        return error(StatusCode::BAD_REQUEST, "home.invalid_tiles");
    };
    let tiles = match body.map(checked) {
        None => None,
        Some(Some(tiles)) => Some(tiles),
        Some(None) => return error(StatusCode::BAD_REQUEST, "home.invalid_tiles"),
    };
    if settings::update(&data_dir, |s| {
        *saved_for(s, stage) = tiles;
    })
    .is_err()
    {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    StatusCode::NO_CONTENT.into_response()
}

/// The IDs without duplicates, or `None` when the list or an ID is out of format.
fn checked(ids: Vec<String>) -> Option<Vec<String>> {
    if ids.len() > MAX_TILES {
        return None;
    }
    let mut unique = Vec::with_capacity(ids.len());
    for id in ids {
        let valid = (1..=MAX_ID_LEN).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !valid {
            return None;
        }
        if !unique.contains(&id) {
            unique.push(id);
        }
    }
    Some(unique)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn format_check() {
        assert_eq!(
            checked(ids(&["chat", "check-in2", "chat"])),
            Some(ids(&["chat", "check-in2"]))
        );
        assert_eq!(checked(Vec::new()), Some(Vec::new()));
        assert_eq!(
            checked(ids(&[&"a".repeat(32)])),
            Some(ids(&[&"a".repeat(32)]))
        );
        assert_eq!(checked(ids(&[&"a".repeat(33)])), None);
        assert_eq!(checked(ids(&[""])), None);
        assert_eq!(checked(ids(&["Chat"])), None);
        assert_eq!(checked(ids(&["chat_box"])), None);
        assert_eq!(checked(ids(&["<script>"])), None);
        assert_eq!(checked(vec!["a".to_string(); 50]), Some(ids(&["a"])));
        assert_eq!(checked(vec!["a".to_string(); 51]), None);
    }
}
