//! 桌面置頂聊天室: the always-on-top chat window. It shows the read-only `/overlay/chat-window/` page, so it gets no
//! admin token and no app command; its capability only lets it drag and close itself. Tauri resizes the undecorated
//! window from its edges natively. Where the window was left is kept in `settings.json`, in physical pixels.
//! With click-through on, clicks go through the window until the unlock hotkey (registered from Rust only; no page
//! gets the global shortcut plugin) unlocks it for a moment.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use host::settings::{self, WindowBounds};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::{AppState, hotkeys, text};

pub const LABEL: &str = "chat-window";
/// The page it shows, relative to the Host (or in dev, the Vite) origin.
const PATH: &str = "/overlay/chat-window/";
/// Moves and resizes come in bursts while dragging; the position is saved once they stop.
const SAVE_AFTER: Duration = Duration::from_millis(500);
/// At least this much of a saved window (physical pixels each way) must be on a monitor, or the system places it.
const VISIBLE: i64 = 48;
/// How often an unlocked window checks where the cursor is.
const WATCH_EVERY: Duration = Duration::from_millis(200);
/// An unlocked window locks again once the cursor has been off it this long.
const RELOCK_AFTER: Duration = Duration::from_secs(3);

/// Opens the window, or brings it to the front when it is open. Async: creating a window from a sync command
/// deadlocks on Windows.
#[tauri::command]
pub async fn open_chat_window(app: AppHandle) -> Result<(), &'static str> {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let port =
        (*app.state::<AppState>().host_port.lock().unwrap()).ok_or("chat_window.open_failed")?;
    open(&app, port).map_err(|e| {
        tracing::error!(code = "chat_window.open_failed", error = %e, "chat window not opened");
        "chat_window.open_failed"
    })
}

fn open(app: &AppHandle, port: u16) -> tauri::Result<()> {
    let origin = crate::app_origin(app, port);
    let url = if cfg!(dev) {
        WebviewUrl::App(PATH.trim_start_matches('/').into())
    } else {
        WebviewUrl::External(
            format!("{origin}{PATH}")
                .parse()
                .expect("valid chat window URL"),
        )
    };
    let saved = settings::load(&app.state::<AppState>().data_dir).chat_window;
    app.state::<AppState>()
        .click_through
        .on
        .store(saved.click_through, Ordering::Relaxed);
    let window = WebviewWindowBuilder::new(app, LABEL, url)
        .title(text::CHAT_WINDOW)
        .inner_size(360.0, 480.0)
        .min_inner_size(160.0, 120.0)
        .always_on_top(true)
        .decorations(false)
        .transparent(true)
        // An undecorated window's shadow is a 1px white border on Windows.
        .shadow(false)
        .visible(false)
        .disable_drag_drop_handler()
        .data_directory(crate::webview_data_dir(app))
        .scroll_bar_style(crate::SCROLL_BAR_STYLE)
        .on_navigation(move |url| navigation_allowed(url, &origin))
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build()?;
    let monitors: Vec<_> = window
        .available_monitors()?
        .iter()
        .map(|m| {
            (
                m.position().x,
                m.position().y,
                m.size().width,
                m.size().height,
            )
        })
        .collect();
    if let Some(b) = saved.bounds.filter(|b| on_screen(b, &monitors)) {
        window.set_position(PhysicalPosition::new(b.x, b.y))?;
        window.set_size(PhysicalSize::new(b.width, b.height))?;
    }
    window.show()?;
    apply(app);
    Ok(())
}

/// Only the chat window's own page on the app's origin.
fn navigation_allowed(url: &tauri::Url, origin: &str) -> bool {
    url.origin().ascii_serialization() == origin && url.path() == PATH
}

/// Whether at least `VISIBLE` pixels each way of `b` lie on one monitor, given as (x, y, width, height).
fn on_screen(b: &WindowBounds, monitors: &[(i32, i32, u32, u32)]) -> bool {
    let (bx, by) = (i64::from(b.x), i64::from(b.y));
    monitors.iter().any(|&(x, y, w, h)| {
        let (x, y) = (i64::from(x), i64::from(y));
        let across = (bx + i64::from(b.width)).min(x + i64::from(w)) - bx.max(x);
        let down = (by + i64::from(b.height)).min(y + i64::from(h)) - by.max(y);
        across >= VISIBLE && down >= VISIBLE
    })
}

/// The window moved or was resized: saves where it is once the moves stop.
pub fn moved(app: &AppHandle) {
    let state = app.state::<AppState>();
    let moves = state.chat_window_moves.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<()>();
        let app = app.clone();
        std::thread::spawn(move || {
            while rx.recv().is_ok() {
                loop {
                    match rx.recv_timeout(SAVE_AFTER) {
                        Ok(()) => continue,
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                save(&app);
            }
        });
        tx
    });
    let _ = moves.send(());
}

