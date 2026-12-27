//! 跳跳 (mic avatar) image sets: each set holds an idle picture and optionally a talking and an AFK one (a missing
//! one falls back to the idle picture). Thin module, no database: `sets.json` and the pictures live together in the
//! data folder's `mic-avatar/`, and the pictures are read from `GET /media/mic-avatar/{name}` (read-only, no token).
//! The first set created is in use; the set in use cannot be deleted while another set exists. Admin routes; the
//! caller adds the token check. `detect` reads the mic and says whether 跳跳 is talking, idle or AFK; `config` tells the overlay which pictures and
//! animation to show.

use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{
        DefaultBodyLimit, Path as UrlPath, Query, State,
        rejection::{BytesRejection, JsonRejection, QueryRejection},
    },
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use toolkit_core::image::ImageFormat;
use utoipa::{IntoParams, ToSchema};

use crate::admin::{ErrorBody, error};

pub(crate) mod config;
pub(crate) mod detect;
pub(crate) use config::MicConfigEvent;
pub(crate) use detect::{MicStateEvent, STATE_EVENT};

/// The largest picture accepted.
pub(crate) const MAX_BYTES: usize = 5 * 1024 * 1024;
pub(crate) const MAX_NAME_CHARS: usize = 40;
const FILE: &str = "sets.json";

#[derive(Clone)]
pub(crate) struct MicAvatarState {
    dir: PathBuf,
    /// One read-modify-write of `sets.json` at a time.
    lock: Arc<Mutex<()>>,
    /// Told after every change of the sets, so the overlay follows.
    config: Arc<config::Feed>,
}

impl MicAvatarState {
    pub(crate) fn new(data_dir: &Path, config: Arc<config::Feed>) -> Self {
        Self {
            dir: data_dir.join(toolkit_core::paths::MIC_AVATAR),
            lock: Arc::default(),
            config,
        }
    }
}

pub(crate) fn routes(data_dir: &Path, config: Arc<config::Feed>) -> Router {
    Router::new()
        .route(
            "/api/admin/mic-avatar/sets",
            get(list_sets).post(create_set),
        )
        .route(
            "/api/admin/mic-avatar/sets/{id}",
            put(update_set).delete(delete_set),
        )
        .route("/api/admin/mic-avatar/sets/{id}/use", post(use_set))
        .route(
            "/api/admin/mic-avatar/pictures",
            post(upload_picture).layer(DefaultBodyLimit::max(MAX_BYTES)),
        )
        .with_state(MicAvatarState::new(data_dir, config))
}

/// The read-only picture files the overlay and the page show: `GET /media/mic-avatar/{name}`, no token.
pub(crate) fn file_routes(data_dir: &Path) -> Router {
    Router::new()
        .route("/media/mic-avatar/{name}", get(image_file))
        .with_state(data_dir.join(toolkit_core::paths::MIC_AVATAR))
}

/// What `sets.json` holds.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
struct Stored {
    sets: Vec<StoredSet>,
    /// The ID of the set in use; `None` only while there is no set.
    active: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct StoredSet {
    id: String,
    name: String,
    idle: String,
    talk: Option<String>,
    afk: Option<String>,
}

/// Which picture the avatar shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Look {
    Idle,
    Talk,
    Afk,
}

impl StoredSet {
    /// The file shown for `look`: a talking or AFK picture left out falls back to the idle one.
    pub(crate) fn picture(&self, look: Look) -> &str {
        let own = match look {
            Look::Idle => None,
            Look::Talk => self.talk.as_deref(),
            Look::Afk => self.afk.as_deref(),
        };
        own.unwrap_or(&self.idle)
    }

    fn pictures(&self) -> impl Iterator<Item = &str> {
        [Some(&self.idle), self.talk.as_ref(), self.afk.as_ref()]
            .into_iter()
            .flatten()
            .map(String::as_str)
    }
}

impl Stored {
    fn pictures(&self) -> HashSet<&str> {
        self.sets.iter().flat_map(StoredSet::pictures).collect()
    }
}

