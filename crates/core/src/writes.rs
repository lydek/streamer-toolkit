//! Background record writes: retried when they fail (e.g. the database busy), counted when they still fail, and
//! queued where a backlog shows in the log.

use std::{
    fmt::Display,
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use tokio::sync::mpsc;

/// Waits before each retry of a failed write; the caller's queue waits too, so order holds.
pub const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// How many writes were not stored since the app started, even after retries; clones share the count.
#[derive(Debug, Clone, Default)]
pub struct FailedWrites(Arc<AtomicU64>);

impl FailedWrites {
    pub fn count(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

/// Runs `write`, and again after each of [`RETRY_DELAYS`] while it fails. A write still failing after the last retry
/// is logged with `code` and counted in `failed`, and its error returned. Only safe for a write that cannot apply
/// twice, or where applying twice after a failure reported past its commit is acceptable.
pub async fn retrying<T, E, F, Fut>(
    code: &'static str,
    failed: &FailedWrites,
    write: F,
) -> Result<T, E>
where
    E: Display,
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    retrying_after(&RETRY_DELAYS, code, failed, write).await
}

/// [`retrying`] with its own waits, for tests that run on real time.
pub async fn retrying_after<T, E, F, Fut>(
    delays: &[Duration],
    code: &'static str,
    failed: &FailedWrites,
    mut write: F,
) -> Result<T, E>
where
    E: Display,
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let mut delays = delays.iter();
    loop {
        match write().await {
            Err(e) => {
                let Some(delay) = delays.next() else {
                    failed.0.fetch_add(1, Ordering::Relaxed);
                    tracing::error!(code, error = %e, "record not stored, even after retries");
                    return Err(e);
                };
                tracing::warn!(code, error = %e, retry_in = ?delay, "retrying");
                tokio::time::sleep(*delay).await;
            }
            done => return done,
        }
    }
}

/// More than this many items waiting in one queue is logged as a warning.
pub const BACKLOG_WARN: usize = 100;

/// An unbounded queue for background work named `name` in the log: a warning once more than [`BACKLOG_WARN`] items
/// wait, and a note once it is empty again. It never drops anything.
pub fn queue<T>(name: &'static str) -> (QueueSender<T>, QueueReceiver<T>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let backlog = Arc::new(Backlog {
        name,
        waiting: AtomicUsize::new(0),
        warned: AtomicBool::new(false),
    });
    (
        QueueSender {
            tx,
            backlog: backlog.clone(),
        },
        QueueReceiver { rx, backlog },
    )
}

pub struct QueueSender<T> {
    tx: mpsc::UnboundedSender<T>,
    backlog: Arc<Backlog>,
}

impl<T> QueueSender<T> {
    /// Fails only once the receiver is gone, handing the item back.
    pub fn send(&self, item: T) -> Result<(), mpsc::error::SendError<T>> {
        self.backlog.added();
        self.tx.send(item).inspect_err(|_| {
            self.backlog.taken();
        })
    }
}

pub struct QueueReceiver<T> {
    rx: mpsc::UnboundedReceiver<T>,
    backlog: Arc<Backlog>,
}

impl<T> QueueReceiver<T> {
    /// The next item, `None` once every sender is gone; cancel safe, like the channel's.
    pub async fn recv(&mut self) -> Option<T> {
        let item = self.rx.recv().await;
        if item.is_some() {
            self.backlog.taken();
        }
        item
    }

    pub fn is_empty(&self) -> bool {
        self.rx.is_empty()
    }
}

struct Backlog {
    name: &'static str,
    waiting: AtomicUsize,
    /// Warned about this backlog and not yet emptied.
    warned: AtomicBool,
}

impl Backlog {
    /// Counts one more waiting item; `true` when that started a backlog (and warned).
    fn added(&self) -> bool {
        let waiting = self.waiting.fetch_add(1, Ordering::Relaxed) + 1;
        let started = waiting > BACKLOG_WARN && !self.warned.swap(true, Ordering::Relaxed);
        if started {
            tracing::warn!(
                queue = self.name,
                waiting,
                "background writes are backing up"
            );
        }
        started
    }

    /// Counts one item taken; `true` when that emptied a backlog warned about (and noted it).
    fn taken(&self) -> bool {
        let waiting = self.waiting.fetch_sub(1, Ordering::Relaxed) - 1;
        let ended = waiting == 0 && self.warned.swap(false, Ordering::Relaxed);
        if ended {
            tracing::info!(queue = self.name, "background writes caught up");
        }
        ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    async fn run(failures: u32) -> (Result<u32, String>, u32, u64) {
        let failed = FailedWrites::default();
        let tries = Cell::new(0);
        let result = retrying("test.storage_failed", &failed, || {
            tries.set(tries.get() + 1);
            let n = tries.get();
            async move {
                if n <= failures {
                    Err("database is locked".to_owned())
                } else {
                    Ok(n)
                }
            }
        })
        .await;
        (result, tries.get(), failed.count())
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_write_is_retried_until_it_goes_through() {
        assert_eq!(run(0).await, (Ok(1), 1, 0));
        assert_eq!(run(3).await, (Ok(4), 4, 0));
    }

    #[tokio::test(start_paused = true)]
    async fn a_write_still_failing_after_the_retries_is_counted() {
        let tries = 1 + RETRY_DELAYS.len() as u32;
        assert_eq!(
            run(u32::MAX).await,
            (Err("database is locked".to_owned()), tries, 1)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_retries_wait_one_two_then_four_seconds() {
        let started = tokio::time::Instant::now();
        run(u32::MAX).await.0.unwrap_err();
        assert_eq!(started.elapsed(), Duration::from_secs(7));
    }

    #[test]
    fn a_backlog_is_reported_once_when_it_starts_and_once_when_it_empties() {
        let backlog = Backlog {
            name: "test",
            waiting: AtomicUsize::new(0),
            warned: AtomicBool::new(false),
        };
        let started: Vec<bool> = (0..BACKLOG_WARN + 3).map(|_| backlog.added()).collect();
        assert_eq!(started.iter().filter(|s| **s).count(), 1);
        assert!(started[BACKLOG_WARN], "past the limit");
        let ended: Vec<bool> = (0..BACKLOG_WARN + 3).map(|_| backlog.taken()).collect();
        assert_eq!(ended.iter().filter(|e| **e).count(), 1);
        assert!(ended[BACKLOG_WARN + 2], "only once empty");
        // Short of the limit: nothing to report.
        assert!(!backlog.added() && !backlog.taken());
    }

    #[tokio::test]
    async fn a_queue_hands_over_everything_in_order() {
        let (tx, mut rx) = queue("test");
        for i in 0..BACKLOG_WARN * 2 {
            tx.send(i).unwrap();
        }
        assert_eq!(rx.backlog.waiting.load(Ordering::Relaxed), BACKLOG_WARN * 2);
        for i in 0..BACKLOG_WARN * 2 {
            assert_eq!(rx.recv().await, Some(i));
        }
        assert!(rx.is_empty() && !rx.backlog.warned.load(Ordering::Relaxed));
        drop(tx);
        assert_eq!(rx.recv().await, None);
    }
}
