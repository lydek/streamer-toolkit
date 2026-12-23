use std::time::{Duration, Instant};

use toolkit_core::{
    events::{ChatBadge, ChatMessage, Fragment},
    settings::{ChatFilterAction, ChatFilterExempt, ChatFilterSettings},
};

use super::*;

fn message(fragments: Vec<Fragment>) -> ChatMessage {
    let text = fragments
        .iter()
        .map(|f| match f {
            Fragment::Text(t) | Fragment::Mention(t) => t.as_str(),
            Fragment::Emote { text, .. } => text.as_str(),
        })
        .collect();
    ChatMessage {
        id: "m".into(),
        broadcaster_id: "42".into(),
        user_id: "7".into(),
        user_login: "viewer".into(),
        user_name: "Viewer".into(),
        color: None,
        text,
        fragments,
        badges: vec![],
        highlighted: false,
        bits: 0,
        reply: None,
        twitch_badges: Vec::new(),
        shared_from: None,
        sent_at: "2026-12-13T10:00:00Z".into(),
    }
}

fn said(text: &str) -> ChatMessage {
    message(vec![Fragment::Text(text.into())])
}

fn emotes(n: usize) -> Vec<Fragment> {
    let emote = || Fragment::Emote {
        id: "25".into(),
        text: "LUL".into(),
    };
    (0..n)
        .flat_map(|_| [emote(), Fragment::Text(" ".into())])
        .collect()
}

fn hits(settings: &ChatFilterSettings, m: &ChatMessage) -> Vec<Rule> {
    broken(m, settings, &mut Recent::default(), Instant::now())
}

#[test]
fn blocked_terms_need_whole_latin_words_and_any_part_of_other_scripts() {
    let mut s = ChatFilterSettings::default();
    s.terms.enabled = true;
    for (term, text, hit) in [
        ("spoil", "no SPOIL please", true),
        ("spoil", "這是spoiler啦", false),
        ("spoil", "這是spoil啦", true),
        ("spoil", "spoiled", false),
        ("*spoil*", "這是spoiler啦", true),
        ("spoil*", "spoilers", true),
        ("spoil*", "unspoil", false),
        ("*spoil", "unspoil", true),
        ("buy*now", "buyitnow", true),
        ("buy*now", "buy it now", false),
        ("free followers", "FREE   followers!", true),
        ("買粉", "便宜買粉加我", true),
        ("spoil", "ｓｐｏｉｌ", true),
        ("spoil", "sp\u{200b}oil", true),
        ("a*b*c", "a1b2c", true),
        ("a*b*c", "a1b 2c", false),
        ("buy*now", "buy a buyitnow", true),
        ("abc", "@abc", true),
    ] {
        s.blocked_terms = vec![term.into()];
        assert_eq!(!hits(&s, &said(text)).is_empty(), hit, "{term} in {text}");
    }
}

#[test]
fn a_term_with_many_stars_stays_quick_on_a_long_message() {
    let mut s = ChatFilterSettings::default();
    s.terms.enabled = true;
    s.blocked_terms = vec!["a*a*a*a*a*a*a*a*a*a*b".into()];
    let long = "a".repeat(500);
    assert!(hits(&s, &said(&long)).is_empty());
    assert!(!hits(&s, &said(&(long + "b"))).is_empty());
}