/// A file naming a picture the Host could not have stored (e.g. `../x` from a restored backup) is unreadable, so no
/// path from it is ever served or removed.
fn load(dir: &Path) -> io::Result<Stored> {
    let stored: Stored = match fs::read(dir.join(FILE)) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Stored::default()),
        Err(e) => return Err(e),
    };
    if let Some(bad) = stored
        .pictures()
        .into_iter()
        .find(|n| ImageFormat::of_file(n).is_none())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("not a stored picture name: {bad:?}"),
        ));
    }
    Ok(stored)
}

/// Written to disk before the rename, as `settings::save` does, so a crash never leaves a half-written file.
fn save(dir: &Path, stored: &Stored) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    let mut file = fs::File::create(&tmp)?;
    file.write_all(&serde_json::to_vec_pretty(stored)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, dir.join(FILE))
}

/// Removes the pictures no set names: one is uploaded before the set that uses it is saved, so a save that never came
/// leaves it behind, and backups would carry it along. Only as the Host starts, when no upload waits for its save. A
/// folder without any set is left alone: its `sets.json` may have been lost. So is one linked from elsewhere, as in a
/// backup: what it holds may not be this app's.
pub(crate) fn remove_unused(data_dir: &Path) {
    let dir = &data_dir.join(toolkit_core::paths::MIC_AVATAR);
    if dir.is_symlink() {
        return;
    }
    let Ok(stored) = load(dir) else { return };
    let used = stored.pictures();
    if used.is_empty() {
        return;
    }
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if ImageFormat::of_file(&name).is_some()
            && !used.contains(name.as_str())
            && let Err(e) = fs::remove_file(entry.path())
        {
            tracing::warn!(error = %e, "unused mic avatar picture not removed");
        }
    }
}

/// Reads, applies `change` and saves, all under the lock. A `sets.json` that cannot be read or parsed is an error and
/// stays as it is. Pictures no set names any more are removed after the new file is saved, never before.
fn update<T>(
    s: &MicAvatarState,
    change: impl FnOnce(&mut Stored, &Path) -> Result<T, Response>,
) -> Result<T, Response> {
    let _guard = s.lock.lock().unwrap_or_else(PoisonError::into_inner);
    let mut stored = load(&s.dir).map_err(|e| unreadable(&e))?;
    let before: HashSet<String> = stored.pictures().into_iter().map(str::to_owned).collect();
    let out = change(&mut stored, &s.dir)?;
    save(&s.dir, &stored).map_err(|e| {
        tracing::error!(error = %e, "mic avatar sets not saved");
        error(StatusCode::INTERNAL_SERVER_ERROR, "mic_avatar.save_failed")
    })?;
    let kept = stored.pictures();
    for gone in before.iter().filter(|n| !kept.contains(n.as_str())) {
        if let Err(e) = fs::remove_file(s.dir.join(gone)) {
            tracing::warn!(error = %e, picture = %gone, "mic avatar picture not removed");
        }
    }
    s.config.publish();
    Ok(out)
}

fn unreadable(e: &io::Error) -> Response {
    tracing::error!(error = %e, "mic avatar sets unreadable");
    error(StatusCode::INTERNAL_SERVER_ERROR, "mic_avatar.unreadable")
}

fn url(name: &str) -> String {
    format!("/media/mic-avatar/{name}")
}

/// A stored picture.
#[derive(Debug, Clone, Serialize, ToSchema, PartialEq, Eq)]
pub(crate) struct MicPicture {
    name: String,
    /// Where the page and the overlay read it.
    url: String,
}

impl MicPicture {
    fn of(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            url: url(name),
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema, PartialEq, Eq)]
pub(crate) struct MicSet {
    id: String,
    name: String,
    idle: MicPicture,
    /// `null` when left out: the idle picture shows instead.
    #[schema(required)]
    talk: Option<MicPicture>,
    /// `null` when left out: the idle picture shows instead.
    #[schema(required)]
    afk: Option<MicPicture>,
}

