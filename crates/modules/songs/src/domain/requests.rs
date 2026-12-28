//! Song requests (docs/modules/songs.md 點歌, 狀態轉換, 回覆): matching a viewer's words, the states a request
//! goes through, and filling in a reply.

use super::{Category, Song, normalize};
use toolkit_core::template_vars as var;
use toolkit_core::time::Timestamp;

/// Queued requests at most.
pub(crate) const QUEUE_MAX: usize = 100;
/// Requests waiting for review at most; past it a request no song matches for sure is not found.
pub(crate) const REVIEW_MAX: usize = 50;
/// The rules' limits (docs/modules/songs.md 點歌規則).
pub(crate) const PER_VIEWER_MAX: u32 = 20;
pub(crate) const SAME_SONG_DAYS_MAX: u32 = 365;
pub(crate) const BLOCKED_MAX: usize = 200;
pub(crate) const BLOCKED_NAME_MAX_CHARS: usize = toolkit_core::twitch::MAX_LOGIN_LEN;
/// A reply's text, as long as a chat message.
pub(crate) use toolkit_core::twitch::MAX_CHAT_MESSAGE_LEN as REPLY_MAX_CHARS;
/// How far a request's KEY moves up or down, in semitones; 練唱台 takes −6 to +6.
pub(crate) const KEY_SHIFT_MAX: i8 = 6;
const DAY_SECS: i64 = 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestState {
    Queued,
    Singing,
    Sung,
    Removed,
}

impl RequestState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Singing => "singing",
            Self::Sung => "sung",
            Self::Removed => "removed",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        [Self::Queued, Self::Singing, Self::Sung, Self::Removed]
            .into_iter()
            .find(|s| s.as_str() == text)
    }

    /// The transitions the table allows; sung and removed are final.
    pub(crate) fn can_become(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Queued, Self::Singing | Self::Removed)
                | (Self::Singing, Self::Sung | Self::Removed)
        )
    }
}

/// The channel point redemption behind a request (Twitch's IDs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redemption {
    pub(crate) id: String,
    pub(crate) reward_id: String,
    /// Channel points spent; `None` when not known (a settlement, or a request from before this was kept).
    pub(crate) cost: Option<u32>,
}

/// A redemption to settle on Twitch: fulfilled once its song was sung, refunded on every other way out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settlement {
    pub(crate) redemption: Redemption,
    pub(crate) fulfil: bool,
    /// Who redeemed it and what they asked for (the song's title, or their words), when known: shown should Twitch
    /// refuse it.
    pub(crate) viewer: Option<String>,
    pub(crate) asked: Option<String>,
}

/// One request, with the song's title and artist as they were, so the history survives the song being deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// UUID v7.
    pub(crate) id: String,
    /// `None` once the song was deleted from the list.
    pub(crate) song_id: Option<String>,
    pub(crate) title: String,
    pub(crate) artist: String,
    /// Twitch user ID and display name of who it is for; the name alone when the streamer typed it, neither for
    /// nobody.
    pub(crate) viewer_id: Option<String>,
    pub(crate) viewer_name: Option<String>,
    /// Requested by the streamer on the page.
    pub(crate) by_hand: bool,
    pub(crate) state: RequestState,
    /// Order among the queued ones, smallest first.
    pub(crate) position: i64,
    pub(crate) requested_at: Timestamp,
    /// When it began to be sung.
    pub(crate) started_at: Option<Timestamp>,
    /// When it was sung or removed.
    pub(crate) finished_at: Option<Timestamp>,
    /// Picked at random (隨機點歌).
    pub(crate) random: bool,
    /// Requested with channel points.
    pub(crate) redemption: Option<Redemption>,
    /// Semitones up (+) or down (−) to sing it in, −6 to +6; 0: the song's own key. Kept on the request, so the
    /// song's next request starts at 0 again.
    pub(crate) key_shift: i8,
}

impl Request {
    /// What leaving for `state` settles on Twitch, when it was requested with channel points: sung fulfils it,
    /// removed refunds it.
    pub(crate) fn settlement(&self) -> Option<Settlement> {
        let fulfil = match self.state {
            RequestState::Sung => true,
            RequestState::Removed => false,
            RequestState::Queued | RequestState::Singing => return None,
        };
        self.redemption.clone().map(|redemption| Settlement {
            redemption,
            fulfil,
            viewer: self.viewer_name.clone(),
            asked: Some(self.title.clone()),
        })
    }

    /// Moves to `next` if the table allows it.
    pub(crate) fn move_to(&mut self, next: RequestState, now: Timestamp) -> bool {
        if !self.state.can_become(next) {
            return false;
        }
        self.state = next;
        match next {
            RequestState::Singing => self.started_at = Some(now),
            RequestState::Sung | RequestState::Removed => self.finished_at = Some(now),
            RequestState::Queued => {}
        }
        true
    }
}

