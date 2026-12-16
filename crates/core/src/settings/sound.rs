//! The sound library and the sound slots.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundSettings {
    pub library: Vec<SoundEntry>,
    /// What plays where, e.g. `alert.follow` → a library sound's ID or `silent`, or (reward slots) several IDs to
    /// pick from. A missing slot plays its default: the built-in sound for alerts, nothing for check-ins.
    pub slots: BTreeMap<String, SlotValue>,
    /// The built-in sound's volume per alert slot, 0–100 (%). A missing slot has the sound module's default.
    pub built_in_volumes: BTreeMap<String, u8>,
    /// Master volume, 0–100 (%), applied on top of each sound's own: reward, alert and check-in sounds.
    pub volume: u8,
}

/// What a sound slot holds: one library sound's ID (or `silent`), or several IDs, one picked each time it plays.
/// Untagged, so a settings file from before lists reads as `One`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(untagged)]
pub enum SlotValue {
    One(String),
    Many(Vec<String>),
}

impl SlotValue {
    /// The IDs it names (`silent` included for `One`).
    pub fn ids(&self) -> Vec<&str> {
        match self {
            Self::One(id) => vec![id.as_str()],
            Self::Many(ids) => ids.iter().map(String::as_str).collect(),
        }
    }

    pub fn contains(&self, id: &str) -> bool {
        self.ids().contains(&id)
    }
}

impl From<&str> for SlotValue {
    fn from(id: &str) -> Self {
        Self::One(id.into())
    }
}

impl From<String> for SlotValue {
    fn from(id: String) -> Self {
        Self::One(id)
    }
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            library: Vec::new(),
            slots: BTreeMap::new(),
            built_in_volumes: BTreeMap::new(),
            volume: 100,
        }
    }
}

/// Keep records for this many days (1–3650), or forever; older ones are deleted on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RecordRetention {
    Days(u16),
    Forever,
}

impl RecordRetention {
    pub const DEFAULT: Self = Self::Days(30);
    pub const MAX_DAYS: u16 = 3650;

    pub fn valid(self) -> bool {
        match self {
            Self::Days(days) => (1..=Self::MAX_DAYS).contains(&days),
            Self::Forever => true,
        }
    }
}

/// A library entry is a sound file, or a combo of other entries (no file of its own).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    #[default]
    File,
    Combo,
}

impl SoundKind {
    fn is_file(&self) -> bool {
        *self == Self::File
    }
}

/// One step of a combo. A sound step starts its sound at the cursor without waiting for it to end; a wait moves the
/// cursor on. `repeat` plays a sound step again `repeat - 1` more times, each `gap_ms` after the start of the one
/// before (the cursor ends at the last start).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ComboStep {
    Sound {
        /// A file sound of the library (a combo cannot hold a combo).
        sound_id: String,
        /// 0–100 (%); left out, 100. Played at this volume times the combo's and the master volume, never the
        /// member's own.
        #[serde(default = "ComboStep::default_volume")]
        #[schema(required)]
        volume: u8,
        /// 1–20; left out, 1.
        #[serde(default = "ComboStep::default_repeat")]
        #[schema(required)]
        repeat: u8,
        /// 0–5000 ms from one start to the next, used when `repeat` is above 1; left out, 100.
        #[serde(default = "ComboStep::default_gap_ms")]
        #[schema(required)]
        gap_ms: u16,
    },
    Wait {
        /// 0–10000 ms.
        ms: u16,
    },
}

impl ComboStep {
    fn default_volume() -> u8 {
        100
    }

    fn default_repeat() -> u8 {
        1
    }

    fn default_gap_ms() -> u16 {
        100
    }
}

/// One library entry: an imported sound (its file is `sounds/<id>.<format>` in the data folder), or a combo.
/// Entries from before combos have neither `kind` nor `steps` and read as files.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundEntry {
    /// UUID v7.
    pub id: String,
    /// Shown to the broadcaster; starts as the original file name, which is never used as a path.
    pub label: String,
    /// 0–100 (%).
    pub volume: u8,
    /// `mp3`, `wav` or `ogg`; empty for a combo.
    pub format: String,
    /// How long it plays, measured by the admin window; `None` until measured, and always `None` for a combo (its
    /// length comes from its steps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "SoundKind::is_file")]
    pub kind: SoundKind,
    /// A combo's steps; empty for a file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<ComboStep>,
}
