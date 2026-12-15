//! What is set up: the settings profile, the bot account, the services in use and the modules put aside.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotAccount {
    pub login: String,
    pub user_id: String,
}

/// One set of the settings a profile covers: module switches, home tiles and shortcuts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub disabled_modules: Vec<String>,
    pub closed_modules: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_tiles: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_tiles_before: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_tiles_after: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hotkeys: Vec<Hotkey>,
    /// `bgm.scene_rules`: what plays on which OBS scene.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bgm_scene_rules: Vec<SceneRule>,
}

/// Twitch or OBS not used at all (設定 › 功能): `unused` lists them; `parked` are the modules that were on and were
/// turned off because of it, so turning the service back on turns exactly those on again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ServiceUse {
    pub unused: Vec<ExternalService>,
    pub parked: Vec<ParkedModule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ExternalService {
    Twitch,
    Obs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ParkedModule {
    /// The service whose switch turned it off.
    pub service: ExternalService,
    /// The module's ID.
    pub id: String,
}
