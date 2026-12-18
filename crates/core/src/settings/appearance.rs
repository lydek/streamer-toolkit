//! The admin window: theme, tab bar and the numbers shown after a stream.

use super::*;

/// The admin UI's themes (themes.ts), four dark and light pairs; `system` follows the operating system's light or dark
/// setting with the 靜默 pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AdminTheme {
    System,
    Quiet,
    QuietLight,
    CalmSlate,
    Daylight,
    StudioWarm,
    WarmPaper,
    Contrast,
    ContrastLight,
}

/// How the admin UI's 下播後 home shows its numbers, so a streamer can look back without number anxiety. `revealed`:
/// numbers shown one by one while masked (the admin UI's IDs, kept until shown all or hidden again).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct AfterNumbers {
    pub mode: NumbersMode,
    pub revealed: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum NumbersMode {
    /// Every number shows.
    Show,
    /// Each number shows as 「––」 until revealed.
    Mask,
    /// The tiles are folded away behind one card.
    Hide,
}

/// Which tab groups the admin UI pins in its tab bar, in order (the rest go into "More"; `[]` pins none), and
/// where the bar sits. The Host checks the format only; which group IDs exist is the admin UI's business.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct TabBar {
    pub groups: Vec<String>,
    pub position: TabBarPosition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum TabBarPosition {
    Top,
    Bottom,
}
