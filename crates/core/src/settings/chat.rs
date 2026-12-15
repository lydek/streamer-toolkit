//! The chat dock, the chat window and how chat lines are shown.

use super::*;

/// Whether the admin UI docks the chat on wide windows, how wide (CSS pixels; the Host checks the range) and on
/// which side of the pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ChatDock {
    pub open: bool,
    pub width: u16,
    /// Missing in settings saved before the choice existed: the right side.
    #[serde(default)]
    pub side: DockSide,
}

/// The always-on-top chat window (桌面置頂聊天室). The admin UI changes the look (the Host checks the ranges); the
/// desktop app keeps where the window was left. Each side writes only its own fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatWindow {
    /// Background opacity in percent, 0-100; the text stays solid.
    pub opacity: u16,
    /// Page zoom in percent, 50-200 in steps of 10.
    pub zoom: u16,
    pub style: ChatWindowStyle,
    pub show: ChatWindowShow,
    /// Clicks go through the window; a hotkey unlocks it for a moment.
    pub click_through: bool,
    /// `None` until the window was moved or resized: the system places it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<WindowBounds>,
}

impl Default for ChatWindow {
    fn default() -> Self {
        Self {
            opacity: 70,
            zoom: 100,
            style: ChatWindowStyle::default(),
            show: ChatWindowShow::default(),
            click_through: false,
            bounds: None,
        }
    }
}

/// The chat window's style: the chat overlay's (its built-in template; the default for the user's own), or one of
/// the built-in templates' looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChatWindowStyle {
    #[default]
    Obs,
    Default,
    Compact,
    Bubble,
}

/// What the chat window shows besides chat. Missing switches (a hand-edited file) take their defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct ChatWindowShow {
    /// Each line's time.
    #[schema(required)]
    pub time: bool,
    /// Twitch chat badges before the name.
    #[schema(required)]
    pub badges: bool,
    /// The 第一次聊天 tag.
    #[schema(required)]
    pub first_chat: bool,
    /// Channel points redemptions.
    #[schema(required)]
    pub redemptions: bool,
    /// Subscriptions, gifted subs, cheers and raids.
    #[schema(required)]
    pub support: bool,
}

impl Default for ChatWindowShow {
    fn default() -> Self {
        Self {
            time: true,
            badges: true,
            first_chat: true,
            redemptions: true,
            support: false,
        }
    }
}

/// A window's outer position and inner size in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum DockSide {
    Left,
    #[default]
    Right,
}

/// How the admin UI shows chat (the chat log page and the docked panel); OBS overlays follow their template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChatDisplay {
    pub style: ChatStyle,
    pub avatars: bool,
    pub badges: bool,
    pub time: bool,
    /// Alerts (follows, subs, cheers, raids…) shown among the chat lines; off shows chat only. A settings file from
    /// before this field reads as on.
    #[serde(default = "shown")]
    pub events: bool,
    /// Percent of the admin UI's text size, 85-130 in steps of 5 (the Host checks).
    pub text_size: u16,
}

fn shown() -> bool {
    true
}

/// How much room each chat line takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChatStyle {
    Compact,
    Standard,
    Comfortable,
}
