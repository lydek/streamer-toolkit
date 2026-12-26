//! Checks whether the broadcaster is live (Helix Get Streams, no scope needed) while signed in: at sign-in and
//! whenever `wake` ticks (EventSub connected, the stream starting or ending), then once a minute while live, to keep
//! the viewer count current (Twitch pushes no viewer count), and only every ten minutes while offline, as a fallback
//! for a stream EventSub missed.

use std::{sync::Arc, time::Duration};

use serde::Deserialize;
use toolkit_core::events::{LiveStream, StreamChange};

use super::{
    auth::AuthError,
    helix::{Helix, HelixError},
};

const MINUTE: Duration = Duration::from_secs(60);
/// While live: the viewer count changes all the time.
const LIVE_EVERY: Duration = MINUTE;
/// While offline: only a fallback, EventSub says when the stream starts.
const OFFLINE_EVERY: Duration = Duration::from_millis(10 * MINUTE.as_millis() as u64);
/// How long EventSub's "it started" keeps the short cadence while every check still says offline: Get Streams lags
/// about a minute, so a hint older than this was a missed end, not a lag.
const STALE_HINT: Duration = Duration::from_millis(3 * MINUTE.as_millis() as u64);

pub struct StreamCheck {
    pub helix: Helix,
    pub deliver: Arc<dyn Fn(StreamChange) + Send + Sync>,
    /// Ticks when a check is worth making now: EventSub connected again, or it said the stream started
    /// (`Some(true)`) or ended (`Some(false)`). Get Streams lags behind those events by a minute or so, so a stream
    /// EventSub says is live keeps the one-minute cadence even while the check still says offline.
    pub wake: tokio::sync::watch::Receiver<Option<bool>>,
    /// Whether EventSub is connected now. While it is not, nothing would say when the stream starts, so the check
    /// keeps the one-minute cadence.
    pub eventsub_up: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl StreamCheck {
    /// Runs until the task is dropped: checks at once on sign-in and on each `wake`, then every minute while live
    /// and every ten minutes while offline; while signed out it checks nothing and says so once.
    pub async fn run(self) {
        let helix = self.helix;
        cadence(
            helix.auth().account(),
            move |user_id| {
                let helix = helix.clone();
                async move { check(&helix, &user_id).await }
            },
            self.deliver,
            self.wake,
            self.eventsub_up,
        )
        .await;
    }
}

/// [`StreamCheck::run`] with the check passed in, so tests count checks on a paused clock without HTTP.
async fn cadence<F, Fut>(
    mut account: tokio::sync::watch::Receiver<Option<String>>,
    check: F,
    deliver: Arc<dyn Fn(StreamChange) + Send + Sync>,
    mut wake: tokio::sync::watch::Receiver<Option<bool>>,
    eventsub_up: Arc<dyn Fn() -> bool + Send + Sync>,
) where
    F: Fn(String) -> Fut,
    Fut: Future<Output = Result<Option<LiveStream>, HelixError>>,
{
    // `None` until a check succeeds: an unknown state keeps the short cadence, only a confirmed offline the long one.
    let mut live: Option<bool> = None;
    // Since when every check has said offline after EventSub's last "it started".
    let mut offline_since: Option<tokio::time::Instant> = None;
    let mut wake_gone = false;
    loop {
        let user_id = account.borrow_and_update().clone();
        if let Some(user_id) = user_id {
            wake.borrow_and_update();
            match check(user_id).await {
                Ok(stream) => {
                    live = Some(stream.is_some());
                    if stream.is_some() {
                        offline_since = None;
                    } else {
                        offline_since.get_or_insert_with(tokio::time::Instant::now);
                    }
                    deliver(StreamChange::Checked(stream));
                }
                // Unknown: the cadence stays as it was.
                Err(e) => tracing::warn!(error = %e, "stream check failed"),
            }
            let hinted_live = *wake.borrow() == Some(true)
                && offline_since.is_none_or(|since| since.elapsed() < STALE_HINT);
            let every = if live == Some(false) && !hinted_live && eventsub_up() {
                OFFLINE_EVERY
            } else {
                LIVE_EVERY
            };
            tokio::select! {
                _ = tokio::time::sleep(every) => continue,
                changed = account.changed() => if changed.is_err() { return },
                woke = wake.changed(), if !wake_gone => {
                    wake_gone = woke.is_err();
                    // A fresh "it started" gets its own lag allowance.
                    if *wake.borrow() == Some(true) {
                        offline_since = None;
                    }
                }
            }
        } else {
            deliver(StreamChange::SignedOut);
            if account.changed().await.is_err() {
                return;
            }
        }
    }
}

#[derive(Deserialize)]
struct Streams {
    data: Vec<StreamRow>,
}

#[derive(Deserialize)]
struct StreamRow {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    started_at: String,
    viewer_count: u32,
    #[serde(default)]
    title: String,
}

/// The broadcaster's live stream, or `None` when not live.
async fn check(helix: &Helix, user_id: &str) -> Result<Option<LiveStream>, HelixError> {
    // Twitch user IDs are digits; anything else never reaches the query string.
    if user_id.is_empty() || !user_id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    let body = helix
        .get_json(&format!("/streams?user_id={user_id}&type=live"))
        .await?;
    // An unreadable answer is a failed check, never "not live".
    live(body).map_err(|_| AuthError::InvalidResponse.into())
}

fn live(body: serde_json::Value) -> Result<Option<LiveStream>, serde_json::Error> {
    let streams: Streams = serde_json::from_value(body)?;
    Ok(streams
        .data
        .into_iter()
        .find(|s| s.kind == "live")
        .map(|s| LiveStream {
            id: s.id,
            started_at: s.started_at,
            viewers: s.viewer_count,
            title: s.title,
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    type Answer = Box<dyn Fn(usize) -> Result<Option<LiveStream>, HelixError> + Send + Sync>;

    struct Checker {
        asked: Arc<AtomicUsize>,
        wake: tokio::sync::watch::Sender<Option<bool>>,
        /// Kept so the account never closes, which would end the task.
        _account: tokio::sync::watch::Sender<Option<String>>,
    }

    /// Runs the cadence for a signed-in account with `answer` (given the 0-based check number) as Get Streams.
    fn checker(
        answer: Answer,
        deliver: Arc<dyn Fn(StreamChange) + Send + Sync>,
        eventsub_up: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Checker {
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        let answer = Arc::new(answer);
        let (account, signed_in) = tokio::sync::watch::channel(Some("42".to_owned()));
        let (wake, woken) = tokio::sync::watch::channel(None);
        tokio::spawn(cadence(
            signed_in,
            move |user_id| {
                assert_eq!(user_id, "42");
                let n = count.fetch_add(1, Ordering::SeqCst);
                let answer = answer.clone();
                async move { answer(n) }
            },
            deliver,
            woken,
            eventsub_up,
        ));
        Checker {
            asked,
            wake,
            _account: account,
        }
    }

    fn on_air() -> LiveStream {
        LiveStream {
            id: "1".into(),
            started_at: "2026-11-29T10:00:00Z".into(),
            viewers: 5,
            title: "hi".into(),
        }
    }

    // The clock is paused, so each sleep runs every check due before it; waits end half a minute off the cadence.
    #[tokio::test(start_paused = true)]
    async fn without_eventsub_or_with_a_stale_start_it_keeps_or_drops_the_short_cadence() {
        let up = Arc::new(AtomicBool::new(false));
        let eventsub = up.clone();
        let c = checker(
            Box::new(|_| Ok(None)),
            Arc::new(|_| {}),
            Arc::new(move || eventsub.load(Ordering::SeqCst)),
        );
        // EventSub down: offline, but every minute all the same (0, 1, 2 and 3 minutes).
        tokio::time::sleep(MINUTE * 3 + MINUTE / 2).await;
        let down = c.asked.load(Ordering::SeqCst);
        assert_eq!(down, 4, "checks without EventSub");
        // EventSub up and saying it started, while every check says offline: short for the lag allowance only
        // (at once, then 1, 2 and 3 minutes later, when the hint has gone stale).
        up.store(true, Ordering::SeqCst);
        c.wake.send_replace(Some(true));
        tokio::time::sleep(STALE_HINT + MINUTE * 2).await;
        assert_eq!(
            c.asked.load(Ordering::SeqCst) - down,
            4,
            "checks under the start hint"
        );
        tokio::time::sleep(MINUTE * 4).await;
        assert_eq!(
            c.asked.load(Ordering::SeqCst) - down,
            4,
            "a stale hint: the long cadence"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_first_check_is_tried_again_in_a_minute_not_ten() {
        // The first answer fails; after that, not live.
        let c = checker(
            Box::new(|n| {
                if n == 0 {
                    Err(HelixError::Refused(503))
                } else {
                    Ok(None)
                }
            }),
            Arc::new(|_| {}),
            Arc::new(|| true),
        );
        // Failed, then asked again a minute later; confirmed offline, then quiet.
        tokio::time::sleep(MINUTE * 3).await;
        assert_eq!(c.asked.load(Ordering::SeqCst), 2);
        tokio::time::sleep(MINUTE * 4).await;
        assert_eq!(
            c.asked.load(Ordering::SeqCst),
            2,
            "offline confirmed: the long cadence"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn asks_every_minute_while_live_and_only_every_ten_while_offline_or_when_woken() {
        let on = Arc::new(AtomicBool::new(false));
        let air = on.clone();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        let c = checker(
            Box::new(move |_| Ok(air.load(Ordering::SeqCst).then(on_air))),
            Arc::new(move |change| log.lock().unwrap().push(change)),
            Arc::new(|| true),
        );
        // Offline: one check at sign-in, none for five minutes.
        tokio::time::sleep(MINUTE * 5).await;
        assert_eq!(c.asked.load(Ordering::SeqCst), 1);
        // EventSub says the stream started, but Get Streams still lags: every minute all the same (at once, then 1
        // and 2 minutes later).
        c.wake.send_replace(Some(true));
        tokio::time::sleep(MINUTE * 2 + MINUTE / 2).await;
        let lagging = c.asked.load(Ordering::SeqCst);
        assert_eq!(lagging, 4, "checks while the check lagged");
        // The check catches up: still every minute (at once, then 4 a minute apart).
        on.store(true, Ordering::SeqCst);
        c.wake.send_replace(Some(true));
        tokio::time::sleep(MINUTE * 4 + MINUTE / 2).await;
        let live = c.asked.load(Ordering::SeqCst);
        assert_eq!(live - lagging, 5, "checks while live");
        assert!(matches!(
            seen.lock().unwrap().last(),
            Some(StreamChange::Checked(Some(_)))
        ));
        // Ended: back to the slow fallback after the woken check.
        on.store(false, Ordering::SeqCst);
        c.wake.send_replace(Some(false));
        tokio::time::sleep(MINUTE * 3).await;
        assert_eq!(
            c.asked.load(Ordering::SeqCst) - live,
            1,
            "checks after it ended"
        );
    }

    #[test]
    fn reads_the_live_stream_or_none() {
        let body = json!({"data": [{"id": "123", "user_id": "42", "type": "live", "viewer_count": 78,
                                    "started_at": "2026-11-19T10:00:00Z", "title": "hi"}],
                          "pagination": {}});
        assert_eq!(
            live(body).unwrap(),
            Some(LiveStream {
                id: "123".into(),
                started_at: "2026-11-19T10:00:00Z".into(),
                viewers: 78,
                title: "hi".into(),
            })
        );
        assert_eq!(live(json!({"data": [], "pagination": {}})).unwrap(), None);
        assert!(
            live(json!({"error": "nope"})).is_err(),
            "an unreadable answer is not \"not live\""
        );
    }

    /// The check itself through Helix: the query it sends, a user ID it never sends and a failed answer.
    #[tokio::test]
    async fn the_check_asks_helix_for_the_live_stream_and_passes_failures_on() {
        let queries = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = queries.clone();
        let app = axum::Router::new().route(
            "/streams",
            axum::routing::get(move |uri: axum::http::Uri| {
                let query = uri.query().unwrap_or_default().to_owned();
                seen.lock().unwrap().push(query.clone());
                async move {
                    if query.starts_with("user_id=7&") {
                        return Err(axum::http::StatusCode::SERVICE_UNAVAILABLE);
                    }
                    Ok(axum::Json(
                        json!({"data": [{"id": "1", "type": "live", "viewer_count": 5,
                                                   "started_at": "2026-11-29T10:00:00Z", "title": "hi"}]}),
                    ))
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let store = Arc::new(crate::secrets::memory::MemoryStore::default());
        *store.value.lock().unwrap() = Some(
            json!({"client_id":"client","access_token":"a","refresh_token":"r","user_id":"42","login":"me",
                   "scopes":crate::twitch::MVP_SCOPES})
            .to_string(),
        );
        let http = crate::tls::https_client(crate::tls::client_config().unwrap());
        let auth = super::super::auth::TwitchAuth::new(
            "client".into(),
            "http://127.0.0.1:1",
            http.clone(),
            store,
        );
        let helix = Helix::new(&base, auth, http);

        assert_eq!(check(&helix, "42").await.unwrap(), Some(on_air()));
        assert_eq!(check(&helix, "42&type=all").await.unwrap(), None);
        assert_eq!(check(&helix, "").await.unwrap(), None);
        assert!(
            check(&helix, "7").await.is_err(),
            "a failed answer is not \"not live\""
        );
        assert_eq!(
            *queries.lock().unwrap(),
            ["user_id=42&type=live", "user_id=7&type=live"],
            "a user ID that is not all digits never reaches Helix"
        );
    }
}
