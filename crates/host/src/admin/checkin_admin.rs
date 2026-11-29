use super::*;
use toolkit_core::time::{self, Timestamp};

/// A channel points reward of the signed-in channel, for picking the check-in reward. `title` is raw Twitch text.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub(crate) struct Reward {
    id: String,
    title: String,
}

#[derive(Deserialize)]
struct RewardList {
    data: Vec<Reward>,
}

/// Helix Get Custom Reward (scope `channel:read:redemptions`). A channel without channel points is refused by
/// Twitch: 502 `twitch.request_refused`.
#[utoipa::path(
    get,
    path = "/api/admin/checkin/rewards",
    tag = "admin",
    responses(
        (status = 200, body = Vec<Reward>),
        (status = 409, description = "`twitch.client_id_required` or `twitch.sign_in_required`", body = ErrorBody),
        (status = 502, description = "`twitch.request_refused`, `twitch.rate_limited` or `twitch.unreachable`", body = ErrorBody),
    )
)]
pub(super) async fn checkin_rewards(State(s): State<Arc<AdminState>>) -> Response {
    let twitch = s.twitch.read().await.clone();
    let Some(user_id) = twitch
        .token()
        .map(|t| t.user_id)
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    else {
        return auth_error(AuthError::SignInRequired);
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    match helix
        .get_json(&format!(
            "/channel_points/custom_rewards?broadcaster_id={user_id}"
        ))
        .await
    {
        Ok(body) => match serde_json::from_value::<RewardList>(body) {
            Ok(list) => Json(list.data).into_response(),
            Err(_) => auth_error(AuthError::InvalidResponse),
        },
        Err(HelixError::Auth(e)) => auth_error(e),
        Err(e @ (HelixError::RateLimited(_) | HelixError::Refused(_))) => {
            error(StatusCode::BAD_GATEWAY, &e.to_string())
        }
    }
}

/// Redemptions waiting for the check-in module (while it is paused), and those it failed to take; also the payload of
/// `checkin.outbox`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct CheckinOutbox {
    pending: u64,
    /// RFC 3339: when the oldest waiting redemption happened.
    oldest_pending_at: Option<String>,
    dead_letters: Vec<CheckinDeadLetter>,
}

/// A redemption the check-in module failed to take five times in a row. `user_name` and `reward_title` are raw
/// Twitch text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct CheckinDeadLetter {
    event_id: String,
    /// RFC 3339: when the redemption happened.
    occurred_at: String,
    /// RFC 3339: the last failed attempt.
    failed_at: String,
    attempts: i64,
    error: String,
    user_name: Option<String>,
    reward_title: Option<String>,
}

fn rfc3339(t: Timestamp) -> String {
    time::millis(t)
}

async fn read_outbox(outbox: &Outbox) -> Result<CheckinOutbox, sqlx::Error> {
    let backlog = outbox.backlog(modules::CHECKIN).await?;
    let dead = outbox.dead_letters(modules::CHECKIN).await?;
    Ok(CheckinOutbox {
        pending: backlog.pending,
        oldest_pending_at: backlog.oldest.map(rfc3339),
        dead_letters: dead
            .into_iter()
            .map(|d| {
                let r =
                    serde_json::from_value::<redemption::RedemptionRecorded>(d.event.payload).ok();
                CheckinDeadLetter {
                    event_id: d.event.id,
                    occurred_at: rfc3339(d.event.occurred_at),
                    failed_at: rfc3339(d.failed_at),
                    attempts: d.attempts,
                    error: d.last_error,
                    user_name: r.as_ref().map(|r| r.user_name.clone()),
                    reward_title: r.map(|r| r.reward_title),
                }
            })
            .collect(),
    })
}

const OUTBOX_EVENT: &str = "checkin.outbox";
/// A burst of deliveries becomes one read.
const OUTBOX_SETTLE: std::time::Duration = std::time::Duration::from_millis(200);
/// A failed read is tried again after this, doubling up to `OUTBOX_RETRY_MOST`.
const OUTBOX_RETRY_FIRST: std::time::Duration = std::time::Duration::from_secs(1);
const OUTBOX_RETRY_MOST: std::time::Duration = std::time::Duration::from_secs(30);

/// A `checkin.outbox` event exactly as `/ws/admin` sends it whenever the check-in backlog or its dead letters change
/// (the same body as `GET /api/admin/checkin/outbox`). Viewer text inside, so admin only: overlay sockets never get
/// `checkin.*` events they do not read.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CheckinOutboxEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: CheckinOutboxType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: CheckinOutbox,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum CheckinOutboxType {
    #[serde(rename = "checkin.outbox")]
    CheckinOutbox,
}

/// Publishes `checkin.outbox` now and whenever it changes (`Outbox::changes`); retained. Needs a Tokio runtime.
pub(crate) fn publish_checkin_outbox(s: Arc<AdminState>, bus: Arc<toolkit_core::bus::EventBus>) {
    follow_outbox(s.outbox.clone(), bus);
}

