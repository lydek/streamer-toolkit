//! The chat bot's rules (docs/modules/chat-bot.md): command names, filling in a message's variables, the posting
//! rate, cooldowns, and remembering what the bot posted so it never answers itself.

use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

use jiff::{Unit, tz::TimeZone};
pub(crate) use toolkit_core::twitch::MAX_CHAT_MESSAGE_LEN as MESSAGE_MAX_CHARS;
use toolkit_core::{
    template_vars as var, time::Timestamp, twitch::MAX_COMMAND_NAME_LEN, zh_tw::bot as words,
};

/// The longest cooldown a command can have.
pub(crate) const COOLDOWN_MAX_SECONDS: u32 = 3600;
/// At most `RATE_MAX` messages in any `RATE_WINDOW` (Twitch allows the broadcaster more; this is the safe value).
pub(crate) const RATE_WINDOW: Duration = Duration::from_secs(30);
pub(crate) const RATE_MAX: usize = 20;
/// Automatic messages waiting at most; more are dropped, and so is one that waited longer than `QUEUE_EXPIRY`.
pub(crate) const QUEUE_MAX: usize = 20;
pub(crate) const QUEUE_EXPIRY: Duration = Duration::from_secs(120);
/// How long, and how many of, the IDs of the bot's own messages are kept.
pub(crate) const SENT_KEEP: Duration = Duration::from_secs(300);
pub(crate) const SENT_MAX: usize = 200;

/// A chat command name: one word, with or without its leading `!` (dropped), 1–25 characters; `None` when it
/// cannot be one.
pub(crate) fn command_name(text: &str) -> Option<String> {
    let word = text.trim();
    let word = word.strip_prefix('!').unwrap_or(word);
    let chars = word.chars().count();
    let ok = (1..=MAX_COMMAND_NAME_LEN).contains(&chars)
        && !word.chars().any(|c| c.is_whitespace() || c == '!');
    ok.then(|| word.to_owned())
}

/// What fills a message's variables; `None` leaves that variable as typed. Each variable also has an English name:
/// `{user}` `{args}` `{target}` `{followage}` `{random:}` `{pick:}` `{count:}` `{uptime}` `{amount}`.
pub(crate) struct Vars<'a> {
    /// `{觀眾}`: the display name of the viewer who triggered it.
    pub(crate) viewer: Option<&'a str>,
    /// `{數量}`: bits, or a raid's viewers.
    pub(crate) amount: Option<u64>,
    /// `{計數:名稱}`: a counter's value by name.
    pub(crate) counters: &'a dyn Fn(&str) -> Option<i64>,
    /// `{直播時長}`: how long the stream has run; `None` when not live.
    pub(crate) live_for: Option<Duration>,
    /// The command a viewer typed; `None` for timers and greetings.
    pub(crate) command: Option<CommandVars<'a>>,
}

/// What only a command reply knows.
pub(crate) struct CommandVars<'a> {
    /// `{參數}`: the text after the command; `{對象}` is its first word.
    pub(crate) args: &'a str,
    /// `{追隨時間}`, already worded (see `followage`).
    pub(crate) followage: &'a str,
}

/// `{追隨時間}`: the two largest units of the calendar time from `since` to `now`, counted in UTC.
pub(crate) fn followage(since: Timestamp, now: Timestamp) -> String {
    let (since, now) = (
        since.to_zoned_datetime(TimeZone::UTC),
        now.to_zoned_datetime(TimeZone::UTC),
    );
    let (y, m, d) = since
        .until((Unit::Year, &now))
        .map_or((0, 0, 0), |s| (s.get_years(), s.get_months(), s.get_days()));
    words::span(y, m, d)
}

