//! The browser sources that show this Host's overlays: listing them, and adding or removing one in a scene.

use std::{collections::HashSet, sync::Arc, time::Duration};

use axum::{
    Json,
    extract::Query,
    extract::State,
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
};
use integrations::obs::Connection;
use serde::{Deserialize, Serialize};
use toolkit_core::streaming::{
    BrowserSource, Scene, SceneItem, StreamingError, StreamingSoftware, StreamingState,
};
use utoipa::ToSchema;

use super::{ObsLink, routes::command_response};
use crate::{
    admin::{ErrorBody, error},
    overlay::OverlayKind,
};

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

/// The overlay a browser source at `url` shows, as [`own_overlay`] gives it. `None` also for the address of the admin
/// UI's previews (`?preview`): it waits for sample data and shows nothing of the stream, so it never counts as the
/// overlay.
fn shown_overlay(url: &str, port: u16) -> Option<String> {
    let mut query = url.split(['?', '&']).skip(1);
    if query.any(|p| p.split('=').next() == Some("preview")) {
        return None;
    }
    own_overlay(url, port)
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
        reaches(scenes, &scene.items, |_| true, sources, &mut seen)
            .then_some(Hold::Indirect(Via::Nested))
    }
}

/// Whether `items`, their groups or the scenes nested in them have an item of `sources`, looking only at the items (and
/// inside the groups and scenes) that `counts`. `seen` stops scenes that nest each other.
fn reaches<'a>(
    scenes: &'a [Scene],
    items: impl IntoIterator<Item = &'a SceneItem>,
    counts: fn(&SceneItem) -> bool,
    sources: &[String],
    seen: &mut HashSet<&'a str>,
) -> bool {
    items.into_iter().filter(|i| counts(i)).any(|i| {
        sources.contains(&i.source)
            || reaches(scenes, &i.children, counts, sources, seen)
            || i.kind == "scene"
                && seen.insert(&i.source)
                && scenes
                    .iter()
                    .find(|s| s.name == i.source)
                    .is_some_and(|s| reaches(scenes, &s.items, counts, sources, seen))
    })
}

/// Whether `items` put one of `sources` on screen: it, and every group and nested scene around it, is shown.
fn on_screen<'a>(
    scenes: &'a [Scene],
    items: impl IntoIterator<Item = &'a SceneItem>,
    sources: &[String],
) -> bool {
    reaches(scenes, items, |i| i.enabled, sources, &mut HashSet::new())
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
            let overlay = shown_overlay(&source.url, link.port)?;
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

/// How long an overlay page that did load may take to connect (it tries every 2 seconds).
const PAGES_CONNECT: Duration = if cfg!(test) {
    Duration::from_millis(50)
} else {
    Duration::from_secs(10)
};

/// How often [`refresh_blank`] goes through the sources at most, when OBS goes away or refuses on the way.
const REFRESH_ROUNDS: u32 = 3;

/// Loads this Host's overlays again in an OBS that was open before the Host: OBS found nothing at their address then
/// and never tries again by itself, so they would stay blank. Once per start, and only the overlays without an open
/// page (`is_open`), so one already on screen never blinks. When OBS goes away on the way, the rest follow once it is
/// back. Needs a Tokio runtime.
pub(crate) fn refresh_blank(
    link: Arc<ObsLink>,
    is_open: impl Fn(OverlayKind) -> bool + Send + Sync + 'static,
) {
    let mut states = link.states();
    tokio::spawn(async move {
        let mut rounds = 0;
        // The sources loaded again so far, with their kind.
        let mut loaded: Vec<(String, OverlayKind)> = Vec::new();
        'connected: loop {
            if states.wait_for(|s| s.scene.is_some()).await.is_err() {
                return;
            }
            tokio::time::sleep(PAGES_CONNECT).await;
            // Taken before anything about it is read.
            let connection = link.control.connection();
            // On another computer 127.0.0.1 is not this Host.
            if !link.obs_is_local() {
                return;
            }
            // OBS went away meanwhile: wait for it to come back.
            let (Ok(connection), Ok(sources)) = (connection, link.browser_sources().await) else {
                continue;
            };
            if rounds == REFRESH_ROUNDS {
                tracing::warn!("blank overlays given up on");
                return;
            }
            rounds += 1;
            let shown = |s: &BrowserSource| kind_of(&shown_overlay(&s.url, link.port)?);
            // Asked once, before any is loaded: two sources of one kind (two leaderboards) are counted together, so the
            // first one's page would make the second one look open.
            let closed: Vec<_> = (sources.iter().filter_map(shown))
                .filter(|kind| !is_open(*kind))
                .collect();
            let mut failed = false;
            for BrowserSource { name, .. } in sources {
                // Read again (kept while nothing changed): the source may show another page by now.
                let Ok(now) = link.control.recent_browser_sources().await else {
                    continue 'connected;
                };
                // Connected again since, maybe to another OBS with a source of the same name: start over there.
                if !link.control.is_current(&connection) {
                    continue 'connected;
                }
                let Some(kind) = now.iter().find(|s| s.name == name).and_then(shown) else {
                    continue;
                };
                // A kind may be open only through a source loaded in an earlier round: its other sources are still blank.
                let blank = closed.contains(&kind)
                    || (loaded.iter().any(|(_, k)| *k == kind)
                        && !loaded.iter().any(|(n, _)| *n == name));
                if !blank {
                    continue;
                }
                let pressed = (link.control)
                    .press_input_button_on(&connection, &name, "refreshnocache")
                    .await;
                match pressed {
                    Ok(()) => {
                        tracing::info!(source = name, "blank overlay loaded again");
                        loaded.push((name, kind));
                    }
                    Err(e) => {
                        tracing::warn!(source = name, error = ?e, "blank overlay not loaded again");
                        // A source that is gone needs no other try.
                        failed |= e != StreamingError::NotFound;
                    }
                }
            }
            if !failed {
                return;
            }
        }
    });
}

