//! How long an alert shows (thin module: simple rules, no aggregates).

use std::time::Duration;

/// The display seconds a broadcaster can choose.
pub(crate) const SECONDS: [u8; 7] = [3, 5, 6, 9, 12, 15, 20];

pub(crate) const KINDS: [&str; 6] = [
    "follow",
    "subscribe",
    "resubscribe",
    "gift",
    "cheer",
    "raid",
];

/// Resubs and cheers get longer by default: they may carry a message to read.
pub(crate) const DEFAULT_SECONDS: u8 = 6;
pub(crate) const LONG_DEFAULT_SECONDS: u8 = 9;

pub(crate) fn long_by_default(kind: &str) -> bool {
    matches!(kind, "resubscribe" | "cheer")
}

/// How long one alert shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Length {
    pub show: Duration,
    /// Set when `show` is the sound's length: how long to show it instead if the sound cannot play.
    pub fallback: Option<Duration>,
}

impl Length {
    /// How long it keeps its turn in the queue. The overlay cannot report that a sound failed, so the turn also
    /// covers the fallback: the next item never runs into an alert still showing.
    pub fn turn(self) -> Duration {
        self.fallback.map_or(self.show, |f| f.max(self.show))
    }
}

/// `chosen` as saved (`None`: nothing saved; `Some(None)`: as long as the sound). Without a sound of known length,
/// and for a value that is not offered, the default.
pub(crate) fn length(
    chosen: Option<Option<u8>>,
    default: Duration,
    sound: Option<Duration>,
) -> Length {
    let fixed = |show| Length {
        show,
        fallback: None,
    };
    match chosen {
        Some(Some(s)) if SECONDS.contains(&s) => fixed(Duration::from_secs(s.into())),
        Some(None) => sound.map_or_else(
            || fixed(default),
            |show| Length {
                show,
                fallback: Some(default),
            },
        ),
        _ => fixed(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_seconds_the_sounds_length_or_the_default() {
        let secs = Duration::from_secs;
        let (default, sound) = (secs(6), Some(secs(2)));
        assert_eq!(length(None, default, sound).show, default);
        assert_eq!(length(Some(Some(20)), default, sound).show, secs(20));
        // Not offered, as from an edited settings file.
        assert_eq!(length(Some(Some(0)), default, sound).show, default);
        assert_eq!(
            length(Some(None), default, sound),
            Length {
                show: secs(2),
                fallback: Some(default)
            }
        );
        assert_eq!(
            length(Some(None), default, None),
            Length {
                show: default,
                fallback: None
            }
        );
    }
}
