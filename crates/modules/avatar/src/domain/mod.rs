//! Interactions: a name and 1 to 5 steps, each turned into VTuber Plus commands. Thin module: the steps are stored
//! as they are written, so they derive their JSON form here.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use toolkit_core::events::{AlertKind, ChannelPointsRedemption, RedemptionChange};
use utoipa::ToSchema;

pub(crate) const MAX_NAME: usize = 40;
const MAX_STEPS: usize = 5;
const MAX_COUNT: u32 = 50;
const MAX_SECONDS: u32 = 30;
/// Throws per second of a "for N seconds" throw: one command carries the count.
const MAX_THROWS_PER_SECOND: u32 = 20;
/// Drops or food per second: one command each, at least `BETWEEN_SENDS` apart, so 1 s fits 5.
const MAX_SENDS_PER_SECOND: u32 = 5;
/// Seconds times per second, over one "for N seconds" step.
const MAX_TOTAL: u32 = 300;
const MAX_DAMAGE: i32 = 100;
/// The highest item number that can be typed in, for items a later VTuber Plus adds.
const MAX_ITEM: i32 = 99;
/// Item number for "each one random".
const RANDOM: i32 = -1;
/// Built-in items VTuber Plus numbers from 0 (the Steam build of 2026-12-10).
const DROP_ITEMS: i32 = 4;
const FOOD_ITEMS: i32 = 5;
/// Between the sends of one "N at once" drop or food, or of one second's: VTuber Plus takes only one per command.
const BETWEEN_SENDS: Duration = Duration::from_millis(200);
/// "For N seconds" sends its per-second count within every second.
const EVERY_SECOND: Duration = Duration::from_secs(1);
/// `VTP_HeadPat` takes a speed; 1 is its normal one (not live-tested yet).
const HEAD_PAT_SPEED: u32 = 1;
/// A Twitch reward ID, in characters.
const MAX_REWARD_ID: usize = toolkit_core::twitch::MAX_REWARD_ID_LEN;
/// Twitch's longest reward title, in characters.
const MAX_REWARD_TITLE: usize = 45;
/// The 7 events and one reward.
const MAX_TRIGGERS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interaction {
    pub id: String,
    pub name: String,
    pub steps: Vec<Step>,
    pub triggers: Vec<Trigger>,
}

/// What starts an interaction by itself. Only shows something: nothing is recorded, so simulated events may start it
/// too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = AvatarTrigger)]
pub enum Trigger {
    /// A viewer's check-in recorded (not a repeat one the same day).
    Checkin,
    /// A viewer's song request entering the queue; one waiting for review, once approved.
    SongRequest,
    Follow,
    /// A sub, a resub, or a gift of subs (once per gift, however many).
    Subscribe,
    Cheer,
    Raid,
    /// VTuber Plus's health falling from above 0 to 0.
    HealthZero,
    /// A channel points reward redeemed. `title` is Twitch's at the time it was picked, shown while the rewards
    /// cannot be read; only `reward_id` is matched.
    Reward {
        reward_id: String,
        title: String,
    },
}

impl Trigger {
    /// Whether this trigger starts on `event` (one the Host reports).
    pub fn matches(&self, event: &Trigger) -> bool {
        match (self, event) {
            (Self::Reward { reward_id: a, .. }, Self::Reward { reward_id: b, .. }) => a == b,
            (a, b) => a == b,
        }
    }

    /// The trigger a Twitch alert is, if any. Twitch also sends a sub per gifted one, left out like the alerts do,
    /// so a gift starts it once.
    pub fn of_alert(kind: &AlertKind) -> Option<Self> {
        match kind {
            AlertKind::Follow => Some(Self::Follow),
            AlertKind::Subscribe { gifted: true, .. } => None,
            AlertKind::Subscribe { .. }
            | AlertKind::Resubscribe { .. }
            | AlertKind::Gift { .. } => Some(Self::Subscribe),
            AlertKind::Cheer { .. } => Some(Self::Cheer),
            AlertKind::Raid { .. } => Some(Self::Raid),
        }
    }

