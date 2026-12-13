//! 模式 as `settings.json` keeps them; the Host checks and applies them (`crates/host/src/modes.rs`). Every choice
//! left out leaves that thing as it is.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// One button's worth of settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Mode {
    /// UUID v7, assigned by the Host; empty for a new one.
    #[serde(default)]
    #[schema(required)]
    pub id: String,
    pub name: String,
    pub icon: ModeIcon,
    /// The scene it switches to.
    pub scene: String,
    /// The scene's sources it shows or hides.
    #[serde(default)]
    #[schema(required)]
    pub sources: Vec<ModeSource>,
    /// The inputs it mutes or sets.
    #[serde(default)]
    #[schema(required)]
    pub audio: Vec<ModeAudio>,
    /// The background music; `null`: left as it is.
    #[serde(default)]
    #[schema(required)]
    pub music: Option<ModeMusic>,
    /// 休息卡片; `null`: left as it is.
    #[serde(default)]
    #[schema(required)]
    pub break_card: Option<ModeBreakCard>,
    /// A chat message sent when the mode starts being used; `null`: none.
    #[serde(default)]
    #[schema(required)]
    pub chat: Option<String>,
    /// 推薦頻道's clips; `null`: left as they are.
    #[serde(default)]
    #[schema(required)]
    pub clips: Option<ModePause>,
    /// 點歌's channel point rewards; `null`: left as they are.
    #[serde(default)]
    #[schema(required)]
    pub rewards: Option<ModePause>,
}

// Volumes are checked finite before saving (and JSON has no NaN), so equality is total.
impl Eq for Mode {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModeIcon {
    Microphone,
    Comments,
    Moon,
    Desktop,
    Star,
}

/// A source by name, not by item ID: every item of that name in the scene (or the group) gets the choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ModeSource {
    /// The group it is in; `null` for the scene's own items.
    #[serde(default)]
    #[schema(required)]
    pub group: Option<String>,
    pub name: String,
    pub shown: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ModeAudio {
    pub input: String,
    /// `null`: muted. Otherwise unmuted at this volume in dB.
    #[serde(default)]
    #[schema(required)]
    pub volume_db: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ModeMusic {
    Stop,
    Play {
        /// A playlist's ID.
        playlist: String,
        /// Its name when chosen, shown once the playlist is gone.
        name: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ModeBreakCard {
    /// Shown, counting down from the apply.
    Show {
        minutes: u32,
    },
    Hide,
}

/// Whether a mode pauses or resumes something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ModePause {
    Pause,
    Resume,
}
