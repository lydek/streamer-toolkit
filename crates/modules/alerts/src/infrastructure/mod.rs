//! Maps the internal alert to the external `alert` payload.

pub mod http;

use std::{path::PathBuf, sync::Arc};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sound::{AlertSound, Cue, SoundService};
use toolkit_core::{
    bus::{Event, EventBus},
    events::{Alert, AlertKind, Source, alert_kind},
    modules::Modules,
    presentation::{Outcome, Presenter, Shown},
};
use utoipa::ToSchema;

use crate::{
    application::{AlertsService, Timing},
    domain::Length,
};

const ALERT: &str = "alert";
const ALERT_VERSION: u32 = 1;
const RECEIVED: &str = "alert.received";
const OUTCOME: &str = "alert.outcome";

impl AlertsService {
    /// Announces each alert on `bus` as `alert.received` when it arrives, and publishes it as `alert` as `presenter`
    /// paces it, with the sound each kind plays.
    pub fn new(
        data_dir: PathBuf,
        bus: Arc<EventBus>,
        modules: Arc<Modules>,
        timing: Timing,
        presenter: Arc<Presenter>,
        sounds: Arc<SoundService>,
    ) -> Self {
        let (announce_bus, announce_sounds) = (bus.clone(), sounds.clone());
        let length_sounds = sounds.clone();
        let outcome_bus = bus.clone();
        Self::with_publisher(
            data_dir,
            modules,
            timing,
            presenter,
            move |alert, source, length| {
                announce_bus.publish(Event {
                    id: alert.id.clone(),
                    event_type: RECEIVED,
                    version: ALERT_VERSION,
                    occurred_at: alert.occurred_at.clone(),
                    source,
                    payload: payload(
                        alert.clone(),
                        length,
                        announce_sounds.alert(alert.kind.name()),
                    ),
                });
            },
            move |alert, source, length, cue| {
                let now = sounds.alert(alert.kind.name());
                let cue = cue.map_or(now.clone(), |timed| timed_cue(timed, now));
                let missing = sounds.cue_missing(&cue);
                bus.publish(Event {
                    id: alert.id.clone(),
                    event_type: ALERT,
                    version: ALERT_VERSION,
                    occurred_at: alert.occurred_at.clone(),
                    source,
                    payload: payload(alert, length, cue),
                });
                if missing {
                    Shown::WithoutSound
                } else {
                    Shown::Yes
                }
            },
        )
        .sound_lengths(move |kind| {
            let cue = length_sounds.alert(kind);
            length_sounds.length(&cue).map(|d| (d, cue))
        })
        .reporting(move |id, play, outcome| {
            let step = if outcome.is_some() {
                "ended"
            } else {
                "waiting"
            };
            outcome_bus.publish(Event {
                id: format!("{id}.{play}.{step}"),
                event_type: OUTCOME,
                version: ALERT_VERSION,
                occurred_at: toolkit_core::time::millis(toolkit_core::time::Timestamp::now()),
                source: Source::System,
                payload: serde_json::to_value(AlertOutcomePayload {
                    id: id.to_owned(),
                    outcome,
                })
                .expect("alert outcome serializes"),
            });
        })
    }
}

/// What became of an alert in 最近事件.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AlertOutcomePayload {
    /// The alert's ID, as in `RecentAlertBody.id`.
    pub id: String,
    /// `null`: waiting to play again (it was replayed).
    #[schema(required)]
    pub outcome: Option<Outcome>,
}

/// An `alert.outcome` event exactly as `/ws/admin` sends it: an alert in 最近事件 played, was skipped or is waiting
/// again after a replay. Admin only (overlay sockets never get it); not kept in snapshots, so the admin UI reads
/// `GET /api/admin/alerts/recent` again after each snapshot.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlertOutcomeEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: AlertOutcomeType,
    pub version: u32,
    pub seq: u64,
    pub occurred_at: String,
    pub source: Source,
    pub payload: AlertOutcomePayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub enum AlertOutcomeType {
    #[serde(rename = "alert.outcome")]
    AlertOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlertKindName {
    Follow,
    Subscribe,
    Resubscribe,
    /// One gift of any number of subs; the subs it hands out get no alert of their own.
    Gift,
    Cheer,
    Raid,
}

impl AlertKindName {
    /// As serialized, e.g. `follow`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Follow => alert_kind::FOLLOW,
            Self::Subscribe => alert_kind::SUBSCRIBE,
            Self::Resubscribe => alert_kind::RESUBSCRIBE,
            Self::Gift => alert_kind::GIFT,
            Self::Cheer => alert_kind::CHEER,
            Self::Raid => alert_kind::RAID,
        }
    }
}

