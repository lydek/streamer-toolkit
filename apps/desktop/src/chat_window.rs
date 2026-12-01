//! 桌面置頂聊天室: the always-on-top chat window. It shows the read-only `/overlay/chat-window/` page, so it gets no
//! admin token and no app command; its capability only lets it drag and close itself. Tauri resizes the undecorated
//! window from its edges natively. Where the window was left is kept in `settings.json`, in physical pixels.

use std::{
    sync::mpsc::{self, RecvTimeoutError},
    time::Duration,
};

use host::settings::{self, WindowBounds};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::{AppState, text};

pub const LABEL: &str = "chat-window";
/// The page it shows, relative to the Host (or in dev, the Vite) origin.
const PATH: &str = "/overlay/chat-window/";
/// Moves and resizes come in bursts while dragging; the position is saved once they stop.
const SAVE_AFTER: Duration = Duration::from_millis(500);
/// At least this much of a saved window (physical pixels each way) must be on a monitor, or the system places it.
const VISIBLE: i64 = 48;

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
    let saved = settings::load(&app.state::<AppState>().data_dir)
        .chat_window
        .bounds;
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
    if let Some(b) = saved.filter(|b| on_screen(b, &monitors)) {
        window.set_position(PhysicalPosition::new(b.x, b.y))?;
        window.set_size(PhysicalSize::new(b.width, b.height))?;
    }
    window.show()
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

#[cfg(test)]
mod tests {
    use super::*;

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
