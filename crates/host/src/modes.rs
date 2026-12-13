//! 模式 (docs/architecture.md): one button for OBS, background music and extras. A mode runs several modules, so it
//! lives in the Host; the saved list is in `settings.json`. The decisions are pure functions. Admin routes; the
//! caller adds the token check.

use std::{collections::HashSet, path::PathBuf};

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use toolkit_core::{modes::Mode, settings};
use utoipa::ToSchema;

use crate::admin::{ErrorBody, error};

const MAX_MODES: usize = 5;
const NAME_MAX: usize = 20;
/// The range `set_input_volume` takes.
const VOLUME_DB: std::ops::RangeInclusive<f32> = -100.0..=26.0;

#[derive(Clone)]
pub(crate) struct ModesState {
    pub(crate) data_dir: PathBuf,
}

pub(crate) fn routes(state: ModesState) -> Router {
    Router::new()
        .route("/api/admin/modes", get(modes).put(set_modes))
        .with_state(state)
}

#[derive(Serialize, Deserialize, ToSchema)]
pub(crate) struct Modes {
    /// In the broadcaster's order.
    modes: Vec<Mode>,
}

/// The saved modes.
#[utoipa::path(
    get,
    path = "/api/admin/modes",
    tag = "admin",
    responses((status = 200, body = Modes))
)]
pub(crate) async fn modes(State(state): State<ModesState>) -> Json<Modes> {
    Json(Modes {
        modes: settings::load(&state.data_dir).modes,
    })
}

/// Replaces every mode; a mode without a saved one's ID gets a new one. Nothing is checked against OBS or the
/// playlists, which may be closed or gone; the admin UI flags what is missing.
#[utoipa::path(
    put,
    path = "/api/admin/modes",
    tag = "admin",
    request_body = Vec<Mode>,
    responses(
        (status = 200, body = Modes),
        (status = 400, description = "`modes.too_many` (over 5), `modes.invalid_name` (empty or over 20 characters), `modes.duplicate_name`, `modes.no_scene`, `modes.invalid_volume` (outside -100 to 26 dB) or `modes.invalid` (not a list of modes, or a source or input listed twice)", body = ErrorBody),
        (status = 500, description = "`settings.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_modes(
    State(state): State<ModesState>,
    body: Result<Json<Vec<Mode>>, JsonRejection>,
) -> Response {
    let Ok(Json(list)) = body else {
        return error(StatusCode::BAD_REQUEST, "modes.invalid");
    };
    let mut checked = Err("modes.invalid");
    let saved = settings::update(&state.data_dir, |s| {
        checked = prepare(list, &s.modes, || uuid::Uuid::now_v7().to_string());
        if let Ok(modes) = &checked {
            s.modes = modes.clone();
        }
    });
    match (checked, saved) {
        (_, Err(_)) => error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed"),
        (Err(code), _) => error(StatusCode::BAD_REQUEST, code),
        (Ok(modes), Ok(_)) => Json(Modes { modes }).into_response(),
    }
}

/// Checks a whole new list against the rules, trims the names, and keeps each saved mode's ID.
fn prepare(
    mut modes: Vec<Mode>,
    saved: &[Mode],
    mut new_id: impl FnMut() -> String,
) -> Result<Vec<Mode>, &'static str> {
    if modes.len() > MAX_MODES {
        return Err("modes.too_many");
    }
    let (mut names, mut ids) = (HashSet::new(), HashSet::new());
    for mode in &mut modes {
        mode.name = mode.name.trim().to_owned();
        if mode.name.is_empty() || mode.name.chars().count() > NAME_MAX {
            return Err("modes.invalid_name");
        }
        if !names.insert(mode.name.clone()) {
            return Err("modes.duplicate_name");
        }
        if mode.scene.is_empty() {
            return Err("modes.no_scene");
        }
        let mut sources = HashSet::new();
        let mut inputs = HashSet::new();
        if !mode
            .sources
            .iter()
            .all(|s| sources.insert((&s.group, &s.name)))
            || !mode.audio.iter().all(|a| inputs.insert(&a.input))
        {
            return Err("modes.invalid");
        }
        if mode
            .audio
            .iter()
            .filter_map(|a| a.volume_db)
            .any(|db| !VOLUME_DB.contains(&db))
        {
            return Err("modes.invalid_volume");
        }
        if !saved.iter().any(|s| s.id == mode.id) || !ids.insert(mode.id.clone()) {
            mode.id = new_id();
        }
    }
    Ok(modes)
}