/// The kind of the overlay at `path`: the folder under `/overlay/`, named as its page connects.
fn kind_of(path: &str) -> Option<OverlayKind> {
    let folder = path.strip_prefix("/overlay/")?.split(['/', '?']).next()?;
    OverlayKind::deserialize(
        serde::de::value::StrDeserializer::<serde::de::value::Error>::new(folder),
    )
    .ok()
}

/// The browser sources showing `overlay`, by name. As in the admin UI, an overlay given with a query (a
/// leaderboard's board and period) matches exactly; one without matches its path whatever the query.
pub(super) fn sources_of(browser: Vec<BrowserSource>, overlay: &str, port: u16) -> Vec<String> {
    let exact = overlay.contains('?');
    browser
        .into_iter()
        .filter(|s| {
            shown_overlay(&s.url, port).is_some_and(|o| {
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

/// An overlay path this Host serves, with its query: exactly what [`shown_overlay`] keeps of an address on this Host,
/// so a source added with it is always recognised (and can be removed) again.
pub(super) fn valid_overlay(overlay: &str) -> bool {
    overlay.len() <= 200
        && !overlay.chars().any(|c| c.is_whitespace() || c.is_control())
        && shown_overlay(&format!("http://127.0.0.1:1{overlay}"), 1).as_deref() == Some(overlay)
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
    // Checked again after OBS answered: new settings meanwhile would put this Host's address in another computer's OBS.
    let (connection, browser, state) = match local_obs(&link).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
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
    } else if let Err(e) = link.check(&body.scene, None) {
        Err(e)
    } else if let Some(source) = existing.first() {
        (link.control)
            .add_source(&connection, &body.scene, source)
            .await
    } else {
        let url = format!("http://127.0.0.1:{}{}", link.port, body.overlay);
        let name = free_name(name, &taken);
        let size = (body.width, body.height);
        (link.control)
            .create_browser_source(&connection, &body.scene, &name, &url, size)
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
/// scene that holds the overlay only through one answers 409 `obs.indirect_source`. Only while OBS runs on this
/// computer.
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
    let (connection, browser, state) = match local_obs(&link).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let sources = sources_of(browser, &query.overlay, link.port);
    let items = match removable(&state.scenes, &query.scene, &sources) {
        Ok(items) => items,
        Err((status, code)) => return error(status, code),
    };
    for item in items {
        let removed = link.control.remove_item(&connection, &query.scene, item);
        if let Err(e) = removed.await {
            return command_response(Err(e));
        }
    }
    command_response(Ok(()))
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ExtraSourcesQuery {
    /// The overlay's path and query, as in `GET /api/admin/obs/sources`.
    overlay: String,
}

/// What was confirmed, as `GET /api/admin/obs/sources/extra` named it.
#[derive(Deserialize, ToSchema)]
pub(crate) struct DropExtrasBody {
    /// The overlay's path and query, as in `GET /api/admin/obs/sources`.
    overlay: String,
    /// The source to leave, also when another scene is on air by now.
    keep: String,
    /// The sources to take out. One that shows the overlay but is not named, such as one added in OBS since, stays.
    remove: Vec<String>,
}

/// What removing an overlay's extra sources would do, by the sources' names in OBS.
#[derive(Serialize, ToSchema)]
pub(crate) struct ExtraSources {
    kept: String,
    removed: Vec<String>,
}

/// What happens to one item of an extra source.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Extra {
    /// The scene shows the overlay without it.
    Remove { scene: String, item: i64 },
    /// It is what shows the overlay in the scene: the source left takes its place.
    Replace { scene: String, item: i64 },
}

/// Whether a group in any scene holds `source`.
fn grouped(scenes: &[Scene], source: &str) -> bool {
    let mut items = scenes.iter().flat_map(|s| &s.items);
    items.any(|i| i.children.iter().any(|c| c.source == source))
}

/// Which of `sources` (browser sources showing one overlay, in OBS's order) stays: one inside a group, since groups are
/// never edited; else one the scene on air shows, so nothing reloads there; else the one in the most scenes.
pub(super) fn source_to_keep<'a>(
    scenes: &[Scene],
    live: Option<&str>,
    sources: &'a [String],
) -> Option<&'a String> {
    let shows = |scene: &Scene, source: &String| {
        on_screen(scenes, &scene.items, std::slice::from_ref(source))
    };
    sources.iter().rev().max_by_key(|source| {
        let on_air = scenes
            .iter()
            .any(|s| Some(s.name.as_str()) == live && shows(s, source));
        let held = scenes.iter().filter(|s| shows(s, source)).count();
        (grouped(scenes, source), on_air, held)
    })
}

/// What to do with the items of `sources` other than `kept` so that every scene keeps showing the overlay.
pub(super) fn drop_extras(
    scenes: &[Scene],
    kept: &str,
    sources: &[String],
) -> Result<Vec<Extra>, (StatusCode, &'static str)> {
    if !sources.iter().any(|s| s == kept) {
        return Err((StatusCode::NOT_FOUND, "obs.not_found"));
    }
    if sources.iter().any(|s| s != kept && grouped(scenes, s)) {
        return Err((StatusCode::CONFLICT, "obs.extra_in_group"));
    }
    let mut steps = Vec::new();
    for scene in scenes {
        let (mut extras, rest): (Vec<&SceneItem>, Vec<_>) = scene
            .items
            .iter()
            .partition(|i| i.source != kept && sources.contains(&i.source));
        // `rest` shows it by the source left, or through a nested scene, which keeps showing it.
        if !on_screen(scenes, rest, sources) {
            // A hidden one is worth keeping only where the source left has no item at all.
            let has_item = scene.items.iter().any(|i| i.source == kept);
            let stand_in = extras
                .iter()
                .position(|i| i.enabled)
                .or((!has_item && !extras.is_empty()).then_some(0));
            if let Some(at) = stand_in {
                steps.push(Extra::Replace {
                    scene: scene.name.clone(),
                    item: extras.remove(at).id,
                });
            }
        }
        steps.extend(extras.iter().map(|i| Extra::Remove {
            scene: scene.name.clone(),
            item: i.id,
        }));
    }
    Ok(steps)
}

/// What a removal is planned from, all of it one OBS on this computer: its connection, which the removal then keeps to,
/// its browser sources, read afresh, and its state.
async fn local_obs(
    link: &ObsLink,
) -> Result<(Connection, Vec<BrowserSource>, StreamingState), Response> {
    // Taken before anything about it is read.
    let connection = link.control.connection();
    // Elsewhere the same address opens that computer's own overlays.
    if !link.obs_is_local() {
        return Err(error(StatusCode::CONFLICT, "obs.not_local"));
    }
    let read = async {
        let connection = connection?;
        let browser = link.browser_sources().await?;
        let state = link.state();
        // New settings or a closed OBS meanwhile: what was read may be of another OBS, or empty.
        if !link.control.is_current(&connection) {
            return Err(StreamingError::NotConnected);
        }
        // shortcut: another scene collection chosen in OBS shows here only once the state is read again, and until then
        // an item's number may be another item's; compare each item's source before removing it if that ever happens.
        Ok((connection, browser, state))
    };
    read.await.map_err(|e| command_response(Err(e)))
}

/// Which browser source `DELETE /api/admin/obs/sources/extra` would leave for an overlay and which would go, to confirm
/// first: a source that goes takes its size, custom CSS and filters with it, and OBS cannot bring it back.
#[utoipa::path(
    get,
    path = "/api/admin/obs/sources/extra",
    tag = "admin",
    params(ExtraSourcesQuery),
    responses(
        (status = 200, body = ExtraSources),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn extra_sources(
    State(link): State<Arc<ObsLink>>,
    Query(query): Query<ExtraSourcesQuery>,
) -> Response {
    if !valid_overlay(&query.overlay) {
        return error(StatusCode::BAD_REQUEST, "obs.invalid_source");
    }
    let (_, browser, state) = match local_obs(&link).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let sources = sources_of(browser, &query.overlay, link.port);
    let Some(kept) = source_to_keep(&state.scenes, state.scene.as_deref(), &sources).cloned()
    else {
        return error(StatusCode::NOT_FOUND, "obs.not_found");
    };
    match drop_extras(&state.scenes, &kept, &sources) {
        Ok(_) => Json(ExtraSources {
            removed: sources.into_iter().filter(|s| *s != kept).collect(),
            kept,
        })
        .into_response(),
        Err((status, code)) => error(status, code),
    }
}

/// Leaves one browser source (`keep`) of those named for an overlay. The others' items go; in a scene that showed the
/// overlay only through one of them, the source left takes its place. OBS drops a source with its last item. Groups are
/// never edited: 409 `obs.extra_in_group` when a source that would go is in one, and nothing changes. A failure part way
/// leaves the rest as it was; asking again finishes it.
#[utoipa::path(
    delete,
    path = "/api/admin/obs/sources/extra",
    tag = "admin",
    request_body = DropExtrasBody,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(crate) async fn remove_extra_sources(
    State(link): State<Arc<ObsLink>>,
    Json(body): Json<DropExtrasBody>,
) -> Response {
    if !valid_overlay(&body.overlay) {
        return error(StatusCode::BAD_REQUEST, "obs.invalid_source");
    }
    let _alone = link.cleaning.lock().await;
    // After the wait, during which new settings may have come.
    let (connection, browser, state) = match local_obs(&link).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let mut sources = sources_of(browser, &body.overlay, link.port);
    sources.retain(|s| *s == body.keep || body.remove.contains(s));
    let steps = match drop_extras(&state.scenes, &body.keep, &sources) {
        Ok(steps) => steps,
        Err((status, code)) => return error(status, code),
    };
    for step in steps {
        let done = match step {
            Extra::Remove { scene, item } => {
                link.control.remove_item(&connection, &scene, item).await
            }
            Extra::Replace { scene, item } => {
                link.control
                    .replace_item(&connection, &scene, item, &body.keep)
                    .await
            }
        };
        if let Err(e) = done {
            return command_response(Err(e));
        }
    }
    StatusCode::NO_CONTENT.into_response()
}
