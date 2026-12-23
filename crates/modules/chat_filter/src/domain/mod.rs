//! The rules as pure functions over one message (docs/modules/chat-filter.md).

use std::{
    collections::VecDeque,
    ops::RangeInclusive,
    time::{Duration, Instant},
};

use toolkit_core::{
    events::{ChatBadge, ChatMessage, Fragment},
    settings::{ChatFilterAction, ChatFilterExempt, ChatFilterSettings},
};

#[cfg(test)]
mod tests;

pub const TERM_MAX_CHARS: usize = 100;
/// The repeat window holds this many messages at most.
// shortcut: in a very fast chat a long window forgets its oldest messages; hold them per viewer if that shows.
const RECENT_MAX: usize = 1000;
/// Top-level domains a bare `name.tld` counts as a link with. English words that often follow a full stop without a
/// space are left out.
const TLDS: &[&str] = &[
    "ai", "app", "au", "be", "biz", "ca", "cc", "cn", "club", "co", "com", "de", "dev", "fr",
    "fun", "gg", "gift", "gl", "hk", "info", "io", "jp", "kr", "link", "live", "ly", "me", "net",
    "online", "org", "ph", "ru", "sg", "shop", "site", "store", "th", "tk", "top", "tv", "tw",
    "uk", "vip", "vn", "xyz",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Terms,
    Links,
    Repeats,
    Emotes,
    Caps,
    Chars,
}

impl Rule {
    /// As records and the API name it (the settings' own keys).
    pub fn key(self) -> &'static str {
        match self {
            Self::Terms => "terms",
            Self::Links => "links",
            Self::Repeats => "repeats",
            Self::Emotes => "emotes",
            Self::Caps => "caps",
            Self::Chars => "chars",
        }
    }
}

/// Twitch's longest timeout: 14 days.
pub const TIMEOUT_MAX_SECONDS: u32 = 14 * 24 * 60 * 60;

/// What each rule's numbers may be, in seconds, times or characters.
pub const REPEATS_SECONDS: RangeInclusive<u32> = 1..=3600;
pub const REPEATS_TIMES: RangeInclusive<u32> = 2..=100;
pub const EMOTES_COUNT: RangeInclusive<u32> = 1..=500;
pub const CAPS_COUNT: RangeInclusive<u32> = 5..=500;
pub const CHARS_COUNT: RangeInclusive<u32> = 3..=500;
/// A rule's timeout.
const TIMEOUT: RangeInclusive<u32> = 1..=TIMEOUT_MAX_SECONDS;

/// What is done, lightest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Penalty {
    Delete,
    Timeout(u32),
    Ban,
}

impl Penalty {
    pub fn key(self) -> &'static str {
        match self {
            Self::Delete => "delete",
            Self::Timeout(_) => "timeout",
            Self::Ban => "ban",
        }
    }
}

fn penalty(rule: Rule, s: &ChatFilterSettings) -> Penalty {
    let (action, seconds) = match rule {
        Rule::Terms => (s.terms.action, s.terms.timeout_seconds),
        Rule::Links => (s.links.action, s.links.timeout_seconds),
        Rule::Repeats => (s.repeats.action, s.repeats.timeout_seconds),
        Rule::Emotes => (s.emotes.action, s.emotes.timeout_seconds),
        Rule::Caps => (s.caps.action, s.caps.timeout_seconds),
        Rule::Chars => (s.chars.action, s.chars.timeout_seconds),
    };
    match action {
        ChatFilterAction::Delete => Penalty::Delete,
        ChatFilterAction::Timeout => Penalty::Timeout(seconds),
        ChatFilterAction::Ban => Penalty::Ban,
    }
}

/// The one thing to do about a message: the heaviest of its broken rules (the first of equals), and that rule.
pub fn verdict(rules: &[Rule], settings: &ChatFilterSettings) -> Option<(Rule, Penalty)> {
    rules
        .iter()
        .map(|&rule| (rule, penalty(rule, settings)))
        .reduce(|worst, next| if next.1 > worst.1 { next } else { worst })
}

/// A value the settings can't be saved with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Limit,
    Term,
    Url,
}