/// Saves where the window is now; called before it closes too, so a last move is not lost.
pub fn save(app: &AppHandle) {
    let Some(w) = app.get_webview_window(LABEL) else {
        return;
    };
    // A minimized window reports -32000,-32000: not where it was left.
    if w.is_minimized().unwrap_or(true) {
        return;
    }
    let (Ok(position), Ok(size)) = (w.outer_position(), w.inner_size()) else {
        return;
    };
    if size.width == 0 || size.height == 0 {
        return;
    }
    let bounds = WindowBounds {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    let data_dir = &app.state::<AppState>().data_dir;
    if settings::load(data_dir).chat_window.bounds == Some(bounds) {
        return;
    }
    if let Err(e) = settings::update(data_dir, |s| s.chat_window.bounds = Some(bounds)) {
        tracing::error!(code = "settings.save_failed", error = %e, "chat window position not saved");
    }
}

/// Click-through: whether it is on (saved in settings.json), unlocked for now, and whether the unlock hotkey was
/// taken by another program. Atomics, not a lock: the window and hotkey calls wait for the main thread, which runs
/// the hotkey handler.
#[derive(Default)]
pub struct ClickThrough {
    on: AtomicBool,
    unlocked: AtomicBool,
    taken: AtomicBool,
    /// The unlock hotkey registered now. Read by the handler, so never held across (un)registering.
    registered: Mutex<Option<Shortcut>>,
    /// Bumped on each unlock, so only the newest unlock's watcher may lock again.
    unlocks: AtomicU64,
}

/// Whether `shortcut` is the registered unlock hotkey.
pub fn is_unlock(app: &AppHandle, shortcut: &Shortcut) -> bool {
    let state = &app.state::<AppState>().click_through;
    *state.registered.lock().unwrap() == Some(*shortcut)
}

/// Releases the registered unlock hotkey unless it is still `keep`, before anything else may take its keys.
pub fn release(app: &AppHandle, keep: Option<Shortcut>) {
    let state = &app.state::<AppState>().click_through;
    let registered = *state.registered.lock().unwrap();
    if let Some(shortcut) = registered.filter(|s| Some(*s) != keep) {
        let _ = app.global_shortcut().unregister(shortcut);
        *state.registered.lock().unwrap() = None;
    }
}

/// The unlock hotkey to register now: none while the admin window takes a combination, so it reaches the page.
pub fn wanted(app: &AppHandle) -> Option<Shortcut> {
    if hotkeys::capturing(app) {
        return None;
    }
    hotkeys::host(app)?.unlock_combo().parse().ok()
}

/// The Host saved click-through: applies it to an open window.
pub fn set_click_through(app: &AppHandle, on: bool) {
    app.state::<AppState>()
        .click_through
        .on
        .store(on, Ordering::Relaxed);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || apply(&handle));
}

/// Clicks go through the window while click-through is on and it is not unlocked. The unlock hotkey is registered
/// only then, so it never takes its keys from other programs otherwise. Main thread only.
pub fn apply(app: &AppHandle) {
    let state = &app.state::<AppState>().click_through;
    let window = app.get_webview_window(LABEL);
    let on = window.is_some() && state.on.load(Ordering::Relaxed);
    if !on {
        state.unlocked.store(false, Ordering::Relaxed);
    }
    if let Some(w) = &window {
        show_unlocked(w, state.unlocked.load(Ordering::Relaxed));
        let _ = w.set_ignore_cursor_events(on && !state.unlocked.load(Ordering::Relaxed));
    }
    let want = if on { wanted(app) } else { None };
    release(app, want);
    let missing = state.registered.lock().unwrap().is_none();
    if let Some(shortcut) = want.filter(|_| missing) {
        let taken = app.global_shortcut().register(shortcut).is_err();
        if taken {
            tracing::warn!(
                code = "chat_window.hotkey_taken",
                "the unlock hotkey is taken by another program"
            );
        } else {
            *state.registered.lock().unwrap() = Some(shortcut);
        }
        state.taken.store(taken, Ordering::Relaxed);
    }
    if !on {
        state.taken.store(false, Ordering::Relaxed);
    }
    if let Some(host) = hotkeys::host(app) {
        host.report_unlock_taken(state.taken.load(Ordering::Relaxed));
    }
}

/// The window closed: clicks and the hotkey are given back.
pub fn closed(app: &AppHandle) {
    let state = &app.state::<AppState>().click_through;
    state.unlocked.store(false, Ordering::Relaxed);
    state.taken.store(false, Ordering::Relaxed);
    release(app, None);
    if let Some(host) = hotkeys::host(app) {
        host.report_unlock_taken(false);
    }
}

/// The unlock hotkey: unlocks the window, or locks it again when pressed while unlocked.
pub fn on_unlock_hotkey(app: &AppHandle) {
    let state = &app.state::<AppState>().click_through;
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    if !state.on.load(Ordering::Relaxed) {
        return;
    }
    if state.unlocked.swap(false, Ordering::Relaxed) {
        apply(app);
        return;
    }
    state.unlocked.store(true, Ordering::Relaxed);
    let unlock = state.unlocks.fetch_add(1, Ordering::Relaxed) + 1;
    show_unlocked(&window, true);
    let _ = window.set_ignore_cursor_events(false);
    let app = app.clone();
    std::thread::spawn(move || watch_unlocked(&app, unlock));
}