#[test]
fn a_link_is_unlisted_unless_its_own_host_is_allowed() {
    let mut s = ChatFilterSettings::default();
    s.links.enabled = true;
    s.allowed_urls = vec!["youtube.com".into(), "vt.social".into()];
    for (text, hit) in [
        ("vt.social/@abc@misskey.io", false),
        ("http://evil.example", true),
        ("https://abc", true),
        ("www.abc.zzz", true),
        ("abc.com", true),
        ("看abc.com.tw喔", true),
        ("EVIL.COM", true),
        ("discord.gg/abc", true),
        ("加我:discord.gg/abc", true),
        ("DC:discord.gg/abc", true),
        ("看/evil.com", true),
        ("yt/evil.com", true),
        ("hi...evil.com", true),
        ("yt:youtube.com/x", false),
        (":D a/b 12:30", false),
        ("C:/art/logo.ai D:\\music\\it.is.me", false),
        ("art/logo.ai /home/me/logo.ai!", false),
        ("art/logo.ai? C:/art/logo.ai...", false),
        ("x/evil.ai/join", true),
        ("x/evil.com..logo.ai", true),
        ("x/evil.com?logo.ai", true),
        ("c:/a/evil.com?x=1", true),
        ("c:/a/evil.com=1", true),
        ("c:/a/evil.com=youtube.com", true),
        ("evil.com=1", true),
        ("youtube.com=1/evil.com", true),
        ("youtube.com=.evil.com", true),
        ("https://youtube.com=.evil.com", true),
        ("youtube.com=1", false),
        ("https://evil.com=.youtube.com", true),
        ("https://evil.com..youtube.com", true),
        ("https://evil.com!.youtube.com", true),
        ("evil.com!.youtube.com", true),
        ("evil.com!1", true),
        ("youtube.com..1/evil.com", true),
        ("youtube.com!1/evil.com", true),
        ("hi..youtube.com/evil.com", false),
        ("https://a_b.youtube.com/evil.com", false),
        ("a_b.youtube.com/evil.com", false),
        ("evil.com@", true),
        ("evil.com@hi", true),
        ("evil.com@youtube.com", true),
        ("evil.com-1", true),
        ("evil.com_hi", true),
        ("youtube.com-1/evil.com", true),
        ("x_youtube.com/evil.com", true),
        ("youtube.com-1 youtube.com_hi", false),
        ("me@youtube.com/evil.com", false),
        ("youtube.com./watch?v=evil.com", false),
        ("my_logo.ai o_o.me C:/my_site.com/a.txt", false),
        ("v=youtube.com/watch?v=evil.com", false),
        ("a=1 x=3.5", false),
        ("c:/a/x:evil.com", true),
        ("c:/a/evil.com..x", true),
        ("c:/a/evil.com/ D:/art/", true),
        ("c:\\a\\discord.gg\\", true),
        ("D:/art/ C:\\art\\", false),
        ("c:/evil.com/x", true),
        ("c:/x/discord.gg/abc", true),
        ("c:/./discord.gg/abc", true),
        ("c://evil.com", true),
        ("c:\\\\evil.com", true),
        ("C:\\\\art\\\\logo.ai", false),
        ("https://youtube.com!https://evil.com", true),
        ("http://例子.測試", true),
        ("youtube.com:discord.gg/abc", true),
        ("youtube.com:8080.evil.com", true),
        ("youtube.com:8080/evil.com", false),
        ("https://youtube.com:discord.gg/abc", true),
        ("https://youtube.com:8080.evil.com", true),
        ("https://youtube.com:8080/evil.com", false),
        ("https://youtube.com:", false),
        ("https://user:discord.gg@youtube.com/a", false),
        ("youtube.com:D", false),
        ("notyoutube.com", true),
        ("youtube.com.evil.com", true),
        ("https://youtube.com@evil.com", true),
        ("https://evil.com\\@youtube.com", true),
        ("evil.com/http://youtube.com", true),
        ("youtube.com,evil.com", true),
        ("https:///evil.com", true),
        ("https://\\/evil.com", true),
        ("https://[2001:db8::1]/", true),
        ("https://youtube.com@[::1]:8080", true),
        ("https://youtube.com@例子.測試", true),
        ("https:///youtube.com/x", false),
        ("3.5", false),
        ("hi.how", false),
        ("e.g. node.js", false),
        ("www...", false),
        ("youtube.com", false),
        ("m.youtube.com/watch?v=evil.com", false),
        ("看https://YouTube.com/x。", false),
        ("(youtube.com)", false),
    ] {
        assert_eq!(!hits(&s, &said(text)).is_empty(), hit, "{text}");
    }
}

#[test]
fn a_repeat_counts_per_viewer_within_the_window() {
    let mut s = ChatFilterSettings::default();
    s.repeats.enabled = true;
    (s.repeats.seconds, s.repeats.times) = (30, 3);
    let mut recent = Recent::default();
    let start = Instant::now();
    let mut send = |user: &str, text: &str, at: u64| {
        let m = ChatMessage {
            user_id: user.into(),
            ..said(text)
        };
        !broken(&m, &s, &mut recent, start + Duration::from_secs(at)).is_empty()
    };
    assert!(!send("7", "Hello", 0));
    assert!(!send("7", " hello\u{e0000} ", 1));
    assert!(!send("8", "hello", 2), "another viewer");
    assert!(!send("7", "other", 3));
    assert!(send("7", "HELLO", 4), "the third time");
    assert!(
        !send("7", "hello", 40),
        "the earlier ones have left the window"
    );
}

#[test]
fn each_count_rule_triggers_at_its_limit_and_not_below() {
    let mut s = ChatFilterSettings::default();
    s.emotes.enabled = true;
    s.emotes.count = 2;
    assert!(hits(&s, &message(emotes(2))).is_empty(), "N is allowed");
    assert_eq!(hits(&s, &message(emotes(3))), [Rule::Emotes]);

    let mut s = ChatFilterSettings::default();
    s.caps.enabled = true;
    s.caps.count = 5;
    assert!(hits(&s, &said("ABCD 中文 123")).is_empty());
    assert_eq!(hits(&s, &said("ABCD E")), [Rule::Caps]);
    assert!(hits(&s, &said("ABCDEf")).is_empty(), "not all upper case");
    // Emotes and mentions are not the viewer's shouting.
    let mut parts = emotes(3);
    parts.push(Fragment::Mention("@ABCDEF".into()));
    parts.push(Fragment::Text(" OK".into()));
    assert!(hits(&s, &message(parts)).is_empty());

    let mut s = ChatFilterSettings::default();
    s.chars.enabled = true;
    s.chars.count = 4;
    assert!(hits(&s, &said("哈哈哈 aaa    ")).is_empty());
    assert_eq!(hits(&s, &said("哈哈哈哈")), [Rule::Chars]);
    assert_eq!(hits(&s, &said("aAaA")), [Rule::Chars]);
    assert!(
        hits(&s, &message(emotes(12))).is_empty(),
        "spaces between emotes"
    );
}

