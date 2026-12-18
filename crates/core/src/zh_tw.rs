//! The zh-TW words the Host writes into settings, or sends to chat and the overlays. An English table takes this
//! one's place, name for name. The names in braces and between `#` are the variables a streamer types.

/// The settings profile every data folder starts with. Also how it is told apart, so renaming it is a data change.
pub const PROFILE_NAME: &str = "預設";

/// Chat command names, without their `!`.
pub mod commands {
    pub const CHECKIN: &str = "打卡";
    pub const SONG_REQUEST: &str = "點歌";
    pub const RANDOM_SONG: &str = "隨機點歌";
}

/// The chat bot's greetings.
pub mod greetings {
    pub const FOLLOW: &str = "謝謝 {觀眾} 的追隨，歡迎！";
    pub const FIRST_CHAT: &str = "歡迎 {觀眾} 第一次來聊天！";
    pub const RETURNING: &str = "{觀眾} 歡迎回來！";
    pub const SUB: &str = "感謝 {觀眾} 的訂閱！";
    pub const BITS_SMALL: &str = "謝謝 {觀眾} 的 {數量} 小奇點！";
    pub const BITS_MEDIUM: &str = "哇！{觀眾} 送了 {數量} 小奇點，太感謝了！";
    pub const BITS_LARGE: &str = "{觀眾} 你是大老闆！{數量} 小奇點！";
    pub const RAID: &str = "感謝 {觀眾} 帶著 {數量} 人揪團！";
}

/// The chat bot's replies to song requests.
pub mod song_replies {
    pub const QUEUED: &str = "{觀眾} 點了「{歌名}」，排在第 {順位} 首";
    pub const REVIEW: &str = "{觀眾}「{輸入}」等實況主確認後再排入";
    pub const NOT_FOUND: &str = "{觀眾} 歌單裡找不到「{輸入}」";
    pub const SEVERAL: &str = "{觀眾} 有好幾首「{輸入}」，請加上歌手";
    pub const NOT_OPEN: &str = "{觀眾}「{歌名}」現在不開放點";
    pub const ALREADY_QUEUED: &str = "{觀眾}「{歌名}」已經在待唱了";
    pub const FULL: &str = "{觀眾} 待唱已經滿了，晚點再點";
    pub const TOO_MANY: &str = "{觀眾} 你點的歌還沒唱完，唱完再點";
    pub const COOLDOWN: &str = "{觀眾}「{歌名}」最近唱過，{天數} 天後才能再點";
    pub const BLOCKED: &str = "{觀眾} 現在不能點歌";
    pub const RANDOM_QUEUED: &str = "{觀眾} 抽到「{歌名}」，排在第 {順位} 首";
    pub const RANDOM_NONE: &str = "{觀眾} 現在沒有能抽的歌";
}

/// The message sent to chat when a raid starts.
pub const RAID_MESSAGE: &str = "我們要揪團去 {頻道} 囉，大家一起來！";

/// The stamp card.
pub mod card {
    pub const TITLE: &str = "#觀眾#";
    pub const DESCRIPTION: &str = "累計 #次數# 次";
    /// The name on the card a test shows.
    pub const TEST_VIEWER: &str = "測試觀眾";
}

/// The break screen.
pub mod break_screen {
    pub const TEXT: &str = "休息一下，馬上回來";
    pub const END_TEXT: &str = "馬上回來";
}

/// What the viewer list calls its Twitch roles and filters; no custom group may take one of these names.
pub mod viewer_roles {
    pub const ALL: &str = "全部";
    pub const BROADCASTER: &str = "實況主";
    pub const MODERATOR: &str = "管理員";
    pub const VIP: &str = "VIP";
    pub const SUBSCRIBER: &str = "訂閱者";
    pub const TEST: &str = "測試帳號";
}

/// What the chat bot's variables say.
pub mod bot {
    /// The viewer of an anonymous cheer.
    pub const ANONYMOUS: &str = "匿名";
    /// The follow age a trial run shows: its sample viewer has no follow date to ask Twitch for.
    pub const SAMPLE_FOLLOWAGE: &str = "1 年 3 個月";
    pub const NOT_FOLLOWING: &str = "未追隨";
    pub const FOLLOWAGE_UNKNOWN: &str = "查不到";
    pub const OFFLINE: &str = "未開播";

    /// The two largest units of a calendar span.
    pub fn span(years: i16, months: i32, days: i32) -> String {
        match (years, months, days) {
            (1.., 0, _) => format!("{years} 年"),
            (1.., ..) => format!("{years} 年 {months} 個月"),
            (_, 1.., ..=0) => format!("{months} 個月"),
            (_, 1.., _) => format!("{months} 個月 {days} 天"),
            (_, _, 1..) => format!("{days} 天"),
            _ => "不到 1 天".to_owned(),
        }
    }
}
