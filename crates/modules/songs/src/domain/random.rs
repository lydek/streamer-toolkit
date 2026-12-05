//! 隨機點歌 (docs/modules/songs.md): which song a random pick takes.

use std::collections::HashMap;

use super::Song;
use toolkit_core::time::Timestamp;

const DAY_SECS: i64 = 86_400;
/// Days since a song was last requested that still add weight; a song never requested weighs one day more.
const WEIGHT_DAYS_MAX: u64 = 365;

/// When songs were last requested (any way) and last picked at random, by song ID.
#[derive(Debug, Default)]
pub struct History {
    pub(crate) last_requested: HashMap<String, Timestamp>,
    pub(crate) last_random: HashMap<String, Timestamp>,
}

/// A song from `candidates` not picked at random within `days`; with `favor_old`, the longer since a song was last
/// requested the likelier it is. `roll(n)` gives a number below `n`.
pub(crate) fn pick<'a>(
    candidates: impl IntoIterator<Item = &'a Song>,
    history: &History,
    days: u32,
    favor_old: bool,
    now: Timestamp,
    roll: impl FnOnce(u64) -> u64,
) -> Option<&'a Song> {
    let wait = i64::from(days) * DAY_SECS;
    let weighed: Vec<(&Song, u64)> = candidates
        .into_iter()
        .filter(|s| {
            // No wait means none, even with the clock set back.
            days == 0
                || history
                    .last_random
                    .get(&s.id)
                    .is_none_or(|t| now.duration_since(*t).as_secs() >= wait)
        })
        .map(|s| {
            let w = if favor_old {
                weight(history.last_requested.get(&s.id), now)
            } else {
                1
            };
            (s, w)
        })
        .collect();
    let total: u64 = weighed.iter().map(|(_, w)| w).sum();
    if total == 0 {
        return None;
    }
    let mut at = roll(total);
    for (song, w) in weighed {
        if at < w {
            return Some(song);
        }
        at -= w;
    }
    None
}

/// 1 plus the whole days since `last` (at most [`WEIGHT_DAYS_MAX`]); never requested is the most.
fn weight(last: Option<&Timestamp>, now: Timestamp) -> u64 {
    match last {
        None => WEIGHT_DAYS_MAX + 2,
        Some(t) => {
            let days =
                u64::try_from(now.duration_since(*t).as_secs().max(0) / DAY_SECS).unwrap_or(0);
            1 + days.min(WEIGHT_DAYS_MAX)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> Song {
        Song {
            id: id.into(),
            title: id.into(),
            artist: String::new(),
            category_id: None,
            youtube_url: None,
            last_sung_at: None,
            request_count: 0,
        }
    }

    fn now() -> Timestamp {
        "2026-12-05T12:00:00Z".parse().unwrap()
    }

    fn days_ago(d: i64) -> Timestamp {
        now() - toolkit_core::time::SignedDuration::from_hours(24 * d)
    }

    #[test]
    fn a_song_picked_at_random_waits_its_days() {
        let songs = [song("a"), song("b")];
        let mut history = History::default();
        history.last_random.insert("a".into(), days_ago(3));
        // Only b is left to pick, whatever the roll.
        for roll in [0, 1] {
            assert_eq!(
                pick(&songs, &history, 7, false, now(), |n| roll % n).map(|s| s.id.as_str()),
                Some("b")
            );
        }
        // After the wait, a is back.
        assert_eq!(
            pick(&songs, &history, 3, false, now(), |_| 0).map(|s| s.id.as_str()),
            Some("a")
        );
        history.last_random.insert("b".into(), days_ago(1));
        assert_eq!(
            pick(&songs, &history, 7, false, now(), |_| 0),
            None,
            "all waiting"
        );
        // No wait: still picks, even after a pick "tomorrow" (the clock set back).
        history.last_random.insert("a".into(), days_ago(-1));
        assert!(pick(&songs, &history, 0, false, now(), |_| 0).is_some());
        assert_eq!(
            pick(&[], &History::default(), 7, true, now(), |_| 0),
            None,
            "none open"
        );
    }

    #[test]
    fn songs_not_requested_for_long_are_likelier() {
        let songs = [song("recent"), song("old"), song("never")];
        let mut history = History::default();
        history.last_requested.insert("recent".into(), days_ago(0));
        history.last_requested.insert("old".into(), days_ago(30));
        let mut total = 0;
        {
            let mut picked = |at: u64| {
                pick(&songs, &history, 7, true, now(), |n| {
                    total = n;
                    at
                })
                .map(|s| s.id.clone())
            };
            // Weights 1, 31 and 367, in that order.
            assert_eq!(picked(0).as_deref(), Some("recent"));
            assert_eq!(picked(1).as_deref(), Some("old"));
            assert_eq!(picked(31).as_deref(), Some("old"));
            assert_eq!(picked(32).as_deref(), Some("never"));
            assert_eq!(picked(398).as_deref(), Some("never"));
        }
        assert_eq!(total, 399);
        // Without favouring, each weighs the same.
        let mut n = 0;
        pick(&songs, &history, 7, false, now(), |t| {
            n = t;
            0
        });
        assert_eq!(n, 3);
    }
}
