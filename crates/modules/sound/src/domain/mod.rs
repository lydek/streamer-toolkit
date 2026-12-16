//! What a sound file may be, and what a combo may hold (thin module: simple checks, no aggregates).

use std::time::Duration;

pub(crate) mod combo;

pub(crate) use toolkit_core::audio::{Format, clean_label};

/// Largest sound file accepted.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;

/// A volume in percent.
pub(crate) fn valid_volume(volume: u8) -> bool {
    volume <= 100
}

/// A slot set to play nothing, rather than its default.
pub(crate) const SILENT: &str = "silent";
/// The built-in alert sound's volume until the broadcaster sets one for the event.
pub(crate) const BUILT_IN_VOLUME: u8 = 60;
/// How long the built-in alert sound lasts: `apps/web/src/overlay/alerts/chime.wav`, made by
/// `scripts/generate-chime.mjs`.
pub(crate) const BUILT_IN_LENGTH: Duration = Duration::from_millis(1200);
pub(crate) const ALERT_KINDS: [&str; 6] = [
    "follow",
    "subscribe",
    "resubscribe",
    "gift",
    "cheer",
    "raid",
];

/// What a slot plays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cue {
    /// The overlay's own built-in sound at a volume (0–100).
    BuiltIn {
        volume: u8,
    },
    Silent,
    /// A library sound at its volume (0–100).
    File {
        id: String,
        volume: u8,
    },
    /// A combo (library entry `id`) as the timeline it plays: each member that is still there, started `at_ms`
    /// after the cue begins. Empty `points` means every member is gone, so it plays as a missing file.
    Timeline {
        id: String,
        points: Vec<CuePoint>,
        /// Where the last sound ends; zero when `points` is empty.
        length: Duration,
    },
}

/// One sound start of a [`Cue::Timeline`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CuePoint {
    /// The member's library ID.
    pub id: String,
    pub at_ms: u64,
    /// 0–100: the step's volume times the combo's, and the master volume once applied.
    pub volume: u8,
}

/// A volume (0–100) with the master volume (0–100) applied on top.
pub(crate) fn scaled(volume: u8, master: u8) -> u8 {
    (u16::from(volume.min(100)) * u16::from(master.min(100)) / 100) as u8
}

impl Cue {
    /// This cue with the master volume (0–100) applied on top of its own.
    pub(crate) fn at(self, master: u8) -> Self {
        let scale = |volume| scaled(volume, master);
        match self {
            Self::BuiltIn { volume } => Self::BuiltIn {
                volume: scale(volume),
            },
            Self::Silent => Self::Silent,
            Self::File { id, volume } => Self::File {
                id,
                volume: scale(volume),
            },
            Self::Timeline { id, points, length } => Self::Timeline {
                id,
                points: points
                    .into_iter()
                    .map(|p| CuePoint {
                        volume: scale(p.volume),
                        ..p
                    })
                    .collect(),
                length,
            },
        }
    }
}

/// Whether `slot` plays the built-in sound by default, so it has a volume of its own for it.
pub(crate) fn has_built_in(slot: &str) -> bool {
    matches!(default_cue(slot), Cue::BuiltIn { .. })
}

/// Whether `slot` names a place a sound can be chosen for: `alert.<kind>`, `checkin`, `checkin.full` or
/// `reward.<Twitch reward ID>`.
pub(crate) fn valid_slot(slot: &str) -> bool {
    match slot.split_once('.') {
        Some(("alert", kind)) => ALERT_KINDS.contains(&kind),
        Some(("checkin", "full")) => true,
        // Twitch reward IDs are UUIDs; anything close enough is kept, nothing that could be markup or a path.
        Some(("reward", id)) => {
            (1..=64).contains(&id.len())
                && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        }
        Some(_) => false,
        None => slot == "checkin",
    }
}