    /// The trigger a redemption is: a new one only. Fulfilling or refunding it later arrives as an update.
    pub fn of_redemption(r: &ChannelPointsRedemption) -> Option<Self> {
        (r.change == RedemptionChange::Added).then(|| Self::Reward {
            reward_id: r.reward_id.clone(),
            title: r.reward_title.clone(),
        })
    }
}

/// One thing the avatar does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schema(as = AvatarStep)]
pub enum Step {
    Throw(Items),
    Drop(Items),
    Food(Items),
    /// An effect VTuber Plus takes off by itself after `seconds` (1–30).
    Timed {
        effect: TimedEffect,
        seconds: u32,
    },
    /// Stays until another face is sent; also becomes the page's current face.
    Expression {
        face: Face,
    },
    /// VTuber Plus's camera 1–9.
    Camera {
        camera: u32,
    },
    Fx {
        fx: Fx,
    },
    Action {
        action: Action,
    },
}

/// Thrown, dropped or fed items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[schema(as = AvatarItems)]
pub struct Items {
    /// The built-in item's number from 0 (or one typed in, 0–99); `-1`: each one random.
    pub item: i32,
    pub amount: Amount,
    /// −100 to 100 per item; negative heals.
    pub damage: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "mode", rename_all = "snake_case")]
#[schema(as = AvatarAmount)]
pub enum Amount {
    /// 1–50 at once.
    Once { count: u32 },
    /// `per_second` every second for 1–30 seconds: 1–20 throws, 1–5 drops or food; at most 300 in all. Data saved
    /// before it existed has none and reads as 1.
    ForSeconds {
        seconds: u32,
        #[serde(default = "one")]
        per_second: u32,
    },
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = AvatarTimedEffect)]
pub enum TimedEffect {
    BigHead,
    Fire,
    Freeze,
    Stink,
    Glasses,
}

/// The faces VTuber Plus takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = AvatarFace)]
pub enum Face {
    Joy,
    Angry,
    Sorrow,
    Fun,
    Surprised,
    Neutral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = AvatarFx)]
pub enum Fx {
    Blur,
    Glitch,
    Grayscale,
    Pixelate,
    Rainbow,
    Shake,
    Wave,
}

/// Effects with nothing to set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = AvatarAction)]
pub enum Action {
    Confetti,
    Bucket,
    Splash,
    Goo,
    Yeet,
    Bonk,
    Alien,
    Spin,
    HeadPat,
    /// Turns the light on or off.
    Light,
    /// Turns the bloom on or off.
    Bloom,
}

/// Trimmed `name` when an interaction with it and `steps` may be saved.
pub(crate) fn valid(name: &str, steps: &[Step]) -> Option<String> {
    let name = name.trim();
    (!name.is_empty() && name.chars().count() <= MAX_NAME && valid_steps(steps))
        .then(|| name.to_owned())
}

pub(crate) fn valid_steps(steps: &[Step]) -> bool {
    (1..=MAX_STEPS).contains(&steps.len()) && steps.iter().all(Step::valid)
}

/// Each trigger at most once, one reward at most, and no damage on an interaction its own health falling to 0
/// starts: it would set itself off again.
pub(crate) fn valid_triggers(triggers: &[Trigger], steps: &[Step]) -> bool {
    // Each event once and one reward: no more than that, checked before the pairwise check below.
    if triggers.len() > MAX_TRIGGERS {
        return false;
    }
    let unique = triggers
        .iter()
        .enumerate()
        .all(|(n, t)| !triggers[..n].contains(t));
    let rewards = triggers
        .iter()
        .filter(|t| matches!(t, Trigger::Reward { .. }))
        .count();
    let rewards_ok = triggers.iter().all(|t| match t {
        Trigger::Reward { reward_id, title } => {
            !reward_id.trim().is_empty()
                && reward_id.chars().count() <= MAX_REWARD_ID
                && !title.trim().is_empty()
                && title.chars().count() <= MAX_REWARD_TITLE
        }
        _ => true,
    });
    let hurts = steps.iter().any(|s| match s {
        Step::Throw(i) | Step::Drop(i) | Step::Food(i) => i.damage > 0,
        _ => false,
    });
    unique && rewards <= 1 && rewards_ok && !(hurts && triggers.contains(&Trigger::HealthZero))
}

