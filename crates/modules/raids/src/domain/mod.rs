//! How long a raid keeps its target out of the live list.

use toolkit_core::time::{SignedDuration, Timestamp};

/// The longest exclusion the broadcaster can set.
pub const EXCLUDE_DAYS_MAX: u16 = 90;

/// How far back a cancel looks for its raid: a raid can only be canceled during Twitch's countdown of about 90 seconds.
pub const COUNTDOWN: SignedDuration = SignedDuration::from_secs(120);

/// Raids started at or after this leave their target out; `None` for 0 days (nothing is left out).
pub(crate) fn cutoff(now: Timestamp, days: u16) -> Option<Timestamp> {
    (days > 0).then(|| now - SignedDuration::from_hours(24 * i64::from(days.min(EXCLUDE_DAYS_MAX))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_reach_back_from_now_and_zero_leaves_nothing_out() {
        let now: Timestamp = "2026-11-30T12:00:00Z".parse().unwrap();
        assert_eq!(cutoff(now, 0), None);
        assert_eq!(
            cutoff(now, 7),
            Some("2026-11-23T12:00:00Z".parse().unwrap())
        );
        assert_eq!(cutoff(now, 1000), cutoff(now, EXCLUDE_DAYS_MAX));
    }
}
