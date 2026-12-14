//! 全域快速鍵: the bindings in `settings.json`, their admin routes (the caller adds the token check; the console has
//! none) and what a pressed one does. Registering them with Windows is the desktop app's (`apps/desktop`): it asks
//! [`Hotkeys::wanted`] for the combinations, says which are taken, and calls [`Hotkeys::press`].

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use toolkit_core::{
    modules::{self, Modules},
    settings::{self, Hotkey, HotkeyAction, Settings},
    streaming::StreamingSoftware,
};
use utoipa::ToSchema;

use bgm::{BgmPlayer, Command, application::player::PlayState};
use counter::{Counters, application::CounterError};
use sound::SoundService;

use crate::{
    admin::{self, AdminState, ErrorBody, error},
    modes::ModesState,
    obs::{self, ObsLink},
};

const MAX_BINDINGS: usize = 50;
/// A scene's name, or the ID of a mode, sound or counter.
const MAX_TARGET_LEN: usize = 256;
/// Windows' own: registering one would take it away from every window.
const WINDOWS_KEYS: [&str; 2] = ["Alt+F4", "Ctrl+Alt+Delete"];
const SYSTEM_RESERVED: (StatusCode, &str) = (StatusCode::CONFLICT, "hotkeys.system_reserved");
/// Unlocks the click-through chat window unless the broadcaster changed it.
const DEFAULT_UNLOCK: &str = "Ctrl+Shift+KeyL";
/// Modifier names in the order a combination lists them.
const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Super"];
/// Keys Windows can register besides letters, digits, the number pad's digits and F1–F24.
const KEYS: [&str; 36] = [
    "Equal",
    "Comma",
    "Minus",
    "Period",
    "Semicolon",
    "Slash",
    "Backquote",
    "BracketLeft",
    "Backslash",
    "BracketRight",
    "Quote",
    "Backspace",
    "Space",
    "Enter",
    "CapsLock",
    "PageUp",
    "PageDown",
    "End",
    "Home",
    "ArrowLeft",
    "ArrowUp",
    "ArrowRight",
    "ArrowDown",
    "PrintScreen",
    "Insert",
    "Delete",
    "NumLock",
    "NumpadAdd",
    "NumpadDecimal",
    "NumpadDivide",
    "NumpadEnter",
    "NumpadEqual",
    "NumpadMultiply",
    "NumpadSubtract",
    "ScrollLock",
    "Pause",
];

/// F13–F24 are on no ordinary keyboard, so they need no modifier.
fn macro_key(key: &str) -> bool {
    function_key(key).is_some_and(|n| n >= 13)
}

fn function_key(key: &str) -> Option<u8> {
    let n = key.strip_prefix('F')?;
    n.parse()
        .ok()
        .filter(|v: &u8| (1..=24).contains(v) && v.to_string() == n)
}

fn known_key(key: &str) -> bool {
    let one = |prefix: &str, ok: fn(&u8) -> bool| {
        key.strip_prefix(prefix)
            .is_some_and(|c| c.len() == 1 && c.bytes().all(|b| ok(&b)))
    };
    one("Key", u8::is_ascii_uppercase)
        || one("Digit", u8::is_ascii_digit)
        || one("Numpad", u8::is_ascii_digit)
        || function_key(key).is_some()
        || KEYS.contains(&key)
}

/// One spelling per combination, so equal strings are the same shortcut: modifiers in order, then one key, with Ctrl
/// or Alt unless the key is F13–F24.
fn valid_combo(combo: &str) -> bool {
    let mut parts: Vec<&str> = combo.split('+').collect();
    let Some(key) = parts.pop() else {
        return false;
    };
    let mut order = MODIFIERS.iter();
    parts.iter().all(|m| order.any(|known| known == m))
        && known_key(key)
        && (macro_key(key) || parts.contains(&"Ctrl") || parts.contains(&"Alt"))
}

fn unlock_of(s: &Settings) -> &str {
    s.unlock_hotkey.as_deref().unwrap_or(DEFAULT_UNLOCK)
}

/// The module whose switch turns an action off.
fn module_of(action: &HotkeyAction) -> &'static str {
    match action {
        HotkeyAction::Scene { .. } | HotkeyAction::Mode { .. } => modules::SCENE,
        HotkeyAction::BgmToggle | HotkeyAction::BgmNext => modules::BGM,
        HotkeyAction::SoundPlay { .. } | HotkeyAction::SoundStop => modules::SOUND,
        HotkeyAction::CounterUp { .. } | HotkeyAction::CounterDown { .. } => modules::COUNTER,
        HotkeyAction::RewardsPause | HotkeyAction::RewardsResume => modules::REWARDS,
    }
}

