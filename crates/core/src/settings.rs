//! User settings stored as `settings.json` in the data folder. Secrets never go here; the Twitch Client ID is
//! public by design.

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use crate::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub port: u16,
    pub twitch_client_id: String,
    /// Twitch scopes the broadcaster agreed to for features, asked for at every sign-in besides the base ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub twitch_scopes: Vec<String>,
    /// Modules the broadcaster turned off; everything else is enabled.
    pub disabled_modules: Vec<String>,
    /// Disabled modules that skip outbox events instead of keeping them (paused, the default, keeps them).
    pub closed_modules: Vec<String>,
    /// The warnings, media and marathon switches were split out of screen tools and counters (once, on the first
    /// start that has them).
    pub modules_split: bool,
    /// Modules that start off (`modules::OFF_BY_DEFAULT`) already put in `disabled_modules` once, so turning one
    /// on later sticks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub modules_defaulted: Vec<String>,
    /// 投票 saved to start again in one click, in the broadcaster's order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub poll_templates: Vec<PollTemplate>,
    /// 聊天機器人 (docs/modules/chat-bot.md); command names and who may use them are in `chat_commands`.
    pub bot: BotSettings,
    /// 聊天過濾 (docs/modules/chat-filter.md).
    pub chat_filter: ChatFilterSettings,
    /// 點歌 (docs/modules/songs.md); the command's name and who may use it are in `chat_commands`.
    pub songs: SongSettings,
    /// 練唱台: where the 雷虎練唱台 program listens (this machine only).
    pub singing_booth: SingingBoothSettings,
    /// 虛擬形象: where VTuber Plus's WebSocket server listens (this machine only).
    pub vtuber_plus: VtuberPlusSettings,
    /// 跳跳: which OBS input is its mic and how talking, idle and AFK are told apart.
    pub mic_avatar: MicAvatarSettings,
    /// Where obs-websocket listens; its password lives in the Windows Credential Manager.
    pub obs: ObsSettings,
    /// "Don't show again" on the close hint: ✕ hides the admin window without asking.
    pub skip_close_hint: bool,
    /// The first-run setup was finished or skipped; see `Settings::setup_finished` for older data folders.
    pub setup_done: bool,
    /// Admin home tile IDs in display order. `None`: never arranged, the admin UI shows its defaults (and nothing
    /// is written); `Some([])`: the broadcaster removed every tile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_tiles: Option<Vec<String>>,
    /// The 開播前 and 下播後 homes, like `home_tiles`, which is the 直播中 one (it was the only home before).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_tiles_before: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_tiles_after: Option<Vec<String>>,
    /// Which home `home_tiles` was saved for (0: tiles in two groups, 1: one grid, 2: one grid with the stage
    /// blocks, 3: the 直播中 home of three). An older list is brought up to date once, the first time it is read (`crates/host/src/home_tiles.rs`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub home_tiles_version: u8,
    /// The admin UI's docked chat panel. `None`: never changed, the admin UI shows its defaults (closed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_dock: Option<ChatDock>,
    /// 桌面置頂聊天室: the always-on-top chat window's look and where it was left.
    pub chat_window: ChatWindow,
    /// How the admin UI shows chat. `None`: never changed, the admin UI's defaults.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_display: Option<ChatDisplay>,
    /// How the 下播後 home shows its numbers. `None`: never changed, they show.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_numbers: Option<AfterNumbers>,
    /// The OBS input the mixer treats as the mic (its tile mutes it). `None`: not chosen; it is never guessed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mixer_mic: Option<String>,
    /// 模式, in the broadcaster's order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<crate::modes::Mode>,
    /// Services the broadcaster chose not to use, and the modules turned off for that. `None`: both in use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub services: Option<ServiceUse>,
    /// The admin UI's tab bar. `None`: never edited, every group is in the bar on top.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab_bar: Option<TabBar>,
    /// The admin UI's text size in percent (the Host checks the range). `None`: never changed, 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<u16>,
    /// The admin UI's theme. `None`: never changed, `lavender`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<AdminTheme>,
    /// 兌換時播放: settle redemptions on Twitch by what they played (fulfilled when everything played, refunded
    /// otherwise). `None`: never changed, on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settle_redemptions: Option<bool>,
    /// The remote console for a paired OBS dock or browser. `None`: never changed, off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub console: Option<ConsoleSettings>,
    /// How long chat and activity records are kept. `None`: never changed, [`RecordRetention::DEFAULT`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record_retention: Option<RecordRetention>,
    /// The chat overlay template: a built-in ID, or `custom` for the data folder's `templates/chat/`. The Host
    /// checks it; an unknown value means the default.
    pub chat_template: String,
    /// The chat overlay's text size in px (16–48); `None` keeps each template's own size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_text_size: Option<u16>,
    /// The alert overlay's built-in template. The Host checks it; an unknown value means the default.
    pub alert_template: String,
    /// How long each alert kind shows: kind → seconds, or `null` for as long as its sound. A missing kind has the
    /// alerts module's default, and that module checks the values.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub alert_seconds: BTreeMap<String, Option<u8>>,
    /// Check-in rules; the check-in module validates them and falls back to defaults for values it cannot use.
    pub checkin: CheckinSettings,
    /// Every feature's chat commands by key (`commands::Declared`); a key not here has its declared default.
    pub chat_commands: BTreeMap<String, crate::commands::CommandEntry>,
    /// Imported sound files; the sound module checks them.
    pub sound: SoundSettings,
    /// Imported background music and its playlists; the bgm module checks them.
    pub bgm: BgmSettings,
    /// Look for a newer release on GitHub at start and every 24 h; off means no request at all.
    pub update_check: bool,
    /// The release the broadcaster chose to skip ("not this one"); only a newer one shows the notice again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dismissed_version: Option<String>,
    /// SO clip playback; the clips module checks it.
    pub clips: ClipsSettings,
    /// 揪團.
    pub raids: RaidSettings,
    /// 全域快速鍵 (設定 › 快速鍵).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hotkeys: Vec<Hotkey>,
    /// The master switch of the shortcuts, turned off; on by default.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hotkeys_off: bool,
    /// The pinned chat window's unlock keys, when changed from Ctrl+Shift+L; spelled like [`Hotkey::combo`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlock_hotkey: Option<String>,
    /// The rewards a shortcut paused and may resume. A mode or the rewards page setting a reward's pause takes it off.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hotkey_paused_rewards: Vec<String>,
    /// The profiles not in use, in their order; the one in use is the fields above ([`Profile`] names which).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub profiles: Vec<Profile>,
    /// The name of the profile in use; `None`: never named, 「預設」.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_name: Option<String>,
    /// Where the profile in use stands among all of them, so switching does not reorder the list.
    #[serde(skip_serializing_if = "is_first")]
    pub profile_position: usize,
    /// Modules the profile in use has closed, kept paused since a switch because they had events waiting.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub held_closed: Vec<String>,
    /// 機器人帳號: who the chat bot speaks as, from its sign-in until signed out; its tokens are only in the secret
    /// store.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot_account: Option<BotAccount>,
}

