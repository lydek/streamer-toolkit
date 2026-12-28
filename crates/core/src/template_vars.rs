//! The variable names a streamer types into messages and card text, without their brackets: `{…}` in chat
//! messages, `#…#` on the stamp card. The chat bot's own variables, with their English spellings, are in its module.

pub const VIEWER: &str = "觀眾";
pub const AMOUNT: &str = "數量";
pub const CHANNEL: &str = "頻道";
pub const SONG: &str = "歌名";
pub const ARTIST: &str = "歌手";
pub const POSITION: &str = "順位";
/// What a viewer typed to ask for a song.
pub const WORDS: &str = "輸入";
pub const DAYS: &str = "天數";
pub const STAMPS: &str = "章數";
pub const TOTAL: &str = "次數";
pub const SLOTS: &str = "格數";

/// `{name}`, as typed in a chat message.
pub fn braced(name: &str) -> String {
    format!("{{{name}}}")
}

/// `#name#`, as typed on the stamp card.
pub fn hashed(name: &str) -> String {
    format!("#{name}#")
}

/// What other chat bots take as the start of a command.
fn starts_command(c: char) -> bool {
    matches!(c, '!' | '/' | '.')
}

/// `text`, `template` with a viewer's own words filled in, without a command those words would start: only a
/// template that starts with one itself posts one.
pub fn without_viewers_command<'a>(template: &str, text: &'a str) -> &'a str {
    if template.trim_start().starts_with(starts_command) {
        return text;
    }
    text.trim_start_matches(|c: char| starts_command(c) || c.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zh_tw::{RAID_MESSAGE, card, greetings, song_replies};

    /// The default texts spell the names out; a renamed variable must be renamed there too.
    #[test]
    fn the_default_texts_only_use_known_variables() {
        let names = [
            VIEWER, AMOUNT, CHANNEL, SONG, ARTIST, POSITION, WORDS, DAYS, STAMPS, TOTAL, SLOTS,
        ];
        for text in [
            greetings::FOLLOW,
            greetings::FIRST_CHAT,
            greetings::RETURNING,
            greetings::SUB,
            greetings::BITS_SMALL,
            greetings::BITS_MEDIUM,
            greetings::BITS_LARGE,
            greetings::RAID,
            song_replies::QUEUED,
            song_replies::REVIEW,
            song_replies::NOT_FOUND,
            song_replies::SEVERAL,
            song_replies::NOT_OPEN,
            song_replies::ALREADY_QUEUED,
            song_replies::FULL,
            song_replies::TOO_MANY,
            song_replies::COOLDOWN,
            song_replies::BLOCKED,
            song_replies::RANDOM_QUEUED,
            song_replies::RANDOM_NONE,
            RAID_MESSAGE,
            card::TITLE,
            card::DESCRIPTION,
        ] {
            let left = names.iter().fold(text.to_owned(), |t, n| {
                t.replace(&braced(n), "").replace(&hashed(n), "")
            });
            assert!(!left.contains(['{', '}', '#']), "{text}");
        }
    }
}
