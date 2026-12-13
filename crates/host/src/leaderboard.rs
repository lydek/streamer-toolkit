//! The leaderboard (排行榜): bits, gifted subs, chat messages and check-ins, for this stream, this month and all
//! records kept. Each module ranks its own records; the Host only composes them, so nothing joins across modules.
//! 本月 starts with the check-in business day (time zone and reset hour); 全部 is whatever the record retention kept,
//! except check-ins, whose 全部 is the lifetime total the check-in page shows. Known chat bots and the signed-in
//! broadcaster are left out, and simulated events are never stored. The boards are announced as `leaderboard.update` for the overlay when they
//! change, worked out again after the events that change them while something shows them (the overlay, a page
//! without a known kind or the admin leaderboard page); admin routes need the token (the caller adds it).

use std::{sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use checkin::CheckinService;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use tokio::sync::{
    broadcast::{Receiver, error::RecvError},
    watch,
};
use toolkit_core::{
    bus::{Event, EventBus, Published},
    events::Source,
};
use utoipa::ToSchema;

use crate::{
    admin::{BotUser, ErrorBody, bot_id, error},
    overlay::OverlayConnections,
};
use toolkit_core::time::{self, Timestamp};

/// Common chat bots, left out of the leaderboard and hidden by the chat log's 隱藏機器人.
// shortcut: a fixed list; a broadcaster's own list waits for viewer roles (phase 7).
pub(crate) const BOTS: [&str; 6] = [
    "nightbot",
    "streamelements",
    "streamlabs",
    "moobot",
    "fossabot",
    "sery_bot",
];
/// How many viewers each board lists.
const TOP: u32 = 10;
/// The events that change a board: a chat message, an alert (bits, gifted subs), a check-in, the stream starting or
/// ending, a Twitch sign-in or logout (the broadcaster left out changes) and a viewer marked as a test account,
/// unmarked or deleted.
const TRIGGERS: [&str; 6] = [
    "chat.message",
    "alert.received",
    "checkin.changed",
    "stream.status",
    "twitch.status",
    crate::admin::viewer_details::CHANGED,
];
/// After a trigger, the boards wait until no other came for this long (records are written in batches, a burst of
/// chat becomes one update)...
const QUIET: Duration = Duration::from_secs(1);
/// ...but no longer than this after the first.
const MOST_WAIT: Duration = Duration::from_secs(2);
/// Worked out again at least this often, for changes no event announces: the month starting, old records cleaned
/// up, check-in page edits and a new check-in time zone or reset hour. Nothing is announced when nothing changed.
const FALLBACK: Duration = Duration::from_secs(600);
const UPDATE: &str = "leaderboard.update";
const UPDATE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BoardKind {
    Bits,
    Gifts,
    Chat,
    Checkins,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Period {
    /// The latest stream (since launch before the first one).
    Stream,
    Month,
    All,
}

/// One viewer on a board. `name` is viewer text: render it as text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct BoardEntry {
    pub(crate) name: String,
    pub(crate) value: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct Board {
    pub(crate) board: BoardKind,
    pub(crate) period: Period,
    /// Most first, at most 10.
    pub(crate) entries: Vec<BoardEntry>,
}

/// Every board for every period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct LeaderboardPayload {
    pub(crate) boards: Vec<Board>,
}

/// A `leaderboard.update` event exactly as `/ws/overlay` sends it when the boards change; the snapshot keeps only
/// the latest one.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LeaderboardEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: LeaderboardType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: LeaderboardPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum LeaderboardType {
    #[serde(rename = "leaderboard.update")]
    LeaderboardUpdate,
}

#[derive(Clone)]
pub(crate) struct LeaderboardState {
    pub(crate) pool: SqlitePool,
    pub(crate) checkin: Arc<CheckinService>,
    pub(crate) launched_at: Timestamp,
    /// The signed-in broadcaster's Twitch user ID, left out of every board under any login it went by.
    pub(crate) broadcaster: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// The bot account's login while it is set up, for the chat log's 隱藏機器人.
    pub(crate) bot_login: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    /// The bot account, left out of every board like the broadcaster.
    pub(crate) bot: BotUser,
}