/// A request from chat no song matched for sure, waiting for the streamer (待審核).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    /// UUID v7.
    pub(crate) id: String,
    /// The viewer's words.
    pub(crate) words: String,
    pub(crate) viewer_id: Option<String>,
    pub(crate) viewer_name: Option<String>,
    /// The closest song open to requests, when one was close enough to suggest; `None` too once it was deleted.
    pub(crate) song_id: Option<String>,
    /// How close the suggestion is, in percent; 0 without one.
    pub(crate) score: u8,
    pub(crate) requested_at: Timestamp,
    /// Requested with channel points.
    pub(crate) redemption: Option<Redemption>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Found<'a> {
    One(&'a Song),
    /// Several songs have that title: the artist tells them apart.
    Several,
    None,
}

/// The song a viewer asked for: their words, normalised, are its title, or "title artist", or "artist title".
pub(crate) fn find<'a>(songs: &'a [Song], words: &str) -> Found<'a> {
    let words = normalize(words);
    if words.is_empty() {
        return Found::None;
    }
    let hits: Vec<&Song> = songs
        .iter()
        .filter(|s| {
            let (title, artist) = (normalize(&s.title), normalize(&s.artist));
            words == title
                || (!artist.is_empty()
                    && (words == format!("{title} {artist}")
                        || words == format!("{artist} {title}")))
        })
        .collect();
    match hits.as_slice() {
        [one] => Found::One(one),
        [] => Found::None,
        _ => Found::Several,
    }
}

/// Whether viewers may request the song: it is uncategorised or its category is open.
pub(crate) fn open(song: &Song, categories: &[Category]) -> bool {
    song.category_id
        .as_ref()
        .and_then(|id| categories.iter().find(|c| &c.id == id))
        .is_none_or(|c| c.requestable)
}

/// Whether a viewer (`login`, display `name`) is on the `blocked` list, ignoring case and blanks around.
pub(crate) fn is_blocked(blocked: &[String], login: &str, name: &str) -> bool {
    let (login, name) = (normalize(login), normalize(name));
    blocked
        .iter()
        .map(|b| normalize(b))
        .any(|b| !b.is_empty() && (b == login || b == name))
}

/// Whole days left (rounded up) before a song sung at `last_sung` may be requested again under a wait of `days`;
/// `None` when it may be now.
pub(crate) fn cooldown_left(
    last_sung: Option<Timestamp>,
    days: u32,
    now: Timestamp,
) -> Option<u32> {
    let last = last_sung.filter(|_| days > 0)?;
    let left = i64::from(days) * DAY_SECS - now.duration_since(last).as_secs();
    (left > 0).then(|| {
        u32::try_from((left + DAY_SECS - 1) / DAY_SECS)
            .unwrap_or(days)
            .min(days)
    })
}

/// What a request from chat came to, which picks the reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Queued, at this place among the queued ones (1 is next).
    Queued(usize),
    /// Picked at random and queued, at this place.
    Picked(usize),
    /// A random pick found nothing to take.
    NothingToPick,
    /// No song matched for sure: waiting for review.
    Review,
    NotFound,
    Several,
    NotOpen,
    AlreadyQueued,
    Full,
    /// The viewer has as many requests as the rules allow.
    TooMany,
    /// The song was sung too recently: this many days left.
    Cooldown(u32),
    Blocked,
}

/// The fixed variables of a reply.
pub(crate) struct ReplyVars<'a> {
    pub(crate) viewer: &'a str,
    pub(crate) title: &'a str,
    pub(crate) artist: &'a str,
    pub(crate) position: Option<usize>,
    pub(crate) words: &'a str,
    pub(crate) days: Option<u32>,
}