/// The `payload` of an `alert` event. Fields the kind does not have are left out.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlertPayload {
    pub kind: AlertKindName,
    /// The viewer, or for a raid the raiding channel; `null` for an anonymous gift or cheer.
    #[schema(required)]
    pub user_id: Option<String>,
    /// `null` for an anonymous gift or cheer.
    #[schema(required)]
    pub user_login: Option<String>,
    /// Raw viewer text; `null` for an anonymous gift or cheer. Overlays escape it when rendering.
    #[schema(required)]
    pub user_name: Option<String>,
    /// Subscription tier, 1 to 3: `subscribe`, `resubscribe`, `gift`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<u8>,
    /// Months subscribed in total: `resubscribe`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub months: Option<u32>,
    /// Subs gifted: `gift`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bits: Option<u32>,
    /// Raiders: `raid`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewers: Option<u32>,
    /// Raw viewer text of a `resubscribe` or `cheer`, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// How long the overlay shows it; the next alert comes after this and a short pause.
    pub duration_ms: u64,
    /// Set when it shows as long as its sound (`durationMs` is the sound's length): how long to show it instead if
    /// the sound cannot play.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback_duration_ms: Option<u64>,
    /// Played once as the alert starts; chosen per kind in the sound settings.
    pub sound: AlertSound,
}

/// An `alert` event exactly as `/ws/overlay` sends it: the event envelope around its payload. Not kept in
/// snapshots, so a reloaded overlay never replays one.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlertEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: AlertType,
    pub version: u32,
    pub seq: u64,
    pub occurred_at: String,
    pub source: Source,
    pub payload: AlertPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub enum AlertType {
    #[serde(rename = "alert")]
    Alert,
}

/// An `alert.received` event exactly as `/ws/overlay` sends it: an alert arrived, sent at once whether or not an
/// overlay will play it (the admin window lists it). Not kept in snapshots.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlertReceivedEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: AlertReceivedType,
    pub version: u32,
    pub seq: u64,
    pub occurred_at: String,
    pub source: Source,
    pub payload: AlertPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub enum AlertReceivedType {
    #[serde(rename = "alert.received")]
    AlertReceived,
}

/// What an alert timed by the sound `timed` plays, the kind now playing `now`: `now` when that is the same sound (its
/// volume as set now) or silence, otherwise `timed`, since another sound may outlast the time the alert shows.
fn timed_cue(timed: Cue, now: Cue) -> Cue {
    let same = match (&timed, &now) {
        (Cue::BuiltIn { .. }, Cue::BuiltIn { .. }) | (_, Cue::Silent) => true,
        (Cue::File { id: a, .. }, Cue::File { id: b, .. }) => a == b,
        // A combo edited since it was queued may now outlast the time the alert shows. One that only lost sounds
        // (a member deleted) cannot, and must not play the deleted ones: every sound it starts was in the timed one, each
        // start matched once (a repeat with no gap starts the same sound at the same time several times).
        (
            Cue::Timeline {
                id: a, points: pa, ..
            },
            Cue::Timeline {
                id: b, points: pb, ..
            },
        ) => {
            let mut left: Vec<_> = pa.iter().map(|x| (&x.id, x.at_ms)).collect();
            a == b
                && pb
                    .iter()
                    .all(|y| match left.iter().position(|x| *x == (&y.id, y.at_ms)) {
                        Some(i) => {
                            left.swap_remove(i);
                            true
                        }
                        None => false,
                    })
        }
        _ => false,
    };
    if same { now } else { timed }
}

fn payload(alert: Alert, length: Length, sound: Cue) -> Value {
    serde_json::to_value(alert_payload(alert, length, sound)).expect("alert payload serializes")
}