/// Works out every board now.
pub(crate) async fn boards(
    s: &LeaderboardState,
    now: Timestamp,
) -> Result<LeaderboardPayload, sqlx::Error> {
    // The latest stream, live or ended; events after it ended belong to no stream's board.
    let (stream_from, stream_until) = stream::latest_session(&s.pool)
        .await?
        .map_or((s.launched_at, None), |session| {
            (session.started_at, session.ended_at)
        });
    // The broadcaster, the bot account and the test accounts.
    let mut left_out = viewers::test_ids(&s.pool).await?;
    left_out.extend((s.broadcaster)());
    left_out.extend(bot_id(&s.bot));
    let me = left_out.as_slice();
    let mut boards = Vec::new();
    for (period, from, until) in [
        (Period::Stream, Some(stream_from), stream_until),
        (Period::Month, Some(s.checkin.month_start(now)), None),
        (Period::All, None, None),
    ] {
        for board in [
            BoardKind::Bits,
            BoardKind::Gifts,
            BoardKind::Chat,
            BoardKind::Checkins,
        ] {
            let ranked = match board {
                BoardKind::Bits => {
                    activity::ranking(
                        &s.pool,
                        activity::Ranking::Bits,
                        from,
                        until,
                        &BOTS,
                        me,
                        TOP,
                    )
                    .await?
                }
                BoardKind::Gifts => {
                    activity::ranking(
                        &s.pool,
                        activity::Ranking::Gifts,
                        from,
                        until,
                        &BOTS,
                        me,
                        TOP,
                    )
                    .await?
                }
                BoardKind::Chat => chat::top_chatters(&s.pool, from, until, &BOTS, me, TOP).await?,
                BoardKind::Checkins => {
                    checkin::top_checkins(&s.pool, from, until, &BOTS, me, TOP).await?
                }
            };
            boards.push(Board {
                board,
                period,
                entries: ranked
                    .into_iter()
                    .map(|(name, value)| BoardEntry { name, value })
                    .collect(),
            });
        }
    }
    Ok(LeaderboardPayload { boards })
}

/// Announces the boards whenever they change while something shows them: worked out again as soon as a watcher
/// comes (the kept boards may be stale), shortly after the events that change them ([`TRIGGERS`]), and at
/// least every [`FALLBACK`]. Nothing is worked out while nothing shows them. Needs a Tokio runtime.
pub(crate) fn start(
    state: LeaderboardState,
    bus: Arc<EventBus>,
    watchers: Arc<OverlayConnections>,
) {
    bus.retain(UPDATE, 1);
    // Subscribed before the first count, so nothing between the two is missed.
    let (_, mut events) = bus.subscribe();
    let mut changes = watchers.changes();
    tokio::spawn(async move {
        let mut last = None;
        loop {
            // Triggers that came meanwhile stay queued: one may name a record still being written, so they get
            // their own turn after this one.
            if !until(&mut changes, || watchers.leaderboard_watched()).await {
                return;
            }
            // Read before working them out: one coming meanwhile gets another turn.
            let arrivals = watchers.leaderboard_arrivals();
            match boards(&state, Timestamp::now()).await {
                Ok(next) if last.as_ref() != Some(&next) => {
                    bus.publish(Event {
                        id: uuid::Uuid::now_v7().to_string(),
                        event_type: UPDATE,
                        version: UPDATE_VERSION,
                        occurred_at: time::millis(Timestamp::now()),
                        source: Source::System,
                        payload: serde_json::to_value(&next).expect("leaderboard serializes"),
                    });
                    last = Some(next);
                }
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "leaderboard not worked out"),
            }
            // A new watcher: the boards may have changed without a trigger. Compared by count, not by watched
            // turning true: a close and a reopen between two looks come as one notice, still watched.
            let arrived = until(&mut changes, || watchers.leaderboard_arrivals() != arrivals);
            if !wait_for_change(&mut events, arrived).await {
                return;
            }
        }
    });
}