/// Whether the message alone shows that nothing is done about the sender: the channel's broadcaster, an ID the Host
/// lists, or a role its own badges show (never a stored role, which may be out of date). Custom groups are not on the
/// message; they are looked up only once it breaks a rule.
pub fn exempt(m: &ChatMessage, always: &[String], ticked: &ChatFilterExempt) -> bool {
    m.from_broadcaster()
        || always.contains(&m.user_id)
        || m.badges.iter().any(|b| match b {
            ChatBadge::Broadcaster | ChatBadge::Moderator => true,
            ChatBadge::Vip => ticked.vips,
            ChatBadge::Subscriber => ticked.subscribers,
        })
}

/// Zero-width, direction and other characters that don't show, used to slip words past a filter.
fn invisible(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{34f}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
        | '\u{e0000}'..='\u{e007f}')
}

/// `text` as compared: invisible characters gone, full-width ASCII as ASCII.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !invisible(*c))
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            '\u{3000}' => ' ',
            c => c,
        })
        .collect()
}

/// What the viewer typed: emotes and @mentions are left out, each as a space so words don't join.
fn typed(m: &ChatMessage) -> String {
    if m.fragments.is_empty() {
        return plain(&m.text);
    }
    let text: String = m
        .fragments
        .iter()
        .map(|f| match f {
            Fragment::Text(text) => text.as_str(),
            Fragment::Emote { .. } | Fragment::Mention(_) => " ",
        })
        .collect();
    plain(&text)
}

/// Lowercase, with runs of spaces as one.
fn words(text: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        let c = if c.is_whitespace() { ' ' } else { c };
        if c != ' ' || out.last() != Some(&' ') {
            out.push(c);
        }
    }
    out
}

