//! Settles redemptions on Twitch by what they played: fulfilled when every part played, refunded when one did not.
//! Both triggers (the redemption stored, a result kept) try the same decision; the first to see every result wins
//! it, so each redemption is sent once.

use std::{sync::Arc, time::Duration};

use sqlx::SqlitePool;
use toolkit_core::{bus::EventBus, time::Timestamp};

use crate::{
    application::{RepositoryError, Settle, SettleOutcome, SettleRequest},
    infrastructure::{db, publish_changed_id},
};

/// One second; a hundredth of that in tests, which run on real time (SQLite works on its own thread, so paused
/// time would run out its timeouts).
#[cfg(not(test))]
const SECOND_MS: u64 = 1000;
#[cfg(test)]
const SECOND_MS: u64 = 10;

/// Waits before each retry of a settlement Twitch could not take.
pub(crate) const RETRY_DELAYS: [Duration; 5] = [
    Duration::from_millis(SECOND_MS),
    Duration::from_millis(2 * SECOND_MS),
    Duration::from_millis(4 * SECOND_MS),
    Duration::from_millis(8 * SECOND_MS),
    Duration::from_millis(16 * SECOND_MS),
];

/// How long after the app starts redemptions left waiting by the restart are settled: results reported before it
/// still reach the records through the outbox first.
pub(crate) const RESUME_AFTER: Duration = Duration::from_millis(30 * SECOND_MS);

#[derive(Clone)]
pub(crate) struct Settling {
    pub(crate) pool: SqlitePool,
    pub(crate) bus: Arc<EventBus>,
    pub(crate) settle: Settle,
}

impl Settling {
    /// A new redemption queued `parts` things to play: kept, then settled if its results are in already.
    pub(crate) async fn expect(
        &self,
        twitch_id: &str,
        reward_id: &str,
        parts: u8,
    ) -> Result<(), RepositoryError> {
        if let Some(request) =
            db::expect_settlement(&self.pool, twitch_id, reward_id, parts, Timestamp::now()).await?
        {
            self.send(request);
        }
        Ok(())
    }

    /// A result was kept for `twitch_id`: settled if that was the last one it waited for.
    pub(crate) async fn check(&self, twitch_id: &str) -> Result<(), RepositoryError> {
        if let Some(request) = db::decide(&self.pool, twitch_id, false).await? {
            self.send(request);
        }
        Ok(())
    }

    /// At startup: sends what was decided but not sent, then, after [`RESUME_AFTER`], settles what still waits from
    /// before `launched_at` (a part lost to the restart never played, so those are refunded).
    pub(crate) fn resume(&self, launched_at: Timestamp) {
        let this = self.clone();
        tokio::spawn(async move {
            match db::decided_before(&this.pool, launched_at).await {
                Ok(requests) => requests.into_iter().for_each(|r| this.send(r)),
                Err(e) => tracing::error!(code = %e, "unsent redemption settlements not read"),
            }
            tokio::time::sleep(RESUME_AFTER).await;
            let waiting = match db::waiting_before(&this.pool, launched_at).await {
                Ok(ids) => ids,
                Err(e) => {
                    tracing::error!(code = %e, "waiting redemption settlements not read");
                    return;
                }
            };
            for id in waiting {
                match db::decide(&this.pool, &id, true).await {
                    Ok(Some(request)) => this.send(request),
                    Ok(None) => {}
                    Err(e) => {
                        tracing::error!(code = %e, redemption = %id, "redemption not settled")
                    }
                }
            }
        });
    }

    fn send(&self, request: SettleRequest) {
        let this = self.clone();
        tokio::spawn(async move { this.send_retrying(request).await });
    }

    async fn send_retrying(&self, request: SettleRequest) {
        let id = request.twitch_redemption_id.clone();
        let mut delays = RETRY_DELAYS.iter();
        let failed = loop {
            match (self.settle)(request.clone()).await {
                SettleOutcome::Done => break None,
                SettleOutcome::Refused(code) => break Some(code),
                SettleOutcome::Failed(code) => match delays.next() {
                    Some(delay) => {
                        tracing::warn!(code = %code, redemption = %id, retry_in = ?delay, "redemption not settled yet");
                        tokio::time::sleep(*delay).await;
                    }
                    None => break Some(code),
                },
            }
        };
        if let Some(code) = &failed {
            tracing::warn!(code = %code, redemption = %id, "redemption not settled");
        }
        if let Err(e) = db::finish_settlement(&self.pool, &id, failed.as_deref()).await {
            tracing::error!(code = %e, redemption = %id, "redemption settlement not kept");
            return;
        }
        // A success shows when Twitch's update comes in; a failure only shows here.
        if failed.is_some()
            && let Ok(Some(record)) = db::record_id(&self.pool, &id).await
        {
            publish_changed_id(&self.bus, record);
        }
    }
}
