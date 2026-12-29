//! The sub marathon timer's rules: what adds time, the cap, and when the clock runs. The Host owns the clock (the
//! overlay never reports back): the remaining time is kept as of an anchor time and counted down from there only
//! while live and not paused.

use toolkit_core::events::AlertKind;
use toolkit_core::time::{SignedDuration, Timestamp};

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;

/// Live is said about once a minute. After this long without it (no network, the computer asleep, signed out of
/// Twitch), whether the stream stayed live is not known any more.
const UNSEEN_MAX_MS: i64 = 10 * MINUTE_MS;

/// The most minutes one sub or 100 bits may add, and the longest cap, in hours (a week).
pub(crate) const MINUTES_MAX: u32 = 24 * 60;
pub(crate) const HOURS_MAX: u32 = 7 * 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarathonOptions {
    /// Added per sub, resub or gifted sub.
    pub sub_minutes: u32,
    /// Added per 100 bits, in proportion (50 bits add half).
    pub bits_minutes: u32,
    /// The remaining time never goes above this.
    pub max_hours: u32,
}

impl MarathonOptions {
    pub(crate) fn valid(self) -> bool {
        self.sub_minutes <= MINUTES_MAX
            && self.bits_minutes <= MINUTES_MAX
            && (1..=HOURS_MAX).contains(&self.max_hours)
    }
}

impl Default for MarathonOptions {
    /// Nothing adds time until the broadcaster sets it up.
    fn default() -> Self {
        Self {
            sub_minutes: 0,
            bits_minutes: 0,
            max_hours: 24,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marathon {
    /// What is left if nothing since `anchor` counts.
    pub remaining_ms: i64,
    /// Where counting goes on from if the stream stayed live: the last time the toolkit saw it live, or later when a
    /// change since met 0 or the cap ([`Self::change`]).
    pub anchor: Timestamp,
    /// Paused by hand; a stream starting never clears it.
    pub paused: bool,
    /// The stream session the clock has counted in.
    pub session: Option<String>,
    pub options: MarathonOptions,
}

impl Marathon {
    pub fn new(now: Timestamp) -> Self {
        Self {
            remaining_ms: 0,
            anchor: now,
            paused: false,
            session: None,
            options: MarathonOptions::default(),
        }
    }

    fn cap_ms(&self) -> i64 {
        i64::from(self.options.max_hours) * HOUR_MS
    }

    fn since_anchor(&self, now: Timestamp) -> i64 {
        i64::try_from((now - self.anchor).as_millis())
            .unwrap_or(i64::MAX)
            .max(0)
    }

    /// What is left at `now` if the time since the anchor counts.
    fn left(&self, now: Timestamp) -> i64 {
        (self.remaining_ms - self.since_anchor(now)).max(0)
    }

    /// Counts down from the anchor to `now` when `counting`, then moves the anchor to `now`.
    fn settle(&mut self, now: Timestamp, counting: bool) {
        if counting {
            self.remaining_ms = self.left(now);
        }
        self.anchor = now;
    }

    /// Changes the remaining time before it is known whether the time since the anchor counts. Both answers are worked
    /// out, since 0 and the cap cut them differently, and kept as one: the anchor moves so that the time since it is
    /// the difference between the two.
    fn change(&mut self, now: Timestamp, change: impl Fn(&mut Self)) {
        let mut counted = self.clone();
        counted.settle(now, !self.paused);
        change(&mut counted);
        change(self);
        let difference = self.remaining_ms - counted.remaining_ms;
        self.anchor = now - SignedDuration::from_millis(difference);
    }

    /// Adds (or with a negative `ms`, takes) time, staying between 0 and the cap.
    fn add_ms(&mut self, ms: i64) {
        self.remaining_ms = (self.remaining_ms.saturating_add(ms)).clamp(0, self.cap_ms());
    }

    /// How much an alert adds: each sub, resub and gifted sub counts once (Twitch's separate subscribe for each
    /// gifted sub is skipped, the gift's count stands for them), bits in proportion; nothing else adds time.
    pub(crate) fn for_alert(&self, kind: &AlertKind) -> i64 {
        let per_sub = i64::from(self.options.sub_minutes) * MINUTE_MS;
        match kind {
            AlertKind::Subscribe { gifted: false, .. } | AlertKind::Resubscribe { .. } => per_sub,
            AlertKind::Gift { count, .. } => per_sub * i64::from(*count),
            AlertKind::Cheer { bits, .. } => {
                i64::from(*bits) * i64::from(self.options.bits_minutes) * MINUTE_MS / 100
            }
            AlertKind::Subscribe { gifted: true, .. }
            | AlertKind::Follow
            | AlertKind::Raid { .. } => 0,
        }
    }

    /// The options, keeping the remaining time under the new cap.
    pub(crate) fn set_options(&mut self, options: MarathonOptions) {
        self.options = options;
        self.remaining_ms = self.remaining_ms.min(self.cap_ms());
    }
}

/// Whether the toolkit has seen the stream live since it started: unknown until the first status, so time while
/// it was closed is only counted once a status says the same stream is still live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    Unknown,
    Live,
    Offline,
}

/// The clock: the marathon and what the toolkit has seen of the stream. The marathon is as of the last status, and a read
/// changes nothing in it: only the next status says whether the time since then counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Clock {
    pub(crate) marathon: Marathon,
    pub(crate) seen: Seen,
    /// When a status last said live, while `seen` is `Live`.
    seen_at: Timestamp,
}

impl Clock {
    pub(crate) fn new(marathon: Marathon) -> Self {
        Self {
            seen_at: marathon.anchor,
            marathon,
            seen: Seen::Unknown,
        }
    }

