//! 設定檔: the named sets of module switches, home tiles and shortcuts (`toolkit_core::profiles`), and switching
//! between them. Admin routes; the caller adds the token check.

use std::{path::PathBuf, sync::Arc};

use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use clips::ClipsService;
use serde::{Deserialize, Serialize};
use toolkit_core::{
    modules::{self, Modules},
    outbox::Outbox,
    profiles::{self, ProfileError},
    settings::{self, Hotkey, ParkedModule, Profile, SceneRule, Settings},
};
use utoipa::ToSchema;

use crate::{
    admin::{ErrorBody, error},
    hotkeys::Hotkeys,
    services::valid_parked,
};

#[derive(Clone)]
pub(crate) struct ProfilesState {
    pub(crate) data_dir: PathBuf,
    pub(crate) modules: Arc<Modules>,
    pub(crate) outbox: Arc<Outbox>,
    pub(crate) clips: Arc<ClipsService>,
    pub(crate) hotkeys: Arc<Hotkeys>,
}

pub(crate) fn routes(state: ProfilesState) -> Router {
    Router::new()
        .route(
            "/api/admin/profiles",
            get(read_profiles).post(create_profile),
        )
        .route(
            "/api/admin/profiles/{name}",
            put(rename_profile).delete(delete_profile),
        )
        .route("/api/admin/profile-switch", post(switch_profile))
        .with_state(state)
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ProfileView {
    name: String,
    active: bool,
    disabled_modules: Vec<String>,
    /// The three homes' saved tiles; `null`: never arranged.
    home_tiles: Option<Vec<String>>,
    home_tiles_before: Option<Vec<String>>,
    home_tiles_after: Option<Vec<String>>,
    hotkeys: Vec<Hotkey>,
    /// The background music's scene rules, in priority order.
    bgm_scene_rules: Vec<SceneRule>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct ProfileName {
    name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct ProfileSwitch {
    name: String,
    /// The modules of the services not in use, which stay off whatever the profile says.
    #[serde(default)]
    blocked: Vec<ParkedModule>,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct ProfileSwitched {
    /// The profile that was in use; switching to it again undoes the switch.
    previous: String,
    /// Modules the profile has closed that were paused instead, because events still wait for them.
    held: Vec<String>,
    /// Names of the profile's scene rules disabled because their playlist was deleted.
    unlinked: Vec<String>,
    profiles: Vec<ProfileView>,
}

fn views(s: &Settings) -> Vec<ProfileView> {
    let active = profiles::active_position(s);
    profiles::all(s)
        .into_iter()
        .enumerate()
        .map(|(i, p): (usize, Profile)| ProfileView {
            name: p.name,
            active: i == active,
            disabled_modules: p.disabled_modules,
            home_tiles: p.home_tiles,
            home_tiles_before: p.home_tiles_before,
            home_tiles_after: p.home_tiles_after,
            hotkeys: p.hotkeys,
            bgm_scene_rules: p.bgm_scene_rules,
        })
        .collect()
}

fn refused(e: ProfileError) -> Response {
    let status = match e {
        ProfileError::InvalidName => StatusCode::BAD_REQUEST,
        ProfileError::NotFound => StatusCode::NOT_FOUND,
        ProfileError::NameTaken | ProfileError::InUse | ProfileError::TooMany => {
            StatusCode::CONFLICT
        }
    };
    error(status, &e.to_string())
}

fn not_saved() -> Response {
    error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed")
}

/// Every profile, in the order they were added.
#[utoipa::path(
    get,
    path = "/api/admin/profiles",
    tag = "admin",
    responses((status = 200, body = Vec<ProfileView>))
)]
pub(crate) async fn read_profiles(State(state): State<ProfilesState>) -> Response {
    Json(views(&settings::load(&state.data_dir))).into_response()
}

/// One change to the list, saved; answers with the list after it.
fn change(
    state: &ProfilesState,
    f: impl FnOnce(&mut Settings) -> Result<(), ProfileError>,
) -> Response {
    let mut done = Ok(());
    match settings::update(&state.data_dir, |s| done = f(s)) {
        Ok(saved) => match done {
            Ok(()) => Json(views(&saved)).into_response(),
            Err(e) => refused(e),
        },
        Err(e) => {
            tracing::error!(code = "settings.save_failed", error = %e, "profiles not saved");
            not_saved()
        }
    }
}

/// A new profile copying the one in use, which stays in use.
#[utoipa::path(
    post,
    path = "/api/admin/profiles",
    tag = "admin",
    request_body = ProfileName,
    responses(
        (status = 200, body = Vec<ProfileView>),
        (status = 400, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn create_profile(
    State(state): State<ProfilesState>,
    body: Result<Json<ProfileName>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return refused(ProfileError::InvalidName);
    };
    change(&state, |s| profiles::create(s, &body.name))
}

#[utoipa::path(
    put,
    path = "/api/admin/profiles/{name}",
    tag = "admin",
    params(("name" = String, Path)),
    request_body = ProfileName,
    responses(
        (status = 200, body = Vec<ProfileView>),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn rename_profile(
    State(state): State<ProfilesState>,
    Path(name): Path<String>,
    body: Result<Json<ProfileName>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return refused(ProfileError::InvalidName);
    };
    change(&state, |s| profiles::rename(s, &name, &body.name))
}

/// Deletes a profile not in use; nothing but its switches, tiles and shortcuts is lost.
#[utoipa::path(
    delete,
    path = "/api/admin/profiles/{name}",
    tag = "admin",
    params(("name" = String, Path)),
    responses(
        (status = 200, body = Vec<ProfileView>),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn delete_profile(
    State(state): State<ProfilesState>,
    Path(name): Path<String>,
) -> Response {
    change(&state, |s| profiles::delete(s, &name))
}

/// Switches to another profile: its switches, home tiles and shortcuts take effect at once.
#[utoipa::path(
    post,
    path = "/api/admin/profile-switch",
    tag = "admin",
    request_body = ProfileSwitch,
    responses(
        (status = 200, body = ProfileSwitched),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn switch_profile(
    State(state): State<ProfilesState>,
    body: Result<Json<ProfileSwitch>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return refused(ProfileError::InvalidName);
    };
    if !valid_parked(&body.blocked) {
        return error(StatusCode::BAD_REQUEST, "services.invalid");
    }
    static SWITCHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = SWITCHING.lock().await;

    let now = settings::load(&state.data_dir);
    let previous = profiles::active_name(&now).to_owned();
    let Some(target) = profiles::all(&now)
        .into_iter()
        .find(|p| p.name == body.name)
    else {
        return refused(ProfileError::NotFound);
    };
    if previous == body.name {
        return Json(ProfileSwitched {
            previous,
            held: Vec::new(),
            unlinked: Vec::new(),
            profiles: views(&now),
        })
        .into_response();
    }
    // As when a closed module is switched on: what was published while it was closed is never delivered.
    for module in &now.closed_modules {
        if !target.closed_modules.contains(module)
            && let Err(e) = state.outbox.skip_pending(module).await
        {
            tracing::error!(code = "outbox.storage_failed", error = %e, "closed-period events not skipped");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "outbox.storage_failed");
        }
    }
    let check = match state.outbox.check_pending().await {
        Ok(check) => check,
        Err(e) => {
            tracing::error!(code = "outbox.storage_failed", error = %e, "pending events not read");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "outbox.storage_failed");
        }
    };

    let unlinked = target
        .bgm_scene_rules
        .iter()
        .filter(|r| profiles::lost_playlist(r, &now.bgm.playlists))
        .map(|r| r.name.clone())
        .collect();
    let clips_were_on = state.modules.is_enabled(modules::CLIPS);
    let switched = state.modules.apply(|s| {
        let held = profiles::activate(s, &body.name, &body.blocked, |m| {
            state.outbox.waiting(&check, m)
        });
        held.map(|held| (held, views(s)))
    });
    let (held, profiles) = match switched {
        Ok(Ok(done)) => done,
        Ok(Err(e)) => return refused(e),
        Err(e) => {
            tracing::error!(code = "settings.save_failed", error = %e, "profile not switched");
            return not_saved();
        }
    };
    state.outbox.wake();
    if clips_were_on && !state.modules.is_enabled(modules::CLIPS) {
        state.clips.turned_off();
    }
    state.hotkeys.replaced();
    Json(ProfileSwitched {
        previous,
        held,
        unlinked,
        profiles,
    })
    .into_response()
}