fn latin(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// Whether `term` is in `text` (both as [`words`] gives them). A Latin letter or digit at either end of the term needs
/// a word boundary there unless a `*` stands there; `*` also stands for any characters of one word in between.
fn has_term(text: &[char], term: &[char]) -> bool {
    let open_start = term.first() == Some(&'*');
    let open_end = term.last() == Some(&'*');
    let pieces: Vec<&[char]> = term
        .split(|c| *c == '*')
        .filter(|p| !p.is_empty())
        .collect();
    let Some((first, rest)) = pieces.split_first() else {
        return false;
    };
    // Every place a match of the pieces so far can end, all at once: a term then costs no more than the message times
    // its pieces, however many `*` it has.
    let mut ends = vec![false; text.len() + 1];
    for at in 0..text.len() {
        if text[at..].starts_with(first)
            && (open_start || !latin(first[0]) || at == 0 || !latin(text[at - 1]))
        {
            ends[at + first.len()] = true;
        }
    }
    let mut last = first[first.len() - 1];
    for next in rest {
        let mut after = vec![false; text.len() + 1];
        // Whether an earlier match ends in this word, so that a `*` reaches from it to here.
        let mut reached = false;
        for at in 0..text.len() {
            reached |= ends[at];
            if reached && text[at..].starts_with(next) {
                after[at + next.len()] = true;
            }
            reached &= text[at] != ' ';
        }
        (ends, last) = (after, next[next.len() - 1]);
    }
    ends.iter().enumerate().any(|(end, hit)| {
        *hit && (open_end || !latin(last) || text.get(end).is_none_or(|c| !latin(*c)))
    })
}

/// Whether `host` is one of `allowed` or under one. What no host name holds (`evil.com=.allowed.com`) is not: the link may
/// end before it.
fn covered(host: &str, allowed: &[String]) -> bool {
    let label = |l: &str| {
        !l.is_empty()
            && l.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    };
    allowed.iter().any(|d| {
        host.strip_suffix(d.as_str()).is_some_and(|sub| {
            sub.is_empty()
                || sub
                    .strip_suffix('.')
                    .is_some_and(|sub| sub.split('.').all(label))
        })
    })
}

/// The host a link's text after any scheme names: up to the path, past any `user@`, without a port.
fn authority(rest: &str) -> &str {
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let host = &rest[..end];
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    host.trim_matches(|c: char| !c.is_ascii_alphanumeric())
}

/// All that follows the `:` right behind the host `authority` finds, none without one.
fn behind_host(rest: &str) -> Option<&str> {
    let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
    let host = rest[..end].rfind('@').map_or(0, |at| at + 1);
    let colon = rest[host..end].find(':')?;
    Some(&rest[host + colon + 1..])
}

/// Whether what follows a host's `:` is a port, with or without a path.
fn is_port(rest: &str) -> bool {
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    after.is_empty() || after.starts_with(['/', '\\', '?', '#'])
}

/// What a scheme leads to, past the further slashes a browser skips: `https:///evil.com`.
fn after_scheme(rest: &str) -> &str {
    rest.trim_start_matches(['/', '\\'])
}

/// Whether what a scheme leads to is a host no allowed domain can name: non-ASCII, or an IPv6 address.
fn never_allowed(rest: &str) -> bool {
    let rest = after_scheme(rest);
    let end = rest
        .find(|c: char| "/?#\\".contains(c) || c.is_whitespace())
        .unwrap_or(rest.len());
    let host = rest[..end].rsplit('@').next().unwrap_or(rest);
    let foreign = |s: &str| {
        s.chars()
            .next()
            .is_some_and(|c| !c.is_ascii() && c.is_alphanumeric())
    };
    let ipv6 = host
        .strip_prefix('[')
        .and_then(|h| h.split_once(']'))
        .is_some_and(|(ip, _)| ip.parse::<std::net::Ipv6Addr>().is_ok());
    foreign(rest) || foreign(host) || ipv6
}

fn domain_labels(host: &str) -> Option<Vec<&str>> {
    let labels: Vec<&str> = host.split('.').collect();
    let fine = labels.len() >= 2
        && labels
            .iter()
            .all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    fine.then_some(labels)
}

/// `host` up to its listed ending when `-` or `_` runs on from there: `evil.com-1` and `evil.com_hi` name `evil.com`.
fn up_to_ending(host: &str) -> &str {
    let last = host.rfind('.').map_or(0, |dot| dot + 1);
    match host[last..].find(['-', '_']) {
        Some(at) if TLDS.contains(&&host[last..last + at]) => &host[..last + at],
        _ => host,
    }
}

/// Whether the last part of a path can be a file's name: `evil.com?x=1` and `evil.com..logo.ai` still name a host.
fn is_file_name(part: &str) -> bool {
    let name = part.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
    !name.contains([':', '?', '#', '=']) && !name.contains("..")
}

/// Whether one run of URL characters (lowercase) links somewhere not allowed.
fn unlisted(chunk: &str, allowed: &[String]) -> bool {
    let scheme = ["http://", "https://"]
        .iter()
        .filter_map(|s| chunk.find(s).map(|at| (at, at + s.len())))
        .min();
    if let Some((at, after)) = scheme {
        let rest = after_scheme(&chunk[after..]);
        let host = authority(rest);
        // What stands before the scheme is a link of its own (`evil.com/http://allowed.com`), and so is what stands in
        // the port's place (`http://allowed.com:evil.com`).
        return (!host.is_empty() && !covered(host, allowed))
            || behind_host(rest).is_some_and(|r| !is_port(r) && unlisted(r, allowed))
            || unlisted(&chunk[..at], allowed);
    }
    let chunk = chunk.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    // The last part of a Windows path (`c:/art/logo.ai`, `c:\\\\art`) is a file, but not one with a slash behind it.
    if let [drive, b':', b'/' | b'\\', path @ ..] = chunk.as_bytes()
        && drive.is_ascii_alphabetic()
    {
        let mut parts = path
            .split(|b| matches!(b, b'/' | b'\\'))
            .filter_map(|f| std::str::from_utf8(f).ok().filter(|f| !f.is_empty()))
            .peekable();
        let mut first = true;
        while let Some(part) = parts.next() {
            let file = !first
                && parts.peek().is_none()
                && !path.ends_with(b"/")
                && !path.ends_with(b"\\")
                && is_file_name(part);
            if !file && unlisted(part, allowed) {
                return true;
            }
            first = false;
        }
        return false;
    }
    // Up to the first of these; the rest is looked at below.
    let (before, rest) = match chunk.split_once([':', '/', '\\', '?', '#', '=']) {
        Some((before, rest)) => (before, Some(rest)),
        None => (chunk, None),
    };
    // Whether the last host, the one the rest follows, is a link.
    let mut linked = false;
    // `hi...evil.com`, `evil.com!1` and `evil.com@hi` name `evil.com`.
    for whole in before
        .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '-' | '_'))
        .flat_map(|h| h.split(".."))
    {
        let whole = whole.trim_matches(['.', '-', '_']);
        let host = up_to_ending(whole);
        let is_link = domain_labels(host).is_some_and(|labels| {
            labels[0] == "www" || TLDS.contains(labels.last().expect("two labels"))
        });
        let is_allowed = covered(host, allowed);
        if is_link && !is_allowed {
            return true;
        }
        // An allowed host is a link whatever its ending.
        linked = (is_link || is_allowed) && host == whole;
    }
    // Behind a link's own host its port and path are not looked at; behind anything else (`dc:evil.com`,
    // `yt/evil.com`, `allowed.com:evil.com`, `allowed.com..1/evil.com`) the rest is.
    let Some(rest) = rest else {
        return false;
    };
    // So is the end of `art/logo.ai`, of all listed endings the only common one of a file.
    let file = chunk[before.len()..].starts_with(['/', '\\'])
        && !rest.contains(['/', '\\'])
        && is_file_name(rest)
        && rest
            .trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
            .ends_with(".ai");
    let its_own = linked
        && match chunk.as_bytes()[before.len()] {
            b':' => is_port(rest),
            // No path begins there: `allowed.com=1/evil.com`.
            b'=' => false,
            _ => true,
        };
    !its_own && !file && unlisted(rest, allowed)
}

