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
        Self {
            queued: "{觀眾} 點了「{歌名}」，排在第 {順位} 首".into(),
            review: "{觀眾}「{輸入}」等實況主確認後再排入".into(),
            not_found: "{觀眾} 歌單裡找不到「{輸入}」".into(),
            several: "{觀眾} 有好幾首「{輸入}」，請加上歌手".into(),
            not_open: "{觀眾}「{歌名}」現在不開放點".into(),
            already_queued: "{觀眾}「{歌名}」已經在待唱了".into(),
            full: "{觀眾} 待唱已經滿了，晚點再點".into(),
            too_many: "{觀眾} 你點的歌還沒唱完，唱完再點".into(),
            cooldown: "{觀眾}「{歌名}」最近唱過，{天數} 天後才能再點".into(),
            blocked: "{觀眾} 現在不能點歌".into(),
            random_queued: "{觀眾} 抽到「{歌名}」，排在第 {順位} 首".into(),
            random_none: "{觀眾} 現在沒有能抽的歌".into(),
        }
    }
}
