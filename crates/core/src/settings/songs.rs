//! 點歌's settings: the rules and the chat bot's replies.

use super::*;

/// 點歌's settings (docs/modules/songs.md).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SongSettings {
    /// What the chat bot answers to a request from chat.
    pub replies: SongReplies,
    pub rules: SongRules,
}

/// 點歌規則: they apply to requests from chat (and channel points), never to the streamer's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct SongRules {
    /// Words that are not exactly a title are matched for typos, romaji and kana; off, they all wait for review.
    pub fuzzy: bool,
    /// Requests one viewer may have queued, singing or waiting for review at once (1–20).
    pub per_viewer: u32,
    /// Days after a song was sung before it may be requested again (0–365); 0: no wait.
    pub same_song_days: u32,
    /// Viewers who may not request: a login or display name each, compared ignoring case.
    pub blocked: Vec<String>,
    /// The channel point reward whose redemptions request the song typed in (點歌).
    pub reward_id: Option<String>,
    /// The channel point reward whose redemptions request a song picked at random (隨機點歌).
    pub random_reward_id: Option<String>,
    /// Days a song picked at random is not picked again (0–365).
    pub random_days: u32,
    /// The longer since a song was last requested, the likelier a random pick takes it.
    pub favor_old: bool,
    /// A chat line naming a song sung before, which is not queued or singing, shows on the song overlay when it was
    /// last sung.
    pub hints: bool,
}

impl Default for SongRules {
    fn default() -> Self {
        Self {
            fuzzy: true,
            per_viewer: 2,
            same_song_days: 3,
            blocked: Vec::new(),
            reward_id: None,
            random_reward_id: None,
            random_days: 7,
            favor_old: true,
            hints: true,
        }
    }
}

/// One reply per outcome of a request; `{觀眾}` `{歌名}` `{歌手}` `{順位}` `{輸入}` `{天數}` are filled in. An empty
/// reply posts nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct SongReplies {
    pub queued: String,
    /// No song matched for sure: it waits for the streamer's review.
    pub review: String,
    pub not_found: String,
    /// Several songs have that title.
    pub several: String,
    /// Its category is closed for requests.
    pub not_open: String,
    pub already_queued: String,
    pub full: String,
    /// The viewer has as many requests as the rules allow.
    pub too_many: String,
    /// The song was sung too recently; `{天數}` is the days left.
    pub cooldown: String,
    /// The viewer may not request.
    pub blocked: String,
    /// A song picked at random was queued.
    pub random_queued: String,
    /// A random pick found nothing to take (no open song, or all of them waiting).
    pub random_none: String,
}

impl Default for SongReplies {
    fn default() -> Self {
        use crate::zh_tw::song_replies;
        Self {
            queued: song_replies::QUEUED.into(),
            review: song_replies::REVIEW.into(),
            not_found: song_replies::NOT_FOUND.into(),
            several: song_replies::SEVERAL.into(),
            not_open: song_replies::NOT_OPEN.into(),
            already_queued: song_replies::ALREADY_QUEUED.into(),
            full: song_replies::FULL.into(),
            too_many: song_replies::TOO_MANY.into(),
            cooldown: song_replies::COOLDOWN.into(),
            blocked: song_replies::BLOCKED.into(),
            random_queued: song_replies::RANDOM_QUEUED.into(),
            random_none: song_replies::RANDOM_NONE.into(),
        }
    }
}
