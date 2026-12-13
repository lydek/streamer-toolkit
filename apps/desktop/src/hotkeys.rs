//! 全域快速鍵: registers the combinations the Host asks for (from Rust only; no page gets the global shortcut plugin)
//! and hands presses back to it. Registration happens on the main thread alone, the one that also runs the handler, so
//! no lock is ever held across it.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use host::Hotkeys;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::{AppState, chat_window};

/// The admin window renews a capture every few seconds; without that (a reloaded page) the shortcuts come back.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Default)]
pub struct State {
    /// Set once the Host listens.
    host: Mutex<Option<Arc<Hotkeys>>>,
    registered: Mutex<Vec<(Shortcut, String)>>,
    /// The running capture's number while the admin window takes a combination; `None` otherwise.
    capture: Mutex<Option<u64>>,
    captures: Mutex<u64>,
}

pub fn start(app: &AppHandle, host: Arc<Hotkeys>) {
    *app.state::<AppState>().hotkeys.host.lock().unwrap() = Some(host);
    sync(app);
}

/// The Host's side, once it listens.
pub fn host(app: &AppHandle) -> Option<Arc<Hotkeys>> {
    app.state::<AppState>().hotkeys.host.lock().unwrap().clone()
}

/// Whether the admin window is taking a combination, so none may be registered.
pub fn capturing(app: &AppHandle) -> bool {
    app.state::<AppState>()
        .hotkeys
        .capture
        .lock()
        .unwrap()
        .is_some()
}

/// Registers what the Host wants now and releases the rest.
pub fn sync(app: &AppHandle) {
    let handle = app.clone();
    if let Err(e) = app.run_on_main_thread(move || apply(&handle)) {
        tracing::error!(code = "hotkeys.not_applied", error = %e, "shortcuts not registered");
    }
}

fn apply(app: &AppHandle) {
    let state = &app.state::<AppState>().hotkeys;
    let Some(host) = host(app) else {
        return;
    };
    // A changed unlock key lets go first: a shortcut may now use its old keys.
    chat_window::release(app, chat_window::wanted(app));
    let suspended = capturing(app);
    let combos = if suspended { Vec::new() } else { host.wanted() };
    let shortcuts = app.global_shortcut();
    let before = std::mem::take(&mut *state.registered.lock().unwrap());
    let (mut kept, gone): (Vec<_>, Vec<_>) =
        before.into_iter().partition(|(_, c)| combos.contains(c));
    for (shortcut, _) in gone {
        let _ = shortcuts.unregister(shortcut);
    }
    let mut taken = Vec::new();
    for combo in combos {
        if kept.iter().any(|(_, c)| *c == combo) {
            continue;
        }
        match combo.parse::<Shortcut>() {
            Ok(shortcut) if shortcuts.register(shortcut).is_ok() => kept.push((shortcut, combo)),
            _ => {
                tracing::warn!(
                    code = "hotkeys.taken",
                    "a shortcut is taken by another program"
                );
                taken.push(combo);
            }
        }
    }
    *state.registered.lock().unwrap() = kept;
    if !suspended {
        host.report_taken(taken);
    }
    // And takes its keys last, after a shortcut that had them let go.
    chat_window::apply(app);
}

/// A registered shortcut was pressed.
pub fn pressed(app: &AppHandle, shortcut: &Shortcut) {
    let state = &app.state::<AppState>().hotkeys;
    let combo = state
        .registered
        .lock()
        .unwrap()
        .iter()
        .find(|(s, _)| s == shortcut)
        .map(|(_, c)| c.clone());
    let host = state.host.lock().unwrap().clone();
    if let (Some(combo), Some(host)) = (combo, host) {
        tauri::async_runtime::spawn(async move { host.press(&combo).await });
    }
}

/// The admin window starts, renews (`on`) or ends taking a combination: while it does, nothing is registered, or a
/// bound key would never reach the page.
#[tauri::command]
pub fn capture_hotkeys(app: AppHandle, on: bool) {
    if !on {
        return end_capture(&app);
    }
    let state = &app.state::<AppState>().hotkeys;
    let number = {
        let mut captures = state.captures.lock().unwrap();
        *captures += 1;
        *captures
    };
    let started = state.capture.lock().unwrap().replace(number).is_none();
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(CAPTURE_TIMEOUT);
        if *handle.state::<AppState>().hotkeys.capture.lock().unwrap() == Some(number) {
            end_capture(&handle);
        }
    });
    if started {
        sync(&app);
    }
}

/// Ends a capture: the page asked, or its window lost focus, closed or stopped renewing.
pub fn end_capture(app: &AppHandle) {
    let ended = app
        .state::<AppState>()
        .hotkeys
        .capture
        .lock()
        .unwrap()
        .take()
        .is_some();
    if ended {
        sync(app);
    }
}