/// Whether `text` holds a link no allowed domain covers.
fn has_unlisted_link(text: &str, allowed: &[String]) -> bool {
    let text = text.to_lowercase();
    // Such a host is split apart below, so it is looked for in the whole text.
    let foreign = ["http://", "https://"].iter().any(|s| {
        text.match_indices(s)
            .any(|(at, _)| never_allowed(&text[at + s.len()..]))
    });
    foreign
        || text
            .split(|c: char| !c.is_ascii_graphic() || ",;\"'<>()[]{}|".contains(c))
            .any(|chunk| unlisted(chunk, allowed))
}

/// At least `count` English letters, every one upper case.
fn all_caps(text: &str, count: u32) -> bool {
    let mut letters = text.chars().filter(char::is_ascii_alphabetic);
    let mut seen = 0;
    letters.all(|c| {
        seen += 1;
        c.is_ascii_uppercase()
    }) && seen >= count
}

/// The same character (either case) `count` times in a row; spaces don't count.
fn same_char(text: &str, count: u32) -> bool {
    let (mut last, mut run) = (' ', 0);
    text.to_lowercase().chars().any(|c| {
        run = if c == last { run + 1 } else { 1 };
        last = c;
        !c.is_whitespace() && run >= count
    })
}

/// What viewers said lately, for the repeat rule; in memory only.
#[derive(Debug, Default)]
pub struct Recent(VecDeque<(Instant, String, String)>);

impl Recent {
    /// Takes in one message and says how often the viewer has now sent that sentence within `window`.
    fn count(&mut self, user_id: &str, text: &str, window: Duration, now: Instant) -> u32 {
        while self
            .0
            .front()
            .is_some_and(|(at, ..)| now.duration_since(*at) > window)
        {
            self.0.pop_front();
        }
        let sentence: String = text.chars().filter(|c| !invisible(*c)).collect();
        let sentence = sentence.trim().to_ascii_lowercase();
        if sentence.is_empty() {
            return 0;
        }
        let before = self
            .0
            .iter()
            .filter(|(_, user, said)| user == user_id && *said == sentence)
            .count() as u32;
        if self.0.len() >= RECENT_MAX {
            self.0.pop_front();
        }
        self.0.push_back((now, user_id.to_owned(), sentence));
        before + 1
    }
}