/// `sound`: what it plays.
fn alert_payload(alert: Alert, length: Length, sound: Cue) -> AlertPayload {
    let base = AlertPayload {
        duration_ms: length.show.as_millis() as u64,
        fallback_duration_ms: length.fallback.map(|d| d.as_millis() as u64),
        sound: sound.into(),
        kind: AlertKindName::Follow,
        user_id: alert.user_id,
        user_login: alert.user_login,
        user_name: alert.user_name,
        tier: None,
        months: None,
        count: None,
        bits: None,
        viewers: None,
        message: None,
    };
    let text = |m: String| (!m.is_empty()).then_some(m);
    match alert.kind {
        AlertKind::Follow => base,
        AlertKind::Subscribe { tier, .. } => AlertPayload {
            kind: AlertKindName::Subscribe,
            tier: Some(tier),
            ..base
        },
        AlertKind::Resubscribe {
            tier,
            months,
            message,
        } => AlertPayload {
            kind: AlertKindName::Resubscribe,
            tier: Some(tier),
            months: Some(months),
            message: text(message),
            ..base
        },
        AlertKind::Gift { tier, count } => AlertPayload {
            kind: AlertKindName::Gift,
            tier: Some(tier),
            count: Some(count),
            ..base
        },
        AlertKind::Cheer { bits, message } => AlertPayload {
            kind: AlertKindName::Cheer,
            bits: Some(bits),
            message: text(message),
            ..base
        },
        AlertKind::Raid { viewers } => AlertPayload {
            kind: AlertKindName::Raid,
            viewers: Some(viewers),
            ..base
        },
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(
    paths(http::recent, http::replay, http::seconds, http::set_seconds),
    components(schemas(http::RecentAlertBody, toolkit_core::presentation::Outcome))
)]
struct AlertsApi;

/// This module's part of the Host's OpenAPI document.
pub fn openapi() -> utoipa::openapi::OpenApi {
    <AlertsApi as utoipa::OpenApi>::openapi()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_timed_alert_keeps_its_sound_but_takes_the_volume_and_mute_set_now() {
        let file = |id: &str, volume| Cue::File {
            id: id.into(),
            volume,
        };
        let built_in = |volume| Cue::BuiltIn { volume };
        assert_eq!(timed_cue(built_in(60), built_in(30)), built_in(30));
        assert_eq!(timed_cue(file("a", 60), file("a", 30)), file("a", 30));
        assert_eq!(timed_cue(file("a", 60), Cue::Silent), Cue::Silent);
        // Another sound may be longer than the alert shows.
        assert_eq!(timed_cue(file("a", 60), file("b", 30)), file("a", 60));
        assert_eq!(timed_cue(built_in(60), file("b", 30)), built_in(60));
    }

    #[test]
    fn a_combo_edited_after_the_alert_queued_keeps_the_timeline_it_was_timed_by() {
        let combo = |points: &[(&str, u64)], volume, length_ms| Cue::Timeline {
            id: "duo".into(),
            points: points
                .iter()
                .map(|(id, at_ms)| sound::CuePoint {
                    id: (*id).into(),
                    at_ms: *at_ms,
                    volume,
                })
                .collect(),
            length: std::time::Duration::from_millis(length_ms),
        };
        let queued = combo(&[("a", 0), ("a", 300)], 60, 1000);
        // Only the volume changed: the volume set now is used.
        let louder = combo(&[("a", 0), ("a", 300)], 90, 1000);
        assert_eq!(timed_cue(queued.clone(), louder.clone()), louder);
        // Steps edited so it runs longer, or starts sounds elsewhere: the one the alert was timed by plays.
        assert_eq!(
            timed_cue(queued.clone(), combo(&[("a", 0), ("a", 9000)], 60, 10_000)),
            queued
        );
        assert_eq!(
            timed_cue(queued.clone(), combo(&[("a", 0), ("b", 300)], 60, 1000)),
            queued
        );
        assert_eq!(timed_cue(queued.clone(), Cue::Silent), Cue::Silent);
    }

    #[test]
    fn a_combo_that_lost_members_while_queued_plays_without_them() {
        let combo = |points: &[(&str, u64)], length_ms| Cue::Timeline {
            id: "trio".into(),
            points: points
                .iter()
                .map(|(id, at_ms)| sound::CuePoint {
                    id: (*id).into(),
                    at_ms: *at_ms,
                    volume: 60,
                })
                .collect(),
            length: std::time::Duration::from_millis(length_ms),
        };
        let queued = combo(&[("a", 0), ("b", 300), ("c", 600)], 1600);
        let fewer = combo(&[("a", 0), ("c", 600)], 1600);
        assert_eq!(timed_cue(queued.clone(), fewer.clone()), fewer);
        // Every member gone: the empty timeline, which reads as a missing sound.
        let none = combo(&[], 0);
        assert_eq!(timed_cue(queued, none.clone()), none);
        // Repeated 20 times with no gap since: 20 starts at the same time, not the one queued.
        let once = combo(&[("a", 0)], 1000);
        let stacked = combo(&[("a", 0); 20], 1000);
        assert_eq!(timed_cue(once.clone(), stacked), once);
    }
}
