//! What a clip reference may be (thin module: simple checks, no aggregates).

/// Longest clip ID accepted, in characters.
const ID_MAX: usize = 100;
/// Most clips waiting in the queue.
pub(crate) const QUEUE_MAX: usize = 50;

/// A clip as Helix Get Clips describes it. `title` and `broadcaster_name` are third-party text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub id: String,
    pub title: String,
    pub broadcaster_name: String,
    /// The channel's Twitch user ID, for looking up its labels.
    pub broadcaster_id: String,
    pub duration_ms: u64,
    /// The channel's content classification labels when it was looked up; any of them may open Twitch's warning.
    pub labels: Vec<String>,
}

/// A Twitch clip ID: letters, digits, `_` and `-` only, so it is safe in a URL query as is. Only parsing makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipId(String);

impl ClipId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn new(id: &str) -> Option<Self> {
        let valid = (1..=ID_MAX).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        valid.then(|| Self(id.to_owned()))
    }
}

/// The clip ID in a Twitch clip URL (`clips.twitch.tv/<id>`, `clips.twitch.tv/embed?clip=<id>` or
/// `twitch.tv/<channel>/clip/<id>`, with or without `https://`), or a bare clip ID. `None` for anything else.
pub(crate) fn parse_clip_id(input: &str) -> Option<ClipId> {
    let input = input.trim();
    let rest = input
        .strip_prefix("https://")
        .or_else(|| input.strip_prefix("http://"))
        .unwrap_or(input);
    let Some((host, path)) = rest.split_once('/') else {
        return ClipId::new(rest);
    };
    let path = path.split('#').next().unwrap_or_default();
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let id = match (host.to_ascii_lowercase().as_str(), segments.as_slice()) {
        ("clips.twitch.tv", ["embed"]) => query.split('&').find_map(|p| p.strip_prefix("clip="))?,
        ("clips.twitch.tv", [id]) => *id,
        ("twitch.tv" | "www.twitch.tv" | "m.twitch.tv", [_channel, "clip", id]) => *id,
        _ => return None,
    };
    ClipId::new(id)
}

/// A Twitch login (`twitch`, `@twitch` or `twitch.tv/twitch`, with or without `https://`), lowercased: 1–25
/// letters, digits and `_`, so it is safe in a URL query as is. `None` for anything else.
pub(crate) fn parse_login(input: &str) -> Option<String> {
    let input = input.trim();
    let rest = input
        .strip_prefix("https://")
        .or_else(|| input.strip_prefix("http://"))
        .unwrap_or(input);
    let login = match rest.split_once('/') {
        Some((host, path))
            if matches!(
                host.to_ascii_lowercase().as_str(),
                "twitch.tv" | "www.twitch.tv" | "m.twitch.tv"
            ) =>
        {
            path.strip_suffix('/').unwrap_or(path)
        }
        Some(_) => return None,
        None => rest.strip_prefix('@').unwrap_or(rest),
    };
    let valid = (1..=toolkit_core::twitch::MAX_LOGIN_LEN).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    valid.then(|| login.to_ascii_lowercase())
}

/// A moderator chat command of the SO page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ChatCommand {
    /// `!so <login>`: a shoutout and the channel's clip.
    Shoutout(String),
    /// `!replay`: the current or last clip again.
    Replay,
}

/// The command `text` starts with (ignoring case); `!so` needs a valid login after it. `None` for anything else.
pub(crate) fn chat_command(text: &str) -> Option<ChatCommand> {
    let mut words = text.split_whitespace();
    let first = words.next()?.strip_prefix('!')?.to_lowercase();
    match first.as_str() {
        "so" => parse_login(words.next()?).map(ChatCommand::Shoutout),
        "replay" => Some(ChatCommand::Replay),
        _ => None,
    }
}

