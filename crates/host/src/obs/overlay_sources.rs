//! The browser sources that show this Host's overlays: listing them, and adding or removing one in a scene.

use std::{collections::HashSet, sync::Arc};

use axum::{
    Json,
    extract::Query,
    extract::State,
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use toolkit_core::streaming::{BrowserSource, Scene, SceneItem, StreamingError, StreamingSoftware};
use utoipa::ToSchema;

use super::{ObsLink, routes::command_response};
use crate::admin::{ErrorBody, error};

/// The overlay path, with its query, that `url` opens on this Host (port `port`); `None` for any other address.
/// Other addresses go no further than this: they may hold another service's token. An address with a user name or
/// password is never ours.
pub(crate) fn own_overlay(url: &str, port: u16) -> Option<String> {
    let uri: Uri = url.parse().ok()?;
    let ours = uri.scheme_str() == Some("http")
        && uri.authority().is_some_and(|a| !a.as_str().contains('@'))
        && matches!(uri.host(), Some("127.0.0.1" | "localhost"))
        && uri.port_u16() == Some(port);
    let path = uri
        .path_and_query()
        .filter(|p| ours && overlay_path(p.path()))?;
    Some(path.as_str().to_owned())
}

/// A path under `/overlay/` that stays there wherever it is resolved: no `.` or `..` segment, no backslash, and no
/// encoded `.`, `/` or backslash.
fn overlay_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    path.starts_with("/overlay/")
        && !path.contains('\\')
        && !["%2e", "%2f", "%5c"].iter().any(|e| lower.contains(e))
        && !path.split('/').any(|s| s == "." || s == "..")
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ObsSources {
    /// Whether OBS is connected; the rest is empty while it is not.
    connected: bool,
    /// Whether OBS runs on this computer; overlays can be added to scenes only then, since the Host's addresses
    /// open nowhere else.
    local: bool,
    /// The scene on air.
    #[schema(required)]
    live_scene: Option<String>,
    /// Every scene, in OBS's order.
    scenes: Vec<String>,
    /// The browser sources that show one of this Host's overlays; other browser sources are left out.
    sources: Vec<OverlaySource>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct OverlaySource {
    /// The source's name in OBS.
    name: String,
    /// The overlay it shows: its path and query, e.g. `/overlay/leaderboard/?board=bits&period=stream`.
    overlay: String,
    /// The scenes that hold it: as their own item, inside one of their groups, or through a scene nested in them.
    scenes: Vec<String>,
    /// The ones of `scenes` that hold it only through a group or a nested scene; it can be taken out in OBS only.
    indirect: Vec<IndirectScene>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct IndirectScene {
    scene: String,
    via: Via,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Via {
    /// Inside one of the scene's own groups.
    Group,
    /// Through another scene used as a source, however deep.
    Nested,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hold {
    Direct,
    Indirect(Via),
}

/// How `scene` holds one of `sources`, if it does; its own item counts before a group's, and a group's before a
/// nested scene's.
pub(super) fn hold(scenes: &[Scene], scene: &Scene, sources: &[String]) -> Option<Hold> {
    let ours = |i: &SceneItem| sources.contains(&i.source);
    if scene.items.iter().any(ours) {
        Some(Hold::Direct)
    } else if scene.items.iter().flat_map(|i| &i.children).any(ours) {
        Some(Hold::Indirect(Via::Group))
    } else {
        let mut seen = HashSet::from([scene.name.as_str()]);
        reaches(scenes, scene, sources, &mut seen).then_some(Hold::Indirect(Via::Nested))
    }
}

/// Whether `scene`, its groups or the scenes nested in them have an item of `sources`. `seen` stops scenes that nest
/// each other.
fn reaches<'a>(
    scenes: &'a [Scene],
    scene: &'a Scene,
    sources: &[String],
    seen: &mut HashSet<&'a str>,
) -> bool {
    scene
        .items
        .iter()
        .flat_map(|i| std::iter::once(i).chain(&i.children))
        .any(|i| {
            sources.contains(&i.source)
                || i.kind == "scene"
                    && seen.insert(&i.source)
                    && scenes
                        .iter()
                        .find(|s| s.name == i.source)
                        .is_some_and(|s| reaches(scenes, s, sources, seen))
        })
}

/// Where this Host's overlays are in OBS: one entry per browser source showing one, with the scenes it is in.
#[utoipa::path(
    get,
    path = "/api/admin/obs/sources",
    tag = "admin",
    responses(
        (status = 200, body = ObsSources),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn overlay_sources(State(link): State<Arc<ObsLink>>) -> Response {
    // Reads may reuse the last 2 seconds' list; adding and removing below read afresh.
    let browser = match link.recent_browser_sources().await {
        Ok(sources) => sources,
        Err(StreamingError::NotConnected) => {
            return Json(ObsSources {
                connected: false,
                local: link.obs_is_local(),
                live_scene: None,
                scenes: Vec::new(),
                sources: Vec::new(),
            })
            .into_response();
        }
        Err(e) => return command_response(Err(e)),
    };
    let state = link.state();
    let sources = browser
        .into_iter()
        .filter_map(|source| {
            let overlay = own_overlay(&source.url, link.port)?;
            let mut scenes = Vec::new();
            let mut indirect = Vec::new();
            for scene in &state.scenes {
                let Some(held) = hold(&state.scenes, scene, std::slice::from_ref(&source.name))
                else {
                    continue;
                };
                scenes.push(scene.name.clone());
                if let Hold::Indirect(via) = held {
                    indirect.push(IndirectScene {
                        scene: scene.name.clone(),
                        via,
                    });
                }
            }
            Some(OverlaySource {
                name: source.name,
                overlay,
                scenes,
                indirect,
            })
        })
        .collect();
    Json(ObsSources {
        connected: true,
        local: link.obs_is_local(),
        live_scene: state.scene.clone(),
        scenes: state.scenes.iter().map(|s| s.name.clone()).collect(),
        sources,
    })
    .into_response()
}

/// The browser sources showing `overlay`, by name. As in the admin UI, an overlay given with a query (a
/// leaderboard's board and period) matches exactly; one without matches its path whatever the query.
pub(super) fn sources_of(browser: Vec<BrowserSource>, overlay: &str, port: u16) -> Vec<String> {
    let exact = overlay.contains('?');
    browser
        .into_iter()
        .filter(|s| {
            own_overlay(&s.url, port).is_some_and(|o| {
                if exact {
                    o == overlay
                } else {
                    o.split('?').next() == Some(overlay)
                }
            })
        })
        .map(|s| s.name)
        .collect()
}

/// `name`, or `name 2`, `name 3`... when a source already has it.
pub(super) fn free_name(name: &str, taken: &[String]) -> String {
    (1..)
        .map(|n| {
            if n == 1 {
                name.to_owned()
            } else {
                format!("{name} {n}")
            }
        })
        .find(|candidate| !taken.contains(candidate))
        .expect("an unused name")
}

/// An overlay path this Host serves, with its query: exactly what [`own_overlay`] keeps of an address on this Host,
/// so a source added with it is always recognised (and can be removed) again.
pub(super) fn valid_overlay(overlay: &str) -> bool {
    overlay.len() <= 200
        && !overlay.chars().any(|c| c.is_whitespace() || c.is_control())
        && own_overlay(&format!("http://127.0.0.1:1{overlay}"), 1).as_deref() == Some(overlay)
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct AddOverlayBody {
    scene: String,
    /// The overlay's path and query, e.g. `/overlay/chat/`.
    overlay: String,
    /// The name for a new browser source (1-100 characters); `name 2` and so on when it is taken.
    name: String,
    /// The new browser source's width, 1-8192.
    width: u32,
    /// The new browser source's height, 1-8192.
    height: u32,
}

/// Puts an overlay in a scene: the browser source already showing it gets a new item there, or a new browser
/// source opens the overlay's address on this Host (never with a token). Nothing is added to a scene that already
/// holds it, even through a group or a nested scene. Only while OBS runs on this computer.
#[utoipa::path(
    post,
    path = "/api/admin/obs/sources",
    tag = "admin",
    request_body = AddOverlayBody,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn add_overlay(
    State(link): State<Arc<ObsLink>>,
    Json(body): Json<AddOverlayBody>,
) -> Response {
    let sized = |n| (1..=8192).contains(&n);
    let name = body.name.trim();
    if !valid_overlay(&body.overlay)
        || !(1..=100).contains(&name.chars().count())
        || !sized(body.width)
        || !sized(body.height)
    {
        return error(StatusCode::BAD_REQUEST, "obs.invalid_source");
    }
    if !link.obs_is_local() {
        return error(StatusCode::CONFLICT, "obs.not_local");
    }
    let browser = match link.browser_sources().await {
        Ok(browser) => browser,
        Err(e) => return command_response(Err(e)),
    };
    let state = link.state();
    let mut taken: Vec<String> = browser.iter().map(|s| s.name.clone()).collect();
    taken.extend(state.inputs.iter().map(|i| i.name.clone()));
    // OBS names scenes and sources from one pool.
    for scene in &state.scenes {
        taken.push(scene.name.clone());
        taken.extend(scene.items.iter().map(|i| i.source.clone()));
    }
    let existing = sources_of(browser, &body.overlay, link.port);
    let held = state
        .scenes
        .iter()
        .any(|s| s.name == body.scene && hold(&state.scenes, s, &existing).is_some());
    let result = if held {
        Ok(())
    } else if let Some(source) = existing.first() {
        link.add_source(&body.scene, source).await
    } else {
        let url = format!("http://127.0.0.1:{}{}", link.port, body.overlay);
        let name = free_name(name, &taken);
        link.create_browser_source(&body.scene, &name, &url, (body.width, body.height))
            .await
    };
    command_response(result)
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct RemoveOverlayQuery {
    scene: String,
    /// The overlay's path and query, as in `GET /api/admin/obs/sources`.
    overlay: String,
}

/// The items to remove to take `sources` out of `scene`: its own only, since groups and nested scenes are never
/// edited.
pub(super) fn removable(
    scenes: &[Scene],
    scene: &str,
    sources: &[String],
) -> Result<Vec<i64>, (StatusCode, &'static str)> {
    const NOT_FOUND: (StatusCode, &str) = (StatusCode::NOT_FOUND, "obs.not_found");
    let scene = scenes.iter().find(|s| s.name == scene).ok_or(NOT_FOUND)?;
    let items: Vec<i64> = scene
        .items
        .iter()
        .filter(|i| sources.contains(&i.source))
        .map(|i| i.id)
        .collect();
    if !items.is_empty() {
        Ok(items)
    } else if hold(scenes, scene, sources).is_some() {
        Err((StatusCode::CONFLICT, "obs.indirect_source"))
    } else {
        Err(NOT_FOUND)
    }
}

/// Takes an overlay out of a scene: removes that scene's items whose source shows the overlay. Items of other
/// sources are never touched; the sources stay in the other scenes. Groups and nested scenes are never edited: a
/// scene that holds the overlay only through one answers 409 `obs.indirect_source`.
#[utoipa::path(
    delete,
    path = "/api/admin/obs/sources",
    tag = "admin",
    params(RemoveOverlayQuery),
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn remove_overlay(
    State(link): State<Arc<ObsLink>>,
    Query(query): Query<RemoveOverlayQuery>,
) -> Response {
    if !valid_overlay(&query.overlay) {
        return error(StatusCode::BAD_REQUEST, "obs.invalid_source");
    }
    let browser = match link.browser_sources().await {
        Ok(browser) => browser,
        Err(e) => return command_response(Err(e)),
    };
    let sources = sources_of(browser, &query.overlay, link.port);
    let items = match removable(&link.state().scenes, &query.scene, &sources) {
        Ok(items) => items,
        Err((status, code)) => return error(status, code),
    };
    for item in items {
        if let Err(e) = link.remove_item(&query.scene, item).await {
            return command_response(Err(e));
        }
    }
    command_response(Ok(()))
}
