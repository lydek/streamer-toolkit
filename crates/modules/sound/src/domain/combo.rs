//! Sound combos: the limits and the time model. A combo is a list of steps over library sounds that plays as a
//! timeline: the cursor starts at 0, a sound step starts its sound at the cursor without waiting for it to end (so
//! sounds overlap), and a wait moves the cursor on.

use std::time::Duration;

use toolkit_core::settings::ComboStep;

pub(crate) const MAX_STEPS: usize = 20;
/// Sound starts after the repeats are expanded.
pub(crate) const MAX_POINTS: usize = 100;
/// From the start to the end of the last sound.
pub(crate) const MAX_LENGTH: Duration = Duration::from_secs(60);
pub(crate) const MAX_REPEAT: u8 = 20;
pub(crate) const MAX_GAP_MS: u16 = 5000;
pub(crate) const MAX_WAIT_MS: u16 = 10_000;
/// A member whose length has not been measured counts as this long.
pub(crate) const UNMEASURED: Duration = Duration::from_secs(5);

/// Why a combo is refused. Each is a `sound.<code>` error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComboProblem {
    /// More than 20 steps.
    TooManySteps,
    /// No play-sound step: an empty or wait-only combo plays nothing.
    NoSound,
    /// A volume over 100, a repeat outside 1–20, a gap over 5000 ms or a wait over 10000 ms.
    InvalidStep,
    /// More than 100 sound starts once repeats are expanded.
    TooManyPoints,
    /// Longer than 60 seconds.
    TooLong,
    /// A step plays a combo; combos hold files only.
    Nested,
    /// A step plays a sound that is not in the library.
    UnknownSound,
}

impl ComboProblem {
    pub fn code(self) -> &'static str {
        match self {
            Self::TooManySteps => "sound.combo_too_many_steps",
            Self::NoSound => "sound.combo_no_sound",
            Self::InvalidStep => "sound.combo_invalid_step",
            Self::TooManyPoints => "sound.combo_too_many_points",
            Self::TooLong => "sound.combo_too_long",
            Self::Nested => "sound.combo_nested",
            Self::UnknownSound => "sound.combo_unknown_sound",
        }
    }
}

/// One sound start of a combo, before the combo's and the master volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point<'a> {
    pub sound_id: &'a str,
    pub at_ms: u64,
    /// The step's volume, 0–100.
    pub volume: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timeline<'a> {
    pub points: Vec<Point<'a>>,
    /// Where the last sound ends (a trailing wait does not count).
    pub length: Duration,
}

/// Where each sound starts and how long the whole combo lasts. `length_of` is a member's length, `None` when not
/// measured; it then counts as 5 seconds.
pub fn expand<'a>(
    steps: &'a [ComboStep],
    length_of: impl Fn(&str) -> Option<Duration>,
) -> Timeline<'a> {
    let mut cursor = 0u64;
    let mut end = 0u64;
    let mut points = Vec::new();
    for step in steps {
        match step {
            ComboStep::Wait { ms } => cursor += u64::from(*ms),
            ComboStep::Sound {
                sound_id,
                volume,
                repeat,
                gap_ms,
            } => {
                let length = length_of(sound_id).unwrap_or(UNMEASURED).as_millis() as u64;
                for i in 0..u64::from(*repeat) {
                    let at_ms = cursor + i * u64::from(*gap_ms);
                    end = end.max(at_ms + length);
                    points.push(Point {
                        sound_id,
                        at_ms,
                        volume: *volume,
                    });
                }
                cursor += u64::from(repeat.saturating_sub(1)) * u64::from(*gap_ms);
            }
        }
    }
    Timeline {
        points,
        length: Duration::from_millis(end),
    }
}

