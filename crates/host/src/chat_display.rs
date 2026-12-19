//! How chat is shown: Twitch badge images, viewers' avatars, and the admin UI's display settings kept in
//! `settings.json`. Admin routes (the caller adds the token check), and the badge images once more on a read-only
//! route for the chat overlay and the chat window.

use std::{path::PathBuf, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{Query, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use integrations::{
    tls::HttpsClient,
    twitch::{
        auth::TwitchAuth,
        helix::{Helix, HelixError},
    },
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tokio::sync::{Mutex, RwLock};
use toolkit_core::{
    settings::{self, ChatDisplay},
    twitch::is_twitch_image,
};
use utoipa::{IntoParams, ToSchema};

use crate::admin::{ErrorBody, error};

/// The chat text size in %: 85-130 in steps of 5.
pub(crate) const TEXT_SIZE: std::ops::RangeInclusive<u16> = 85..=130;
pub(crate) const TEXT_SIZE_STEP: u16 = 5;
/// The most viewers one avatar request asks about.
const AVATARS: usize = 200;

/// How long after a failed badge read Twitch is not asked again, so chat does not wait on an unreachable Twitch
/// every time the admin UI opens it.
const BADGE_RETRY: Duration = Duration::from_secs(60);

/// The broadcaster the badges were read for, and the badges.
type BadgeCache = Arc<Mutex<Option<(String, Badges)>>>;

enum Badges {
    Read(Vec<BadgeImage>),
    /// The last read failed; Twitch is asked again from then on.
    Failed(tokio::time::Instant),
}

#[derive(Clone)]
pub(crate) struct DisplayState {
    data_dir: PathBuf,
    pool: SqlitePool,
    helix: String,
    http: HttpsClient,
    twitch: Arc<RwLock<TwitchAuth>>,
    /// The badges of the broadcaster they were read for, kept for this launch.
    badges: BadgeCache,
}

/// The admin routes, and the overlay pages' route (no token: it only answers with public badge images).
pub(crate) fn routes(
    data_dir: PathBuf,
    pool: SqlitePool,
    helix: String,
    http: HttpsClient,
    twitch: Arc<RwLock<TwitchAuth>>,
) -> (Router, Router) {
    let state = DisplayState {
        data_dir,
        pool,
        helix,
        http,
        twitch,
        badges: Arc::default(),
    };
    // One cache for both, so the two never ask Twitch twice.
    let overlay = Router::new()
        .route("/api/overlay/chat/badges", get(badges))
        .with_state(state.clone());
    let admin = Router::new()
        .route(
            "/api/admin/chat-display",
            get(chat_display).put(set_chat_display),
        )
        .route("/api/admin/chat/badges", get(badges))
        .route("/api/admin/viewers/avatars", get(avatars))
        .with_state(state);
    (admin, overlay)
}

/// The chat display settings; `null` when never changed (the admin UI shows its defaults).
#[utoipa::path(
    get,
    path = "/api/admin/chat-display",
    tag = "admin",
    responses((status = 200, body = Option<ChatDisplay>))
)]
pub(crate) async fn chat_display(State(s): State<DisplayState>) -> Json<Option<ChatDisplay>> {
    Json(settings::load(&s.data_dir).chat_display)
}

/// Saves the chat display settings; `textSize` is 85-130 in steps of 5.
#[utoipa::path(
    put,
    path = "/api/admin/chat-display",
    tag = "admin",
    request_body = ChatDisplay,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn set_chat_display(
    State(s): State<DisplayState>,
    body: Result<Json<ChatDisplay>, JsonRejection>,
) -> Response {
    let Ok(Json(display)) = body else {
        return error(StatusCode::BAD_REQUEST, "chat_display.invalid");
    };
    if !TEXT_SIZE.contains(&display.text_size) || display.text_size % TEXT_SIZE_STEP != 0 {
        return error(StatusCode::BAD_REQUEST, "chat_display.invalid");
    }
    if settings::update(&s.data_dir, |st| st.chat_display = Some(display)).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    StatusCode::NO_CONTENT.into_response()
}

/// One Twitch chat badge version and its image.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BadgeImage {
    set_id: String,
    id: String,
    /// Twitch's name for it, e.g. `Moderator` (raw text).
    title: String,
    /// On Twitch's image CDN only.
    url: String,
}

/// Twitch's global chat badges and the broadcaster's own (subscriber badges and the like), read once per launch;
/// empty while signed out or when Twitch cannot be reached, so chat just shows no badge images. A failed read is
/// tried again after a minute at the earliest (later when Helix asks to wait longer).
#[utoipa::path(
    get,
    path = "/api/admin/chat/badges",
    tag = "admin",
    responses((status = 200, body = Vec<BadgeImage>))
)]
pub(crate) async fn badges(State(s): State<DisplayState>) -> Json<Vec<BadgeImage>> {
    let auth = s.twitch.read().await.clone();
    let Some(broadcaster) = auth.account().borrow().clone() else {
        return Json(Vec::new());
    };
    let mut cache = s.badges.lock().await;
    match cache.as_ref() {
        Some((owner, Badges::Read(badges))) if *owner == broadcaster => {
            return Json(badges.clone());
        }
        Some((owner, Badges::Failed(retry_at)))
            if *owner == broadcaster && tokio::time::Instant::now() < *retry_at =>
        {
            return Json(Vec::new());
        }
        _ => {}
    }
    let helix = Helix::new(&s.helix, auth, s.http.clone());
    let mut all = Vec::new();
    for path in [
        "/chat/badges/global".to_owned(),
        format!("/chat/badges?broadcaster_id={broadcaster}"),
    ] {
        match helix.get_json(&path).await {
            Ok(body) => all.extend(badge_images(&body)),
            Err(e) => {
                tracing::warn!(error = %e, "chat badges not read");
                let wait = match e {
                    HelixError::RateLimited(Some(reset)) => reset.max(BADGE_RETRY),
                    _ => BADGE_RETRY,
                };
                *cache = Some((
                    broadcaster,
                    Badges::Failed(tokio::time::Instant::now() + wait),
                ));
                return Json(Vec::new());
            }
        }
    }
    *cache = Some((broadcaster, Badges::Read(all.clone())));
    Json(all)
}

