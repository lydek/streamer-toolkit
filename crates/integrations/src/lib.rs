//! Adapters for external platforms (Twitch, OBS, VTuber Plus). Business modules never depend on these SDK details.

use std::time::Duration;

pub mod obs;
pub mod releases;
pub mod secrets;
pub mod singing_booth;
pub mod tls;
pub mod twitch;
pub mod vtuber_plus;

const MAX_BACKOFF_SECS: u64 = 60;

/// Reconnect delay after `failures` (at least 1) failures in a row: 1 s, doubling, at most 60 s.
pub(crate) fn backoff(failures: u32) -> Duration {
    Duration::from_secs((1u64 << failures.saturating_sub(1).min(6)).min(MAX_BACKOFF_SECS))
}

/// How long a connection must stay up before the next failure starts the backoff over at 1 s.
const STABLE_AFTER: Duration = Duration::from_secs(30);

/// Reconnect backoff that starts over only after a stable connection, so a server that drops every connection
/// right after it opens still gets ever longer waits.
#[derive(Default)]
pub(crate) struct Backoff {
    failures: u32,
    up_since: Option<tokio::time::Instant>,
}

impl Backoff {
    /// The connection is up and working.
    pub(crate) fn up(&mut self) {
        self.up_since = Some(tokio::time::Instant::now());
    }

    /// The connection ended or never came up: how long to wait before the next attempt.
    pub(crate) fn ended(&mut self) -> Duration {
        if self
            .up_since
            .take()
            .is_some_and(|at| at.elapsed() >= STABLE_AFTER)
        {
            self.failures = 0;
        }
        self.failures += 1;
        backoff(self.failures)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn backoff_doubles_up_to_a_minute() {
        let secs: Vec<u64> = (1..=9).map(|n| super::backoff(n).as_secs()).collect();
        assert_eq!(secs, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
    }

    #[tokio::test(start_paused = true)]
    async fn backoff_starts_over_only_after_a_stable_connection() {
        let mut backoff = super::Backoff::default();
        assert_eq!(backoff.ended().as_secs(), 1);
        // Up, then dropped within seconds: the wait keeps growing.
        backoff.up();
        tokio::time::advance(std::time::Duration::from_secs(5)).await;
        assert_eq!(backoff.ended().as_secs(), 2);
        backoff.up();
        assert_eq!(backoff.ended().as_secs(), 4);
        // Up long enough: back to the shortest wait.
        backoff.up();
        tokio::time::advance(super::STABLE_AFTER).await;
        assert_eq!(backoff.ended().as_secs(), 1);
    }
}
