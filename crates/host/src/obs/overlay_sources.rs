//! The browser sources that show this Host's overlays: listing them, and adding or removing one in a scene.

use std::sync::Arc;

use axum::{
    Json,
    extract::Query,
    extract::State,
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use toolkit_core::streaming::{BrowserSource, StreamingError, StreamingSoftware};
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
    /// The scenes it is an item of (items inside a group are not counted).
    scenes: Vec<String>,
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
    let browser = match link.browser_sources().await {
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
            let scenes = state
                .scenes
                .iter()
                .filter(|s| s.items.iter().any(|i| i.source == source.name))
                .map(|s| s.name.clone())
                .collect();
            Some(OverlaySource {
                name: source.name,
                overlay,
                scenes,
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
/// source opens the overlay's address on this Host (never with a token). Only while OBS runs on this computer.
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
    taken.extend(
        state
            .scenes
            .iter()
            .flat_map(|s| s.items.iter().map(|i| i.source.clone())),
    );
    let existing = sources_of(browser, &body.overlay, link.port);
    let in_scene = |source: &String| {
        state
            .scenes
            .iter()
            .any(|s| s.name == body.scene && s.items.iter().any(|i| &i.source == source))
    };
    let result = if existing.iter().any(in_scene) {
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

/// Takes an overlay out of a scene: removes that scene's items whose source shows the overlay. Items of other
/// sources are never touched; the sources stay in the other scenes.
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
    let items: Vec<i64> = link
        .state()
        .scenes
        .iter()
        .filter(|s| s.name == query.scene)
        .flat_map(|s| s.items.iter())
        .filter(|i| sources.contains(&i.source))
        .map(|i| i.id)
        .collect();
    if items.is_empty() {
        return error(StatusCode::NOT_FOUND, "obs.not_found");
    }
    for item in items {
        if let Err(e) = link.remove_item(&query.scene, item).await {
            return command_response(Err(e));
        }
    }
    command_response(Ok(()))
}