/// The badge versions in a Helix Get Chat Badges answer whose image is on Twitch's CDN; a channel's version comes
/// after (and so wins over) the global one with the same set and ID.
fn badge_images(body: &serde_json::Value) -> Vec<BadgeImage> {
    let mut out = Vec::new();
    for set in body["data"].as_array().into_iter().flatten() {
        let Some(set_id) = set["set_id"].as_str() else {
            continue;
        };
        for v in set["versions"].as_array().into_iter().flatten() {
            let (Some(id), Some(url)) = (v["id"].as_str(), v["image_url_2x"].as_str()) else {
                continue;
            };
            if !is_twitch_image(url) {
                continue;
            }
            out.push(BadgeImage {
                set_id: set_id.to_owned(),
                id: id.to_owned(),
                title: v["title"].as_str().unwrap_or_default().to_owned(),
                url: url.to_owned(),
            });
        }
    }
    out
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct AvatarQuery {
    /// Twitch user IDs, comma-separated (at most 200).
    ids: String,
}

/// The stored avatars of these viewers, by Twitch user ID; viewers without one (yet) are left out.
#[utoipa::path(
    get,
    path = "/api/admin/viewers/avatars",
    tag = "admin",
    params(AvatarQuery),
    responses(
        (status = 200, body = std::collections::HashMap<String, String>),
        (status = 400, body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn avatars(
    State(s): State<DisplayState>,
    Query(q): Query<AvatarQuery>,
) -> Response {
    let ids: Vec<String> = q
        .ids
        .split(',')
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();
    if ids.len() > AVATARS
        || !ids
            .iter()
            .all(|id| id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit()))
    {
        return error(StatusCode::BAD_REQUEST, "viewers.invalid_ids");
    }
    match viewers::avatars(&s.pool, &ids).await {
        Ok(found) => Json(found).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "avatars not read");
            error(StatusCode::INTERNAL_SERVER_ERROR, "viewers.storage_failed")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failed read is not retried at once; once the wait is over, Twitch is asked again.
    #[tokio::test]
    async fn a_failed_badge_read_waits_before_asking_again() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let asked = Arc::new(AtomicU32::new(0));
        let app = Router::new().fallback({
            let asked = asked.clone();
            move || async move {
                asked.fetch_add(1, Ordering::SeqCst);
                StatusCode::SERVICE_UNAVAILABLE
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let helix = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let http = integrations::tls::https_client(integrations::tls::client_config().unwrap());
        let auth = TwitchAuth::new(
            "cid".into(),
            "http://127.0.0.1:1",
            http.clone(),
            Arc::new(integrations::secrets::InMemory::with(
                integrations::twitch::auth::fake_stored_token(),
            )),
        );
        let state = DisplayState {
            data_dir: PathBuf::new(),
            pool: SqlitePool::connect_lazy("sqlite::memory:").unwrap(),
            helix,
            http,
            twitch: Arc::new(RwLock::new(auth)),
            badges: Arc::default(),
        };

        assert!(badges(State(state.clone())).await.0.is_empty());
        let first = asked.load(Ordering::SeqCst);
        assert!(first > 0);
        assert!(badges(State(state.clone())).await.0.is_empty());
        assert_eq!(asked.load(Ordering::SeqCst), first, "not asked again yet");

        if let Some((_, Badges::Failed(retry_at))) = state.badges.lock().await.as_mut() {
            *retry_at = tokio::time::Instant::now();
        }
        assert!(badges(State(state.clone())).await.0.is_empty());
        assert!(
            asked.load(Ordering::SeqCst) > first,
            "asked again after the wait"
        );
    }

    #[test]
    fn badge_images_keep_only_twitch_cdn_urls() {
        let body = serde_json::json!({"data": [
            {"set_id": "moderator", "versions": [
                {"id": "1", "title": "Moderator", "image_url_2x": "https://static-cdn.jtvnw.net/badges/v1/mod/2"}]},
            {"set_id": "evil", "versions": [
                {"id": "1", "title": "Evil", "image_url_2x": "https://evil.example/x.png"},
                {"id": "2", "title": "No URL"}]}
        ]});
        assert_eq!(
            badge_images(&body),
            [BadgeImage {
                set_id: "moderator".into(),
                id: "1".into(),
                title: "Moderator".into(),
                url: "https://static-cdn.jtvnw.net/badges/v1/mod/2".into(),
            }]
        );
    }
}