/// What a slot plays with nothing chosen: alerts keep their built-in sound, everything else is silent.
pub(crate) fn default_cue(slot: &str) -> Cue {
    match slot.starts_with("alert.") {
        true => Cue::BuiltIn {
            volume: BUILT_IN_VOLUME,
        },
        false => Cue::Silent,
    }
}

/// Only reward slots take several sounds (one picked each time); alerts and check-ins keep one.
pub(crate) fn takes_several(slot: &str) -> bool {
    slot.starts_with("reward.")
}

/// The most sounds one slot picks from.
pub(crate) const SEVERAL_MAX: usize = 20;

/// One of `ids` by `roll`, never `last` while there is another to pick; `None` when `ids` is empty.
pub(crate) fn pick<'a>(ids: &[&'a str], last: Option<&str>, roll: u64) -> Option<&'a str> {
    let choices: Vec<&str> = match ids
        .iter()
        .filter(|id| Some(**id) != last)
        .copied()
        .collect::<Vec<_>>()
    {
        others if others.is_empty() => ids.to_vec(),
        others => others,
    };
    (!choices.is_empty()).then(|| choices[(roll % choices.len() as u64) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_never_repeats_the_last_one_while_there_is_another() {
        let ids = ["a", "b", "c"];
        for roll in 0..30 {
            assert_ne!(pick(&ids, Some("b"), roll), Some("b"));
        }
        // Every one comes up across rolls.
        let seen: std::collections::HashSet<_> =
            (0..30).filter_map(|r| pick(&ids, None, r)).collect();
        assert_eq!(seen.len(), 3);
        // One sound: that one, even if it was the last.
        assert_eq!(pick(&["a"], Some("a"), 7), Some("a"));
        assert_eq!(pick(&[], None, 7), None);
        assert!(
            takes_several("reward.r1")
                && !takes_several("alert.follow")
                && !takes_several("checkin")
        );
    }

    #[test]
    fn slots_and_their_defaults() {
        for slot in [
            "alert.follow",
            "alert.raid",
            "checkin",
            "checkin.full",
            "reward.92af127c-7326-4483-a52b-b0da0be61c01",
        ] {
            assert!(valid_slot(slot), "{slot}");
        }
        for slot in [
            "alert",
            "alert.",
            "alert.host",
            "checkin.",
            "checkin.half",
            "reward.",
            "reward.<b>",
            "reward.a/b",
            &format!("reward.{}", "a".repeat(65)),
            "x",
            "",
        ] {
            assert!(!valid_slot(slot), "{slot}");
        }
        assert_eq!(default_cue("alert.cheer"), Cue::BuiltIn { volume: 60 });
        assert_eq!(default_cue("checkin.full"), Cue::Silent);
        assert_eq!(default_cue("reward.r1"), Cue::Silent);
    }

    #[test]
    fn volume_is_a_percentage() {
        assert!(valid_volume(0) && valid_volume(100));
        assert!(!valid_volume(101));
    }

    #[test]
    fn the_master_volume_scales_every_point_of_a_timeline() {
        let point = |at_ms, volume| CuePoint {
            id: "a".into(),
            at_ms,
            volume,
        };
        let timeline = |volume| Cue::Timeline {
            id: "c".into(),
            points: vec![point(0, volume), point(75, volume)],
            length: Duration::from_millis(1000),
        };
        assert_eq!(timeline(80).at(50), timeline(40));
        assert_eq!(timeline(90).at(100), timeline(90));
    }

    #[test]
    fn the_master_volume_scales_every_cue() {
        let file = |volume| Cue::File {
            id: "a".into(),
            volume,
        };
        assert_eq!(file(80).at(50), file(40));
        assert_eq!(file(80).at(100), file(80));
        assert_eq!(
            Cue::BuiltIn { volume: 100 }.at(0),
            Cue::BuiltIn { volume: 0 }
        );
        assert_eq!(Cue::Silent.at(50), Cue::Silent);
        // An edited settings file cannot push past 100%.
        assert_eq!(file(200).at(200), file(100));
    }
}
