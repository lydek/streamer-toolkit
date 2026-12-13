//! Module registry with the enable/disable switch. Disabling keeps a module's data; while disabled its
//! in-memory events (chat and the like) are dropped, not kept for later.

use std::{collections::HashSet, io, path::PathBuf, sync::RwLock};

use serde::Serialize;

use crate::settings;

/// Modules that exist in this build. A module is enabled unless the broadcaster turned it off (or it starts off,
/// `OFF_BY_DEFAULT`, and was not turned on yet).
pub const CHAT: &str = "chat";
pub const ALERTS: &str = "alerts";
pub const REDEMPTION: &str = "redemption";
pub const CHECKIN: &str = "checkin";
pub const SOUND: &str = "sound";
/// OBS scenes and items, through the streaming-software port; the switch only shows or hides its pages.
pub const SCENE: &str = "scene";
/// Background music: the music library and its playlists.
pub const BGM: &str = "bgm";
/// Counters: global counts with chat commands.
pub const COUNTER: &str = "counter";
/// The sub marathon timer: time added by subs and bits, on its own overlay.
pub const MARATHON: &str = "marathon";
/// The break card; the ID is its page's path, so its home tile keeps the ID it had while unbuilt (it was all of
/// the screen tools until the warnings and media got switches of their own).
pub const SCREEN_TOOLS: &str = "screen-tools";
/// The on-stream warnings.
pub const WARNINGS: &str = "warnings";
/// Videos and GIFs played on a redemption (on the alerts overlay).
pub const MEDIA: &str = "media";
/// 音訊混音: OBS's audio inputs, through the streaming-software port; the switch only shows or hides its page and
/// tile.
pub const MIXER: &str = "mixer";
/// 直播資訊: the title, category and tags on Twitch; the switch only shows or hides its page and tile.
pub const STREAM_INFO: &str = "stream-info";
/// 頻道點數獎勵管理: listing and changing the channel's custom rewards; the switch only shows or hides its page and
/// tile.
pub const REWARDS: &str = "rewards";
/// 投票與預測: Twitch's own polls and predictions; the switch only shows or hides its page and tile.
pub const POLLS: &str = "polls";
/// 聊天機器人: commands, timed messages, and thanks and greetings posted as the streamer (docs/modules/chat-bot.md).
pub const BOT: &str = "bot";
/// 點歌: the song list, requests and their rules (docs/modules/songs.md).
pub const SONGS: &str = "songs";
/// SO clips: a queue of Twitch clips played on their own overlay.
pub const CLIPS: &str = "clips";
/// 揪團: starting and canceling a raid on Twitch; the switch only shows or hides its page.
pub const RAIDS: &str = "raids";
/// 觀眾清單: the switch only shows or hides its page; viewers are recorded either way.
pub const VIEWERS: &str = "viewers";
/// 自訂身分組: only shows or hides the groups; they and their members are kept either way.
pub const ROLES: &str = "roles";
/// 聊天過濾: takes down messages that break its rules (docs/modules/chat-filter.md).
pub const CHAT_FILTER: &str = "chat-filter";
/// 練唱台: accompaniments from the 雷虎練唱台 program for the song queue (docs/modules/songs.md); needs 點歌.
pub const SINGING_BOOTH: &str = "singing-booth";
/// 虛擬形象: the VTuber Plus connection.
pub const AVATAR: &str = "avatar";
/// 跳跳: the mic avatar that swaps images for talking, idle and AFK.
pub const MIC_AVATAR: &str = "mic-avatar";
pub const ALL: &[&str] = &[
    CHAT,
    ALERTS,
    REDEMPTION,
    CHECKIN,
    SOUND,
    SCENE,
    BGM,
    COUNTER,
    MARATHON,
    SCREEN_TOOLS,
    WARNINGS,
    MEDIA,
    MIXER,
    STREAM_INFO,
    REWARDS,
    POLLS,
    BOT,
    SONGS,
    CLIPS,
    RAIDS,
    VIEWERS,
    ROLES,
    CHAT_FILTER,
    SINGING_BOOTH,
    AVATAR,
    MIC_AVATAR,
];

/// Modules that start off: each needs a Twitch scope the base sign-in lacks, so turning it on asks for that first, or
/// (練唱台, 虛擬形象) a program not everyone has, or (自訂身分組) the viewer list, which starts off. 聊天過濾 acts on viewers,
/// so it waits to be asked.
pub const OFF_BY_DEFAULT: &[&str] = &[
    STREAM_INFO,
    REWARDS,
    POLLS,
    BOT,
    RAIDS,
    VIEWERS,
    ROLES,
    CHAT_FILTER,
    SINGING_BOOTH,
    AVATAR,
];