// Each variable as typed, in either language.
const VIEWER: [&str; 2] = [var::VIEWER, "user"];
const ARGS: [&str; 2] = ["參數", "args"];
const TARGET: [&str; 2] = ["對象", "target"];
pub(crate) const FOLLOWAGE: [&str; 2] = ["追隨時間", "followage"];
const AMOUNT: [&str; 2] = [var::AMOUNT, "amount"];
const UPTIME: [&str; 2] = ["直播時長", "uptime"];
const RANDOM_PREFIXES: [&str; 2] = ["隨機:", "random:"];
const PICK_PREFIXES: [&str; 2] = ["抽:", "pick:"];
/// How a counter variable starts, inside its braces.
pub(crate) const COUNTER_PREFIXES: [&str; 2] = ["計數:", "count:"];

/// What follows either spelling of a variable's prefix.
fn after_prefix<'a>(key: &'a str, prefixes: [&str; 2]) -> Option<&'a str> {
    prefixes.iter().find_map(|p| key.strip_prefix(p))
}

/// `{隨機:最小-最大}`, both ends included: whole numbers from 0, or numbers with a `-` or a decimal point, of up to 9
/// digits and 6 decimals. The number drawn shows as many decimals as the end written with the most.
fn random(range: &str) -> Option<String> {
    let whole = |s: &str| {
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse::<u64>().ok())
            .flatten()
    };
    // The `-` between the ends is the first one that follows a digit: any other is a minus sign.
    let (at, _) = range
        .match_indices('-')
        .find(|(i, _)| range[..*i].ends_with(|c: char| c.is_ascii_digit()))?;
    let (min, max) = (&range[..at], &range[at + 1..]);
    if let (Some(min), Some(max)) = (whole(min), whole(max)) {
        return (min <= max).then(|| fastrand::u64(min..=max).to_string());
    }
    let ((min, low_places), (max, high_places)) = (decimal(min)?, decimal(max)?);
    let places = low_places.max(high_places);
    // Both in the smaller unit, so every number drawn is exact.
    let scaled = |n: i64, at: u32| n * 10_i64.pow(places - at);
    let (min, max) = (scaled(min, low_places), scaled(max, high_places));
    if min > max {
        return None;
    }
    let drawn = fastrand::i64(min..=max);
    let sign = if drawn < 0 { "-" } else { "" };
    let (abs, unit) = (drawn.unsigned_abs(), 10_u64.pow(places));
    Some(match places as usize {
        0 => format!("{sign}{abs}"),
        width => format!("{sign}{}.{:0width$}", abs / unit, abs % unit),
    })
}

/// `-?` digits (up to 9), optionally `.` and 1–6 more: the number without its point, and how many decimals it has.
fn decimal(text: &str) -> Option<(i64, u32)> {
    let digits =
        |s: &str, max: usize| (1..=max).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, places) = match unsigned.split_once('.') {
        Some((whole, places)) if digits(places, 6) => (whole, places),
        Some(_) => return None,
        None => (unsigned, ""),
    };
    if !digits(whole, 9) {
        return None;
    }
    let value: i64 = format!("{whole}{places}").parse().ok()?;
    let value = if unsigned.len() < text.len() {
        -value
    } else {
        value
    };
    Some((value, places.len() as u32))
}

/// `{抽:甲|乙}`: one of the options that are not empty. A variable inside it leaves the whole thing as typed.
fn pick(options: &str) -> Option<String> {
    if options.contains('{') {
        return None;
    }
    let options: Vec<&str> = options
        .split('|')
        .map(str::trim)
        .filter(|o| !o.is_empty())
        .collect();
    (!options.is_empty()).then(|| options[fastrand::usize(..options.len())].to_owned())
}

