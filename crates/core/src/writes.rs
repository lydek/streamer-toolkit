//! Background record writes: retried when they fail (e.g. the database busy), counted when they still fail.

use std::{
    fmt::Display,
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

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
    mut write: F,
) -> Result<T, E>
where
    E: Display,
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let mut delays = RETRY_DELAYS.iter();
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
}