impl From<&StoredSet> for MicSet {
    fn from(s: &StoredSet) -> Self {
        Self {
            id: s.id.clone(),
            name: s.name.clone(),
            idle: MicPicture::of(&s.idle),
            talk: s.talk.as_deref().map(MicPicture::of),
            afk: s.afk.as_deref().map(MicPicture::of),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct MicSets {
    sets: Vec<MicSet>,
    /// The ID of the set in use; `null` only while there is no set.
    #[schema(required)]
    active: Option<String>,
}

/// A set to keep; the pictures are stored names from the upload.
#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct MicSetBody {
    /// 1 to 40 characters.
    name: String,
    idle: String,
    talk: Option<String>,
    afk: Option<String>,
}

impl MicSetBody {
    /// The set under `id`, once its name and pictures check out.
    fn check(self, id: String, dir: &Path) -> Result<StoredSet, Response> {
        let name = self.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err(error(StatusCode::BAD_REQUEST, "mic_avatar.invalid_name"));
        }
        if self.idle.is_empty() {
            return Err(error(StatusCode::BAD_REQUEST, "mic_avatar.idle_required"));
        }
        let stored = |n: &str| ImageFormat::of_file(n).is_some() && dir.join(n).is_file();
        let left_out = |n: &Option<String>| n.as_deref().is_some_and(|n| !stored(n));
        if !stored(&self.idle) || left_out(&self.talk) || left_out(&self.afk) {
            return Err(error(
                StatusCode::BAD_REQUEST,
                "mic_avatar.picture_not_found",
            ));
        }
        Ok(StoredSet {
            id,
            name,
            idle: self.idle,
            talk: self.talk,
            afk: self.afk,
        })
    }
}

/// The image sets and the one in use.
#[utoipa::path(
    get,
    path = "/api/admin/mic-avatar/sets",
    tag = "admin",
    responses(
        (status = 200, body = MicSets),
        (status = 500, description = "`mic_avatar.unreadable`: `sets.json` cannot be read; it is left as it is", body = ErrorBody),
    )
)]
pub(crate) async fn list_sets(State(s): State<MicAvatarState>) -> Response {
    let _guard = s.lock.lock().unwrap_or_else(PoisonError::into_inner);
    match load(&s.dir) {
        Ok(stored) => Json(MicSets {
            sets: stored.sets.iter().map(MicSet::from).collect(),
            active: stored.active,
        })
        .into_response(),
        Err(e) => unreadable(&e),
    }
}

/// Adds a set. The first one is in use.
#[utoipa::path(
    post,
    path = "/api/admin/mic-avatar/sets",
    tag = "admin",
    request_body = MicSetBody,
    responses(
        (status = 200, body = MicSet),
        (status = 400, description = "`mic_avatar.invalid`, `mic_avatar.invalid_name` (empty or over 40 characters), `mic_avatar.idle_required` or `mic_avatar.picture_not_found` (not uploaded)", body = ErrorBody),
        (status = 500, description = "`mic_avatar.unreadable` or `mic_avatar.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn create_set(
    State(s): State<MicAvatarState>,
    body: Result<Json<MicSetBody>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "mic_avatar.invalid");
    };
    let made = update(&s, |stored, dir| {
        let set = body.check(uuid::Uuid::now_v7().to_string(), dir)?;
        if stored.active.is_none() {
            stored.active = Some(set.id.clone());
        }
        stored.sets.push(set.clone());
        Ok(set)
    });
    match made {
        Ok(set) => Json(MicSet::from(&set)).into_response(),
        Err(r) => r,
    }
}

/// Replaces a set's name and pictures; pictures it no longer names are removed.
#[utoipa::path(
    put,
    path = "/api/admin/mic-avatar/sets/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = MicSetBody,
    responses(
        (status = 200, body = MicSet),
        (status = 400, description = "As adding a set", body = ErrorBody),
        (status = 404, description = "`mic_avatar.set_not_found`", body = ErrorBody),
        (status = 500, description = "`mic_avatar.unreadable` or `mic_avatar.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn update_set(
    State(s): State<MicAvatarState>,
    UrlPath(id): UrlPath<String>,
    body: Result<Json<MicSetBody>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "mic_avatar.invalid");
    };
    let changed = update(&s, |stored, dir| {
        let at = stored
            .sets
            .iter()
            .position(|set| set.id == id)
            .ok_or_else(set_not_found)?;
        let set = body.check(id, dir)?;
        stored.sets[at] = set.clone();
        Ok(set)
    });
    match changed {
        Ok(set) => Json(MicSet::from(&set)).into_response(),
        Err(r) => r,
    }
}