impl Step {
    fn valid(&self) -> bool {
        match self {
            Self::Throw(i) => i.valid(true),
            Self::Drop(i) | Self::Food(i) => i.valid(false),
            Self::Timed { seconds, .. } => (1..=MAX_SECONDS).contains(seconds),
            Self::Camera { camera } => (1..=9).contains(camera),
            Self::Expression { .. } | Self::Fx { .. } | Self::Action { .. } => true,
        }
    }

    /// The seconds it keeps sending, for a "for N seconds" step.
    pub fn seconds(&self) -> u32 {
        match self {
            Self::Throw(i) | Self::Drop(i) | Self::Food(i) => match i.amount {
                Amount::ForSeconds { seconds, .. } => seconds,
                Amount::Once { .. } => 0,
            },
            _ => 0,
        }
    }
}

impl Items {
    /// `throw`: whether these are thrown, not dropped or fed.
    fn valid(&self, throw: bool) -> bool {
        let per_second = if throw {
            MAX_THROWS_PER_SECOND
        } else {
            MAX_SENDS_PER_SECOND
        };
        (RANDOM..=MAX_ITEM).contains(&self.item)
            && (-MAX_DAMAGE..=MAX_DAMAGE).contains(&self.damage)
            && match self.amount {
                Amount::Once { count } => (1..=MAX_COUNT).contains(&count),
                Amount::ForSeconds {
                    seconds,
                    per_second: n,
                } => {
                    (1..=MAX_SECONDS).contains(&seconds)
                        && (1..=per_second).contains(&n)
                        && seconds * n <= MAX_TOTAL
                }
            }
    }
}

impl Face {
    /// VTuber Plus's name for it (case-sensitive).
    pub fn command(self) -> String {
        let name = match self {
            Self::Joy => "Joy",
            Self::Angry => "Angry",
            Self::Sorrow => "Sorrow",
            Self::Fun => "Fun",
            Self::Surprised => "Surprised",
            Self::Neutral => "Neutral",
        };
        format!("VTP_Expression:{name}")
    }
}

/// What running a step does, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Planned {
    Send(String),
    Express(Face),
    Wait(Duration),
}

