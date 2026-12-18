//! Shoutout clips, raids and saved polls.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipsSettings {
    /// Seconds between a clip's estimated end and the next clip, 0–30.
    pub buffer_secs: u32,
    /// Refuse clips from channels with content classification labels: their embed opens with a warning to click.
    pub skip_labeled: bool,
    /// A shoutout queues the channel's most viewed clip no longer than this many seconds, 5–60.
    pub so_max_secs: u32,
    /// Made in the last this many days, 1–365.
    pub so_days: u32,
    /// A raid from Twitch gets a shoutout (and its clip) by itself.
    pub so_on_raid: bool,
    /// 模式 paused the clips: nothing plays until released.
    pub held: bool,
}

/// 揪團.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct RaidSettings {
    /// Said in chat before a raid, with `{頻道}` filled with the target's display name.
    pub message: String,
    /// Channels raided within this many days are left out of the live list; 0 leaves none out.
    pub exclude_days: u16,
}

impl Default for RaidSettings {
    fn default() -> Self {
        Self {
            message: crate::zh_tw::RAID_MESSAGE.into(),
            exclude_days: 7,
        }
    }
}

impl Default for ClipsSettings {
    fn default() -> Self {
        Self {
            buffer_secs: 2,
            skip_labeled: true,
            so_max_secs: 60,
            so_days: 90,
            so_on_raid: false,
            held: false,
        }
    }
}

/// A poll saved to start again: its question, choices and how long voting lasts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PollTemplate {
    pub title: String,
    pub choices: Vec<String>,
    pub seconds: u32,
}