/// The reply with `{觀眾}` `{歌名}` `{歌手}` `{順位}` `{輸入}` `{天數}` filled in, in one pass: a viewer's words or a
/// title holding a variable stay as they are.
pub(crate) fn fill(template: &str, v: &ReplyVars) -> String {
    let position = v.position.map(|p| p.to_string()).unwrap_or_default();
    let days = v.days.map(|d| d.to_string()).unwrap_or_default();
    let vars = [
        (var::VIEWER, v.viewer),
        (var::SONG, v.title),
        (var::ARTIST, v.artist),
        (var::POSITION, position.as_str()),
        (var::WORDS, v.words),
        (var::DAYS, days.as_str()),
    ]
    .map(|(name, value)| (var::braced(name), value));
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let at = &rest[open..];
        match vars.iter().find(|(name, _)| at.starts_with(name.as_str())) {
            Some((name, value)) => {
                out.push_str(value);
                rest = &at[name.len()..];
            }
            None => {
                out.push('{');
                rest = &at[1..];
            }
        }
    }
    out.push_str(rest);
    // The bot posts it as it is, so the viewer's words must not start a command here.
    if template.contains(&var::braced(var::WORDS)) {
        out = var::without_viewers_command(template, &out).to_owned();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, title: &str, artist: &str, category: Option<&str>) -> Song {
        Song {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            category_id: category.map(Into::into),
            youtube_url: None,
            last_sung_at: None,
            request_count: 0,
        }
    }

    #[test]
    fn a_request_matches_the_title_or_title_and_artist_either_way() {
        let songs = [
            song("1", "晴天", "周杰倫", None),
            song("2", "Lemon", "米津玄師", None),
            song("3", "Lemon", "Other", None),
        ];
        assert_eq!(find(&songs, " 晴天 "), Found::One(&songs[0]));
        assert_eq!(find(&songs, "周杰倫　晴天"), Found::One(&songs[0]));
        assert_eq!(find(&songs, "ＬＥＭＯＮ 米津玄師"), Found::One(&songs[1]));
        assert_eq!(find(&songs, "lemon"), Found::Several);
        assert_eq!(find(&songs, "晴"), Found::None);
        assert_eq!(find(&songs, ""), Found::None);
    }

    #[test]
    fn only_open_categories_and_uncategorised_songs_can_be_requested() {
        let categories = [
            Category {
                id: "c1".into(),
                name: "華語".into(),
                requestable: true,
            },
            Category {
                id: "c2".into(),
                name: "待練".into(),
                requestable: false,
            },
        ];
        assert!(open(&song("1", "a", "", None), &categories));
        assert!(open(&song("1", "a", "", Some("c1")), &categories));
        assert!(!open(&song("1", "a", "", Some("c2")), &categories));
    }

    #[test]
    fn states_change_only_as_the_table_allows() {
        use RequestState::*;
        let all = [Queued, Singing, Sung, Removed];
        let allowed: Vec<_> = all
            .iter()
            .flat_map(|a| all.iter().map(move |b| (*a, *b)))
            .filter(|(a, b)| a.can_become(*b))
            .collect();
        assert_eq!(
            allowed,
            [
                (Queued, Singing),
                (Queued, Removed),
                (Singing, Sung),
                (Singing, Removed)
            ]
        );
        for s in all {
            assert_eq!(RequestState::parse(s.as_str()), Some(s));
        }
    }

    #[test]
    fn a_reply_fills_its_variables_once_and_leaves_the_viewers_words_alone() {
        let vars = ReplyVars {
            viewer: "小魚",
            title: "{觀眾}",
            artist: "",
            position: Some(3),
            words: "{歌名} {計數:x}",
            days: Some(2),
        };
        assert_eq!(
            fill(
                "{觀眾} 點了「{歌名}」第 {順位} 首；你打了 {輸入} {未知}，{天數} 天",
                &vars
            ),
            "小魚 點了「{觀眾}」第 3 首；你打了 {歌名} {計數:x} {未知}，2 天"
        );
    }

    #[test]
    fn a_viewers_words_never_start_a_command() {
        let vars = ReplyVars {
            viewer: "小魚",
            title: "",
            artist: "",
            position: None,
            words: "!so /ban",
            days: None,
        };
        assert_eq!(fill("{輸入} 找不到", &vars), "so /ban 找不到");
        assert_eq!(fill("{歌手} {輸入}", &vars), "so /ban");
        assert_eq!(fill("找不到 {輸入}", &vars), "找不到 !so /ban");
        // The streamer's own command stays.
        assert_eq!(fill("!log {輸入}", &vars), "!log !so /ban");
        assert_eq!(fill("!log {觀眾}", &vars), "!log 小魚");
    }

    #[test]
    fn blocked_viewers_match_by_login_or_name_ignoring_case() {
        let blocked = ["Troll".to_owned(), " 小黑 ".to_owned(), String::new()];
        assert!(is_blocked(&blocked, "troll", "某人"));
        assert!(is_blocked(&blocked, "someone", "小黑"));
        assert!(!is_blocked(&blocked, "fish", "小魚"));
        assert!(
            !is_blocked(&blocked, "", ""),
            "an empty entry blocks nobody"
        );
    }

    #[test]
    fn a_song_waits_whole_days_after_it_was_sung() {
        let now: Timestamp = "2026-12-05T12:00:00Z".parse().unwrap();
        let at = |t: &str| Some(t.parse::<Timestamp>().unwrap());
        assert_eq!(cooldown_left(at("2026-12-05T11:00:00Z"), 3, now), Some(3));
        assert_eq!(cooldown_left(at("2026-12-03T11:00:00Z"), 3, now), Some(1));
        assert_eq!(
            cooldown_left(at("2026-12-02T12:00:00Z"), 3, now),
            None,
            "exactly 3 days later"
        );
        assert_eq!(
            cooldown_left(at("2026-12-05T11:00:00Z"), 0, now),
            None,
            "no wait"
        );
        assert_eq!(cooldown_left(None, 3, now), None, "never sung");
        // The clock set back: sung "tomorrow".
        let ahead = at("2026-12-06T12:00:00Z");
        assert_eq!(cooldown_left(ahead, 0, now), None, "no wait");
        assert_eq!(
            cooldown_left(ahead, 3, now),
            Some(3),
            "never longer than its days"
        );
    }
}