/// The commands `steps` send and the waits between them. A step is done once its last command is sent (a "for N
/// seconds" one after N seconds); the next starts right away, without waiting for the effect to play out.
/// `random(n)` picks an item number below `n`.
pub(crate) fn plan(steps: &[Step], mut random: impl FnMut(i32) -> i32) -> Vec<Planned> {
    let mut out = Vec::new();
    for step in steps {
        match step {
            Step::Throw(i) => match i.amount {
                // Throw takes its count in one command, and -1 for "each random".
                Amount::Once { count } => out.push(Planned::Send(format!(
                    "VTP_Throw:{count}:{}:0:{}",
                    i.item, i.damage
                ))),
                Amount::ForSeconds {
                    seconds,
                    per_second,
                } => {
                    for _ in 0..seconds {
                        out.push(Planned::Send(format!(
                            "VTP_Throw:{per_second}:{}:0:{}",
                            i.item, i.damage
                        )));
                        out.push(Planned::Wait(EVERY_SECOND));
                    }
                }
            },
            Step::Drop(i) | Step::Food(i) => {
                let (command, built_in) = match step {
                    Step::Drop(_) => ("VTP_Drop", DROP_ITEMS),
                    _ => ("VTP_Food", FOOD_ITEMS),
                };
                // -1 is untested for these, so "each random" is picked here from the known items.
                let mut send = |out: &mut Vec<Planned>| {
                    let item = if i.item == RANDOM {
                        random(built_in)
                    } else {
                        i.item
                    };
                    out.push(Planned::Send(format!("{command}:{item}:0:{}", i.damage)));
                };
                match i.amount {
                    Amount::Once { count } => {
                        for n in 0..count {
                            if n > 0 {
                                out.push(Planned::Wait(BETWEEN_SENDS));
                            }
                            send(&mut out);
                        }
                    }
                    Amount::ForSeconds {
                        seconds,
                        per_second,
                    } => {
                        // The sends are spread `BETWEEN_SENDS` apart, and the rest of the second follows.
                        let rest = EVERY_SECOND
                            .saturating_sub(BETWEEN_SENDS * per_second.saturating_sub(1));
                        for _ in 0..seconds {
                            for n in 0..per_second {
                                if n > 0 {
                                    out.push(Planned::Wait(BETWEEN_SENDS));
                                }
                                send(&mut out);
                            }
                            out.push(Planned::Wait(rest));
                        }
                    }
                }
            }
            Step::Timed { effect, seconds } => {
                let name = match effect {
                    TimedEffect::BigHead => "BigHead",
                    TimedEffect::Fire => "Fire",
                    TimedEffect::Freeze => "Freeze",
                    TimedEffect::Stink => "Stink",
                    TimedEffect::Glasses => "Glasses",
                };
                out.push(Planned::Send(format!("VTP_{name}:{seconds}")));
            }
            Step::Expression { face } => out.push(Planned::Express(*face)),
            Step::Camera { camera } => out.push(Planned::Send(format!("VTP_Camera:{camera}"))),
            Step::Fx { fx } => {
                let name = match fx {
                    Fx::Blur => "Blur",
                    Fx::Glitch => "Glitch",
                    Fx::Grayscale => "Grayscale",
                    Fx::Pixelate => "Pixelate",
                    Fx::Rainbow => "Rainbow",
                    Fx::Shake => "Shake",
                    Fx::Wave => "Wave",
                };
                out.push(Planned::Send(format!("VTP_FX:{name}")));
            }
            Step::Action { action } => out.push(Planned::Send(match action {
                Action::Confetti => "VTP_Confetti".into(),
                Action::Bucket => "VTP_Bucket".into(),
                Action::Splash => "VTP_Splash".into(),
                Action::Goo => "VTP_Goo".into(),
                Action::Yeet => "VTP_Yeet".into(),
                Action::Bonk => "VTP_Bonk".into(),
                Action::Alien => "VTP_Alien".into(),
                Action::Spin => "VTP_Spin".into(),
                Action::HeadPat => format!("VTP_HeadPat:{HEAD_PAT_SPEED}"),
                Action::Light => "VTP_Light".into(),
                Action::Bloom => "VTP_Bloom".into(),
            })),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(item: i32, amount: Amount, damage: i32) -> Items {
        Items {
            item,
            amount,
            damage,
        }
    }

    fn secs(seconds: u32, per_second: u32) -> Amount {
        Amount::ForSeconds {
            seconds,
            per_second,
        }
    }

    fn sent(steps: &[Step]) -> Vec<String> {
        plan(steps, |_| 0)
            .into_iter()
            .filter_map(|p| match p {
                Planned::Send(c) => Some(c),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn every_kind_of_step_becomes_the_command_vtuber_plus_takes() {
        let once = |n| Amount::Once { count: n };
        assert_eq!(
            sent(&[
                Step::Throw(items(-1, once(3), 5)),
                Step::Drop(items(3, once(1), 30)),
                Step::Food(items(2, once(1), -10)),
                Step::Timed {
                    effect: TimedEffect::BigHead,
                    seconds: 10
                },
                Step::Camera { camera: 9 },
                Step::Fx { fx: Fx::Grayscale },
                Step::Action {
                    action: Action::HeadPat
                },
                Step::Action {
                    action: Action::Confetti
                },
            ]),
            [
                "VTP_Throw:3:-1:0:5",
                "VTP_Drop:3:0:30",
                "VTP_Food:2:0:-10",
                "VTP_BigHead:10",
                "VTP_Camera:9",
                "VTP_FX:Grayscale",
                "VTP_HeadPat:1",
                "VTP_Confetti",
            ]
        );
        assert_eq!(
            plan(&[Step::Expression { face: Face::Sorrow }], |_| 0),
            [Planned::Express(Face::Sorrow)]
        );
        assert_eq!(Face::Surprised.command(), "VTP_Expression:Surprised");
    }

    #[test]
    fn drops_and_food_send_one_command_per_item_and_pick_random_ones_from_the_known_items() {
        let mut asked = Vec::new();
        let planned = plan(
            &[Step::Drop(items(RANDOM, Amount::Once { count: 3 }, 0))],
            |n| {
                asked.push(n);
                2
            },
        );
        assert_eq!(
            planned,
            [
                Planned::Send("VTP_Drop:2:0:0".into()),
                Planned::Wait(BETWEEN_SENDS),
                Planned::Send("VTP_Drop:2:0:0".into()),
                Planned::Wait(BETWEEN_SENDS),
                Planned::Send("VTP_Drop:2:0:0".into()),
            ]
        );
        assert_eq!(asked, [DROP_ITEMS; 3]);
        let mut asked = Vec::new();
        plan(
            &[Step::Food(items(RANDOM, Amount::Once { count: 1 }, 0))],
            |n| {
                asked.push(n);
                0
            },
        );
        assert_eq!(asked, [FOOD_ITEMS]);
    }

    #[test]
    fn for_n_seconds_sends_one_every_second_and_ends_after_n_seconds() {
        let planned = plan(&[Step::Throw(items(0, secs(3, 1), 1))], |_| 0);
        let one = Planned::Send("VTP_Throw:1:0:0:1".into());
        let wait = Planned::Wait(EVERY_SECOND);
        assert_eq!(
            planned,
            [
                one.clone(),
                wait.clone(),
                one.clone(),
                wait.clone(),
                one,
                wait
            ]
        );
        assert_eq!(
            sent(&[Step::Food(items(1, secs(2, 1), 0))]),
            ["VTP_Food:1:0:0", "VTP_Food:1:0:0"]
        );
    }

    #[test]
    fn a_throw_per_second_carries_its_count_and_drops_and_food_are_spread_over_the_second() {
        assert_eq!(
            plan(&[Step::Throw(items(0, secs(2, 20), 1))], |_| 0),
            [
                Planned::Send("VTP_Throw:20:0:0:1".into()),
                Planned::Wait(EVERY_SECOND),
                Planned::Send("VTP_Throw:20:0:0:1".into()),
                Planned::Wait(EVERY_SECOND),
            ]
        );
        let planned = plan(&[Step::Drop(items(3, secs(2, 5), 0))], |_| 0);
        let send = Planned::Send("VTP_Drop:3:0:0".into());
        let gap = Planned::Wait(BETWEEN_SENDS);
        let second = [
            send.clone(),
            gap.clone(),
            send.clone(),
            gap.clone(),
            send.clone(),
            gap.clone(),
            send.clone(),
            gap.clone(),
            send,
            gap,
        ];
        assert_eq!(planned, [second.clone(), second].concat());
        // Each second lasts one second, whatever the count, and no two sends are closer than `BETWEEN_SENDS`.
        for per_second in 1..=MAX_SENDS_PER_SECOND {
            let planned = plan(&[Step::Food(items(1, secs(1, per_second), 0))], |_| 0);
            let waits: Vec<_> = planned
                .iter()
                .filter_map(|p| match p {
                    Planned::Wait(d) => Some(*d),
                    _ => None,
                })
                .collect();
            assert_eq!(waits.iter().sum::<Duration>(), EVERY_SECOND);
            assert!(waits.iter().all(|d| *d >= BETWEEN_SENDS), "{waits:?}");
        }
    }

    #[test]
    fn limits() {
        let throw = |item, amount, damage| vec![Step::Throw(items(item, amount, damage))];
        let once = |n| Amount::Once { count: n };
        let secs = |n| secs(n, 1);
        assert_eq!(
            valid(" 砸鐵砧 ", &throw(0, once(1), 0)).as_deref(),
            Some("砸鐵砧")
        );
        assert!(valid(&"字".repeat(40), &throw(0, once(1), 0)).is_some());
        for bad in ["", "  ", &"字".repeat(41)] {
            assert_eq!(valid(bad, &throw(0, once(1), 0)), None, "{bad}");
        }
        for ok in [
            throw(-1, once(50), 100),
            throw(99, secs(30), -100),
            throw(0, secs(1), 0),
        ] {
            assert!(valid_steps(&ok), "{ok:?}");
        }
        for bad in [
            vec![],
            throw(-2, once(1), 0),
            throw(100, once(1), 0),
            throw(0, once(0), 0),
            throw(0, once(51), 0),
            throw(0, secs(0), 0),
            throw(0, secs(31), 0),
            throw(0, once(1), 101),
            throw(0, once(1), -101),
            vec![Step::Timed {
                effect: TimedEffect::Fire,
                seconds: 31,
            }],
            vec![Step::Timed {
                effect: TimedEffect::Fire,
                seconds: 0,
            }],
            vec![Step::Camera { camera: 0 }],
            vec![Step::Camera { camera: 10 }],
            vec![
                Step::Action {
                    action: Action::Spin
                };
                6
            ],
        ] {
            assert!(!valid_steps(&bad), "{bad:?}");
        }
        assert!(valid_steps(&vec![
            Step::Action {
                action: Action::Spin
            };
            5
        ]));
    }

    #[test]
    fn per_second_is_1_to_20_for_throws_1_to_5_for_drops_and_food_and_300_in_all() {
        let ok = |step: fn(Items) -> Step, seconds, per_second| {
            valid_steps(&[step(items(0, secs(seconds, per_second), 0))])
        };
        assert!(ok(Step::Throw, 1, 20));
        assert!(ok(Step::Throw, 15, 20));
        assert!(ok(Step::Drop, 30, 5));
        assert!(ok(Step::Food, 30, 5));
        assert!(!ok(Step::Throw, 1, 21));
        assert!(!ok(Step::Throw, 16, 20));
        assert!(!ok(Step::Throw, 1, 0));
        assert!(!ok(Step::Drop, 1, 6));
        assert!(!ok(Step::Food, 1, 6));
        assert!(!ok(Step::Food, 1, 0));
        assert!(!ok(Step::Throw, 30, u32::MAX));
    }

    #[test]
    fn an_amount_saved_without_a_per_second_reads_as_1() {
        let old: Amount = serde_json::from_str(r#"{"mode":"for_seconds","seconds":10}"#).unwrap();
        assert_eq!(old, secs(10, 1));
        let now: Amount =
            serde_json::from_str(r#"{"mode":"for_seconds","seconds":10,"per_second":4}"#).unwrap();
        assert_eq!(now, secs(10, 4));
    }

    #[test]
    fn triggers_are_each_set_once_one_reward_at_most_and_health_at_0_never_hurts() {
        let reward = |id: &str| Trigger::Reward {
            reward_id: id.into(),
            title: "砸鐵砧".into(),
        };
        let hit = |damage| vec![Step::Throw(items(0, Amount::Once { count: 1 }, damage))];
        assert!(valid_triggers(&[], &hit(5)));
        assert!(valid_triggers(
            &[Trigger::Follow, Trigger::Checkin, reward("r1")],
            &hit(5)
        ));
        assert!(valid_triggers(&[Trigger::HealthZero], &hit(0)));
        // Healing is fine.
        assert!(valid_triggers(&[Trigger::HealthZero], &hit(-10)));
        assert!(!valid_triggers(&[Trigger::HealthZero], &hit(1)));
        assert!(!valid_triggers(
            &[Trigger::Follow, Trigger::Follow],
            &hit(0)
        ));
        assert!(!valid_triggers(&[reward("r1"), reward("r2")], &hit(0)));
        assert!(!valid_triggers(&[reward(" ")], &hit(0)));
        assert!(!valid_triggers(&[reward(&"r".repeat(65))], &hit(0)));
        let untitled = Trigger::Reward {
            reward_id: "r1".into(),
            title: String::new(),
        };
        assert!(!valid_triggers(&[untitled], &hit(0)));
        // A reward is matched by its ID; Twitch's title may have changed since.
        assert!(reward("r1").matches(&Trigger::Reward {
            reward_id: "r1".into(),
            title: "新名字".into()
        }));
        assert!(!reward("r1").matches(&reward("r2")));
        assert!(!Trigger::Follow.matches(&Trigger::Raid));
    }

    #[test]
    fn a_sub_resub_or_gift_is_a_subscribe_and_a_gifted_sub_is_nothing() {
        use AlertKind::*;
        let of = |k: AlertKind| Trigger::of_alert(&k);
        assert_eq!(of(Follow), Some(Trigger::Follow));
        assert_eq!(
            of(Subscribe {
                tier: 1,
                gifted: false
            }),
            Some(Trigger::Subscribe)
        );
        assert_eq!(
            of(Subscribe {
                tier: 1,
                gifted: true
            }),
            None
        );
        assert_eq!(
            of(Resubscribe {
                tier: 1,
                months: 3,
                message: String::new()
            }),
            Some(Trigger::Subscribe)
        );
        assert_eq!(of(Gift { tier: 1, count: 5 }), Some(Trigger::Subscribe));
        assert_eq!(
            of(Cheer {
                bits: 100,
                message: String::new()
            }),
            Some(Trigger::Cheer)
        );
        assert_eq!(of(Raid { viewers: 3 }), Some(Trigger::Raid));
    }

    #[test]
    fn a_new_redemption_is_its_reward_and_an_update_is_nothing() {
        use toolkit_core::events::RedemptionStatus;
        let mut r = ChannelPointsRedemption {
            id: "x".into(),
            change: RedemptionChange::Added,
            user_id: "1".into(),
            user_login: "fish".into(),
            user_name: "Fish".into(),
            reward_id: "r1".into(),
            reward_title: "砸鐵砧".into(),
            reward_cost: 100,
            user_input: String::new(),
            status: RedemptionStatus::Unfulfilled,
            redeemed_at: String::new(),
        };
        assert_eq!(
            Trigger::of_redemption(&r),
            Some(Trigger::Reward {
                reward_id: "r1".into(),
                title: "砸鐵砧".into()
            })
        );
        r.change = RedemptionChange::Updated;
        r.status = RedemptionStatus::Fulfilled;
        assert_eq!(Trigger::of_redemption(&r), None);
    }

    #[test]
    fn steps_read_back_from_their_stored_form() {
        let json = r#"[{"kind":"drop","item":3,"amount":{"mode":"once","count":1},"damage":30},
            {"kind":"timed","effect":"big_head","seconds":5},{"kind":"expression","face":"sorrow"},
            {"kind":"action","action":"head_pat"}]"#;
        let steps: Vec<Step> = serde_json::from_str(json).unwrap();
        assert_eq!(
            steps[0],
            Step::Drop(items(3, Amount::Once { count: 1 }, 30))
        );
        assert_eq!(
            serde_json::from_str::<Vec<Step>>(&serde_json::to_string(&steps).unwrap()).unwrap(),
            steps
        );
    }
}