/// Waits until `holds` does, looked at now and after each socket opening or closing (it reads counts, so changes
/// that come together are not missed); `false` once the Host is gone.
async fn until(changes: &mut watch::Receiver<()>, holds: impl Fn() -> bool) -> bool {
    loop {
        if holds() {
            return true;
        }
        if changes.changed().await.is_err() {
            return false;
        }
    }
}

/// Waits for a trigger and then for a quiet moment ([`QUIET`], at most [`MOST_WAIT`] in all), or for [`FALLBACK`]
/// without any, or for `interrupt` before the first trigger (what it returns); once a trigger came, the quiet moment
/// is always waited out, since its record may still be being written. `false` once the bus is gone.
async fn wait_for_change(
    events: &mut Receiver<Published>,
    interrupt: impl std::future::Future<Output = bool>,
) -> bool {
    tokio::select! {
        woke = tokio::time::timeout(FALLBACK, next_trigger(events)) => match woke {
            Err(_) => return true,
            Ok(false) => return false,
            Ok(true) => {}
        },
        more = interrupt => return more,
    }
    let deadline = tokio::time::Instant::now() + MOST_WAIT;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return true;
        }
        match tokio::time::timeout(QUIET.min(left), next_trigger(events)).await {
            Ok(true) => {}
            Ok(false) => return false,
            Err(_) => return true,
        }
    }
}

/// `true` at the next trigger (or when events were missed, which may have held one); `false` once the bus is gone.
async fn next_trigger(events: &mut Receiver<Published>) -> bool {
    loop {
        match events.recv().await {
            Ok(event) if TRIGGERS.contains(&event.event_type) => return true,
            Ok(_) => {}
            Err(RecvError::Lagged(_)) => return true,
            Err(RecvError::Closed) => return false,
        }
    }
}

pub(crate) fn routes(state: LeaderboardState) -> Router {
    Router::new()
        .route("/api/admin/leaderboard", get(leaderboard))
        .route("/api/admin/chat/bots", get(bots))
        .with_state(state)
}

#[utoipa::path(
    get,
    path = "/api/admin/leaderboard",
    tag = "admin",
    responses(
        (status = 200, body = LeaderboardPayload),
        (status = 500, description = "`leaderboard.storage_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn leaderboard(State(s): State<LeaderboardState>) -> Response {
    match boards(&s, Timestamp::now()).await {
        Ok(b) => Json(b).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "leaderboard not read");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "leaderboard.storage_failed",
            )
        }
    }
}