/// Modules split out of another one, with the one they came from: each starts in that one's state (off, closed).
const SPLIT: &[(&str, &str)] = &[
    (WARNINGS, SCREEN_TOOLS),
    (MEDIA, SCREEN_TOOLS),
    (MARATHON, COUNTER),
];

#[derive(Debug, thiserror::Error)]
pub enum ModuleError {
    #[error("modules.unknown")]
    Unknown,
    #[error("modules.save_failed")]
    SaveFailed(#[from] io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ModuleState {
    pub id: &'static str,
    pub enabled: bool,
    /// Disabled and skipping its outbox events ("close"); a disabled module that is not closed is paused and keeps
    /// them for later.
    pub closed: bool,
}

#[derive(Default)]
struct Switches {
    disabled: HashSet<String>,
    closed: HashSet<String>,
}

impl Switches {
    /// From the saved lists; only a disabled module can be closed.
    fn of(disabled: Vec<String>, closed: Vec<String>) -> Self {
        let disabled: HashSet<String> = disabled.into_iter().collect();
        let closed = closed
            .into_iter()
            .filter(|m| disabled.contains(m))
            .collect();
        Self { disabled, closed }
    }
}

pub struct Modules {
    data_dir: PathBuf,
    switches: RwLock<Switches>,
    /// Ticks whenever a switch changes.
    changes: tokio::sync::watch::Sender<()>,
}

/// Brings the switches of the settings in use and of every stored profile up to date: split-out modules get the state
/// of the one they came from, and each module that starts off and was never put off before is put off. The markers are
/// global, so a profile not upgraded now never would be. `true` when anything changed.
fn upgrade(s: &mut settings::Settings) -> bool {
    let split_now = !s.modules_split;
    // Before any is marked, so the stored profiles get the same ones.
    let new: Vec<&str> = OFF_BY_DEFAULT
        .iter()
        .copied()
        .filter(|id| !s.modules_defaulted.iter().any(|m| m == id))
        .collect();
    if !split_now && new.is_empty() {
        return false;
    }
    let mut lists = vec![(&mut s.disabled_modules, &mut s.closed_modules)];
    lists.extend(
        s.profiles
            .iter_mut()
            .map(|p| (&mut p.disabled_modules, &mut p.closed_modules)),
    );
    for (disabled, closed) in lists {
        if split_now {
            split(disabled);
            split(closed);
        }
        for id in &new {
            if !disabled.iter().any(|m| m == id) {
                disabled.push((*id).to_owned());
            }
        }
        disabled.sort();
    }
    s.modules_split = true;
    s.modules_defaulted
        .extend(new.iter().map(|id| (*id).to_owned()));
    true
}

fn split(list: &mut Vec<String>) {
    for (new, old) in SPLIT {
        if list.iter().any(|m| m == old) && !list.iter().any(|m| m == new) {
            list.push((*new).to_owned());
        }
    }
    list.sort();
}

fn sorted(set: &HashSet<String>) -> Vec<String> {
    let mut list: Vec<String> = set.iter().cloned().collect();
    list.sort();
    list
}

impl Modules {
    pub fn load(data_dir: PathBuf) -> Self {
        let mut s = settings::load(&data_dir);
        if upgrade(&mut s) {
            // Saved so it happens once; a failed save tries again next start, which gives the same states.
            if let Err(e) = settings::update(&data_dir, |saved| {
                upgrade(saved);
            }) {
                tracing::warn!(error = %e, "split or default-off module switches not saved");
            }
        }
        Self {
            data_dir,
            switches: RwLock::new(Switches::of(s.disabled_modules, s.closed_modules)),
            changes: tokio::sync::watch::Sender::new(()),
        }
    }

    /// Ticks whenever a module is enabled, paused or closed.
    pub fn changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.changes.subscribe()
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        !self.switches.read().unwrap().disabled.contains(id)
    }

    /// Disabled with "close": its outbox events are skipped, never delivered later.
    pub fn is_closed(&self, id: &str) -> bool {
        self.switches.read().unwrap().closed.contains(id)
    }

    pub fn list(&self) -> Vec<ModuleState> {
        ALL.iter()
            .map(|id| ModuleState {
                id,
                enabled: self.is_enabled(id),
                closed: self.is_closed(id),
            })
            .collect()
    }

    /// Enables, or disables as paused (outbox events kept for later).
    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<(), ModuleError> {
        self.set(id, !enabled, false)
    }

    /// Disables as closed (outbox events skipped); a paused module switches to closed.
    pub fn close(&self, id: &str) -> Result<(), ModuleError> {
        self.set(id, true, true)
    }