fn valid_action(action: &HotkeyAction) -> bool {
    match action {
        HotkeyAction::Scene { scene: target }
        | HotkeyAction::Mode { mode: target }
        | HotkeyAction::SoundPlay { sound: target }
        | HotkeyAction::CounterUp { counter: target }
        | HotkeyAction::CounterDown { counter: target } => {
            !target.is_empty() && target.len() <= MAX_TARGET_LEN
        }
        HotkeyAction::BgmToggle
        | HotkeyAction::BgmNext
        | HotkeyAction::SoundStop
        | HotkeyAction::RewardsPause
        | HotkeyAction::RewardsResume => true,
    }
}

/// What the desktop app reported and the last presses ran into; gone on restart.
#[derive(Default)]
struct Runtime {
    /// Combinations another program holds.
    taken: HashSet<String>,
    unlock_taken: bool,
    /// Why each binding's last press failed, by its ID.
    failed: HashMap<String, String>,
}

/// What pressed shortcuts act on: the services behind the admin pages' own buttons.
pub(crate) struct Targets {
    pub(crate) obs: Arc<ObsLink>,
    pub(crate) modes: ModesState,
    pub(crate) player: Arc<BgmPlayer>,
    pub(crate) sounds: Arc<SoundService>,
    pub(crate) counters: Arc<Counters>,
    pub(crate) admin: Arc<AdminState>,
}

impl Targets {
    /// Does what the admin page's button for it does; `Err` is the error code.
    async fn run(&self, action: &HotkeyAction) -> Result<(), String> {
        let music = |command| self.player.command(command).map_err(|e| e.to_string());
        let counter = |id, delta| async move {
            self.counters
                .add(id, delta)
                .await
                .map_err(|e| match e {
                    CounterError::NotFound => "counter.not_found".to_owned(),
                    e => {
                        tracing::error!(code = "counter.storage_failed", error = ?e, "counter not stored");
                        "counter.storage_failed".to_owned()
                    }
                })
        };
        match action {
            HotkeyAction::Scene { scene } => self
                .obs
                .switch_scene(scene)
                .await
                .map_err(|e| obs::error_code(e).1.to_owned()),
            HotkeyAction::Mode { mode } => match self.modes.apply_saved(mode).await {
                Ok(applied) => match applied.failed.into_iter().next() {
                    Some(step) => Err(step.code),
                    None => Ok(()),
                },
                Err((_, code)) => Err(code.to_owned()),
            },
            HotkeyAction::BgmToggle => music(match self.player.status().state {
                PlayState::Playing => Command::Pause,
                _ => Command::Play { playlist: None },
            }),
            HotkeyAction::BgmNext => music(Command::Next),
            HotkeyAction::SoundPlay { sound } => {
                self.sounds.play_test(sound).map_err(|e| e.to_string())
            }
            HotkeyAction::SoundStop => {
                self.sounds.stop_tests();
                Ok(())
            }
            HotkeyAction::CounterUp { counter: id } => counter(id, 1).await,
            HotkeyAction::CounterDown { counter: id } => counter(id, -1).await,
            HotkeyAction::RewardsPause => admin::rewards::pause_all_rewards(&self.admin).await,
            HotkeyAction::RewardsResume => admin::rewards::resume_paused_rewards(&self.admin).await,
        }
    }
}

pub struct Hotkeys {
    data_dir: PathBuf,
    modules: Arc<Modules>,
    targets: Targets,
    /// Told when the combinations to register may have changed.
    changed: Arc<dyn Fn() + Send + Sync>,
    runtime: Mutex<Runtime>,
}