fn is_first(position: &usize) -> bool {
    *position == 0
}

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
    #[serde(skip_serializing_if = "is_zero")]
    pub home_tiles_version: u8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hotkeys: Vec<Hotkey>,
    /// `bgm.scene_rules`: what plays on which OBS scene.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bgm_scene_rules: Vec<SceneRule>,
}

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

/// The admin UI's themes (themes.ts); `system` follows the operating system's light or dark setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AdminTheme {
    System,
    Lavender,
    Contrast,
    Mocha,
    Graphite,
    SakuraNight,
    Daylight,
    Milktea,
    Sakura,
    Slate,
    ContrastLight,
}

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

impl Settings {
    /// Whether the broadcaster chose not to use `service`: the Host does not connect to it then.
    pub fn unused(&self, service: ExternalService) -> bool {
        self.services
            .as_ref()
            .is_some_and(|s| s.unused.contains(&service))
    }

    /// Whether the first-run setup is behind the broadcaster: finished or skipped, or a data folder from before
    /// the setup existed that already has a Twitch Client ID or OBS settings of its own.
    pub fn setup_finished(&self) -> bool {
        self.setup_done || !self.twitch_client_id.is_empty() || self.obs != ObsSettings::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ParkedModule {
    /// The service whose switch turned it off.
    pub service: ExternalService,
    /// The module's ID.
    pub id: String,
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

/// One imported sound; its file is `sounds/<id>.<format>` in the data folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundEntry {
    /// UUID v7.
    pub id: String,
    /// Shown to the broadcaster; starts as the original file name, which is never used as a path.
    pub label: String,
    /// 0–100 (%).
    pub volume: u8,
    /// `mp3`, `wav` or `ogg`.
    pub format: String,
    /// How long it plays, measured by the admin window; `None` until measured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
}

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
            message: "我們要揪團去 {頻道} 囉，大家一起來！".into(),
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckinSettings {
    /// The chat command without its `!`. Only read: it moved to `chat_commands` (key `checkin`), and the
    /// check-in module carries an older file's value over once.
    #[serde(skip_serializing)]
    pub command: String,
    /// IANA time zone the business day is judged in.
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

impl Default for CheckinSettings {
    fn default() -> Self {
        Self {
            command: "打卡".into(),
            time_zone: "Asia/Taipei".into(),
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
            title: "#觀眾#".into(),
            description: "累計 #次數# 次".into(),
            animation: "slide".into(),
            show_repeat: false,
        }
    }
}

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

impl Default for Settings {
    fn default() -> Self {
        Self {
            port: crate::DEFAULT_PORT,
            twitch_client_id: String::new(),
            twitch_scopes: Vec::new(),
            clips: ClipsSettings::default(),
            raids: RaidSettings::default(),
            disabled_modules: Vec::new(),
            closed_modules: Vec::new(),
            modules_split: false,
            modules_defaulted: Vec::new(),
            poll_templates: Vec::new(),
            bot: BotSettings::default(),
            chat_filter: ChatFilterSettings::default(),
            songs: SongSettings::default(),
            singing_booth: SingingBoothSettings::default(),
            vtuber_plus: VtuberPlusSettings::default(),
            mic_avatar: MicAvatarSettings::default(),
            obs: ObsSettings::default(),
            skip_close_hint: false,
            setup_done: false,
            home_tiles: None,
            home_tiles_before: None,
            home_tiles_after: None,
            home_tiles_version: 0,
            chat_dock: None,
            chat_window: ChatWindow::default(),
            chat_display: None,
            after_numbers: None,
            mixer_mic: None,
            modes: Vec::new(),
            services: None,
            tab_bar: None,
            text_size: None,
            theme: None,
            settle_redemptions: None,
            console: None,
            record_retention: None,
            chat_template: "default".into(),
            chat_text_size: None,
            alert_template: "default".into(),
            alert_seconds: BTreeMap::new(),
            checkin: CheckinSettings::default(),
            chat_commands: BTreeMap::new(),
            sound: SoundSettings::default(),
            bgm: BgmSettings::default(),
            update_check: true,
            dismissed_version: None,
            hotkeys: Vec::new(),
            hotkeys_off: false,
            unlock_hotkey: None,
            hotkey_paused_rewards: Vec::new(),
            profiles: Vec::new(),
            profile_name: None,
            profile_position: 0,
            held_closed: Vec::new(),
            bot_account: None,
        }
    }
}

pub fn path(config_dir: &Path) -> PathBuf {
    config_dir.join("settings.json")
}

/// Missing settings mean defaults. A file that cannot be read or parsed also falls back to defaults so startup is
/// never blocked; [`update`] then refuses to write, so the file is never overwritten.
pub fn load(config_dir: &Path) -> Settings {
    read(config_dir).unwrap_or_default()
}

/// Like [`load`], but a file that exists and cannot be read or parsed is an error (`InvalidData` when it does
/// not parse). Each broken version is first copied next to it, see [`back_up`].
pub fn read(config_dir: &Path) -> io::Result<Settings> {
    let path = path(config_dir);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(e) => {
            back_up(&path);
            return Err(e);
        }
    };
    serde_json::from_str(&text).map_err(|e| {
        back_up(&path);
        io::Error::new(io::ErrorKind::InvalidData, e)
    })
}

/// Copies a broken settings file to `settings.json.<UTC time>.bak`; returns whether a copy was made. Each broken
/// version is copied once (the admin UI polls settings), and never over an earlier copy.
fn back_up(path: &Path) -> bool {
    let current = match fs::read(path) {
        Ok(current) => current,
        Err(e) => {
            tracing::error!(code = "settings.unreadable", error = %e, "could not keep a copy");
            return false;
        }
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    let kept = fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        name.starts_with("settings.json.")
            && name.ends_with(".bak")
            && fs::read(e.path()).is_ok_and(|b| b == current)
    });
    if kept {
        return false;
    }
    let stamp = Timestamp::now().strftime("%Y%m%dT%H%M%S%3fZ");
    let backup = path.with_extension(format!("json.{stamp}.bak"));
    match write_synced(&backup, &current) {
        Ok(()) => {
            tracing::warn!(code = "settings.unreadable", backup = %backup.display(), "kept a copy");
            true
        }
        Err(e) => {
            tracing::error!(code = "settings.unreadable", error = %e, "could not keep a copy");
            false
        }
    }
}

/// Writes and flushes to disk before returning.
fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

pub fn save(config_dir: &Path, settings: &Settings) -> io::Result<()> {
    fs::create_dir_all(config_dir)?;
    let path = path(config_dir);
    // Written to disk before the rename, so a crash or power cut never leaves a half-written or empty file.
    let tmp = path.with_extension("json.tmp");
    write_synced(&tmp, &serde_json::to_vec_pretty(settings)?)?;
    fs::rename(tmp, path)
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// Reads, applies `change`, and saves in one step. Serialized so two callers never lose each other's change. A
/// settings file that cannot be read or parsed is an error and stays as it is.
pub fn update(config_dir: &Path, change: impl FnOnce(&mut Settings)) -> io::Result<Settings> {
    static WRITER: Mutex<()> = Mutex::new(());
    // The lock guards no data, only the order of writers: a panic inside `change` must not stop later saves.
    let _writer = WRITER.lock().unwrap_or_else(PoisonError::into_inner);
    let mut settings = read(config_dir)?;
    change(&mut settings);
    save(config_dir, &settings)?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_keeps_defaults() {
        let s: Settings = serde_json::from_str(r#"{"port":5000}"#).unwrap();
        assert_eq!(s.port, 5000);
        assert_eq!(s.twitch_client_id, "");
        assert_eq!(s.obs, ObsSettings::default());
        assert_eq!((s.obs.host.as_str(), s.obs.port), ("127.0.0.1", 4455));
    }

    #[test]
    fn setup_counts_as_finished_for_folders_set_up_before_it_existed() {
        let fresh: Settings = serde_json::from_str("{}").unwrap();
        assert!(!fresh.setup_finished());
        let done: Settings = serde_json::from_str(r#"{"setup_done":true}"#).unwrap();
        assert!(done.setup_finished());
        // Upgraded folders: no flag yet, but a Client ID or OBS settings of their own.
        let with_client_id: Settings =
            serde_json::from_str(r#"{"twitch_client_id":"abc"}"#).unwrap();
        assert!(with_client_id.setup_finished());
        let with_obs: Settings =
            serde_json::from_str(r#"{"obs":{"host":"192.168.1.5","port":4455}}"#).unwrap();
        assert!(with_obs.setup_finished());
    }

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn backups(dir: &Path) -> Vec<String> {
        let mut kept: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "bak"))
            .map(|p| fs::read_to_string(p).unwrap())
            .collect();
        kept.sort();
        kept
    }

    #[test]
    fn broken_file_is_backed_up_before_defaults_are_used() {
        let tmp = temp_dir();
        let dir = tmp.path().to_path_buf();
        let broken = r#"{"port":"not a number","twitch_client_id":"abc"}"#;
        fs::write(path(&dir), broken).unwrap();
        assert_eq!(load(&dir), Settings::default());
        assert_eq!(backups(&dir), [broken]);
        assert!(
            !back_up(&path(&dir)),
            "same broken file is not copied again"
        );
        fs::write(path(&dir), "{").unwrap();
        assert!(back_up(&path(&dir)), "a different broken file is copied");
        assert_eq!(backups(&dir), ["{", broken], "never over an earlier copy");
    }

    #[test]
    fn a_broken_file_is_never_overwritten_by_a_save() {
        let tmp = temp_dir();
        let dir = tmp.path().to_path_buf();
        let broken = r#"{"port":5000,"twitch_client_id":"abc""#;
        fs::write(path(&dir), broken).unwrap();
        let e = update(&dir, |s| s.skip_close_hint = true).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        assert!(read(&dir).is_err());
        assert_eq!(
            fs::read_to_string(path(&dir)).unwrap(),
            broken,
            "byte for byte"
        );
        assert_eq!(backups(&dir), [broken]);
    }

    #[test]
    fn home_tiles_tell_never_arranged_from_emptied() {
        let never = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!never.contains("home_tiles"), "None writes nothing");
        let emptied = Settings {
            home_tiles: Some(Vec::new()),
            ..Settings::default()
        };
        let text = serde_json::to_string(&emptied).unwrap();
        assert!(text.contains(r#""home_tiles":[]"#), "{text}");
        assert_eq!(
            serde_json::from_str::<Settings>(&text).unwrap().home_tiles,
            Some(Vec::new())
        );
        assert_eq!(
            serde_json::from_str::<Settings>(&never).unwrap().home_tiles,
            None
        );
    }

    #[test]
    fn update_round_trips() {
        let tmp = temp_dir();
        let dir = tmp.path().to_path_buf();
        let saved = update(&dir, |s| s.twitch_client_id = "abc".into()).unwrap();
        assert_eq!(load(&dir), saved);
    }

    #[test]
    fn a_panic_inside_update_saves_nothing_and_later_updates_still_save() {
        let tmp = temp_dir();
        let dir = tmp.path().to_path_buf();
        update(&dir, |s| s.port = 5000).unwrap();
        let panicked = std::panic::catch_unwind(|| {
            update(&dir, |s| {
                s.port = 1;
                panic!("a bug inside the change");
            })
        });
        assert!(panicked.is_err());
        assert_eq!(load(&dir).port, 5000, "the file stays as it was");
        update(&dir, |s| s.port = 6000).unwrap();
        assert_eq!(load(&dir).port, 6000);
    }
}

/// A poll saved to start again: its question, choices and how long voting lasts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct PollTemplate {
    pub title: String,
    pub choices: Vec<String>,
    pub seconds: u32,
}

/// 點歌's settings (docs/modules/songs.md).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SongSettings {
    /// What the chat bot answers to a request from chat.
    pub replies: SongReplies,
    pub rules: SongRules,
}

/// 點歌規則: they apply to requests from chat (and channel points), never to the streamer's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct SongRules {
    /// Words that are not exactly a title are matched for typos, romaji and kana; off, they all wait for review.
    pub fuzzy: bool,
    /// Requests one viewer may have queued, singing or waiting for review at once (1–20).
    pub per_viewer: u32,
    /// Days after a song was sung before it may be requested again (0–365); 0: no wait.
    pub same_song_days: u32,
    /// Viewers who may not request: a login or display name each, compared ignoring case.
    pub blocked: Vec<String>,
    /// The channel point reward whose redemptions request the song typed in (點歌).
    pub reward_id: Option<String>,
    /// The channel point reward whose redemptions request a song picked at random (隨機點歌).
    pub random_reward_id: Option<String>,
    /// Days a song picked at random is not picked again (0–365).
    pub random_days: u32,
    /// The longer since a song was last requested, the likelier a random pick takes it.
    pub favor_old: bool,
    /// A chat line naming a song sung before, which is not queued or singing, shows on the song overlay when it was
    /// last sung.
    pub hints: bool,
}

impl Default for SongRules {
    fn default() -> Self {
        Self {
            fuzzy: true,
            per_viewer: 2,
            same_song_days: 3,
            blocked: Vec::new(),
            reward_id: None,
            random_reward_id: None,
            random_days: 7,
            favor_old: true,
            hints: true,
        }
    }
}

/// One reply per outcome of a request; `{觀眾}` `{歌名}` `{歌手}` `{順位}` `{輸入}` `{天數}` are filled in. An empty
/// reply posts nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct SongReplies {
    pub queued: String,
    /// No song matched for sure: it waits for the streamer's review.
    pub review: String,
    pub not_found: String,
    /// Several songs have that title.
    pub several: String,
    /// Its category is closed for requests.
    pub not_open: String,
    pub already_queued: String,
    pub full: String,
    /// The viewer has as many requests as the rules allow.
    pub too_many: String,
    /// The song was sung too recently; `{天數}` is the days left.
    pub cooldown: String,
    /// The viewer may not request.
    pub blocked: String,
    /// A song picked at random was queued.
    pub random_queued: String,
    /// A random pick found nothing to take (no open song, or all of them waiting).
    pub random_none: String,
}

impl Default for SongReplies {
    fn default() -> Self {
        Self {
            queued: "{觀眾} 點了「{歌名}」，排在第 {順位} 首".into(),
            review: "{觀眾}「{輸入}」等實況主確認後再排入".into(),
            not_found: "{觀眾} 歌單裡找不到「{輸入}」".into(),
            several: "{觀眾} 有好幾首「{輸入}」，請加上歌手".into(),
            not_open: "{觀眾}「{歌名}」現在不開放點".into(),
            already_queued: "{觀眾}「{歌名}」已經在待唱了".into(),
            full: "{觀眾} 待唱已經滿了，晚點再點".into(),
            too_many: "{觀眾} 你點的歌還沒唱完，唱完再點".into(),
            cooldown: "{觀眾}「{歌名}」最近唱過，{天數} 天後才能再點".into(),
            blocked: "{觀眾} 現在不能點歌".into(),
            random_queued: "{觀眾} 抽到「{歌名}」，排在第 {順位} 首".into(),
            random_none: "{觀眾} 現在沒有能抽的歌".into(),
        }
    }
}

/// Who the chat filter leaves alone besides the broadcaster and moderators, who always are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct ChatFilterExempt {
    pub vips: bool,
    pub subscribers: bool,
    /// IDs of custom viewer groups.
    pub groups: Vec<String>,
}