/// Removes a set and its pictures. The set in use stays while another set exists.
#[utoipa::path(
    delete,
    path = "/api/admin/mic-avatar/sets/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`mic_avatar.set_not_found`", body = ErrorBody),
        (status = 409, description = "`mic_avatar.set_in_use`: use another set first", body = ErrorBody),
        (status = 500, description = "`mic_avatar.unreadable` or `mic_avatar.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn delete_set(
    State(s): State<MicAvatarState>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    let gone = update(&s, |stored, _| {
        let at = stored
            .sets
            .iter()
            .position(|set| set.id == id)
            .ok_or_else(set_not_found)?;
        let in_use = stored.active.as_deref() == Some(id.as_str());
        if in_use && stored.sets.len() > 1 {
            return Err(error(StatusCode::CONFLICT, "mic_avatar.set_in_use"));
        }
        stored.sets.remove(at);
        if in_use {
            stored.active = None;
        }
        Ok(())
    });
    match gone {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(r) => r,
    }
}

/// Makes a set the one in use.
#[utoipa::path(
    post,
    path = "/api/admin/mic-avatar/sets/{id}/use",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`mic_avatar.set_not_found`", body = ErrorBody),
        (status = 500, description = "`mic_avatar.unreadable` or `mic_avatar.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn use_set(
    State(s): State<MicAvatarState>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    let used = update(&s, |stored, _| {
        if !stored.sets.iter().any(|set| set.id == id) {
            return Err(set_not_found());
        }
        stored.active = Some(id);
        Ok(())
    });
    match used {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(r) => r,
    }
}

fn set_not_found() -> Response {
    error(StatusCode::NOT_FOUND, "mic_avatar.set_not_found")
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct PictureQuery {
    /// The original file name: its extension must match the content.
    name: String,
}

/// Stores a PNG, JPG, GIF or WebP picture (at most 5 MB, no SVG) under a new name for a set to use. The body is the
/// file itself. A picture no set names stays until one does.
#[utoipa::path(
    post,
    path = "/api/admin/mic-avatar/pictures",
    tag = "admin",
    params(PictureQuery),
    request_body(content = String, content_type = "application/octet-stream", description = "The image file"),
    responses(
        (status = 200, body = MicPicture),
        (status = 400, description = "`mic_avatar.unsupported_image`: not a PNG, JPG, GIF or WebP file (by extension and content)", body = ErrorBody),
        (status = 413, description = "`mic_avatar.image_too_large`: larger than 5 MB", body = ErrorBody),
        (status = 500, description = "`mic_avatar.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn upload_picture(
    State(s): State<MicAvatarState>,
    query: Result<Query<PictureQuery>, QueryRejection>,
    body: Result<Bytes, BytesRejection>,
) -> Response {
    let Ok(Query(q)) = query else {
        return error(StatusCode::BAD_REQUEST, "mic_avatar.unsupported_image");
    };
    let bytes = match body {
        Ok(b) => b,
        Err(e) if e.status() == StatusCode::PAYLOAD_TOO_LARGE => {
            return error(StatusCode::PAYLOAD_TOO_LARGE, "mic_avatar.image_too_large");
        }
        Err(_) => return error(StatusCode::BAD_REQUEST, "mic_avatar.unsupported_image"),
    };
    let Some(format) = ImageFormat::detect(&q.name, &bytes) else {
        return error(StatusCode::BAD_REQUEST, "mic_avatar.unsupported_image");
    };
    // A new name every time, so no cache shows a replaced picture.
    let name = format!("{}.{}", uuid::Uuid::now_v7(), format.extension());
    let saved = async {
        tokio::fs::create_dir_all(&s.dir).await?;
        crate::file_name::write_new(s.dir.join(&name), bytes).await
    };
    match saved.await {
        Ok(()) => Json(MicPicture::of(&name)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "mic avatar picture not saved");
            error(StatusCode::INTERNAL_SERVER_ERROR, "mic_avatar.save_failed")
        }
    }
}

/// A picture with the Content-Type of its format, never sniffed; only UUID names of the four formats are served.
pub(crate) async fn image_file(
    State(dir): State<PathBuf>,
    UrlPath(name): UrlPath<String>,
) -> Response {
    let Some(format) = ImageFormat::of_file(&name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(bytes) = tokio::fs::read(dir.join(&name)).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut res = Response::new(Body::from(bytes));
    let headers = res.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.content_type()),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    res
}

#[cfg(test)]
mod tests;