    fn counting(&self) -> bool {
        self.seen == Seen::Live && !self.marathon.paused
    }

    /// Too long without a status, the clock is as after a restart: the stream may have ended meanwhile.
    fn doubt(&mut self, now: Timestamp) {
        if self.seen == Seen::Live && (now - self.seen_at).as_millis() > i128::from(UNSEEN_MAX_MS) {
            self.seen = Seen::Unknown;
        }
    }

    /// The marathon as it stands at `now`, and whether it is counting down.
    pub(crate) fn look(&mut self, now: Timestamp) -> (Marathon, bool) {
        self.doubt(now);
        let mut shown = self.marathon.clone();
        shown.settle(now, self.counting());
        let running = self.counting() && shown.remaining_ms > 0;
        (shown, running)
    }

    /// A live status for `session`, which started at `started_at`. The same stream counts since the anchor (also
    /// after a restart, as the stream stayed live), unless the toolkit saw it go offline since; a new stream counts
    /// from its start. A manual pause stays.
    pub(crate) fn live(&mut self, session: &str, started_at: Timestamp, now: Timestamp) {
        let m = &mut self.marathon;
        let same = m.session.as_deref() == Some(session);
        if !same {
            m.anchor = m.anchor.max(started_at);
        }
        let counted = !(same && self.seen == Seen::Offline);
        m.settle(now, counted && !m.paused);
        m.session = Some(session.to_owned());
        self.seen = Seen::Live;
        self.seen_at = now;
    }

    /// An offline status: counts up to now if the toolkit saw the stream live a moment ago, otherwise only up to the
    /// last time it did.
    pub(crate) fn offline(&mut self, now: Timestamp) {
        self.doubt(now);
        if self.seen == Seen::Live {
            self.marathon.settle(now, self.counting());
        }
        self.seen = Seen::Offline;
    }

    /// A pause or resume while it is not known whether the stream is live gives up the time since the last status:
    /// none of it is counted.
    pub(crate) fn pause(&mut self, paused: bool, now: Timestamp) {
        self.doubt(now);
        self.marathon.settle(now, self.counting());
        self.marathon.paused = paused;
    }

    /// Adds (or with a negative `ms`, takes) time.
    pub(crate) fn add(&mut self, ms: i64, now: Timestamp) {
        self.doubt(now);
        // Down to 0 on screen: what is added starts from there, whatever the next status says.
        if self.counting() && self.marathon.left(now) == 0 {
            self.marathon.settle(now, true);
        }
        self.marathon.change(now, |m| m.add_ms(ms));
    }