#[test]
fn only_the_heaviest_action_of_the_broken_rules_is_taken() {
    let mut s = ChatFilterSettings::default();
    assert_eq!(verdict(&[], &s), None);
    assert_eq!(
        verdict(&[Rule::Terms, Rule::Repeats, Rule::Chars], &s),
        Some((Rule::Repeats, Penalty::Timeout(60))),
        "the defaults: the longer of the two timeouts"
    );
    s.links.action = ChatFilterAction::Ban;
    assert_eq!(
        verdict(&[Rule::Terms, Rule::Links, Rule::Repeats], &s),
        Some((Rule::Links, Penalty::Ban))
    );
    assert_eq!(
        verdict(&[Rule::Terms, Rule::Emotes], &s),
        Some((Rule::Terms, Penalty::Delete))
    );
}

#[test]
fn a_timeout_is_from_one_second_to_fourteen_days() {
    for (seconds, fine) in [(0, false), (1, true), (1_209_600, true), (1_209_601, false)] {
        let mut s = ChatFilterSettings::default();
        s.caps.timeout_seconds = seconds;
        assert_eq!(check(&mut s).is_ok(), fine, "{seconds}");
    }
}

#[test]
fn nothing_is_on_by_default() {
    let s = ChatFilterSettings {
        blocked_terms: vec!["SHOUT".into()],
        ..Default::default()
    };
    assert!(hits(&s, &said("SHOUTTTTTTTTTTTTTTTT abc.com")).is_empty());
}

#[test]
fn the_broadcaster_listed_ids_and_badged_roles_are_exempt() {
    let ticked = ChatFilterExempt::default();
    assert!(!exempt(&said("x"), &[], &ticked));
    assert!(exempt(&said("x"), &["7".into()], &ticked));
    let own = ChatMessage {
        user_id: "42".into(),
        ..said("x")
    };
    assert!(exempt(&own, &[], &ticked));
    let simulated = ChatMessage {
        user_id: String::new(),
        broadcaster_id: String::new(),
        ..said("x")
    };
    assert!(
        !exempt(&simulated, &[], &ticked),
        "no broadcaster ID is not the broadcaster"
    );
    for badge in [ChatBadge::Moderator, ChatBadge::Vip, ChatBadge::Subscriber] {
        let m = ChatMessage {
            badges: vec![badge],
            ..said("x")
        };
        assert!(exempt(&m, &[], &ticked), "{badge:?}");
    }
    let nobody = ChatFilterExempt {
        vips: false,
        subscribers: false,
        ..ticked
    };
    for (badge, left_alone) in [
        (ChatBadge::Broadcaster, true),
        (ChatBadge::Moderator, true),
        (ChatBadge::Vip, false),
        (ChatBadge::Subscriber, false),
    ] {
        let m = ChatMessage {
            badges: vec![badge],
            ..said("x")
        };
        assert_eq!(exempt(&m, &[], &nobody), left_alone, "{badge:?}");
    }
}

#[test]
fn settings_below_a_minimum_or_with_a_bad_entry_are_refused_and_lists_tidied() {
    let set = |change: fn(&mut ChatFilterSettings)| {
        let mut s = ChatFilterSettings::default();
        change(&mut s);
        check(&mut s).map(|()| s)
    };
    assert!(set(|_| {}).is_ok(), "the defaults");
    assert_eq!(set(|s| s.repeats.times = 1), Err(Invalid::Limit));
    assert_eq!(set(|s| s.chars.count = 2), Err(Invalid::Limit));
    assert_eq!(set(|s| s.caps.count = 4), Err(Invalid::Limit));
    assert!(set(|s| (s.repeats.times, s.chars.count, s.caps.count) = (2, 3, 5)).is_ok());
    assert_eq!(
        set(|s| s.blocked_terms = vec!["**".into()]),
        Err(Invalid::Term)
    );
    assert_eq!(
        set(|s| s.blocked_terms = vec![" ".into()]),
        Err(Invalid::Term)
    );
    assert_eq!(
        set(|s| s.allowed_urls = vec!["youtube".into()]),
        Err(Invalid::Url)
    );
    let tidy = set(|s| {
        s.blocked_terms = vec![" Spam ".into(), "spam".into()];
        s.allowed_urls = vec!["https://www.YouTube.com/c/x".into(), "youtube.com".into()];
    })
    .unwrap();
    assert_eq!(tidy.blocked_terms, ["Spam"]);
    assert_eq!(tidy.allowed_urls, ["youtube.com"]);
}
