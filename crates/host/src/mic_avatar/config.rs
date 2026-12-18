//! What 跳跳's overlay shows: the pictures of the set in use, the switch animation and whether the module is on,
//! published as the retained `mic-avatar.config`. It is published at start and again after every set change, every
//! animation save and every module switch, and only when it differs from the last one. The overlay is read-only: it
//! gets this and `mic-avatar.state`, never the mic levels. Admin routes; the caller adds the token check.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    modules::{self, Modules},
    settings::{self, MicAnimation},
    time::{self, Timestamp},
};
use utoipa::ToSchema;

use super::{Look, load, url};
use crate::admin::{ErrorBody, error};

pub(crate) const CONFIG_EVENT: &str = "mic-avatar.config";
const CONFIG_VERSION: u32 = 1;

/// The three pictures of the set in use, as addresses; a left-out one is the idle picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct MicImages {
    talking: String,
    idle: String,
    afk: String,
}

/// The `payload` of a `mic-avatar.config` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct MicConfig {
    /// The module is on.
    enabled: bool,
    animation: MicAnimation,
    /// `null` while there is no set (or `sets.json` cannot be read): the overlay shows nothing.
    #[schema(required)]
    images: Option<MicImages>,
}

/// A `mic-avatar.config` event exactly as `/ws/overlay` and `/ws/admin` send it; the snapshot keeps only the latest.
// The bus serializes its own envelope; the snapshot test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MicConfigEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: MicConfigType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: MicConfig,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum MicConfigType {
    #[serde(rename = "mic-avatar.config")]
    MicConfig,
}

/// Works out the config from the data folder and the module switch, and publishes it when it changed.
pub(crate) struct Feed {
    data_dir: PathBuf,
    bus: Arc<EventBus>,
    modules: Arc<Modules>,
    /// Held while publishing, so two changes never publish out of order.
    last: Mutex<Option<MicConfig>>,
}

impl Feed {
    fn current(&self) -> MicConfig {
        let images = match load(&self.data_dir.join(toolkit_core::paths::MIC_AVATAR)) {
            Ok(stored) => stored
                .active
                .as_ref()
                .and_then(|id| stored.sets.iter().find(|set| &set.id == id))
                .map(|set| MicImages {
                    talking: url(set.picture(Look::Talk)),
                    idle: url(set.picture(Look::Idle)),
                    afk: url(set.picture(Look::Afk)),
                }),
            // Left as it is for the admin page to report; the overlay shows nothing meanwhile.
            Err(_) => None,
        };
        MicConfig {
            enabled: self.modules.is_enabled(modules::MIC_AVATAR),
            animation: settings::load(&self.data_dir).mic_avatar.animation,
            images,
        }
    }

    pub(crate) fn publish(&self) {
        // Locked before reading, so a slower caller holding older sets never publishes over a newer config.
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let now = self.current();
        if last.as_ref() == Some(&now) {
            return;
        }
        self.bus.publish(Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: CONFIG_EVENT,
            version: CONFIG_VERSION,
            occurred_at: time::millis(Timestamp::now()),
            source: Source::System,
            payload: serde_json::to_value(&now).expect("mic config serializes"),
        });
        *last = Some(now);
    }
}

/// Publishes the config now (kept in the snapshot) and again whenever a module is switched. Needs a Tokio runtime.
pub(crate) fn start(data_dir: PathBuf, bus: Arc<EventBus>, modules: Arc<Modules>) -> Arc<Feed> {
    bus.retain(CONFIG_EVENT, 1);
    let mut switches = modules.changes();
    let feed = Arc::new(Feed {
        data_dir,
        bus,
        modules,
        last: Mutex::new(None),
    });
    feed.publish();
    let watching = feed.clone();
    tokio::spawn(async move {
        while switches.changed().await.is_ok() {
            watching.publish();
        }
    });
    feed
}

pub(crate) fn routes(feed: Arc<Feed>) -> Router {
    Router::new()
        .route(
            "/api/admin/mic-avatar/animation",
            get(get_animation).put(put_animation),
        )
        .with_state(feed)
}

/// How the overlay switches pictures.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct MicAnimationBody {
    animation: MicAnimation,
}

/// The animation in use.
#[utoipa::path(
    get,
    path = "/api/admin/mic-avatar/animation",
    tag = "admin",
    responses((status = 200, body = MicAnimationBody))
)]
pub(crate) async fn get_animation(State(f): State<Arc<Feed>>) -> Json<MicAnimationBody> {
    Json(MicAnimationBody {
        animation: settings::load(&f.data_dir).mic_avatar.animation,
    })
}

/// Saves the animation; the overlay applies it at once.
#[utoipa::path(
    put,
    path = "/api/admin/mic-avatar/animation",
    tag = "admin",
    request_body = MicAnimationBody,
    responses(
        (status = 204),
        (status = 400, description = "`mic_avatar.invalid_animation`: not one of the five", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(crate) async fn put_animation(
    State(f): State<Arc<Feed>>,
    body: Result<Json<MicAnimationBody>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "mic_avatar.invalid_animation");
    };
    if settings::update(&f.data_dir, |s| s.mic_avatar.animation = body.animation).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    f.publish();
    StatusCode::NO_CONTENT.into_response()
}