    /// The options, keeping the remaining time under the new cap.
    pub(crate) fn set_options(&mut self, options: MarathonOptions, now: Timestamp) {
        self.doubt(now);
        self.marathon.change(now, |m| m.set_options(options));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(min: i64) -> Timestamp {
        "2026-11-21T10:00:00Z".parse::<Timestamp>().unwrap() + SignedDuration::from_mins(min)
    }

    fn clock(remaining_min: i64) -> Clock {
        let mut m = Marathon::new(at(0));
        m.options = MarathonOptions {
            sub_minutes: 5,
            bits_minutes: 2,
            max_hours: 2,
        };
        m.remaining_ms = remaining_min * MINUTE_MS;
        Clock::new(m)
    }

    fn minutes(c: &Clock) -> i64 {
        c.marathon.remaining_ms / MINUTE_MS
    }

    /// Counting down as of the last status or change.
    fn running(c: &Clock) -> bool {
        c.counting() && c.marathon.remaining_ms > 0
    }

    #[test]
    fn options_allow_up_to_a_day_per_sub_or_100_bits_and_a_week_long_cap() {
        let options = |sub_minutes, bits_minutes, max_hours| MarathonOptions {
            sub_minutes,
            bits_minutes,
            max_hours,
        };
        for ok in [options(1440, 1440, 168), options(0, 0, 1)] {
            assert!(ok.valid(), "{ok:?}");
        }
        for bad in [
            options(1441, 0, 1),
            options(0, 1441, 1),
            options(0, 0, 169),
            options(0, 0, 0),
        ] {
            assert!(!bad.valid(), "{bad:?}");
        }
    }

    #[test]
    fn subs_resubs_gifts_and_bits_add_time_up_to_the_cap() {
        let mut c = clock(0);
        let m = &c.marathon;
        assert_eq!(
            m.for_alert(&AlertKind::Subscribe {
                tier: 1,
                gifted: false
            }),
            5 * MINUTE_MS
        );
        assert_eq!(
            m.for_alert(&AlertKind::Resubscribe {
                tier: 3,
                months: 9,
                message: String::new()
            }),
            5 * MINUTE_MS
        );
        // A gift of 3 counts three times; the subscribe Twitch sends for each gifted sub counts nothing.
        assert_eq!(
            m.for_alert(&AlertKind::Gift { tier: 1, count: 3 }),
            15 * MINUTE_MS
        );
        assert_eq!(
            m.for_alert(&AlertKind::Subscribe {
                tier: 1,
                gifted: true
            }),
            0
        );
        assert_eq!(
            m.for_alert(&AlertKind::Cheer {
                bits: 150,
                message: String::new()
            }),
            3 * MINUTE_MS
        );
        assert_eq!(m.for_alert(&AlertKind::Follow), 0);
        assert_eq!(m.for_alert(&AlertKind::Raid { viewers: 50 }), 0);

        c.add(100 * MINUTE_MS, at(0));
        c.add(100 * MINUTE_MS, at(0));
        assert_eq!(minutes(&c), 120, "never above the cap");
        c.add(-500 * MINUTE_MS, at(0));
        assert_eq!(minutes(&c), 0, "never below 0");
        c.add(90 * MINUTE_MS, at(0));
        let lower = MarathonOptions {
            max_hours: 1,
            ..c.marathon.options
        };
        c.set_options(lower, at(0));
        assert_eq!(minutes(&c), 60, "a lower cap trims it");
    }

    #[test]
    fn it_counts_down_only_while_live_and_not_paused() {
        let mut c = clock(60);
        c.look(at(10));
        assert_eq!(minutes(&c), 60, "not live yet");
        c.live("s1", at(10), at(10));
        c.live("s1", at(10), at(20));
        assert_eq!(minutes(&c), 50);
        assert!(running(&c));
        c.offline(at(25));
        assert_eq!(minutes(&c), 45);
        c.look(at(40));
        assert_eq!(minutes(&c), 45, "offline");

        // A manual pause stays when the next stream starts.
        c.pause(true, at(40));
        c.live("s2", at(50), at(50));
        c.live("s2", at(50), at(70));
        assert_eq!((minutes(&c), running(&c)), (45, false));
        c.pause(false, at(70));
        c.live("s2", at(50), at(75));
        assert_eq!(minutes(&c), 40);
    }

    #[test]
    fn time_while_closed_counts_only_while_the_same_stream_stayed_live() {
        // Closed during s1 at minute 10 (last seen live), restarted at 40 with s1 still live: 30 more minutes.
        let mut c = clock(60);
        c.live("s1", at(0), at(0));
        c.live("s1", at(0), at(10));
        let saved = c.marathon.clone();
        let mut restarted = Clock::new(saved.clone());
        restarted.live("s1", at(0), at(40));
        assert_eq!(minutes(&restarted), 20);

        // s1 ended while closed and s2 started at 50: s1 counts only to its last sighting, s2 from its start.
        let mut restarted = Clock::new(saved.clone());
        restarted.live("s2", at(50), at(55));
        assert_eq!(minutes(&restarted), 45);

        // s1 ended while closed and nothing is live: the offline time is not counted.
        let mut restarted = Clock::new(saved);
        restarted.offline(at(40));
        assert_eq!(minutes(&restarted), 50);
        restarted.look(at(90));
        assert_eq!(minutes(&restarted), 50);
    }

    #[test]
    fn reads_and_changes_before_the_first_status_keep_the_closed_time() {
        // Closed during s1 at minute 10; restarted at 40, read and given 5 minutes before the first status at 45.
        let mut c = clock(60);
        c.live("s1", at(0), at(0));
        c.live("s1", at(0), at(10));
        let saved = c.marathon.clone();
        let mut restarted = Clock::new(saved.clone());
        restarted.look(at(40));
        restarted.add(5 * MINUTE_MS, at(42));
        assert_eq!(restarted.marathon.anchor, at(10));
        restarted.live("s1", at(0), at(45));
        assert_eq!(
            minutes(&restarted),
            20,
            "50 + 5, less the 35 minutes since the last sighting"
        );

        // A new stream counts from its start, also after a read.
        let mut restarted = Clock::new(saved.clone());
        restarted.look(at(40));
        restarted.live("s2", at(50), at(55));
        assert_eq!(minutes(&restarted), 45);

        // Offline at the first status: nothing counted.
        let mut restarted = Clock::new(saved.clone());
        restarted.look(at(40));
        restarted.offline(at(41));
        assert_eq!(minutes(&restarted), 50);

        // At 0 when closed: time added before the first status is not taken by the closed time.
        let mut empty = Clock::new(Marathon {
            remaining_ms: 0,
            ..saved.clone()
        });
        empty.add(10 * MINUTE_MS, at(40));
        empty.live("s1", at(0), at(41));
        assert_eq!(minutes(&empty), 9);

        // Paused before closing: a restart counts nothing.
        let mut paused = c.clone();
        paused.pause(true, at(10));
        let mut restarted = Clock::new(paused.marathon);
        restarted.live("s1", at(0), at(40));
        assert_eq!((minutes(&restarted), running(&restarted)), (50, false));

        // Paused and resumed before the first status: the closed time is given up, counting resumes from there.
        let mut restarted = Clock::new(saved);
        restarted.pause(true, at(40));
        restarted.pause(false, at(41));
        restarted.live("s1", at(0), at(46));
        assert_eq!(minutes(&restarted), 45);
    }

    #[test]
    fn time_added_before_the_first_status_is_capped_after_the_closed_time_is_taken() {
        // Cap 2 h, 100 minutes left when last seen live at 0; restarted and given 60 minutes at 30.
        let mut c = clock(100);
        c.live("s1", at(0), at(0));
        let saved = c.marathon.clone();
        let added = |marathon: &Marathon| {
            let mut c = Clock::new(marathon.clone());
            c.add(60 * MINUTE_MS, at(30));
            assert_eq!(
                c.marathon.remaining_ms,
                120 * MINUTE_MS,
                "never shown above the cap"
            );
            c
        };

        // Still live: 100 - 30 + 60, capped at 120.
        let mut same = added(&saved);
        same.live("s1", at(0), at(30));
        assert_eq!(same.marathon.remaining_ms, 120 * MINUTE_MS);
        // The status 5 minutes after the time was added: those 5 minutes count down.
        let mut late = added(&saved);
        late.live("s1", at(0), at(35));
        assert_eq!(late.marathon.remaining_ms, 115 * MINUTE_MS);
        // Ended while closed: the closed time is not taken, so the cap holds.
        let mut ended = added(&saved);
        ended.offline(at(30));
        assert_eq!(ended.marathon.remaining_ms, 120 * MINUTE_MS);
        // A new stream starting at the status: nothing of the closed time is taken.
        let mut next = added(&saved);
        next.live("s2", at(30), at(30));
        assert_eq!(next.marathon.remaining_ms, 120 * MINUTE_MS);
        // 30 minutes taken back at 31: 119 - 30 if it stayed live, 120 - 30 if it ended.
        let mut taken = added(&saved);
        taken.add(-30 * MINUTE_MS, at(31));
        let mut ended = taken.clone();
        taken.live("s1", at(0), at(31));
        assert_eq!(taken.marathon.remaining_ms, 89 * MINUTE_MS);
        ended.offline(at(31));
        assert_eq!(ended.marathon.remaining_ms, 90 * MINUTE_MS);
        // Only the closed time so far is held: given 60 at 10, 90 + 60 is capped at 120 then, so 100 at 30.
        let mut short = Clock::new(saved.clone());
        short.add(60 * MINUTE_MS, at(10));
        short.live("s1", at(0), at(30));
        assert_eq!(short.marathon.remaining_ms, 100 * MINUTE_MS);
        // Paused before closing: nothing counts.
        let mut paused = c.clone();
        paused.pause(true, at(0));
        let mut paused = added(&paused.marathon);
        paused.live("s1", at(0), at(30));
        assert_eq!(paused.marathon.remaining_ms, 120 * MINUTE_MS);
        // Taken back to 0 at 31, then 10 given at 32: what was held for the closed time is gone with it, so 9 at 33.
        let mut emptied = added(&saved);
        emptied.add(-120 * MINUTE_MS, at(31));
        emptied.add(10 * MINUTE_MS, at(32));
        emptied.live("s1", at(0), at(33));
        assert_eq!(emptied.marathon.remaining_ms, 9 * MINUTE_MS);
        // A new stream from 40, seen at 45 after 30 were taken back at 31: only its 5 minutes count, so 85.
        let mut later = added(&saved);
        later.add(-30 * MINUTE_MS, at(31));
        later.live("s2", at(40), at(45));
        assert_eq!(later.marathon.remaining_ms, 85 * MINUTE_MS);
    }

    #[test]
    fn the_same_stream_seen_offline_then_live_again_skips_the_gap() {
        let mut c = clock(60);
        c.live("s1", at(0), at(0));
        c.offline(at(10));
        c.live("s1", at(0), at(30));
        c.live("s1", at(0), at(35));
        assert_eq!(minutes(&c), 45);
    }

    #[test]
    fn a_long_time_without_a_status_counts_only_if_the_same_stream_stayed_live() {
        // Last seen live at 10; then no network until 100, with the page read and 5 minutes added meanwhile.
        let mut c = clock(100);
        c.live("s1", at(0), at(0));
        c.live("s1", at(0), at(10));
        c.look(at(40));
        c.add(5 * MINUTE_MS, at(50));
        assert_eq!((minutes(&c), running(&c)), (95, false));

        let mut ended = c.clone();
        ended.offline(at(100));
        assert_eq!(minutes(&ended), 95);
        let mut same = c.clone();
        same.live("s1", at(0), at(100));
        assert_eq!((minutes(&same), running(&same)), (5, true));
        let mut next = c.clone();
        next.live("s2", at(80), at(100));
        assert_eq!(minutes(&next), 75);

        // The status that ends it comes first, with nothing read in between.
        let mut c = clock(100);
        c.live("s1", at(0), at(10));
        c.offline(at(100));
        assert_eq!(minutes(&c), 100 - 10);
        // Read, and 40 minutes added at a cap of 2 hours, before 10 minutes were over: what that took comes back too.
        let mut c = clock(100);
        c.live("s1", at(0), at(10));
        assert_eq!(c.look(at(19)).0.remaining_ms, 81 * MINUTE_MS);
        c.add(40 * MINUTE_MS, at(20));
        assert_eq!(minutes(&c), 120);
        let mut ended = c.clone();
        ended.offline(at(100));
        assert_eq!(minutes(&ended), 120);
        c.live("s1", at(0), at(100));
        assert_eq!(minutes(&c), 40);
        // Paused from 12 to 18: only that part is certain, and the pause itself is never counted.
        let mut c = clock(100);
        c.live("s1", at(0), at(10));
        c.pause(true, at(12));
        c.pause(false, at(18));
        c.look(at(19));
        let mut ended = c.clone();
        ended.offline(at(100));
        assert_eq!(minutes(&ended), 88);
        c.live("s1", at(0), at(50));
        assert_eq!(minutes(&c), 88 - 32);
        // Used up and added to, or emptied by hand: what was taken before that stays taken.
        let mut c = clock(15);
        c.live("s1", at(0), at(10));
        c.add(30 * MINUTE_MS, at(17));
        c.offline(at(100));
        assert_eq!(minutes(&c), 30);
        let mut c = clock(15);
        c.live("s1", at(0), at(10));
        c.add(-10 * MINUTE_MS, at(12));
        c.offline(at(100));
        assert_eq!(minutes(&c), 0);
        // Paused and resumed meanwhile: that time is given up, as before the first status.
        let mut c = clock(100);
        c.live("s1", at(0), at(10));
        c.pause(true, at(60));
        c.pause(false, at(61));
        c.live("s1", at(0), at(70));
        assert_eq!(minutes(&c), 100 - 10 - 9);
    }

    #[test]
    fn changes_without_a_status_come_out_as_if_it_had_been_there() {
        // 5 minutes left at the last status: used up at 5, and 30 minutes added, each minute until 30.
        for added in 6..30 {
            let mut c = clock(5);
            c.live("s1", at(0), at(0));
            c.look(at(4));
            c.add(30 * MINUTE_MS, at(added));
            c.live("s1", at(0), at(added + 1));
            assert_eq!(minutes(&c), 29, "added at {added}");
        }
        // The cap lowered to an hour at 9 or 30, with 100 left at 0: trimmed then, and counted on from there.
        for (lowered, left) in [(9, 59), (30, 59), (60, 39)] {
            let mut c = clock(100);
            c.live("s1", at(0), at(0));
            let lower = MarathonOptions {
                max_hours: 1,
                ..c.marathon.options
            };
            c.set_options(lower, at(lowered));
            let mut ended = c.clone();
            c.live("s1", at(0), at(lowered + 1));
            assert_eq!(minutes(&c), left, "lowered at {lowered}");
            ended.offline(at(100));
            assert_eq!(minutes(&ended), 60);
        }
        // Any order of reads, changes and restarts: the same stream still live gives what a clock that saw every minute
        // has.
        let mut seed: u32 = 7;
        let mut next = |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            i64::from((seed >> 16) % below)
        };
        for _ in 0..2000 {
            let mut c = clock(next(121));
            c.live("s1", at(0), at(0));
            let (mut left, mut now) = (minutes(&c), 0);
            for _ in 0..next(6) {
                let later = next(25);
                now += later;
                left = (left - later).max(0);
                match next(4) {
                    0 => drop(c.look(at(now))),
                    1 => c = Clock::new(c.marathon.clone()),
                    2 => {
                        let hours = u32::try_from(next(3) + 1).unwrap();
                        let options = MarathonOptions {
                            max_hours: hours,
                            ..c.marathon.options
                        };
                        c.set_options(options, at(now));
                        left = left.min(i64::from(hours) * 60);
                    }
                    _ => {
                        let added = next(120) - 50;
                        c.add(added * MINUTE_MS, at(now));
                        left =
                            (left + added).clamp(0, i64::from(c.marathon.options.max_hours) * 60);
                    }
                }
                assert!((left..=180).contains(&minutes(&c)));
            }
            c.live("s1", at(0), at(now + 1));
            assert_eq!(minutes(&c), (left - 1).max(0));
        }
    }

    #[test]
    fn a_read_changes_nothing_the_next_status_says() {
        let after = |read: Option<i64>, status: &dyn Fn(&mut Clock)| {
            let mut c = clock(100);
            c.live("s1", at(0), at(0));
            if let Some(read) = read {
                c.look(at(read));
            }
            status(&mut c);
            minutes(&c)
        };
        for read in [None, Some(8), Some(15)] {
            // Another stream from 9, seen at 20; s1 is only known live at 0.
            assert_eq!(after(read, &|c| c.live("s2", at(9), at(20))), 89);
            // Offline long after, and offline once the toolkit was started again.
            assert_eq!(after(read, &|c| c.offline(at(40))), 100);
            let restarted = after(read, &|c| {
                *c = Clock::new(c.marathon.clone());
                c.offline(at(9));
            });
            assert_eq!(restarted, 100);
        }
    }

    #[test]
    fn it_stops_at_zero() {
        let mut c = clock(5);
        c.live("s1", at(0), at(0));
        c.live("s1", at(0), at(20));
        assert_eq!((c.marathon.remaining_ms, running(&c)), (0, false));
        c.add(10 * MINUTE_MS, at(20));
        assert!(running(&c), "added time runs again while live");
    }
}