/// Every rule that is on and that `m` breaks. `recent` takes the message in while the repeat rule is on.
pub fn broken(
    m: &ChatMessage,
    settings: &ChatFilterSettings,
    recent: &mut Recent,
    now: Instant,
) -> Vec<Rule> {
    let mut rules = Vec::new();
    let typed = typed(m);
    if settings.terms.enabled {
        let text = words(&typed);
        if settings
            .blocked_terms
            .iter()
            .any(|term| has_term(&text, &words(&plain(term))))
        {
            rules.push(Rule::Terms);
        }
    }
    if settings.links.enabled && has_unlisted_link(&typed, &settings.allowed_urls) {
        rules.push(Rule::Links);
    }
    let repeats = &settings.repeats;
    if repeats.enabled {
        let window = Duration::from_secs(repeats.seconds.into());
        if recent.count(&m.user_id, &m.text, window, now) >= repeats.times {
            rules.push(Rule::Repeats);
        }
    }
    let emotes = m
        .fragments
        .iter()
        .filter(|f| matches!(f, Fragment::Emote { .. }))
        .count();
    if settings.emotes.enabled && emotes > settings.emotes.count as usize {
        rules.push(Rule::Emotes);
    }
    if settings.caps.enabled && all_caps(&typed, settings.caps.count) {
        rules.push(Rule::Caps);
    }
    if settings.chars.enabled && same_char(&typed, settings.chars.count) {
        rules.push(Rule::Chars);
    }
    rules
}

/// An allowed address as kept: the domain only, without a scheme, `www.` or path.
fn allowed_domain(input: &str) -> Option<String> {
    let text = plain(input).trim().to_lowercase();
    let rest = ["http://", "https://"]
        .iter()
        .find_map(|s| text.strip_prefix(s))
        .unwrap_or(&text);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].strip_prefix("www.").unwrap_or(&rest[..end]);
    let host = host.strip_suffix('.').unwrap_or(host);
    domain_labels(host)?;
    Some(host.to_owned())
}

/// Checks the limits and tidies both lists in place (trimmed, no repeats).
pub fn check(s: &mut ChatFilterSettings) -> Result<(), Invalid> {
    let limits = [
        (s.repeats.seconds, REPEATS_SECONDS),
        (s.repeats.times, REPEATS_TIMES),
        (s.emotes.count, EMOTES_COUNT),
        (s.caps.count, CAPS_COUNT),
        (s.chars.count, CHARS_COUNT),
        (s.terms.timeout_seconds, TIMEOUT),
        (s.links.timeout_seconds, TIMEOUT),
        (s.repeats.timeout_seconds, TIMEOUT),
        (s.emotes.timeout_seconds, TIMEOUT),
        (s.caps.timeout_seconds, TIMEOUT),
        (s.chars.timeout_seconds, TIMEOUT),
    ];
    if limits.iter().any(|(value, range)| !range.contains(value)) {
        return Err(Invalid::Limit);
    }
    let mut terms: Vec<String> = Vec::new();
    for term in &s.blocked_terms {
        let term = term.trim();
        let compared = plain(term);
        if compared
            .trim_matches(|c: char| c == '*' || c.is_whitespace())
            .is_empty()
            || term.chars().count() > TERM_MAX_CHARS
        {
            return Err(Invalid::Term);
        }
        if !terms.iter().any(|t| words(&plain(t)) == words(&compared)) {
            terms.push(term.to_owned());
        }
    }
    let mut urls: Vec<String> = Vec::new();
    for url in &s.allowed_urls {
        let domain = allowed_domain(url).ok_or(Invalid::Url)?;
        if !urls.contains(&domain) {
            urls.push(domain);
        }
    }
    let mut groups: Vec<String> = Vec::new();
    for id in &s.exempt.groups {
        if !id.is_empty() && !groups.contains(id) {
            groups.push(id.clone());
        }
    }
    s.blocked_terms = terms;
    s.allowed_urls = urls;
    s.exempt.groups = groups;
    Ok(())
}