/// Locks the window again once the cursor has been outside it for `RELOCK_AFTER`; dragging or resizing keeps the
/// cursor on it. Polled, since a window that clicks went through never saw the cursor arrive.
fn watch_unlocked(app: &AppHandle, unlock: u64) {
    let mut last_inside = Instant::now();
    loop {
        std::thread::sleep(WATCH_EVERY);
        let state = &app.state::<AppState>().click_through;
        if !state.unlocked.load(Ordering::Relaxed)
            || state.unlocks.load(Ordering::Relaxed) != unlock
        {
            return;
        }
        let Some(window) = app.get_webview_window(LABEL) else {
            return;
        };
        let (Ok(cursor), Ok(position), Ok(size)) = (
            app.cursor_position(),
            window.outer_position(),
            window.outer_size(),
        ) else {
            continue;
        };
        if inside(
            (cursor.x, cursor.y),
            (position.x, position.y),
            (size.width, size.height),
        ) {
            last_inside = Instant::now();
        } else if last_inside.elapsed() >= RELOCK_AFTER {
            state.unlocked.store(false, Ordering::Relaxed);
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || apply(&handle));
            return;
        }
    }
}

/// Marks the page while unlocked, so it shows its frame and drag bar; set from here, the page needs no permission.
fn show_unlocked(window: &tauri::WebviewWindow, unlocked: bool) {
    let _ = window.eval(if unlocked {
        "document.documentElement.setAttribute('data-unlocked', '')"
    } else {
        "document.documentElement.removeAttribute('data-unlocked')"
    });
}

/// Whether the cursor (physical pixels) is on the window at `position` of `size`.
fn inside(cursor: (f64, f64), position: (i32, i32), size: (u32, u32)) -> bool {
    let (x, y) = (f64::from(position.0), f64::from(position.1));
    (x..x + f64::from(size.0)).contains(&cursor.0) && (y..y + f64::from(size.1)).contains(&cursor.1)
}

/// Whether another program holds the unlock hotkey, so the admin page can say so; known once the window is open
/// with click-through on.
#[tauri::command]
pub async fn chat_window_hotkey_taken(app: AppHandle) -> bool {
    // A save answers before the main thread has registered the keys: read there, after what is queued.
    let (tx, mut rx) = tauri::async_runtime::channel(1);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let taken = &handle.state::<AppState>().click_through.taken;
        let _ = tx.try_send(taken.load(Ordering::Relaxed));
    });
    rx.recv().await.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_is_on_the_window_inside_its_edges() {
        let on = |x, y| inside((x, y), (-1200, 40), (400, 600));
        assert!(on(-1200.0, 40.0) && on(-801.0, 639.0) && on(-1000.5, 300.0));
        assert!(
            !on(-800.0, 300.0) && !on(-1000.0, 640.0) && !on(-1201.0, 300.0) && !on(-1000.0, 39.0)
        );
    }

    #[test]
    fn the_window_stays_on_its_own_page() {
        let origin = "http://127.0.0.1:47810";
        let ok = |url: &str| navigation_allowed(&url.parse().unwrap(), origin);
        assert!(ok("http://127.0.0.1:47810/overlay/chat-window/"));
        assert!(ok("http://127.0.0.1:47810/overlay/chat-window/?x=1"));
        assert!(!ok("http://127.0.0.1:47810/admin"));
        assert!(!ok("http://127.0.0.1:47810/overlay/chat/"));
        assert!(!ok("http://127.0.0.1:47811/overlay/chat-window/"));
        assert!(!ok("https://example.com/overlay/chat-window/"));
    }

    #[test]
    fn a_saved_window_must_still_be_on_a_monitor() {
        let monitors = [(0, 0, 1920, 1080), (-2560, -200, 2560, 1440)];
        let at = |x, y| WindowBounds {
            x,
            y,
            width: 400,
            height: 600,
        };
        assert!(on_screen(&at(100, 100), &monitors));
        assert!(on_screen(&at(-1200, 0), &monitors), "on the left monitor");
        assert!(
            on_screen(&at(1920 - 48, 1080 - 48), &monitors),
            "just enough showing"
        );
        assert!(
            !on_screen(&at(1920 - 47, 100), &monitors),
            "too little showing"
        );
        assert!(
            !on_screen(&at(5000, 100), &monitors),
            "the monitor it was on is gone"
        );
        assert!(!on_screen(&at(-32000, -32000), &monitors), "minimized");
        let huge = WindowBounds {
            x: i32::MAX,
            y: i32::MAX,
            width: u32::MAX,
            height: u32::MAX,
        };
        assert!(
            !on_screen(&huge, &monitors),
            "no overflow on an edited file"
        );
        assert!(!on_screen(&at(100, 100), &[]));
    }
}
