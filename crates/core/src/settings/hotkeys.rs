//! Global shortcuts and the actions they run.

use super::*;

/// One global shortcut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Hotkey {
    /// UUID v7; empty in a new one the admin UI sends.
    #[serde(default)]
    pub id: String,
    /// Modifiers (`Ctrl`, `Alt`, `Shift`, `Super`, in that order) and a key named by its `KeyboardEvent.code`,
    /// joined by `+`.
    pub combo: String,
    pub action: HotkeyAction,
}

/// What a shortcut does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HotkeyAction {
    /// Puts an OBS scene on air.
    Scene {
        scene: String,
    },
    /// Applies a saved mode, by its ID.
    Mode {
        mode: String,
    },
    /// Pauses the background music, or plays it again.
    BgmToggle,
    BgmNext,
    /// Plays a sound of the library on `/overlay/sound/`, as 「在 OBS 播放」 does.
    SoundPlay {
        sound: String,
    },
    SoundStop,
    CounterUp {
        counter: String,
    },
    CounterDown {
        counter: String,
    },
    /// Pauses every reward the toolkit made that is not paused.
    RewardsPause,
    /// Resumes the rewards the shortcut paused.
    RewardsResume,
}