/// The limits that do not need the library: step count, each step's ranges, one sound step at least, and the
/// number of sound starts.
pub fn check_shape(steps: &[ComboStep]) -> Result<(), ComboProblem> {
    if steps.len() > MAX_STEPS {
        return Err(ComboProblem::TooManySteps);
    }
    let in_range = |step: &ComboStep| match step {
        ComboStep::Sound {
            volume,
            repeat,
            gap_ms,
            ..
        } => *volume <= 100 && (1..=MAX_REPEAT).contains(repeat) && *gap_ms <= MAX_GAP_MS,
        ComboStep::Wait { ms } => *ms <= MAX_WAIT_MS,
    };
    if !steps.iter().all(in_range) {
        return Err(ComboProblem::InvalidStep);
    }
    if !steps.iter().any(|s| matches!(s, ComboStep::Sound { .. })) {
        return Err(ComboProblem::NoSound);
    }
    let points: usize = steps
        .iter()
        .map(|s| match s {
            ComboStep::Sound { repeat, .. } => usize::from(*repeat),
            ComboStep::Wait { .. } => 0,
        })
        .sum();
    if points > MAX_POINTS {
        return Err(ComboProblem::TooManyPoints);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(id: &str, repeat: u8, gap_ms: u16) -> ComboStep {
        ComboStep::Sound {
            sound_id: id.into(),
            volume: 100,
            repeat,
            gap_ms,
        }
    }

    fn wait(ms: u16) -> ComboStep {
        ComboStep::Wait { ms }
    }

    const SECOND: fn(&str) -> Option<Duration> = |_| Some(Duration::from_secs(1));

    #[test]
    fn a_repeat_starts_each_pass_a_gap_after_the_last_start_and_the_passes_overlap() {
        let steps = [sound("a", 5, 75)];
        let t = expand(&steps, SECOND);
        let at: Vec<u64> = t.points.iter().map(|p| p.at_ms).collect();
        assert_eq!(at, [0, 75, 150, 225, 300]);
        // Where the last one ends, not the sum of the passes.
        assert_eq!(t.length, Duration::from_millis(1300));
    }

    #[test]
    fn a_wait_moves_the_cursor_and_the_sounds_do_not_block() {
        // The second sound starts while the first still plays; the wait puts the third after both.
        let steps = [
            sound("a", 1, 0),
            sound("b", 2, 400),
            wait(500),
            sound("c", 1, 0),
        ];
        let t = expand(&steps, |id| {
            Some(Duration::from_millis(if id == "a" { 3000 } else { 1000 }))
        });
        let at: Vec<(&str, u64)> = t.points.iter().map(|p| (p.sound_id, p.at_ms)).collect();
        assert_eq!(at, [("a", 0), ("b", 0), ("b", 400), ("c", 900)]);
        // `a` outlasts every later sound.
        assert_eq!(t.length, Duration::from_millis(3000));
    }

    #[test]
    fn a_trailing_wait_and_an_unmeasured_member_count_as_the_rules_say() {
        let steps = [sound("a", 1, 0), wait(9000)];
        assert_eq!(expand(&steps, SECOND).length, Duration::from_secs(1));
        assert_eq!(expand(&steps, |_| None).length, UNMEASURED);
    }

    #[test]
    fn the_shape_limits() {
        assert_eq!(check_shape(&[sound("a", 1, 100)]), Ok(()));
        assert_eq!(check_shape(&[]), Err(ComboProblem::NoSound));
        assert_eq!(check_shape(&[wait(100)]), Err(ComboProblem::NoSound));
        let twenty = vec![sound("a", 1, 100); 20];
        assert_eq!(check_shape(&twenty), Ok(()));
        let twenty_one = vec![sound("a", 1, 100); 21];
        assert_eq!(check_shape(&twenty_one), Err(ComboProblem::TooManySteps));
        // 5 steps × 20 repeats is exactly 100 starts; one more is refused.
        let hundred = vec![sound("a", 20, 0); 5];
        assert_eq!(check_shape(&hundred), Ok(()));
        let more = [hundred.clone(), vec![sound("a", 1, 0)]].concat();
        assert_eq!(check_shape(&more), Err(ComboProblem::TooManyPoints));
        for bad in [
            sound("a", 0, 100),
            sound("a", 21, 100),
            sound("a", 2, 5001),
            ComboStep::Sound {
                sound_id: "a".into(),
                volume: 101,
                repeat: 1,
                gap_ms: 0,
            },
            wait(10_001),
        ] {
            assert_eq!(
                check_shape(&[sound("a", 1, 0), bad]),
                Err(ComboProblem::InvalidStep)
            );
        }
        assert_eq!(check_shape(&[sound("a", 20, 5000), wait(10_000)]), Ok(()));
    }
}
