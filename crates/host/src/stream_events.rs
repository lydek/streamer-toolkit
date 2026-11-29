//! The bus events the chat bot and the counters follow: the first-chat mark and the stream status.

use std::future::Future;

use tokio::sync::{broadcast, mpsc};
use toolkit_core::{bus::Published, time::Timestamp};

/// Statuses waiting for the counters; a status past this is dropped, as a lagged one is.
const STATUSES_WAITING: usize = 16;

/// Hands `chat.first` to `first_chat` and each stream status to `status` (the chat bot) at once, and to
/// `save_status` (the counters) on a worker of its own, in order. Saving can wait on the database, and the listener
/// must keep up with chat meanwhile, or the bus would lag and drop a first-chat mark.
pub(crate) fn follow<F, S, Save, Saved>(
    mut events: broadcast::Receiver<Published>,
    first_chat: F,
    status: S,
    save_status: Save,
) where
    F: Fn(&str) + Send + 'static,
    S: Fn(Option<Timestamp>) + Send + 'static,
    Save: Fn(counter::StreamState) -> Saved + Send + 'static,
    Saved: Future<Output = ()> + Send,
{
    let (statuses, mut waiting) = mpsc::channel(STATUSES_WAITING);
    tokio::spawn(async move {
        while let Some(state) = waiting.recv().await {
            save_status(state).await;
        }
    });
    tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => match event.event_type {
                    // The chat module's first-chat mark, once it is lined up with its message.
                    "chat.first" => {
                        let Ok(e) = serde_json::from_str::<serde_json::Value>(&event) else {
                            continue;
                        };
                        if let Some(id) = e["payload"]["messageId"].as_str() {
                            first_chat(id);
                        }
                    }
                    "stream.status" => {
                        let Ok(e) = serde_json::from_str::<serde_json::Value>(&event) else {
                            continue;
                        };
                        let state = match e["payload"]["state"].as_str() {
                            Some("live") => e["payload"]["startedAt"]
                                .as_str()
                                .and_then(|t| t.parse::<Timestamp>().ok())
                                .map(|t| counter::StreamState::Live { started_at: t }),
                            Some("offline") => Some(counter::StreamState::Offline),
                            _ => None,
                        };
                        if let Some(state) = state {
                            status(match &state {
                                counter::StreamState::Live { started_at } => Some(*started_at),
                                counter::StreamState::Offline => None,
                            });
                            // A status dropped while the counters are behind is repeated by the next check.
                            let _ = statuses.try_send(state);
                        }
                    }
                    _ => {}
                },
                // A missed status is repeated by the next check.
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Arc, Mutex},
        time::Duration,
    };

    use serde_json::json;
    use toolkit_core::{
        bus::{Event, EventBus},
        events::Source,
    };

    use super::*;

    fn event(event_type: &'static str, payload: serde_json::Value) -> Event {
        Event {
            id: "e".into(),
            event_type,
            version: 1,
            occurred_at: "2026-11-30T00:00:00Z".into(),
            source: Source::Twitch,
            payload,
        }
    }

    #[tokio::test]
    async fn a_first_chat_mark_is_not_lost_while_the_counters_wait_on_the_database() {
        let bus = EventBus::default();
        let (_, events) = bus.subscribe();
        let marks = Arc::new(Mutex::new(Vec::<String>::new()));
        let statuses = Arc::new(Mutex::new(Vec::<Option<Timestamp>>::new()));
        let saved = Arc::new(Mutex::new(0));
        follow(
            events,
            {
                let marks = marks.clone();
                move |id| marks.lock().unwrap().push(id.to_owned())
            },
            {
                let statuses = statuses.clone();
                move |s| statuses.lock().unwrap().push(s)
            },
            {
                let saved = saved.clone();
                move |_| {
                    *saved.lock().unwrap() += 1;
                    // The database never answers.
                    std::future::pending()
                }
            },
        );
        let live = json!({"state": "live", "startedAt": "2026-11-30T00:00:00Z"});
        bus.publish(event("stream.status", live));
        bus.publish(event("stream.status", json!({"state": "offline"})));
        tokio::time::timeout(Duration::from_secs(5), async {
            while statuses.lock().unwrap().len() < 2 || *saved.lock().unwrap() == 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("both statuses are read");
        // More than the bus keeps for a subscriber that falls behind.
        for _ in 0..1000 {
            bus.publish(event("chat.message", json!({})));
        }
        bus.publish(event("chat.first", json!({"messageId": "m1"})));
        tokio::time::timeout(Duration::from_secs(5), async {
            while marks.lock().unwrap().is_empty() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the first-chat mark arrives");
        assert_eq!(*marks.lock().unwrap(), ["m1"]);
        // The bot got both statuses in order; the counters are still on the first.
        let started: Timestamp = "2026-11-30T00:00:00Z".parse().unwrap();
        assert_eq!(*statuses.lock().unwrap(), [Some(started), None]);
        assert_eq!(*saved.lock().unwrap(), 1);
    }
}