/// `H:MM`.
fn hours_minutes(d: Duration) -> String {
    let minutes = d.as_secs() / 60;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

/// A message with its variables filled in.
pub(crate) struct Filled {
    /// What would be posted; `None` when nothing is left to send.
    pub(crate) text: Option<String>,
    /// The variables left as typed (unknown, not available here, or with a value they cannot take), each once.
    pub(crate) left: Vec<String>,
}

/// The message with its variables replaced, trimmed and cut to Twitch's limit.
/// Only fixed replacements, in one pass (a value is never read for variables): one it does not know stays as typed.
/// A viewer's words (`{參數}`, `{對象}`) cannot make the streamer's account post a command.
pub(crate) fn render(template: &str, vars: &Vars) -> Filled {
    let mut left: Vec<String> = Vec::new();
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    let mut viewer_words = false;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let key = &after[..close];
        let command = vars.command.as_ref();
        viewer_words |= command.is_some() && (ARGS.contains(&key) || TARGET.contains(&key));
        let value = match key {
            k if VIEWER.contains(&k) => vars.viewer.map(str::to_owned),
            k if ARGS.contains(&k) => command.map(|c| c.args.to_owned()),
            k if TARGET.contains(&k) => command.and_then(|c| {
                let first = c.args.split_whitespace().next().unwrap_or("");
                let name = first.trim_start_matches('@');
                if name.is_empty() {
                    vars.viewer.map(str::to_owned)
                } else {
                    Some(name.to_owned())
                }
            }),
            k if FOLLOWAGE.contains(&k) => command.map(|c| c.followage.to_owned()),
            k if AMOUNT.contains(&k) => vars.amount.map(|n| n.to_string()),
            k if UPTIME.contains(&k) => Some(
                vars.live_for
                    .map_or_else(|| words::OFFLINE.to_owned(), hours_minutes),
            ),
            _ => {
                if let Some(range) = after_prefix(key, RANDOM_PREFIXES) {
                    random(range)
                } else if let Some(options) = after_prefix(key, PICK_PREFIXES) {
                    pick(options)
                } else {
                    after_prefix(key, COUNTER_PREFIXES)
                        .and_then(|name| (vars.counters)(name))
                        .map(|n| n.to_string())
                }
            }
        };
        match value {
            Some(v) => out.push_str(&v),
            None => {
                let typed = &rest[open..open + 1 + close + 1];
                out.push_str(typed);
                if !left.iter().any(|v| v == typed) {
                    left.push(typed.to_owned());
                }
            }
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    let mut text = out.trim();
    if viewer_words {
        text = var::without_viewers_command(template, text);
    }
    let text = (!text.is_empty()).then(|| text.chars().take(MESSAGE_MAX_CHARS).collect());
    Filled { text, left }
}

/// The messages posted in the last `RATE_WINDOW`, the streamer's own included.
#[derive(Default)]
pub(crate) struct RateWindow {
    sent: VecDeque<Instant>,
}

impl RateWindow {
    pub(crate) fn record(&mut self, at: Instant) {
        self.sent.push_back(at);
    }

    /// How long until one more may go out at `now`; zero when it may now.
    pub(crate) fn wait(&mut self, now: Instant) -> Duration {
        while self
            .sent
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= RATE_WINDOW)
        {
            self.sent.pop_front();
        }
        if self.sent.len() < RATE_MAX {
            return Duration::ZERO;
        }
        (self.sent[0] + RATE_WINDOW).saturating_duration_since(now)
    }
}

/// Twitch's IDs of the bot's own messages, kept for `SENT_KEEP` (at most `SENT_MAX`).
#[derive(Default)]
pub(crate) struct SentMessages {
    ids: VecDeque<(Instant, String)>,
}

impl SentMessages {
    pub(crate) fn remember(&mut self, id: String, at: Instant) {
        self.ids.push_back((at, id));
        while self.ids.len() > SENT_MAX {
            self.ids.pop_front();
        }
    }

    pub(crate) fn contains(&mut self, id: &str, now: Instant) -> bool {
        while self
            .ids
            .front()
            .is_some_and(|(t, _)| now.saturating_duration_since(*t) >= SENT_KEEP)
        {
            self.ids.pop_front();
        }
        self.ids.iter().any(|(_, i)| i == id)
    }
}

/// A timer's next time after `now`: every `every` from the stream's `start`, the first one `every` after it.
pub(crate) fn next_due(start: Instant, every: Duration, now: Instant) -> Instant {
    if every.is_zero() {
        return now;
    }
    let first = start + every;
    if now < first {
        return first;
    }
    let passed = now.duration_since(start).as_nanos() / every.as_nanos();
    start + every * (passed as u32 + 1)
}

/// When each command last replied: to anyone (no user ID), and to each viewer (by Twitch user ID); `true` while that
/// reply still waits to be posted.
#[derive(Default)]
pub(crate) struct Cooldowns {
    last: HashMap<(String, Option<String>), (Instant, bool)>,
}

impl Cooldowns {
    /// Whether neither the shared cooldown of command `id` nor `user_id`'s own is still running. One whose reply waits
    /// to be posted has not begun, so it has not run out either.
    pub(crate) fn ready(
        &self,
        id: &str,
        user_id: &str,
        shared: Duration,
        per_viewer: Duration,
        now: Instant,
    ) -> bool {
        let running = |user: Option<&str>, cooldown| {
            self.last
                .get(&(id.to_owned(), user.map(str::to_owned)))
                .is_some_and(|(at, waits)| {
                    let left = now.saturating_duration_since(*at) < cooldown;
                    left || (*waits && !cooldown.is_zero())
                })
        };
        !running(None, shared) && !running(Some(user_id), per_viewer)
    }

    /// Starts both cooldowns of command `id` and says yes, unless either the shared one or `user_id`'s own is still
    /// running (then neither starts again). Entries no cooldown can reach any more are dropped.
    pub(crate) fn take(
        &mut self,
        id: &str,
        user_id: &str,
        shared: Duration,
        per_viewer: Duration,
        now: Instant,
    ) -> bool {
        let longest = Duration::from_secs(COOLDOWN_MAX_SECONDS.into());
        self.last
            .retain(|_, (at, _)| now.saturating_duration_since(*at) < longest);
        if !self.ready(id, user_id, shared, per_viewer, now) {
            return false;
        }
        self.last.insert((id.to_owned(), None), (now, true));
        if !per_viewer.is_zero() {
            self.last
                .insert((id.to_owned(), Some(user_id.to_owned())), (now, true));
        }
        true
    }

    /// The reply [`Self::take`] let through at `taken` was posted at `posted`, which both cooldowns now count from;
    /// `None`: it was not, so neither runs.
    pub(crate) fn settle(
        &mut self,
        id: &str,
        user_id: &str,
        taken: Instant,
        posted: Option<Instant>,
    ) {
        for user in [None, Some(user_id.to_owned())] {
            let key = (id.to_owned(), user);
            // Taken again since: that reply settles its own.
            if self.last.get(&key).is_some_and(|(at, _)| *at == taken) {
                match posted {
                    Some(at) => self.last.insert(key, (at, false)),
                    None => self.last.remove(&key),
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars<'a>(counters: &'a dyn Fn(&str) -> Option<i64>) -> Vars<'a> {
        Vars {
            viewer: Some("小魚"),
            amount: Some(100),
            counters,
            live_for: Some(Duration::from_secs(3 * 3600 + 5 * 60 + 59)),
            command: None,
        }
    }

    fn typed<'a>(counters: &'a dyn Fn(&str) -> Option<i64>, args: &'a str) -> Vars<'a> {
        Vars {
            command: Some(CommandVars {
                args,
                followage: "12 天",
            }),
            ..vars(counters)
        }
    }

    #[test]
    fn command_replies_read_what_the_viewer_typed() {
        let none = |_: &str| None;
        let say = |template: &str, args: &str| render(template, &typed(&none, args)).text;
        assert_eq!(
            say("{觀眾} 抱了 {對象}（{參數}）", "@小明 一下").as_deref(),
            Some("小魚 抱了 小明（@小明 一下）")
        );
        assert_eq!(say("{對象}", "").as_deref(), Some("小魚"));
        assert_eq!(say("{對象}", "@ 你").as_deref(), Some("小魚"));
        assert_eq!(say("[{參數}]", "").as_deref(), Some("[]"));
        assert_eq!(say("追了 {追隨時間}", "").as_deref(), Some("追了 12 天"));
        // A viewer's words are posted, never read as variables.
        assert_eq!(say("{參數}", "{觀眾}").as_deref(), Some("{觀眾}"));
        // Timers and greetings have none of the three.
        assert_eq!(
            render("{參數}{對象}{追隨時間}", &vars(&none))
                .text
                .as_deref(),
            Some("{參數}{對象}{追隨時間}")
        );
    }

    #[test]
    fn what_stays_as_typed_is_listed_once() {
        let counters = |name: &str| (name == "死亡").then_some(7);
        let template = concat!(
            "{觀衆} {args} {random:9-1} {random:1-100000000000000000000} ",
            "{count:沒有} {count:死亡} {user} {觀衆} {未完",
        );
        assert_eq!(
            render(template, &vars(&counters)).left,
            [
                "{觀衆}",
                "{args}",
                "{random:9-1}",
                "{random:1-100000000000000000000}",
                "{count:沒有}",
            ]
        );
        assert!(render("{user} {amount}", &vars(&counters)).left.is_empty());
    }

    #[test]
    fn english_names_fill_in_like_the_chinese_ones() {
        let counters = |name: &str| (name == "死亡").then_some(7);
        let say = |template: &str, args: &str| render(template, &typed(&counters, args)).text;
        for (zh, en) in [
            ("{觀眾}", "{user}"),
            ("{參數}", "{args}"),
            ("{對象}", "{target}"),
            ("{追隨時間}", "{followage}"),
            ("{隨機:5-5}", "{random:5-5}"),
            ("{抽:甲|甲}", "{pick:甲|甲}"),
            ("{計數:死亡}", "{count:死亡}"),
            ("{直播時長}", "{uptime}"),
            ("{數量}", "{amount}"),
        ] {
            let filled = say(zh, "@小明 一下");
            assert_ne!(filled.as_deref(), Some(zh));
            assert_eq!(say(en, "@小明 一下"), filled, "{en}");
        }
        assert_eq!(
            say("{user} {觀眾} {count:死亡} {計數:死亡}", "").as_deref(),
            Some("小魚 小魚 7 7")
        );
        // A viewer's words cannot start a command under either name.
        assert_eq!(say("{args}", "!so x").as_deref(), Some("so x"));
        assert_eq!(say("{target}", "/me").as_deref(), Some("me"));
    }

    #[test]
    fn a_viewers_words_never_start_a_command() {
        let none = |_: &str| None;
        let say = |template: &str, args: &str| render(template, &typed(&none, args)).text;
        assert_eq!(say("{參數}", "!so someone").as_deref(), Some("so someone"));
        assert_eq!(say("  {參數}", "! ! /ban x").as_deref(), Some("ban x"));
        assert_eq!(
            say("{對象} 你好", ".timeout").as_deref(),
            Some("timeout 你好")
        );
        assert_eq!(say("{參數}", "! / ."), None);
        // The streamer's own leading command stays.
        assert_eq!(say(" !so {對象}", "小明").as_deref(), Some("!so 小明"));
        assert_eq!(say("{抽:/me}", "").as_deref(), Some("/me"));
    }

    #[test]
    fn random_and_pick_choose_within_what_was_written() {
        let none = |_: &str| None;
        let say = |template: &str| render(template, &vars(&none)).text.unwrap();
        for _ in 0..50 {
            assert!(["1", "2", "3"].contains(&say("{隨機:1-3}").as_str()));
            assert!(["a", "b"].contains(&say("{抽: a || b }").as_str()));
        }
        assert_eq!(say("{隨機:5-5}"), "5");
        for (range, only) in [
            ("-3--3", "-3"),
            ("-0.5--0.5", "-0.5"),
            ("2-2.00", "2.00"),
            ("-0.0-0", "0.0"),
            ("999999999.000001-999999999.000001", "999999999.000001"),
            ("-999999999--999999999", "-999999999"),
            (
                "18446744073709551615-18446744073709551615",
                "18446744073709551615",
            ),
        ] {
            assert_eq!(say(&format!("{{random:{range}}}")), only);
        }
        for _ in 0..50 {
            assert!(["-2", "-1", "0", "1"].contains(&say("{隨機:-2-1}").as_str()));
            assert!(["-0.1", "0.0", "0.1"].contains(&say("{隨機:-0.1-0.1}").as_str()));
        }
        for typed in [
            "{隨機:9-1}",
            "{隨機:5--5}",
            "{隨機:-1--2}",
            "{隨機:.5-1}",
            "{隨機:1.-2}",
            "{隨機:0.1234567-1}",
            "{隨機:-1000000000-0}",
            "{隨機:0-18446744073709551616}",
            "{隨機:+1-5}",
            "{隨機:1}",
            "{隨機:a-b}",
            "{抽:}",
            "{抽: | }",
            "{抽:{觀眾}|x}",
        ] {
            assert_eq!(say(typed), typed);
        }
    }

    #[test]
    fn followage_names_the_two_largest_units() {
        let at = |s: &str| s.parse::<Timestamp>().unwrap();
        let now = at("2026-03-15T12:00:00Z");
        for (since, text) in [
            ("2026-03-15T01:00:00Z", "不到 1 天"),
            ("2026-03-03T12:00:00Z", "12 天"),
            ("2026-01-10T12:00:00Z", "2 個月 5 天"),
            ("2026-01-15T12:00:00Z", "2 個月"),
            ("2024-12-01T12:00:00Z", "1 年 3 個月"),
            ("2025-03-10T12:00:00Z", "1 年"),
        ] {
            assert_eq!(followage(at(since), now), text, "{since}");
        }
    }

    #[test]
    fn command_names_are_one_word() {
        assert_eq!(command_name(" !discord "), Some("discord".into()));
        assert_eq!(command_name("死亡"), Some("死亡".into()));
        for bad in ["", "!", "a b", "a!b", &"字".repeat(26)] {
            assert_eq!(command_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn variables_are_filled_in_and_unknown_ones_stay() {
        let counters = |name: &str| (name == "死亡次數").then_some(7);
        assert_eq!(
            render(
                " 嗨 {觀眾}，{數量} 點，死了 {計數:死亡次數} 次，開台 {直播時長}，{計數:沒有} {歌單網址} {未完",
                &vars(&counters)
            ).text
            .as_deref(),
            Some("嗨 小魚，100 點，死了 7 次，開台 3:05，{計數:沒有} {歌單網址} {未完")
        );
        let none = |_: &str| None;
        let offline = Vars {
            command: None,
            viewer: None,
            amount: None,
            counters: &none,
            live_for: None,
        };
        assert_eq!(
            render("{觀眾} {數量} {直播時長}", &offline).text.as_deref(),
            Some("{觀眾} {數量} 未開播")
        );
        assert_eq!(render("   ", &offline).text, None);
        assert_eq!(
            render(&"字".repeat(600), &offline)
                .text
                .unwrap()
                .chars()
                .count(),
            MESSAGE_MAX_CHARS
        );
    }

    #[test]
    fn at_most_twenty_messages_go_out_in_any_thirty_seconds() {
        let start = Instant::now();
        let mut window = RateWindow::default();
        for i in 0..RATE_MAX {
            assert_eq!(window.wait(start), Duration::ZERO);
            window.record(start + Duration::from_secs(i as u64));
        }
        let now = start + Duration::from_secs(20);
        // The first one leaves the window 30 s after it went out.
        assert_eq!(window.wait(now), Duration::from_secs(10));
        assert_eq!(window.wait(start + RATE_WINDOW), Duration::ZERO);
    }

    #[test]
    fn the_bot_knows_its_own_messages_for_five_minutes() {
        let start = Instant::now();
        let mut sent = SentMessages::default();
        sent.remember("m1".into(), start);
        assert!(sent.contains("m1", start + Duration::from_secs(299)));
        assert!(!sent.contains("m2", start));
        assert!(!sent.contains("m1", start + SENT_KEEP));
        for i in 0..=SENT_MAX {
            sent.remember(format!("x{i}"), start);
        }
        assert!(!sent.contains("x0", start));
        assert!(sent.contains(&format!("x{SENT_MAX}"), start));
    }

    #[test]
    fn timers_count_their_intervals_from_the_stream_start() {
        let start = Instant::now();
        let five = Duration::from_secs(300);
        assert_eq!(next_due(start, five, start), start + five);
        assert_eq!(
            next_due(start, five, start + Duration::from_secs(299)),
            start + five
        );
        // Exactly on time, or joining mid-stream: the next one after now.
        assert_eq!(next_due(start, five, start + five), start + five * 2);
        assert_eq!(
            next_due(start, five, start + Duration::from_secs(1234)),
            start + five * 5
        );
    }

    #[test]
    fn a_command_cools_down_from_its_last_reply() {
        let start = Instant::now();
        let mut cooldowns = Cooldowns::default();
        let thirty = Duration::from_secs(30);
        let none = Duration::ZERO;
        // Each reply is posted at once.
        let mut take = |id, user, shared, own, at| {
            let ready = cooldowns.take(id, user, shared, own, start + at);
            if ready {
                cooldowns.settle(id, user, start + at, Some(start + at));
            }
            ready
        };
        assert!(take("c", "1", thirty, none, none));
        assert!(!take("c", "2", thirty, none, Duration::from_secs(29)));
        assert!(take("other", "1", thirty, none, none));
        assert!(take("c", "1", thirty, none, thirty));
        assert!(take("none", "1", none, none, none));
        assert!(take("none", "1", none, none, none));

        // Each viewer waits out their own; the others are not held up by it.
        assert!(take("own", "1", none, thirty, none));
        assert!(!take("own", "1", none, thirty, Duration::from_secs(29)));
        assert!(take("own", "2", none, thirty, none));
        assert!(take("own", "1", none, thirty, thirty));

        // A refusal by either starts neither again.
        let minute = Duration::from_secs(60);
        assert!(take("both", "1", thirty, minute, none));
        assert!(!take("both", "1", thirty, minute, thirty));
        assert!(take("both", "2", thirty, minute, thirty));
        assert!(!take("both", "3", thirty, minute, Duration::from_secs(59)));
        assert!(take("both", "1", thirty, minute, minute));

        // From when the reply was posted, and not at all when it was not.
        assert!(cooldowns.take("sent", "1", thirty, minute, start));
        assert!(cooldowns.take("unsent", "1", thirty, minute, start));
        // While it waits to be posted, no other goes out, however short the cooldown.
        assert!(!cooldowns.take("sent", "1", none, thirty, start + minute));
        assert!(!cooldowns.take("sent", "2", thirty, none, start + minute));
        assert!(cooldowns.ready("sent", "1", none, none, start));
        let ten = Duration::from_secs(10);
        cooldowns.settle("sent", "1", start, Some(start + ten));
        cooldowns.settle("unsent", "1", start, None);
        let mut take =
            |id, user, shared, own, at| cooldowns.take(id, user, shared, own, start + at);
        assert!(!take("sent", "2", thirty, minute, thirty));
        assert!(take("sent", "2", thirty, minute, thirty + ten));
        assert!(!take("sent", "1", none, minute, minute));
        assert!(take("unsent", "1", thirty, minute, ten));

        // Nothing is kept past the longest cooldown, not even a reply never heard of again.
        let later = Duration::from_secs(u64::from(COOLDOWN_MAX_SECONDS)) + minute;
        assert!(take("last", "9", none, none, later));
        assert_eq!(cooldowns.last.len(), 1);
    }
}