impl Hotkeys {
    pub(crate) fn new(
        data_dir: PathBuf,
        modules: Arc<Modules>,
        targets: Targets,
        changed: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            data_dir,
            modules,
            targets,
            changed,
            runtime: Mutex::default(),
        }
    }

    /// The combinations to register now: none while the master switch is off, and not those of a switched-off
    /// feature, which would be taken from other programs for nothing.
    pub fn wanted(&self) -> Vec<String> {
        let s = settings::load(&self.data_dir);
        if s.hotkeys_off {
            return Vec::new();
        }
        s.hotkeys
            .into_iter()
            .filter(|h| self.modules.is_enabled(module_of(&h.action)))
            .map(|h| h.combo)
            .collect()
    }

    /// The keys that unlock the chat window: not a binding, and not subject to the master switch.
    pub fn unlock_combo(&self) -> String {
        unlock_of(&settings::load(&self.data_dir)).to_owned()
    }

    /// Whether Windows refused the unlock keys; known only while the chat window clicks through.
    pub fn report_unlock_taken(&self, taken: bool) {
        self.runtime.lock().unwrap().unlock_taken = taken;
    }

    /// The combinations Windows refused at the last registration.
    pub fn report_taken(&self, taken: Vec<String>) {
        self.runtime.lock().unwrap().taken = taken.into_iter().collect();
    }

    /// Runs what the stored binding for `combo` does, unless its feature is switched off.
    pub async fn press(&self, combo: &str) {
        let s = settings::load(&self.data_dir);
        if s.hotkeys_off {
            return;
        }
        let Some(hotkey) = s.hotkeys.into_iter().find(|h| h.combo == combo) else {
            return;
        };
        if !self.modules.is_enabled(module_of(&hotkey.action)) {
            return;
        }
        let done = self.targets.run(&hotkey.action).await;
        let mut runtime = self.runtime.lock().unwrap();
        match done {
            Ok(()) => runtime.failed.remove(&hotkey.id),
            Err(code) => runtime.failed.insert(hotkey.id, code),
        };
    }

    /// The stored list was replaced by a profile switch.
    pub(crate) fn replaced(&self) {
        self.runtime.lock().unwrap().failed.clear();
        (self.changed)();
    }

    /// The other profile that already has a shortcut on `unlock`, when those are new unlock keys.
    fn profile_using(&self, unlock: &str) -> Option<String> {
        let s = settings::load(&self.data_dir);
        if unlock == unlock_of(&s) {
            return None;
        }
        s.profiles
            .into_iter()
            .find(|p| p.hotkeys.iter().any(|h| h.combo == unlock))
            .map(|p| p.name)
    }

    fn view(&self, s: Settings) -> HotkeysView {
        let runtime = self.runtime.lock().unwrap();
        HotkeysView {
            enabled: !s.hotkeys_off,
            unlock: UnlockView {
                combo: unlock_of(&s).to_owned(),
                taken: runtime.unlock_taken,
            },
            bindings: s
                .hotkeys
                .into_iter()
                .map(|h| HotkeyView {
                    taken: !s.hotkeys_off && runtime.taken.contains(&h.combo),
                    failed: runtime.failed.get(&h.id).cloned(),
                    id: h.id,
                    combo: h.combo,
                    action: h.action,
                })
                .collect(),
        }
    }

    /// Checks and saves the whole list. A new or changed action needs its feature on; one kept as it was does not.
    fn save(&self, body: HotkeysBody) -> Result<Settings, (StatusCode, &'static str)> {
        const INVALID: (StatusCode, &str) = (StatusCode::BAD_REQUEST, "hotkeys.invalid");
        let now = settings::load(&self.data_dir);
        let off = body.enabled.map(|on| !on);
        let listed = body.bindings.is_some();
        let sent = body.bindings.unwrap_or_else(|| now.hotkeys.clone());
        if sent.len() > MAX_BINDINGS {
            return Err(INVALID);
        }
        let new_unlock = body.unlock.is_some();
        let unlock = body.unlock.unwrap_or_else(|| unlock_of(&now).to_owned());
        if !valid_combo(&unlock) {
            return Err(INVALID);
        }
        if WINDOWS_KEYS.contains(&unlock.as_str()) {
            return Err(SYSTEM_RESERVED);
        }
        let before = now.hotkeys;
        let mut combos = HashSet::new();
        let mut ids = HashSet::new();
        let mut bindings: Vec<Hotkey> = Vec::with_capacity(sent.len());
        for mut h in sent {
            if !valid_combo(&h.combo) || !valid_action(&h.action) {
                return Err(INVALID);
            }
            if WINDOWS_KEYS.contains(&h.combo.as_str()) {
                return Err(SYSTEM_RESERVED);
            }
            if h.combo == unlock {
                return Err((StatusCode::CONFLICT, "hotkeys.reserved"));
            }
            if !combos.insert(h.combo.clone()) {
                return Err((StatusCode::CONFLICT, "hotkeys.duplicate"));
            }
            let kept = before.iter().find(|b| b.id == h.id);
            if kept.is_none_or(|b| b.action != h.action)
                && !self.modules.is_enabled(module_of(&h.action))
            {
                return Err((StatusCode::CONFLICT, "hotkeys.feature_off"));
            }
            if kept.is_none() {
                h.id = uuid::Uuid::now_v7().to_string();
            }
            if !ids.insert(h.id.clone()) {
                return Err(INVALID);
            }
            bindings.push(h);
        }
        let saved = settings::update(&self.data_dir, |s| {
            // Only what was sent: the rest may have changed since `now` was read.
            if listed {
                s.hotkeys = bindings;
            }
            if let Some(off) = off {
                s.hotkeys_off = off;
            }
            if new_unlock {
                s.unlock_hotkey = (unlock != DEFAULT_UNLOCK).then_some(unlock);
            }
        })
        .map_err(|e| {
            tracing::error!(code = "settings.save_failed", error = %e, "shortcuts not saved");
            (StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed")
        })?;
        let mut runtime = self.runtime.lock().unwrap();
        runtime.failed.retain(|id, _| {
            saved
                .hotkeys
                .iter()
                .any(|h| h.id == *id && before.contains(h))
        });
        drop(runtime);
        (self.changed)();
        Ok(saved)
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct HotkeysView {
    /// The master switch.
    enabled: bool,
    bindings: Vec<HotkeyView>,
    unlock: UnlockView,
}

/// The pinned chat window's unlock keys.
#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct UnlockView {
    combo: String,
    /// Another program holds them.
    taken: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub(crate) struct HotkeyView {
    id: String,
    combo: String,
    action: HotkeyAction,
    /// Another program holds the combination.
    taken: bool,
    /// The error code of the last press, when it failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    failed: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub(crate) struct HotkeysBody {
    /// Left out: unchanged, as for the other two.
    #[schema(nullable = false)]
    enabled: Option<bool>,
    /// The whole list; a binding without a known `id` is a new one.
    #[schema(nullable = false)]
    bindings: Option<Vec<Hotkey>>,
    /// The chat window's unlock keys; left out: unchanged.
    #[schema(nullable = false)]
    unlock: Option<String>,
}

pub(crate) fn routes(hotkeys: Arc<Hotkeys>) -> Router {
    Router::new()
        .route("/api/admin/hotkeys", get(read_hotkeys).put(set_hotkeys))
        .with_state(hotkeys)
}

/// The global shortcuts, with what is known about each.
#[utoipa::path(
    get,
    path = "/api/admin/hotkeys",
    tag = "admin",
    responses((status = 200, body = HotkeysView))
)]
pub(crate) async fn read_hotkeys(State(hotkeys): State<Arc<Hotkeys>>) -> Json<HotkeysView> {
    let s = settings::load(&hotkeys.data_dir);
    Json(hotkeys.view(s))
}

