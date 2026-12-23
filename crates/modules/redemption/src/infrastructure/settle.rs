//! Settles redemptions on Twitch by what they played: fulfilled when every part played, refunded when one did not.
//! Both triggers (the redemption stored, a result kept) try the same decision; the first to see every result wins
//! it, so each redemption is sent once.

use std::{sync::Arc, time::Duration};

use sqlx::SqlitePool;
use toolkit_core::{
    bus::EventBus,
    events::RedemptionStatus,
    modules::{self, Modules},
    time::Timestamp,
};

use crate::{
    application::{RepositoryError, Settle, SettleOutcome, SettleRequest},
    domain::Status,
    infrastructure::{db, publish_changed_id},
};

/// One second; a hundredth of that in tests, which run on real time (SQLite works on its own thread, so paused
/// time would run out its timeouts).
#[cfg(not(test))]
const SECOND_MS: u64 = 1000;
#[cfg(test)]
const SECOND_MS: u64 = 10;

/// Waits before each retry of a settlement Twitch could not take.
pub(crate) const RETRY_DELAYS: [Duration; 5] = toolkit_core::twitch::settle_retry_delays(SECOND_MS);

/// How long after the app starts redemptions left waiting by the restart are settled: results reported before it
/// still reach the records through the outbox first. In tests, long enough to write a result within it.
pub(crate) const RESUME_AFTER: Duration =
    Duration::from_millis(if cfg!(test) { 100 } else { 30 } * SECOND_MS);

/// How a redemption Twitch no longer holds open ended; `None` when it does not say.
pub(crate) fn ended(status: RedemptionStatus) -> Option<Status> {
    match status {
        RedemptionStatus::Fulfilled => Some(Status::Fulfilled),
        RedemptionStatus::Canceled => Some(Status::Canceled),
        RedemptionStatus::Unfulfilled | RedemptionStatus::Unknown => None,
    }
}

#[derive(Clone)]
pub(crate) struct Settling {
    pub(crate) pool: SqlitePool,
    pub(crate) bus: Arc<EventBus>,
    pub(crate) settle: Settle,
}

impl Settling {
    /// A result was kept for `twitch_id`: settled if that was the last one it waited for.
    pub(crate) async fn check(&self, twitch_id: &str) -> Result<(), RepositoryError> {
        if let Some(request) = db::decide(&self.pool, twitch_id, false).await? {
            self.send(request);
        }
        Ok(())
    }

    /// At startup: sends what was decided but not sent, then, after [`RESUME_AFTER`], settles what still waits from
    /// before `launched_at` (a part lost to the restart never played, so those are refunded). While the module is
    /// off, its results are held back in the outbox, so nothing is judged until it has been on that long.
    pub(crate) fn resume(&self, launched_at: Timestamp, modules: Arc<Modules>) {
        let this = self.clone();
        tokio::spawn(async move {
            match db::decided_before(&this.pool, launched_at).await {
                Ok(requests) => requests.into_iter().for_each(|r| this.send(r)),
                Err(e) => tracing::error!(code = %e, "unsent redemption settlements not read"),
            }
            let mut switches = modules.changes();
            // Switched off while waiting: results may have been held back again, so the wait starts over.
            'wait: loop {
                while !modules.is_enabled(modules::REDEMPTION) {
                    if switches.changed().await.is_err() {
                        return;
                    }
                }
                let on_long_enough = tokio::time::sleep(RESUME_AFTER);
                tokio::pin!(on_long_enough);
                loop {
                    tokio::select! {
                        () = &mut on_long_enough => break,
                        changed = switches.changed() => match changed {
                            Err(_) => return,
                            Ok(()) if !modules.is_enabled(modules::REDEMPTION) => continue 'wait,
                            // Another module's switch.
                            Ok(()) => {}
                        }
                    }
                }
                let waiting = match db::waiting_before(&this.pool, launched_at).await {
                    Ok(ids) => ids,
                    Err(e) => {
                        tracing::error!(code = %e, "waiting redemption settlements not read");
                        return;
                    }
                };
                for id in waiting {
                    if !modules.is_enabled(modules::REDEMPTION) {
                        continue 'wait;
                    }
                    match db::decide(&this.pool, &id, true).await {
                        Ok(Some(request)) => this.send(request),
                        Ok(None) => {}
                        Err(e) => {
                            tracing::error!(code = %e, redemption = %id, "redemption not settled")
                        }
                    }
                }
                return;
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
        let mut ended = None;
        let failed = loop {
            match (self.settle)(request.clone()).await {
                SettleOutcome::Done => break None,
                SettleOutcome::Elsewhere(status) => {
                    ended = Some(status);
                    break None;
                }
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
        // Settled on Twitch already: no update is coming, so the record takes Twitch's answer with the settlement.
        let status = ended.and_then(self::ended);
        match db::finish_settlement(&self.pool, &id, failed.as_deref(), status).await {
            Ok(Some(record)) => publish_changed_id(&self.bus, record),
            Ok(None) => {}
            Err(e) => {
                tracing::error!(code = %e, redemption = %id, "redemption settlement not kept");
                return;
            }
        }
        // A success shows when Twitch's update comes in; a failure only shows here.
        if failed.is_some()
            && let Ok(Some(record)) = db::record_id(&self.pool, &id).await
        {
            publish_changed_id(&self.bus, record);
        }
    }
}
