//! The check-in feature and its card style.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckinSettings {
    /// The default chat command without its `!`. Never saved: the one in use is in `chat_commands` (key `checkin`).
    #[serde(skip_serializing)]
    pub command: String,
    /// IANA time zone the business day is judged in; the computer's own until one is chosen.
    pub time_zone: String,
    /// Local hour (0–23) a new business day starts.
    pub reset_hour: u32,
    /// Slots on a stamp card.
    pub card_slots: u32,
    /// Twitch ID of the channel points reward that checks in; `None`: chat only.
    pub reward_id: Option<String>,
    /// How the stamp card looks on the overlay; the check-in module checks it.
    pub card: CardStyle,
}

/// The computer's IANA time zone; `UTC` when the system's zone has no name.
fn system_time_zone() -> String {
    jiff::tz::TimeZone::try_system()
        .ok()
        .and_then(|zone| zone.iana_name().map(str::to_owned))
        .unwrap_or_else(|| "UTC".into())
}

impl Default for CheckinSettings {
    fn default() -> Self {
        Self {
            command: crate::zh_tw::commands::CHECKIN.into(),
            time_zone: system_time_zone(),
            reset_hour: 0,
            card_slots: 10,
            reward_id: None,
            card: CardStyle::default(),
        }
    }
}

/// The stamp card's look. Images are file names in the data folder's `checkin/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardStyle {
    /// `simple` or `journal`.
    pub preset: String,
    /// `#RRGGBB`.
    pub background_color: String,
    pub background_image: Option<String>,
    /// `#RRGGBB`.
    pub stamp_color: String,
    pub stamp_image: Option<String>,
    /// Slots per row.
    pub per_row: u32,
    /// May hold `#觀眾#`, `#章數#`, `#次數#` and `#格數#`.
    pub title: String,
    /// May hold the same variables as `title`.
    pub description: String,
    /// `fade`, `slide`, `pop` or `none`.
    pub animation: String,
    /// A repeat check-in on the same business day shows the card too (nothing is recorded).
    pub show_repeat: bool,
}

impl Default for CardStyle {
    fn default() -> Self {
        Self {
            preset: "simple".into(),
            background_color: "#181624".into(),
            background_image: None,
            stamp_color: "#d8b7ff".into(),
            stamp_image: None,
            per_row: 10,
            title: crate::zh_tw::card::TITLE.into(),
            description: crate::zh_tw::card::DESCRIPTION.into(),
            animation: "slide".into(),
            show_repeat: false,
        }
    }
}