/// Replaces the shortcuts and the master switch.
#[utoipa::path(
    put,
    path = "/api/admin/hotkeys",
    tag = "admin",
    request_body = HotkeysBody,
    responses(
        (status = 200, body = HotkeysView),
        (status = 400, description = "`hotkeys.invalid`", body = ErrorBody),
        (status = 409, description = "`hotkeys.duplicate`, `hotkeys.reserved`, `hotkeys.system_reserved` or `hotkeys.feature_off`", body = ErrorBody),
        (status = 500, description = "`settings.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_hotkeys(
    State(hotkeys): State<Arc<Hotkeys>>,
    body: Result<Json<HotkeysBody>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "hotkeys.invalid");
    };
    if let Some(unlock) = &body.unlock
        && let Some(profile) = hotkeys.profile_using(unlock)
    {
        let used = serde_json::json!({ "code": "hotkeys.used_by_profile", "profile": profile });
        return (StatusCode::CONFLICT, Json(used)).into_response();
    }
    match hotkeys.save(body) {
        Ok(saved) => Json(hotkeys.view(saved)).into_response(),
        Err((status, code)) => error(status, code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_combination_needs_ctrl_or_alt_and_one_spelling() {
        for ok in [
            "Ctrl+KeyA",
            "Alt+Digit1",
            "Ctrl+Alt+Shift+Super+Numpad0",
            "Ctrl+Shift+ArrowUp",
            "F13",
            "Shift+F24",
        ] {
            assert!(valid_combo(ok), "{ok}");
        }
        for bad in [
            "KeyA",
            "F12",
            "Shift+KeyA",
            "Super+KeyA",
            "Alt+Ctrl+KeyA",
            "Ctrl+Ctrl+KeyA",
            "Ctrl+A",
            "Ctrl+Escape",
            "Ctrl+Tab",
            "Ctrl+F25",
            "Ctrl+F013",
            "Ctrl+",
            "Ctrl+ControlLeft",
            "",
        ] {
            assert!(!valid_combo(bad), "{bad}");
        }
    }
}