/// The chat bots the chat log can hide (lowercase logins): the common ones and the bot account.
#[utoipa::path(
    get,
    path = "/api/admin/chat/bots",
    tag = "admin",
    responses((status = 200, body = Vec<String>))
)]
pub(crate) async fn bots(State(s): State<LeaderboardState>) -> Json<Vec<String>> {
    let own = (s.bot_login)().map(|login| login.to_lowercase());
    Json(BOTS.iter().map(|b| (*b).to_owned()).chain(own).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(bus: &EventBus, event_type: &'static str) {
        bus.publish(Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type,
            version: 1,
            occurred_at: "2026-11-29T10:00:00.000Z".into(),
            source: Source::Twitch,
            payload: serde_json::json!({}),
        });
    }

    #[tokio::test(start_paused = true)]
    async fn a_burst_of_triggers_wakes_once_after_a_quiet_moment_and_others_never() {
        let bus = Arc::new(EventBus::default());
        let (_, mut events) = bus.subscribe();
        let start = tokio::time::Instant::now();
        let feeder = bus.clone();
        tokio::spawn(async move {
            // Unrelated events wake nothing; then 50 chat messages within a second.
            event(&feeder, "obs.status");
            event(&feeder, "presentation.queue");
            tokio::time::sleep(Duration::from_secs(5)).await;
            for _ in 0..50 {
                event(&feeder, "chat.message");
                tokio::time::sleep(Duration::from_millis(18)).await;
            }
        });
        assert!(wait_for_change(&mut events, std::future::pending()).await);
        let woke = start.elapsed();
        // The burst ran from 5 s to about 5.9 s: one wake, 2 s after its first message at most.
        assert!(
            woke >= Duration::from_secs(6) && woke <= Duration::from_secs(7),
            "{woke:?}"
        );
    }

    #[tokio::test]
    async fn it_waits_until_the_condition_holds_even_when_changes_come_together() {
        let (tx, mut changes) = watch::channel(());
        let count = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let seen = count.clone();
        let waiting = tokio::spawn(async move {
            until(&mut changes, || {
                seen.load(std::sync::atomic::Ordering::Relaxed) == 2
            })
            .await
        });
        tokio::task::yield_now().await;
        assert!(!waiting.is_finished());
        count.store(1, std::sync::atomic::Ordering::Relaxed);
        tx.send_replace(());
        tokio::task::yield_now().await;
        assert!(!waiting.is_finished(), "not yet");
        // A watcher leaving and another coming without a look in between: one notice, the count still tells.
        count.store(2, std::sync::atomic::Ordering::Relaxed);
        tx.send_replace(());
        tx.send_replace(());
        assert!(waiting.await.unwrap());

        let (tx, mut changes) = watch::channel(());
        drop(tx);
        assert!(!until(&mut changes, || false).await, "the Host is gone");
    }

    #[tokio::test(start_paused = true)]
    async fn a_new_watcher_wakes_it_at_once_but_never_cuts_a_quiet_moment_short() {
        let bus = Arc::new(EventBus::default());
        let (_, mut events) = bus.subscribe();
        let start = tokio::time::Instant::now();
        let soon = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            true
        };
        assert!(wait_for_change(&mut events, soon).await);
        assert_eq!(
            start.elapsed(),
            Duration::from_millis(100),
            "no trigger yet"
        );

        // A chat message whose record is still being written, then a watcher 100 ms later.
        let start = tokio::time::Instant::now();
        event(&bus, "chat.message");
        let soon = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            true
        };
        assert!(wait_for_change(&mut events, soon).await);
        assert_eq!(start.elapsed(), QUIET);
    }

    #[tokio::test(start_paused = true)]
    async fn without_triggers_it_wakes_only_for_the_fallback() {
        let bus = Arc::new(EventBus::default());
        let (_, mut events) = bus.subscribe();
        let start = tokio::time::Instant::now();
        assert!(wait_for_change(&mut events, std::future::pending()).await);
        assert_eq!(start.elapsed(), FALLBACK);
    }

    // Named here, not read from TRIGGERS: a sign-in alone changes who is left out.
    #[tokio::test(start_paused = true)]
    async fn a_twitch_sign_in_change_wakes_it() {
        let bus = Arc::new(EventBus::default());
        let (_, mut events) = bus.subscribe();
        let start = tokio::time::Instant::now();
        event(&bus, "twitch.status");
        assert!(wait_for_change(&mut events, std::future::pending()).await);
        assert_eq!(start.elapsed(), QUIET);
    }

    #[tokio::test(start_paused = true)]
    async fn each_kind_of_trigger_wakes_it() {
        let bus = Arc::new(EventBus::default());
        let (_, mut events) = bus.subscribe();
        for trigger in TRIGGERS {
            let start = tokio::time::Instant::now();
            event(&bus, trigger);
            assert!(wait_for_change(&mut events, std::future::pending()).await);
            assert_eq!(start.elapsed(), QUIET, "{trigger}");
        }
    }
}