#[cfg(test)]
mod tests {
    use toolkit_core::modes::{ModeAudio, ModeIcon, ModeSource};

    use super::*;

    fn mode(id: &str, name: &str) -> Mode {
        Mode {
            id: id.into(),
            name: name.into(),
            icon: ModeIcon::Star,
            scene: "Main".into(),
            sources: Vec::new(),
            audio: Vec::new(),
            music: None,
        }
    }

    fn check(modes: Vec<Mode>, saved: &[Mode]) -> Result<Vec<Mode>, &'static str> {
        let mut next = 0;
        prepare(modes, saved, || {
            next += 1;
            format!("new-{next}")
        })
    }

    #[test]
    fn saved_ids_stay_and_new_or_repeated_ones_are_assigned() {
        let saved = [mode("a", "A")];
        let got = check(
            vec![
                mode("a", " A "),
                mode("", "B"),
                mode("made-up", "C"),
                mode("a", "D"),
            ],
            &saved,
        )
        .unwrap();
        let ids: Vec<_> = got.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["a", "new-1", "new-2", "new-3"]);
        assert_eq!(got[0].name, "A");
    }

    #[test]
    fn bad_lists_are_refused_with_the_reason() {
        let six = (0..6).map(|i| mode("", &i.to_string())).collect();
        assert_eq!(check(six, &[]), Err("modes.too_many"));
        for name in ["  ", &"字".repeat(21)] {
            assert_eq!(check(vec![mode("", name)], &[]), Err("modes.invalid_name"));
        }
        assert!(check(vec![mode("", &"字".repeat(20))], &[]).is_ok());
        assert_eq!(
            check(vec![mode("", "A"), mode("", "A ")], &[]),
            Err("modes.duplicate_name")
        );
        let mut no_scene = mode("", "A");
        no_scene.scene.clear();
        assert_eq!(check(vec![no_scene], &[]), Err("modes.no_scene"));
        for db in [-100.1, 26.1, f32::NAN, f32::INFINITY] {
            let mut loud = mode("", "A");
            loud.audio = vec![ModeAudio {
                input: "Mic".into(),
                volume_db: Some(db),
            }];
            assert_eq!(check(vec![loud], &[]), Err("modes.invalid_volume"));
        }
        let mut twice = mode("", "A");
        twice.sources = vec![
            ModeSource {
                group: None,
                name: "Cam".into(),
                shown: true,
            };
            2
        ];
        assert_eq!(check(vec![twice], &[]), Err("modes.invalid"));
    }

    #[tokio::test]
    async fn the_list_is_saved_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let state = ModesState {
            data_dir: dir.path().to_owned(),
        };
        assert!(modes(State(state.clone())).await.0.modes.is_empty());
        let response = set_modes(State(state.clone()), Ok(Json(vec![mode("", "唱歌")]))).await;
        assert_eq!(response.status(), StatusCode::OK);
        let saved = modes(State(state.clone())).await.0.modes;
        assert_eq!(saved.len(), 1);
        assert!(!saved[0].id.is_empty());
        assert_eq!(settings::load(dir.path()).modes, saved);
        // A refused list changes nothing.
        let response = set_modes(State(state.clone()), Ok(Json(vec![mode("", " ")]))).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(modes(State(state)).await.0.modes, saved);
    }
}
