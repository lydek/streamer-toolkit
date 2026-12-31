//! User settings stored as `settings.json` in the data folder. Secrets never go here; the Twitch Client ID is
//! public by design.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

mod appearance;
mod bgm;
mod bot;
mod chat;
mod chat_filter;
mod checkin;
mod hotkeys;
mod integrations;
mod setup;
mod songs;
mod sound;
mod store;
mod stream;

#[cfg(test)]
mod tests;

pub use appearance::*;
pub use bgm::*;
pub use bot::*;
pub use chat::*;
pub use chat_filter::*;
pub use checkin::*;
pub use hotkeys::*;
pub use integrations::*;
pub use setup::*;
pub use songs::*;
pub use sound::*;
pub use store::{load, path, read, unsaved, update};
pub use stream::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub port: u16,
    pub twitch_client_id: String,
    /// Twitch scopes the broadcaster agreed to for features, asked for at every sign-in besides the base ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub twitch_scopes: Vec<String>,
    /// Modules turned off; everything else is enabled. A new data folder starts with `modules::OFF_BY_DEFAULT`.
    pub disabled_modules: Vec<String>,
    /// Disabled modules that skip outbox events instead of keeping them (paused, the default, keeps them).
    pub closed_modules: Vec<String>,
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
    /// The first-run setup was finished or skipped.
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
    /// The tab bar of the admin UI on a phone. `None`: never edited, the groups are in their own order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab_bar: Option<TabBar>,
    /// The admin UI's text size in percent (the Host checks the range). `None`: never changed, 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<u16>,
    /// The admin UI's theme. `None`: never changed, `quiet`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<AdminTheme>,
    /// The admin UI's language. `None`: never changed, `zh-TW`.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "appearance::known_language"
    )]
    pub language: Option<AdminLanguage>,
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

impl Settings {
    /// Whether the broadcaster chose not to use `service`: the Host does not connect to it then.
    pub fn unused(&self, service: ExternalService) -> bool {
        self.services
            .as_ref()
            .is_some_and(|s| s.unused.contains(&service))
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
            disabled_modules: crate::modules::OFF_BY_DEFAULT
                .iter()
                .map(|id| (*id).to_owned())
                .collect(),
            closed_modules: Vec::new(),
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
            language: None,
            settle_redemptions: None,
            console: None,
            record_retention: None,
            chat_template: "default".into(),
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
