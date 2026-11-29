//! Stores Twitch activity one record at a time, in arrival order, and deletes records past the retention on start
//! and once a day.

use std::{
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use tokio::sync::mpsc;
use toolkit_core::{
    events::{Alert, Source},
    settings::{self, RecordRetention},
    writes::{FailedWrites, retrying},
};

use crate::domain::{self, Record};
use toolkit_core::time::Timestamp;

const PURGE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Keeps a retention change and each clean-up batch apart: a batch deletes under the retention saved when it starts,
/// and a change is saved (and answered) only between batches, never while one waits for the database.
static RETENTION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, thiserror::Error)]
#[error("activity.storage_failed: {0}")]
pub(crate) struct RepositoryError(pub(crate) String);

pub(crate) trait ActivityRepository: Send + Sync + 'static {
    /// `false` when a record with that EventSub message ID is already stored.
    fn insert(&self, r: &Record) -> impl Future<Output = Result<bool, RepositoryError>> + Send;
    /// Deletes one batch of the records from before `cutoff`, committed on its own; returns how many, 0 once none are
    /// left.
    fn delete_batch_before(
        &self,
        cutoff: Timestamp,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;
    fn count_before(
        &self,
        cutoff: Timestamp,
    ) -> impl Future<Output = Result<u64, RepositoryError>> + Send;
}

/// Asks the stream module for the session an event arriving now belongs to; the answer comes once every stream
/// change before it is applied.
pub(crate) type SessionAsk = Arc<dyn Fn() -> SessionAnswer + Send + Sync>;
pub(crate) type SessionAnswer = Pin<Box<dyn Future<Output = Option<String>> + Send>>;

pub struct ActivityService {
    tx: mpsc::UnboundedSender<(Alert, SessionAnswer)>,
    ask: SessionAsk,
    failed: FailedWrites,
}

impl ActivityService {
    /// Spawns the worker that stores records in order, and the one that deletes old ones on start and once a
    /// day; needs a Tokio runtime.
    pub(crate) fn start<R: ActivityRepository>(
        repo: R,
        data_dir: PathBuf,
        ask: SessionAsk,
    ) -> Self {
        let repo = Arc::new(repo);
        let (tx, mut rx) = mpsc::unbounded_channel::<(
            Alert,
            Pin<Box<dyn Future<Output = Option<String>> + Send>>,
        )>();
        let (worker, failed) = (repo.clone(), FailedWrites::default());
        let failures = failed.clone();
        tokio::spawn(async move {
            while let Some((alert, session)) = rx.recv().await {
                let record = Record::from_alert(alert, session.await, Timestamp::now());
                // A retry after a write that went through stores nothing: the Twitch message ID keeps one record.
                let _ = retrying("activity.storage_failed", &failures, || {
                    worker.insert(&record)
                })
                .await;
            }
        });
        tokio::spawn(async move {
            loop {
                match retention(&data_dir) {
                    Some(_) => {
                        if let Err(e) = purge(&*repo, &data_dir).await {
                            tracing::error!(error = %e, "old activity records not deleted");
                        }
                    }
                    None => tracing::warn!(
                        code = "activity.retention_unreadable",
                        "settings.json unreadable: old activity records kept this time"
                    ),
                }
                tokio::time::sleep(PURGE_EVERY).await;
            }
        });
        Self { tx, ask, failed }
    }

    /// Records not stored since the app started, even after retries.
    pub fn failed_writes(&self) -> u64 {
        self.failed.count()
    }

    /// Stores a follow, sub, resub, gift, cheer or raid from Twitch, in the session it arrived in; simulated ones are
    /// never stored.
    pub fn receive(&self, alert: Alert, source: Source) {
        if source == Source::Twitch {
            // Asked now, not when stored, so a start that arrived just before counts.
            let _ = self.tx.send((alert, (self.ask)()));
        }
    }
}

/// How many records a change to `next` would delete now.
pub(crate) async fn expired<R: ActivityRepository>(
    repo: &R,
    next: RecordRetention,
) -> Result<u64, RepositoryError> {
    match domain::cutoff(next, Timestamp::now()) {
        Some(cutoff) => repo.count_before(cutoff).await,
        None => Ok(0),
    }
}

