//! Background music: the scene rules, tracks and playlists.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BgmSettings {
    pub library: Vec<MusicEntry>,
    pub playlists: Vec<Playlist>,
    /// The player's volume, 0–100 (%).
    pub volume: u8,
    /// The player plays playlists in random order instead of their own.
    pub shuffle: bool,
    /// What plays on which OBS scene; with none, switching scenes leaves the player alone.
    pub scene_rules: Vec<SceneRule>,
}

impl Default for BgmSettings {
    fn default() -> Self {
        Self {
            library: Vec::new(),
            playlists: Vec::new(),
            volume: 50,
            shuffle: false,
            scene_rules: Vec::new(),
        }
    }
}

/// A playlist that plays on some OBS scenes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SceneRule {
    /// UUID v7.
    pub id: String,
    pub name: String,
    /// Scene names, compared without regard to case.
    pub scenes: Vec<String>,
    /// `None` once its playlist was deleted; the rule is then disabled.
    pub playlist: Option<String>,
    pub shuffle: bool,
    /// 0–100 (%).
    pub volume: u8,
    /// Switching to one of its scenes starts its playlist.
    pub autoplay: bool,
    /// Switching away to a scene whose rule does not autoplay stops the music.
    pub stop_on_leave: bool,
    pub enabled: bool,
}

/// One imported track; its file is `music/<id>.<format>` in the data folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicEntry {
    /// UUID v7.
    pub id: String,
    /// Shown to the broadcaster; starts as the original file name, which is never used as a path.
    pub title: String,
    /// `mp3`, `wav` or `ogg`.
    pub format: String,
    /// How long it plays, measured by the admin window; `None` until measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    /// UUID v7.
    pub id: String,
    pub name: String,
    /// Track IDs in play order; a track can be in several playlists.
    pub tracks: Vec<String>,
}
