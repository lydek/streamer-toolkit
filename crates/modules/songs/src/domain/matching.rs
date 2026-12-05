//! Matching a viewer's words to the song list when they are not exactly a title (docs/modules/songs.md 比對): typos,
//! romaji and kana, the artist before or after the title.

use strsim::normalized_levenshtein;
use wana_kana::ConvertJapanese;

use super::{Song, normalize};

/// A match at least this close is sure enough to queue without review.
pub(crate) const SURE: f64 = 0.8;
/// A sure match must also be this much closer than the next song, or two songs are too alike to pick from.
pub(crate) const MARGIN: f64 = 0.1;
/// Below this no song is suggested.
pub(crate) const SUGGEST: f64 = 0.5;
/// Words holding a whole title and something more (a nickname for the artist) are this close: worth suggesting,
/// never sure.
pub(crate) const HOLDS_TITLE: f64 = 0.75;
/// The shortest title [`HOLDS_TITLE`] looks for, in characters; a one-character title is in too many words.
const HOLDS_TITLE_MIN_CHARS: usize = 2;
/// Floating-point slack for the comparisons above (0.9 - 0.8 is not quite 0.1).
const SLACK: f64 = 1e-9;
// A title with something more is suggested, never sure.
const _: () = assert!(SUGGEST < HOLDS_TITLE && HOLDS_TITLE < SURE && SURE <= 1.0);

/// Text as matched: normalised, kana as romaji, only letters and digits (no blanks or punctuation), and `l` as `r`
/// (romaji has no `l`, so "remon" and "Lemon" meet).
pub(crate) fn fold(text: &str) -> String {
    normalize(text)
        .as_str()
        .to_romaji()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| if c == 'l' { 'r' } else { c })
        .collect()
}

/// How close folded `words` are to `song`, from 0 to 1: the title alone, or with the artist on either side.
fn closeness(words: &str, song: &Song) -> f64 {
    let (title, artist) = (fold(&song.title), fold(&song.artist));
    let mut best = normalized_levenshtein(words, &title);
    if !artist.is_empty() {
        best = best
            .max(normalized_levenshtein(words, &format!("{title}{artist}")))
            .max(normalized_levenshtein(words, &format!("{artist}{title}")));
    }
    if title.chars().count() >= HOLDS_TITLE_MIN_CHARS && words != title && words.contains(&title) {
        best = best.max(HOLDS_TITLE);
    }
    best
}

/// What fuzzy matching makes of a viewer's words.
#[derive(Debug, PartialEq)]
pub(crate) enum Guess<'a> {
    /// Sure: queue it.
    Sure(&'a Song),
    /// Not sure: the closest song and how close in percent, when one is close enough to suggest.
    Unsure(Option<(&'a Song, u8)>),
}

/// The song among `songs` closest to `words`.
pub(crate) fn guess<'a>(songs: impl IntoIterator<Item = &'a Song>, words: &str) -> Guess<'a> {
    let words = fold(words);
    if words.is_empty() {
        return Guess::Unsure(None);
    }
    let mut scored: Vec<(f64, &Song)> = songs
        .into_iter()
        .map(|s| (closeness(&words, s), s))
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    match scored.as_slice() {
        [(best, song), rest @ ..] if *best >= SUGGEST - SLACK => {
            let clear = rest
                .first()
                .is_none_or(|(next, _)| best - next >= MARGIN - SLACK);
            if *best >= SURE - SLACK && clear {
                Guess::Sure(song)
            } else {
                // 0–1 as a whole percent; never 100 for a match that was not sure.
                Guess::Unsure(Some((song, (best * 100.0).floor().min(99.0) as u8)))
            }
        }
        _ => Guess::Unsure(None),
    }
}

/// The shortest folded title a chat line is checked for: a title of letters outside ASCII (Chinese, Japanese) needs
/// this many characters...
const MENTION_MIN_CHARS: usize = 2;
/// ...and one in ASCII (English, or kana as romaji) this many, so a word like "up" is not found inside every line.
const MENTION_MIN_ASCII: usize = 4;

