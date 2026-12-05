//! 點歌's notices on the bus (docs/modules/songs.md): the queue changed, so the 點歌 page reads it again, what the
//! 點歌 overlay shows, and hints for songs chat names.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use toolkit_core::time::{self, Timestamp};
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
};
use utoipa::ToSchema;

pub(crate) const CHANGED: &str = "songs.changed";
pub(crate) const QUEUE: &str = "songs.queue";
pub(crate) const HINT: &str = "songs.hint";

/// A `songs.changed` event exactly as `/ws/overlay` sends it: the queue changed (a request from chat or a change on
/// the page). It carries nothing and is not kept in the snapshot; the page reads `GET /api/admin/song-requests`.
// The bus serializes its own envelope.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SongsChangedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: SongsChangedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: SongsChangedPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum SongsChangedType {
    #[serde(rename = "songs.changed")]
    SongsChanged,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct SongsChangedPayload {}

/// A `songs.queue` event exactly as `/ws/overlay` sends it: what the 點歌 overlay shows, sent at start and with each
/// change of the queue. The snapshot keeps the latest.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SongsQueueEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: SongsQueueType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: SongsQueuePayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum SongsQueueType {
    #[serde(rename = "songs.queue")]
    SongsQueue,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct SongsQueuePayload {
    /// The song being sung.
    singing: Option<ShownSong>,
    /// The next queued songs in order, at most 5.
    next: Vec<ShownSong>,
}

/// A request as the overlay shows it. Viewers' words: show them as text only.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct ShownSong {
    title: String,
    /// Empty: no artist.
    artist: String,
    /// Who it is for; `null` for nobody.
    viewer: Option<String>,
}

impl From<songs::Shown> for ShownSong {
    fn from(s: songs::Shown) -> Self {
        Self {
            title: s.title,
            artist: s.artist,
            viewer: s.viewer,
        }
    }
}

/// A `songs.hint` event exactly as `/ws/overlay` sends it: chat named a song sung before that is not queued or
/// singing, so the 點歌 overlay shows for a moment when it was last sung. Not kept in the snapshot.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SongsHintEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: SongsHintType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: SongsHintPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum SongsHintType {
    #[serde(rename = "songs.hint")]
    SongsHint,
}

/// A song from the list; show its title as text only.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SongsHintPayload {
    title: String,
    /// Empty: no artist.
    artist: String,
    /// When it was last sung (RFC 3339); the overlay counts the days in its own time zone.
    sung_at: String,
}

fn publish(bus: &EventBus, event_type: &'static str, payload: serde_json::Value) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type,
        version: 1,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::System,
        payload,
    });
}

/// Announces each change of the queue on the bus: `songs.changed` for the page, `songs.queue` for the overlay.
pub(crate) fn announce_changes(bus: Arc<EventBus>) -> songs::Changed {
    bus.retain(QUEUE, 1);
    Arc::new(move |queue: Option<songs::Queue>| {
        publish(&bus, CHANGED, serde_json::json!({}));
        // Unread: the snapshot keeps the last one known.
        let Some(queue) = queue else { return };
        let payload = SongsQueuePayload {
            singing: queue.singing.map(Into::into),
            next: queue.next.into_iter().map(Into::into).collect(),
        };
        publish(
            &bus,
            QUEUE,
            serde_json::to_value(payload).expect("plain data serializes"),
        );
    })
}

/// Puts each hint on the bus as `songs.hint`.
pub(crate) fn announce_hints(bus: Arc<EventBus>) -> songs::Hinted {
    Arc::new(move |hint: songs::Hint| {
        let payload = SongsHintPayload {
            title: hint.title,
            artist: hint.artist,
            sung_at: time::millis(hint.sung_at),
        };
        publish(
            &bus,
            HINT,
            serde_json::to_value(payload).expect("plain data serializes"),
        );
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_tells_the_page_and_keeps_the_overlay_queue_for_snapshots() {
        let bus = Arc::new(EventBus::default());
        let announce = announce_changes(bus.clone());
        let shown = |title: &str, viewer: Option<&str>| songs::Shown {
            title: title.into(),
            artist: "周杰倫".into(),
            viewer: viewer.map(Into::into),
        };
        announce(Some(songs::Queue {
            singing: Some(shown("晴天", Some("小魚"))),
            next: vec![shown("七里香", None)],
        }));
        announce(Some(songs::Queue::default()));
        // A queue that could not be read still tells the page, and keeps the last one known.
        announce(None);
        let (snapshot, _) = bus.subscribe();
        let snapshot: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
        let kept = snapshot["payload"][QUEUE].as_array().unwrap();
        assert_eq!(kept.len(), 1, "only the latest");
        assert_eq!(
            kept[0]["payload"],
            serde_json::json!({ "singing": null, "next": [] })
        );
        assert!(snapshot["payload"].get(CHANGED).is_none());
        assert_eq!(snapshot["seq"], 5);
    }

    #[test]
    fn a_hint_goes_to_the_overlay_but_not_into_snapshots() {
        let bus = Arc::new(EventBus::default());
        let (_, mut live) = bus.subscribe();
        announce_hints(bus.clone())(songs::Hint {
            title: "Lemon".into(),
            artist: "米津玄師".into(),
            sung_at: "2026-12-02T12:00:00Z".parse().unwrap(),
        });
        let event = live.try_recv().unwrap();
        assert_eq!(event.event_type, HINT);
        let wire: serde_json::Value = serde_json::from_str(&event.text).unwrap();
        assert_eq!(
            wire["payload"],
            serde_json::json!({ "title": "Lemon", "artist": "米津玄師", "sungAt": "2026-12-02T12:00:00.000Z" })
        );
        let (snapshot, _) = bus.subscribe();
        let snapshot: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
        assert!(snapshot["payload"].get(HINT).is_none());
    }
}