fn follow_outbox(outbox: Arc<Outbox>, bus: Arc<toolkit_core::bus::EventBus>) {
    bus.retain(OUTBOX_EVENT, 1);
    tokio::spawn(async move {
        let mut changes = outbox.changes();
        let mut last: Option<CheckinOutbox> = None;
        let mut retry = OUTBOX_RETRY_FIRST;
        loop {
            match read_outbox(&outbox).await {
                Ok(now) => {
                    retry = OUTBOX_RETRY_FIRST;
                    if last.as_ref() != Some(&now) {
                        bus.publish(toolkit_core::bus::Event {
                            id: uuid::Uuid::now_v7().to_string(),
                            event_type: OUTBOX_EVENT,
                            version: 1,
                            occurred_at: rfc3339(Timestamp::now()),
                            source: Source::System,
                            payload: serde_json::to_value(&now)
                                .expect("check-in outbox serializes"),
                        });
                        last = Some(now);
                    }
                }
                // Read again soon, not only at the next change: nothing may change for a long time.
                Err(e) => {
                    tracing::warn!(code = "outbox.storage_failed", error = %e, retry_in = ?retry, "check-in outbox not read");
                    tokio::select! {
                        _ = tokio::time::sleep(retry) => {}
                        changed = changes.changed() => if changed.is_err() { return },
                    }
                    retry = (retry * 2).min(OUTBOX_RETRY_MOST);
                    continue;
                }
            }
            if changes.changed().await.is_err() {
                return;
            }
            tokio::time::sleep(OUTBOX_SETTLE).await;
        }
    });
}

#[utoipa::path(
    get,
    path = "/api/admin/checkin/outbox",
    tag = "admin",
    responses((status = 200, body = CheckinOutbox), (status = 500, description = "`outbox.storage_failed`", body = ErrorBody))
)]
pub(super) async fn checkin_outbox(State(s): State<Arc<AdminState>>) -> Response {
    match read_outbox(&s.outbox).await {
        Ok(outbox) => Json(outbox).into_response(),
        Err(e) => {
            tracing::error!(code = "outbox.storage_failed", error = %e, "outbox not read");
            error(StatusCode::INTERNAL_SERVER_ERROR, "outbox.storage_failed")
        }
    }
}

fn dead_letter_result(result: sqlx::Result<bool>) -> Response {
    match result {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "outbox.not_found"),
        Err(e) => {
            tracing::error!(code = "outbox.storage_failed", error = %e, "dead letter not changed");
            error(StatusCode::INTERNAL_SERVER_ERROR, "outbox.storage_failed")
        }
    }
}

/// Puts a dead letter back in line with a fresh set of attempts.
#[utoipa::path(
    post,
    path = "/api/admin/checkin/outbox/{event_id}/retry",
    tag = "admin",
    params(("event_id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`outbox.not_found`: no such dead letter", body = ErrorBody),
        (status = 500, description = "`outbox.storage_failed`", body = ErrorBody),
    )
)]
pub(super) async fn retry_dead_letter(
    State(s): State<Arc<AdminState>>,
    Path(event_id): Path<String>,
) -> Response {
    dead_letter_result(s.outbox.retry(modules::CHECKIN, &event_id).await)
}

/// Gives up on a dead letter: that redemption never checks in.
#[utoipa::path(
    post,
    path = "/api/admin/checkin/outbox/{event_id}/skip",
    tag = "admin",
    params(("event_id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, description = "`outbox.not_found`: no such dead letter", body = ErrorBody),
        (status = 500, description = "`outbox.storage_failed`", body = ErrorBody),
    )
)]
pub(super) async fn skip_dead_letter(
    State(s): State<Arc<AdminState>>,
    Path(event_id): Path<String>,
) -> Response {
    dead_letter_result(s.outbox.skip(modules::CHECKIN, &event_id).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use toolkit_core::outbox::{Handled, OutboxEvent, Subscriber, Subscription};

    struct Never;
    impl Subscriber for Never {
        fn handle<'a>(&'a self, _: &'a OutboxEvent) -> Handled<'a> {
            Box::pin(async { Ok(()) })
        }
    }

    /// The next `checkin.outbox` event on `events`, as JSON.
    async fn next_outbox(
        events: &mut tokio::sync::broadcast::Receiver<toolkit_core::bus::Published>,
    ) -> serde_json::Value {
        loop {
            let published = tokio::time::timeout(std::time::Duration::from_secs(5), events.recv())
                .await
                .expect("a checkin.outbox event in time")
                .unwrap();
            if published.event_type == OUTBOX_EVENT {
                return serde_json::from_str(&published).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn the_backlog_is_published_at_once_and_again_after_each_change() {
        let pool = crate::db::memory_migrated().await;
        let dir = std::env::temp_dir().join(format!("st-checkin-outbox-{}", std::process::id()));
        let outbox = Outbox::new(
            pool,
            Arc::new(toolkit_core::modules::Modules::load(dir)),
            vec![Subscription {
                module: modules::CHECKIN,
                event_type: "redemption.recorded",
                handler: Arc::new(Never),
            }],
        );
        let bus = Arc::new(toolkit_core::bus::EventBus::default());
        let (_, mut events) = bus.subscribe();
        follow_outbox(outbox.clone(), bus.clone());
        assert_eq!(next_outbox(&mut events).await["payload"]["pending"], 0);
        // Waiting for the check-in module (the dispatcher is not running here): pushed without being asked.
        outbox
            .publish_now(&OutboxEvent {
                id: "e1".into(),
                event_type: "redemption.recorded".into(),
                payload: serde_json::json!({}),
                occurred_at: Timestamp::now(),
            })
            .await
            .unwrap();
        assert_eq!(next_outbox(&mut events).await["payload"]["pending"], 1);
    }
}