/// The song among `songs` whose title a chat line holds, both folded; the longest such title (the most specific).
pub(crate) fn mentioned<'a>(
    songs: impl IntoIterator<Item = &'a Song>,
    line: &str,
) -> Option<&'a Song> {
    let line = fold(line);
    songs
        .into_iter()
        .map(|s| (s, fold(&s.title)))
        .filter(|(_, title)| {
            let min = if title.is_ascii() {
                MENTION_MIN_ASCII
            } else {
                MENTION_MIN_CHARS
            };
            title.chars().count() >= min && line.contains(title.as_str())
        })
        .max_by_key(|(_, title)| title.chars().count())
        .map(|(s, _)| s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_line_names_the_longest_title_it_holds_in_any_spelling() {
        let songs = [
            song("Lemon", "米津玄師"),
            song("晴天", "周杰倫"),
            song("晴天娃娃", ""),
            song("愛", ""),
            song("Up", ""),
        ];
        let named = |line: &str| mentioned(&songs, line).map(|s| s.title.as_str());
        assert_eq!(named("今天可以唱 LEMON 嗎"), Some("Lemon"));
        assert_eq!(named("れもん聽過了"), Some("Lemon"));
        assert_eq!(named("想聽晴天"), Some("晴天"));
        assert_eq!(named("晴天娃娃好可愛"), Some("晴天娃娃"));
        // Too short to tell from ordinary words.
        assert_eq!(named("我愛你"), None);
        assert_eq!(named("what's up"), None);
        assert_eq!(named(""), None);
    }

    fn song(title: &str, artist: &str) -> Song {
        Song {
            id: title.into(),
            title: title.into(),
            artist: artist.into(),
            category_id: None,
            youtube_url: None,
            last_sung_at: None,
            request_count: 0,
        }
    }

    fn list() -> Vec<Song> {
        vec![
            song("Lemon", "米津玄師"),
            song("マリーゴールド", "あいみょん"),
            song("晴天", "周杰倫"),
            song("告白氣球", "周杰倫"),
            song("小幸運", "田馥甄"),
            song("Shape of You", "Ed Sheeran"),
        ]
    }

    fn sure<'a>(songs: &'a [Song], words: &str) -> Option<&'a str> {
        match guess(songs, words) {
            Guess::Sure(s) => Some(s.title.as_str()),
            Guess::Unsure(_) => None,
        }
    }

    fn suggested<'a>(songs: &'a [Song], words: &str) -> Option<&'a str> {
        match guess(songs, words) {
            Guess::Unsure(Some((s, _))) => Some(s.title.as_str()),
            _ => None,
        }
    }

    #[test]
    fn the_thresholds_hold_at_their_edges() {
        // 0.9 against 0.8: exactly the margin, so sure.
        let songs = [song("abcdefghix", ""), song("abcdefghxx", "")];
        assert_eq!(sure(&songs, "abcdefghij"), Some("abcdefghix"));
        // Exactly 0.8 with nothing close: sure; exactly 0.5: suggested.
        assert_eq!(
            sure(&[song("abcdefghxx", "")], "abcdefghij"),
            Some("abcdefghxx")
        );
        assert_eq!(
            suggested(&[song("abcdexxxxx", "")], "abcdefghij"),
            Some("abcdexxxxx")
        );
    }

    #[test]
    fn romaji_and_kana_meet() {
        let songs = list();
        assert_eq!(sure(&songs, "remon"), Some("Lemon"));
        assert_eq!(sure(&songs, "れもん"), Some("Lemon"));
        assert_eq!(sure(&songs, "レモン"), Some("Lemon"));
        assert_eq!(sure(&songs, "まりーごーるど"), Some("マリーゴールド"));
    }

    #[test]
    fn the_artist_may_come_before_or_after_the_title() {
        let songs = list();
        assert_eq!(sure(&songs, "米津玄師 れもん"), Some("Lemon"));
        assert_eq!(sure(&songs, "れもん 米津玄師"), Some("Lemon"));
        assert_eq!(
            sure(&songs, "shape of you - ed sheeran"),
            Some("Shape of You")
        );
        assert_eq!(
            sure(&songs, "Ed Sheeran / Shape of You"),
            Some("Shape of You")
        );
    }

    #[test]
    fn a_small_typo_is_sure_and_a_bigger_one_is_suggested() {
        let songs = list();
        assert_eq!(sure(&songs, "shape of yuo"), Some("Shape of You"));
        assert_eq!(sure(&songs, "Lemonn"), Some("Lemon"));
        assert_eq!(
            sure(&songs, "告白汽球"),
            None,
            "one wrong character in four"
        );
        assert_eq!(suggested(&songs, "告白汽球"), Some("告白氣球"));
    }

    #[test]
    fn a_title_with_something_more_is_suggested_not_sure() {
        let songs = list();
        assert_eq!(sure(&songs, "晴天 周董"), None);
        assert_eq!(suggested(&songs, "晴天 周董"), Some("晴天"));
        let Guess::Unsure(Some((_, percent))) = guess(&songs, "晴天 周董") else {
            panic!("suggested");
        };
        assert!((75..100).contains(&percent), "{percent}");
    }

    #[test]
    fn words_like_no_song_suggest_nothing() {
        let songs = list();
        assert_eq!(guess(&songs, "那首很紅的抖音歌"), Guess::Unsure(None));
        assert_eq!(guess(&songs, " ！？ "), Guess::Unsure(None));
        assert_eq!(guess(&[], "lemon"), Guess::Unsure(None));
    }

    #[test]
    fn two_songs_as_close_are_never_sure() {
        let songs = [song("Lemon", "米津玄師"), song("Lemon", "Other")];
        assert_eq!(sure(&songs, "remon"), None);
        assert_eq!(suggested(&songs, "remon"), Some("Lemon"));
    }
}