/// Saves `next`, then deletes what it no longer keeps (the broadcaster confirmed that): a failed save deletes
/// nothing. Returns how many were deleted.
pub(crate) async fn set_retention<R: ActivityRepository>(
    repo: &R,
    data_dir: &Path,
    next: RecordRetention,
) -> Result<u64, SetError> {
    if !next.valid() {
        return Err(SetError::Invalid);
    }
    {
        let _between_batches = RETENTION.lock().await;
        settings::update(data_dir, |s| s.record_retention = Some(next))
            .map_err(|_| SetError::SaveFailed)?;
    }
    // A delete that stops part way leaves the rest to the next clean-up under the saved retention.
    purge(repo, data_dir).await.map_err(SetError::Storage)
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum SetError {
    #[error("activity.invalid_retention")]
    Invalid,
    #[error("settings.save_failed")]
    SaveFailed,
    #[error(transparent)]
    Storage(RepositoryError),
}

/// The saved retention, the default when never changed; `None` when `settings.json` cannot be read or holds an
/// invalid one, so nothing is ever deleted on a guess.
pub(crate) fn retention(data_dir: &Path) -> Option<RecordRetention> {
    match settings::read(data_dir) {
        Ok(s) => match s.record_retention {
            None => Some(RecordRetention::DEFAULT),
            Some(r) => r.valid().then_some(r),
        },
        Err(_) => None,
    }
}

/// Deletes what the saved retention no longer keeps a batch at a time, so other writes get in between; returns how
/// many. The retention is read again before each batch, so a longer one saved meanwhile keeps what it now covers;
/// nothing more is deleted once it cannot be read.
async fn purge<R: ActivityRepository>(repo: &R, data_dir: &Path) -> Result<u64, RepositoryError> {
    let mut deleted = 0;
    loop {
        let _batch = RETENTION.lock().await;
        let Some(cutoff) = retention(data_dir).and_then(|r| domain::cutoff(r, Timestamp::now()))
        else {
            return Ok(deleted);
        };
        match repo.delete_batch_before(cutoff).await? {
            0 => return Ok(deleted),
            n => deleted += n,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Deletes a full batch every time; the first one stands in for the broadcaster saving `then` meanwhile.
    struct Busy {
        data_dir: PathBuf,
        then: RecordRetention,
        cutoffs: Mutex<Vec<Timestamp>>,
    }

    impl ActivityRepository for Busy {
        async fn insert(&self, _: &Record) -> Result<bool, RepositoryError> {
            unreachable!()
        }
        async fn delete_batch_before(&self, cutoff: Timestamp) -> Result<u64, RepositoryError> {
            let mut cutoffs = self.cutoffs.lock().unwrap();
            if cutoffs.is_empty() {
                settings::update(&self.data_dir, |s| s.record_retention = Some(self.then)).unwrap();
            }
            cutoffs.push(cutoff);
            Ok(if cutoffs.len() < 3 { 5000 } else { 0 })
        }
        async fn count_before(&self, _: Timestamp) -> Result<u64, RepositoryError> {
            unreachable!()
        }
    }

    async fn purged_while_saving(name: &str, then: RecordRetention) -> (u64, Vec<Timestamp>) {
        let dir =
            std::env::temp_dir().join(format!("activity-purge-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        settings::update(&dir, |s| {
            s.record_retention = Some(RecordRetention::Days(30))
        })
        .unwrap();
        let repo = Busy {
            data_dir: dir.clone(),
            then,
            cutoffs: Mutex::default(),
        };
        let deleted = purge(&repo, &dir).await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
        (deleted, repo.cutoffs.into_inner().unwrap())
    }

    #[tokio::test]
    async fn a_longer_retention_saved_during_a_clean_up_keeps_what_it_covers() {
        let (deleted, cutoffs) = purged_while_saving("longer", RecordRetention::Days(90)).await;
        assert_eq!(deleted, 10_000);
        assert!(
            cutoffs[1] < cutoffs[0] - toolkit_core::time::days(59),
            "{cutoffs:?}"
        );
        let (deleted, cutoffs) = purged_while_saving("forever", RecordRetention::Forever).await;
        assert_eq!((deleted, cutoffs.len()), (5000, 1), "forever stops it");
    }

    /// Waits in its first batch, as for the database connection, until `go` is notified.
    struct Waiting {
        go: Arc<tokio::sync::Notify>,
        batches: Mutex<u32>,
    }

    impl ActivityRepository for Waiting {
        async fn insert(&self, _: &Record) -> Result<bool, RepositoryError> {
            unreachable!()
        }
        async fn delete_batch_before(&self, _: Timestamp) -> Result<u64, RepositoryError> {
            let first = {
                let mut batches = self.batches.lock().unwrap();
                *batches += 1;
                *batches == 1
            };
            if first {
                self.go.notified().await;
            }
            Ok(5000)
        }
        async fn count_before(&self, _: Timestamp) -> Result<u64, RepositoryError> {
            unreachable!()
        }
    }

    #[tokio::test]
    async fn a_retention_change_waits_for_the_batch_under_way_and_stops_the_next() {
        let dir = std::env::temp_dir().join(format!("activity-purge-wait-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        settings::update(&dir, |s| {
            s.record_retention = Some(RecordRetention::Days(30))
        })
        .unwrap();
        let go = Arc::new(tokio::sync::Notify::new());
        let repo = Arc::new(Waiting {
            go: go.clone(),
            batches: Mutex::new(0),
        });
        let clean_up = tokio::spawn({
            let (repo, dir) = (repo.clone(), dir.clone());
            async move { purge(&*repo, &dir).await.unwrap() }
        });
        while *repo.batches.lock().unwrap() == 0 {
            tokio::task::yield_now().await;
        }
        let change = tokio::spawn({
            let (repo, dir) = (repo.clone(), dir.clone());
            async move {
                set_retention(&*repo, &dir, RecordRetention::Forever)
                    .await
                    .unwrap()
            }
        });
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert!(
            !change.is_finished(),
            "answered while a batch under the old retention waits"
        );
        assert_eq!(retention(&dir), Some(RecordRetention::Days(30)));
        go.notify_one();
        assert_eq!(clean_up.await.unwrap(), 5000, "the batch under way ends it");
        assert_eq!(change.await.unwrap(), 0);
        assert_eq!(
            *repo.batches.lock().unwrap(),
            1,
            "no batch after forever was saved"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