impl Default for ChatFilterExempt {
    fn default() -> Self {
        Self {
            vips: true,
            subscribers: true,
            groups: Vec::new(),
        }
    }
}

/// 聊天過濾 (docs/modules/chat-filter.md): which rules are on, their limits and lists. Every rule starts off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct ChatFilterSettings {
    pub terms: ChatFilterSwitch,
    pub links: ChatFilterSwitch,
    pub repeats: ChatFilterRepeats,
    pub emotes: ChatFilterEmotes,
    pub caps: ChatFilterCaps,
    pub chars: ChatFilterChars,
    /// Blocked words and phrases; `*` stands for the rest of a word.
    pub blocked_terms: Vec<String>,
    /// Domains links may point to, with everything under them.
    pub allowed_urls: Vec<String>,
    pub exempt: ChatFilterExempt,
}

/// What is done about a message that breaks a rule.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChatFilterAction {
    #[default]
    Delete,
    Timeout,
    Ban,
}

/// Each rule's switch, what it does, and how long its timeout lasts (kept while another action is chosen).
macro_rules! chat_filter_rule {
    ($(#[$doc:meta])* $name:ident, $action:ident, $timeout:literal $(, $limit:ident = $value:literal)*) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
        #[serde(default)]
        pub struct $name {
            pub enabled: bool,
            pub action: ChatFilterAction,
            /// 1 to 1209600 (14 days).
            pub timeout_seconds: u32,
            $(pub $limit: u32,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self {
                    enabled: false,
                    action: ChatFilterAction::$action,
                    timeout_seconds: $timeout,
                    $($limit: $value,)*
                }
            }
        }
    };
}

chat_filter_rule!(
    /// A rule with no limit to set.
    ChatFilterSwitch,
    Delete,
    600
);
chat_filter_rule!(
    /// The same sentence `times` times within `seconds`.
    ChatFilterRepeats,
    Timeout,
    60,
    seconds = 30,
    times = 3
);
chat_filter_rule!(
    /// More than `count` Twitch emotes.
    ChatFilterEmotes,
    Delete,
    600,
    count = 15
);
chat_filter_rule!(
    /// At least `count` English letters, all upper case.
    ChatFilterCaps,
    Delete,
    600,
    count = 10
);
chat_filter_rule!(
    /// One character `count` times in a row.
    ChatFilterChars,
    Timeout,
    30,
    count = 12
);

/// What the chat bot says (docs/modules/chat-bot.md).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BotSettings {
    /// Each command's reply and cooldown; its name and who may use it are under `bot.<id>` in `chat_commands`.
    pub commands: Vec<BotCommand>,
    pub timers: Vec<BotTimer>,
    pub greetings: BotGreetings,
}