/// The most viewed clip no longer than `max_ms`; the first listed wins a tie.
pub(crate) fn pick_clip(clips: Vec<(Clip, u64)>, max_ms: u64) -> Option<Clip> {
    clips
        .into_iter()
        .filter(|(clip, _)| clip.duration_ms <= max_ms)
        .fold(None::<(Clip, u64)>, |best, (clip, views)| match best {
            Some(b) if b.1 >= views => Some(b),
            _ => Some((clip, views)),
        })
        .map(|(clip, _)| clip)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "AwkwardHelplessSalamanderSwiftRage";
    const NEW: &str = "CrispyJollyGullHassaanChop-nPlLKGxGRcBj37e4";

    #[test]
    fn clip_urls_and_bare_ids_parse() {
        for input in [
            OLD.to_owned(),
            format!("  {NEW}\n"),
            format!("https://clips.twitch.tv/{OLD}"),
            format!("clips.twitch.tv/{NEW}/"),
            format!("https://www.twitch.tv/twitch/clip/{NEW}?filter=clips&range=all"),
            format!("http://twitch.tv/twitch/clip/{OLD}#t"),
            format!("https://m.twitch.tv/twitch/clip/{OLD}"),
            format!("https://WWW.Twitch.TV/twitch/clip/{OLD}"),
            format!("https://clips.twitch.tv/embed?clip={NEW}&parent=localhost&autoplay=true"),
            format!("https://clips.twitch.tv/embed?parent=localhost&clip={OLD}"),
        ] {
            let want = if input.contains(NEW) { NEW } else { OLD };
            let id = parse_clip_id(&input);
            assert_eq!(id.as_ref().map(ClipId::as_str), Some(want), "{input}");
        }
    }

    #[test]
    fn anything_else_is_refused() {
        for input in [
            String::new(),
            "   ".into(),
            "not a clip".into(),
            "clip<script>".into(),
            "a".repeat(ID_MAX + 1),
            "clips.twitch.tv".into(),
            format!("https://example.com/{OLD}"),
            format!("https://clips.twitch.tv.example.com/{OLD}"),
            format!("https://evil@clips.twitch.tv/{OLD}"),
            format!("https://clips.twitch.tv:8080/{OLD}"),
            format!("https://clips.twitch.tv/embed/{OLD}"),
            "https://clips.twitch.tv/embed".into(),
            "https://clips.twitch.tv/embed?parent=localhost".into(),
            "https://clips.twitch.tv/embed?clip=bad%20id".into(),
            format!("https://www.twitch.tv/twitch/videos/{OLD}"),
            format!("https://www.twitch.tv/{OLD}"),
            "https://clips.twitch.tv/bad%20id".into(),
            format!("ftp://clips.twitch.tv/{OLD}"),
        ] {
            assert_eq!(parse_clip_id(&input), None, "{input}");
        }
    }

    #[test]
    fn logins_parse_from_names_and_channel_urls() {
        for input in [
            "Twitch_01",
            " @twitch_01 ",
            "twitch.tv/twitch_01",
            "https://www.twitch.tv/Twitch_01/",
            "http://m.twitch.tv/twitch_01",
        ] {
            assert_eq!(parse_login(input).as_deref(), Some("twitch_01"), "{input}");
        }
        for input in [
            "",
            "@",
            "has space",
            "a&b=1",
            &"a".repeat(26),
            "https://example.com/twitch",
            "https://www.twitch.tv/twitch/clip/x",
            "twitch.tv/",
            "@@twitch",
        ] {
            assert_eq!(parse_login(input), None, "{input}");
        }
    }

    #[test]
    fn chat_commands_parse() {
        assert_eq!(
            chat_command("!so @NightOwl_TW thanks"),
            Some(ChatCommand::Shoutout("nightowl_tw".into()))
        );
        assert_eq!(
            chat_command("!SO twitch"),
            Some(ChatCommand::Shoutout("twitch".into()))
        );
        assert_eq!(chat_command("!replay"), Some(ChatCommand::Replay));
        assert_eq!(chat_command("  !Replay now"), Some(ChatCommand::Replay));
        for text in [
            // There is no stop command, and `!skip` is not an alias for one.
            "!stop",
            "!skip",
            "!so",
            "!so bad&name",
            "so twitch",
            "!soon twitch",
            "!replaying",
            "hello !replay",
            "",
        ] {
            assert_eq!(chat_command(text), None, "{text}");
        }
    }

    #[test]
    fn the_most_viewed_clip_that_fits_is_picked() {
        let clip = |id: &str, secs: u64| Clip {
            id: id.into(),
            title: id.into(),
            broadcaster_name: "b".into(),
            broadcaster_id: "1".into(),
            duration_ms: secs * 1000,
            labels: Vec::new(),
        };
        let clips = vec![
            (clip("short", 20), 10),
            (clip("long", 61), 999),
            (clip("popular", 60), 50),
            (clip("tied", 30), 50),
        ];
        assert_eq!(pick_clip(clips.clone(), 60_000).unwrap().id, "popular");
        assert_eq!(pick_clip(clips, 20_000).unwrap().id, "short");
        assert_eq!(pick_clip(Vec::new(), 60_000), None);
    }
}