    /// Lets `change` rewrite the settings, switches included, in one write; the switches follow what was written.
    /// Takes the switches lock before the settings one, as every other change does.
    pub fn apply<T>(
        &self,
        change: impl FnOnce(&mut settings::Settings) -> T,
    ) -> Result<T, ModuleError> {
        let mut switches = self.switches.write().unwrap();
        let mut out = None;
        let saved = settings::update(&self.data_dir, |s| out = Some(change(s)))?;
        *switches = Switches::of(saved.disabled_modules, saved.closed_modules);
        drop(switches);
        self.changes.send_replace(());
        Ok(out.expect("a saved update ran its change"))
    }

    /// Runs `f` while no switch is being changed: before or after a whole change, never during one.
    pub(crate) fn between_switches<T>(&self, f: impl FnOnce() -> T) -> T {
        let _switches = self.switches.read().unwrap();
        f()
    }

    /// Saves first, so the switch never claims a state that is not on disk.
    fn set(&self, id: &str, disabled: bool, closed: bool) -> Result<(), ModuleError> {
        if !ALL.contains(&id) {
            return Err(ModuleError::Unknown);
        }
        let mut switches = self.switches.write().unwrap();
        let mut next_disabled = switches.disabled.clone();
        let mut next_closed = switches.closed.clone();
        if disabled {
            next_disabled.insert(id.to_owned());
        } else {
            next_disabled.remove(id);
        }
        if closed {
            next_closed.insert(id.to_owned());
        } else {
            next_closed.remove(id);
        }
        settings::update(&self.data_dir, |s| {
            s.disabled_modules = sorted(&next_disabled);
            s.closed_modules = sorted(&next_closed);
            // Set by hand: no longer the one a profile switch holds paused.
            s.held_closed.retain(|m| m != id);
        })?;
        *switches = Switches {
            disabled: next_disabled,
            closed: next_closed,
        };
        drop(switches);
        self.changes.send_replace(());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn split_out_modules_start_in_the_state_of_the_one_they_came_from_once() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        settings::update(&dir, |s| {
            s.disabled_modules = vec!["counter".into(), "screen-tools".into()];
            s.closed_modules = vec!["screen-tools".into()];
        })
        .unwrap();
        let m = Modules::load(dir.clone());
        for id in [SCREEN_TOOLS, WARNINGS, MEDIA] {
            assert!(!m.is_enabled(id) && m.is_closed(id), "{id}");
        }
        assert!(!m.is_enabled(MARATHON) && !m.is_closed(MARATHON));
        // Turned back on afterwards, it stays on after a restart: the split happens once.
        m.set_enabled(WARNINGS, true).unwrap();
        assert!(Modules::load(dir.clone()).is_enabled(WARNINGS));
    }

    use super::*;

    #[test]
    fn modules_needing_a_scope_start_off_once() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let m = Modules::load(dir.clone());
        assert!(!m.is_enabled(STREAM_INFO) && !m.is_closed(STREAM_INFO));
        assert!(!m.is_enabled(AVATAR) && !m.is_closed(AVATAR));
        assert!(m.is_enabled(CHAT));
        // Turned on, it stays on after a restart.
        m.set_enabled(STREAM_INFO, true).unwrap();
        assert!(Modules::load(dir.clone()).is_enabled(STREAM_INFO));
    }

    #[test]
    fn switch_persists_and_rejects_unknown_modules() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let modules = Modules::load(dir.clone());
        assert!(modules.is_enabled(CHAT));

        modules.set_enabled(CHAT, false).unwrap();
        assert!(!modules.is_enabled(CHAT));
        assert!(
            !Modules::load(dir.clone()).is_enabled(CHAT),
            "kept across restarts"
        );

        modules.set_enabled(CHAT, true).unwrap();
        assert!(Modules::load(dir.clone()).is_enabled(CHAT));
        assert!(matches!(
            modules.set_enabled("nope", false),
            Err(ModuleError::Unknown)
        ));

        modules.close(CHECKIN).unwrap();
        let reloaded = Modules::load(dir.clone());
        assert!(
            !reloaded.is_enabled(CHECKIN) && reloaded.is_closed(CHECKIN),
            "closed is kept"
        );
        modules.set_enabled(CHECKIN, false).unwrap();
        assert!(!modules.is_closed(CHECKIN), "disabling again pauses");
        modules.close(CHECKIN).unwrap();
        modules.set_enabled(CHECKIN, true).unwrap();
        assert!(modules.is_enabled(CHECKIN) && !modules.is_closed(CHECKIN));
    }
}
