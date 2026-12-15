//! The remote console, the singing booth, VTuber Plus, the mic avatar and OBS.

use std::path::PathBuf;

use super::*;

/// The remote console: whether it listens, and on which port (`None`: the build's default; the Host checks a saved
/// one).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConsoleSettings {
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
}

/// 練唱台: the 雷虎練唱台 program's address, `<host>:<port>` on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SingingBoothSettings {
    pub address: String,
}

impl Default for SingingBoothSettings {
    fn default() -> Self {
        Self {
            address: "127.0.0.1:8765".into(),
        }
    }
}

/// 虛擬形象: VTuber Plus's WebSocket address, `<host>:<port>` on this machine, and where it is installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VtuberPlusSettings {
    pub address: String,
    /// VTuber Plus's folder on a local drive; only its `VTuber Plus_Data\hp.txt` is read. `None`: no health.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_dir: Option<PathBuf>,
}

impl Default for VtuberPlusSettings {
    fn default() -> Self {
        Self {
            address: "localhost:4430".into(),
            install_dir: None,
        }
    }
}

/// 跳跳's mic and what counts as talking; the mic avatar module checks the ranges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicAvatarSettings {
    /// An OBS input's name; `None`: not chosen (it is never guessed, and is not the mixer's mic).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// Speaking threshold, 0-100 % of the meter's scale.
    pub threshold: u8,
    /// 0-100: how long a level must hold above or below the threshold before the state changes.
    pub smoothing: u8,
    /// Minutes without talking before AFK; 0 never switches.
    pub afk_minutes: u8,
    /// How the overlay changes from one picture to the next.
    pub animation: MicAnimation,
}

impl Default for MicAvatarSettings {
    fn default() -> Self {
        Self {
            input: None,
            threshold: 30,
            smoothing: 60,
            afk_minutes: 3,
            animation: MicAnimation::default(),
        }
    }
}

/// How 跳跳's overlay switches pictures: 跳一下, 淡入淡出, 縮放, 滑入 or 直接切換.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MicAnimation {
    #[default]
    Bounce,
    Fade,
    Zoom,
    Slide,
    Cut,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObsSettings {
    pub host: String,
    pub port: u16,
}

impl Default for ObsSettings {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: 4455,
        }
    }
}