/// 自動感謝與歡迎: one message per kind, each switched on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct BotGreetings {
    pub follow: Greeting,
    pub first_chat: Greeting,
    pub returning: ReturnGreeting,
    /// Subs and resubs; gifted subs are not thanked.
    pub sub: Greeting,
    pub bits: BitsGreeting,
    pub raid: Greeting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Greeting {
    pub enabled: bool,
    pub message: String,
}

/// A returning viewer's first message this stream, after `days` or more without being seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ReturnGreeting {
    pub enabled: bool,
    pub message: String,
    /// `false`: only tag the chat line (回訪 · N 天沒來); `true`: post the message.
    pub post: bool,
    pub days: u32,
}

/// Bits in three tiers: 1–99, 100–999, 1000 and more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BitsGreeting {
    pub enabled: bool,
    pub small: String,
    pub medium: String,
    pub large: String,
}

impl Default for BotGreetings {
    /// The prototype's messages, each kind on as there (the module itself starts off).
    fn default() -> Self {
        let greeting = |enabled: bool, message: &str| Greeting {
            enabled,
            message: message.into(),
        };
        Self {
            follow: greeting(true, "謝謝 {觀眾} 的追隨，歡迎！"),
            first_chat: greeting(false, "歡迎 {觀眾} 第一次來聊天！"),
            returning: ReturnGreeting {
                enabled: true,
                message: "{觀眾} 歡迎回來！".into(),
                post: false,
                days: 7,
            },
            sub: greeting(true, "感謝 {觀眾} 的訂閱！"),
            bits: BitsGreeting {
                enabled: true,
                small: "謝謝 {觀眾} 的 {數量} 小奇點！".into(),
                medium: "哇！{觀眾} 送了 {數量} 小奇點，太感謝了！".into(),
                large: "{觀眾} 你是大老闆！{數量} 小奇點！".into(),
            },
            raid: greeting(true, "感謝 {觀眾} 帶著 {數量} 人揪團！"),
        }
    }
}

/// A message posted on a timer while live, unless chat was too quiet since its last one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotTimer {
    /// UUID v7.
    pub id: String,
    pub name: String,
    pub message: String,
    pub every_minutes: u32,
    /// Chat lines needed since its last send (or the stream's start); fewer skip this time.
    pub min_chat_lines: u32,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotCommand {
    /// UUID v7; its key in the command table is `bot.<id>`.
    pub id: String,
    pub reply: String,
    /// Shared by everyone; 0: no cooldown.
    pub cooldown_seconds: u32,
    /// Each viewer's own; 0: no cooldown.
    #[serde(default)]
    pub viewer_cooldown_seconds: u32,
    pub enabled: bool,
}
