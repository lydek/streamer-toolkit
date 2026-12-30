// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chat_window;
mod close_hint;
mod data_folder;
mod hotkeys;
mod text;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

use host::{
    AlertTiming, BoundHost, CheckinTiming, ExitWork, HostConfig, HostError, PRESENTATION_GAP,
    TwitchEndpoints, settings,
};
use integrations::{
    secrets::{CredentialManager, InMemory, SecretStore},
    twitch::auth::fake_stored_token,
};
use secrecy::{ExposeSecret, SecretString};
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    ipc::CapabilityBuilder,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};
use tauri_plugin_global_shortcut::ShortcutState;
use tauri_plugin_opener::OpenerExt;
use tracing_appender::{non_blocking::WorkerGuard, rolling};
use tracing_subscriber::{
    EnvFilter, Layer,
    filter::{LevelFilter, Targets},
    fmt,
    layer::SubscriberExt,
    util::SubscriberInitExt,
};

const ADMIN: &str = "admin";
const PORT_PAGE: &str = "port";
/// Sent to the admin window: `true` shows the close hint, `false` closes it.
const CLOSE_HINT_EVENT: &str = "close-hint";
const TWITCH_ACTIVATE_URL: &str = "https://www.twitch.tv/activate";
/// The pages the first-run setup sends a new streamer to: two-factor settings (Twitch requires it to register an app)
/// and the Developer Console's app list.
const TWITCH_PAGES: &[(&str, &str)] = &[
    ("security", "https://www.twitch.tv/settings/security"),
    ("console", "https://dev.twitch.tv/console/apps"),
];
/// The new-version notice's download page; never a URL from the release API's response.
const RELEASES_URL: &str = "https://github.com/lydek/streamer-toolkit/releases/latest";
const WEBVIEW2_DOWNLOAD_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";
const LOG_DAYS: usize = 14;
/// Release builds keep `host::DEFAULT_PORT` (47810). Must match apps/web/dev-server.ts (dev-server.test.ts checks).
const DEV_DEFAULT_PORT: u16 = 47811;
/// The remote console's default port in dev builds, so a dev build never takes a release build's
/// (`host::CONSOLE_DEFAULT_PORT`, 47820).
const DEV_CONSOLE_PORT: u16 = 47821;
/// How long quitting waits for writes already accepted (`host::ExitWork`).
const EXIT_DRAIN: std::time::Duration = std::time::Duration::from_secs(10);

struct AppState {
    admin_token: SecretString,
    data_dir: PathBuf,
    twitch_secrets: Arc<dyn SecretStore>,
    obs_secrets: Arc<dyn SecretStore>,
    bot_secrets: Arc<dyn SecretStore>,
    /// Twitch's own addresses, or the fake Twitch's in a dev build with `TOOLKIT_FAKE_SERVICES`.
    twitch: TwitchEndpoints,
    /// Set once the Host listens; lets the tray open the admin window later (e.g. after WebView2 is installed).
    host_port: Mutex<Option<u16>>,
    /// Held by a try from the port page, so that two at once cannot each start a Host.
    retrying: tauri::async_runtime::Mutex<()>,
    exit_work: Mutex<Option<ExitWork>>,
    exiting: AtomicBool,
    db: host::db::SqlitePool,
    close_hint: Mutex<close_hint::CloseHint>,
    /// Tells the chat window's saver it moved; started with the first move.
    chat_window_moves: OnceLock<mpsc::Sender<()>>,
    click_through: chat_window::ClickThrough,
    hotkeys: hotkeys::State,
}

fn main() {
    let mut context = tauri::generate_context!();
    let base_identifier = context.config().identifier.clone();
    let data_dir =
        data_folder::resolve().unwrap_or_else(|e| fail(&text::data_folder_unusable("", &e)));
    if !cfg!(dev) && data_folder::opened_from_zip(&data_dir) {
        fail(text::OPENED_FROM_ZIP);
    }
    // Before anything is written: a refused folder must not even get logs, so only a failure after `init_logs`
    // leaves the system's own message behind.
    let unusable = |e: std::io::Error| -> ! {
        tracing::error!(code = "data_folder.unusable", error = %e, "data folder not usable");
        fail(&text::data_folder_unusable(
            &data_dir.display().to_string(),
            &e,
        ))
    };
    match data_folder::dev_access(
        cfg!(dev),
        data_folder::has_flag("--data-dir"),
        data_folder::has_flag(data_folder::ALLOW_RELEASE_DATA),
        || data_folder::folder_state(&data_dir),
    ) {
        Ok(data_folder::DevAccess::Allow) => {}
        Ok(data_folder::DevAccess::Mark) => {
            data_folder::mark_dev(&data_dir).unwrap_or_else(|e| unusable(e))
        }
        Ok(data_folder::DevAccess::Refuse) => fail(&text::dev_refuses_folder(
            &data_dir.display().to_string(),
            data_folder::ALLOW_RELEASE_DATA,
        )),
        Err(e) => unusable(e),
    }
    data_folder::ensure_writable(&data_dir).unwrap_or_else(|e| unusable(e));
    init_logs(&data_dir.join(host::paths::LOGS));
    log_panics(crashed);
    let instance = data_folder::instance_id(&data_dir).unwrap_or_else(|e| unusable(e));
    tracing::info!(data_dir = %data_dir.display(), "starting");
    // The single-instance plugin names its lock after the identifier: one running copy per data folder.
    context.config_mut().identifier = format!("{base_identifier}.i{instance}");

    let app = tauri::Builder::default()
        // Registered first: a second copy on the same folder hands off before it ever tries to bind the port.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app)
        }))
        .plugin(tauri_plugin_opener::init())
        // Used from Rust only, behind pick_vtuber_plus_folder and pick_image_file; no window is granted the plugin's own commands.
        .plugin(tauri_plugin_dialog::init())
        // Registered from Rust only (hotkeys.rs, and the chat window's unlock key); no window is granted its
        // commands.
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if chat_window::is_unlock(app, shortcut) {
                        chat_window::on_unlock_hotkey(app);
                    } else {
                        hotkeys::pressed(app, shortcut);
                    }
                })
                .build(),
        )
        .setup(move |app| {
            if let Err(e) = set_up(app, &data_dir, &instance) {
                // Returned to Tauri, it would only panic: no window says so, and the log leaves out the reason.
                tracing::error!(code = "desktop.setup_failed", error = %e, "app not set up");
                fail(text::APP_FAILED)
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            retry_with_port,
            get_admin_token,
            open_twitch_activate,
            open_twitch_page,
            open_download_page,
            open_twitch_chat,
            open_twitch_automod,
            open_logs_folder,
            close_hint,
            chat_window::open_chat_window,
            chat_window::chat_window_hotkey_taken,
            hotkeys::capture_hotkeys,
            pick_vtuber_plus_folder,
            pick_image_file
        ])
        .build(context)
        .unwrap_or_else(|e| {
            tracing::error!(code = "desktop.build_failed", error = %e, "app not built");
            fail(text::APP_FAILED)
        });
    app.run(move |app, event| match event {
        // Closing the admin window only hides it; overlays keep running until Quit in the tray.
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { api, .. },
            ..
        } if label == ADMIN => {
            api.prevent_close();
            hotkeys::end_capture(app);
            admin_close_requested(app);
        }
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::Focused(false),
            ..
        } if label == ADMIN => hotkeys::end_capture(app),
        // Before it goes, so a move made just before closing is kept.
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { .. },
            ..
        } if label == chat_window::LABEL => chat_window::save(app),
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::Destroyed,
            ..
        } if label == chat_window::LABEL => chat_window::closed(app),
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::Moved(_) | WindowEvent::Resized(_),
            ..
        } if label == chat_window::LABEL => chat_window::moved(app),
        // Keep running in the tray when the port page is closed.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        // Flush buffered log lines before the process ends.
        RunEvent::Exit => flush_logs(),
        _ => {}
    });
}

/// The fake Twitch of `crates/fakes` (`pnpm dev:fake`), as `<host>:<port>`; read by dev builds only.
const FAKE_SERVICES: &str = "TOOLKIT_FAKE_SERVICES";

/// The fake Twitch's addresses for `TOOLKIT_FAKE_SERVICES`: dev builds only, and only on this machine.
fn fake_services(is_dev: bool, value: Option<&str>) -> Option<TwitchEndpoints> {
    value.filter(|_| is_dev).and_then(TwitchEndpoints::fake)
}

/// The port the first try binds. A new folder of a dev build starts on `DEV_DEFAULT_PORT`, so a dev build never
/// takes the port OBS browser sources point at. A `settings.json` written by a script makes the folder not new:
/// such scripts must write `port` themselves, or the saved default (`host::DEFAULT_PORT`) applies.
fn start_port(is_dev: bool, first_run: bool, saved: impl FnOnce() -> u16) -> u16 {
    if is_dev && first_run {
        DEV_DEFAULT_PORT
    } else {
        saved()
    }
}

/// Binds `port`, or on a first run any free one when it is taken; later a taken port is the caller's to ask about.
async fn bind_first<T>(
    port: u16,
    first_run: bool,
    bind: impl AsyncFn(u16) -> Result<T, HostError>,
) -> Result<T, HostError> {
    match bind(port).await {
        Err(HostError::PortInUse(_)) if first_run => bind(0).await,
        other => other,
    }
}

/// Crates that print whole OBS responses (browser source URLs with overlay tokens) or socket frames at trace.
const QUIET_AT_TRACE: [&str; 5] = [
    "obws",
    "tungstenite",
    "tokio_tungstenite",
    "hyper",
    "reqwest",
];

/// The log filter from `RUST_LOG` (info when unset or invalid).
fn log_filter(env: Option<&str>) -> EnvFilter {
    env.and_then(|directives| EnvFilter::try_new(directives).ok())
        .unwrap_or_else(|| EnvFilter::new("info"))
}

/// Keeps [`QUIET_AT_TRACE`] and every module under them at info, whatever `RUST_LOG` says (`obws::client=trace`
/// included): a filter of its own on each output, which the user's directives never reach.
fn quiet_at_trace() -> Targets {
    QUIET_AT_TRACE.into_iter().fold(
        Targets::new().with_default(LevelFilter::TRACE),
        |t, name| t.with_target(name, LevelFilter::INFO),
    )
}

/// JSON lines, one file per day, the last `LOG_DAYS` kept. Dev builds also print to stderr.
fn init_logs(dir: &Path) {
    // tracing-appender prunes old files before it creates the folder, which prints an error on first start.
    let Some(guard) = open_logs(dir) else { return };
    *LOG_GUARD.lock().unwrap() = Some(guard);
}

/// Keeps the log writer's thread running; dropping it writes out what is still buffered.
static LOG_GUARD: Mutex<Option<WorkerGuard>> = Mutex::new(None);

/// Writes out buffered log lines. `process::exit` skips destructors, so `fail` calls this first.
fn flush_logs() {
    let guard = LOG_GUARD.lock().unwrap().take();
    drop(guard);
}

fn open_logs(dir: &Path) -> Option<WorkerGuard> {
    std::fs::create_dir_all(dir).ok()?;
    let appender = rolling::Builder::new()
        .rotation(rolling::Rotation::DAILY)
        .filename_prefix("streamer-toolkit")
        .filename_suffix("log")
        .max_log_files(LOG_DAYS)
        .build(dir)
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = log_filter(std::env::var("RUST_LOG").ok().as_deref());
    let console = cfg!(dev).then(|| {
        fmt::layer()
            .with_writer(std::io::stderr)
            .with_filter(quiet_at_trace())
    });
    tracing_subscriber::registry()
        .with(filter)
        .with(
            fmt::layer()
                .json()
                .with_line_number(true)
                .with_writer(writer)
                .with_filter(quiet_at_trace()),
        )
        .with(console)
        .init();
    Some(guard)
}

/// Opens the data and starts the Host, once the single-instance lock is held.
fn set_up(
    app: &mut tauri::App,
    data_dir: &Path,
    instance: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    CredentialManager::init()?;
    // After the single-instance lock, so a second copy on this folder never migrates under the first;
    // a confirmed restore goes in before the database opens.
    let version = app.package_info().version.to_string();
    let notice = host::restore_pending(data_dir).then(restore_notice);
    let applied = tauri::async_runtime::block_on(host::apply_pending(data_dir, &version));
    if let Some(close) = notice {
        close();
    }
    match applied {
        Ok(false) => {}
        Ok(true) => message_box(text::RESTORED, false),
        Err(e @ host::BackupError::PutBack(_)) => {
            tracing::error!(code = "backup.put_back_failed", error = %e, "data not put back");
            fail(&text::restore_put_back_failed(
                &data_dir.display().to_string(),
                &e,
            ))
        }
        Err(e @ host::BackupError::IdDamaged(_)) => {
            tracing::error!(code = "backup.restore_id_damaged", error = %e, "restore cannot go on");
            fail(&text::restore_id_damaged(&data_dir.display().to_string()))
        }
        Err(host::BackupError::Kept(kept)) => {
            tracing::error!(code = "backup.previous_kept", kept = %kept.display(), "data of an unfinished restore kept");
            let moved = kept.parent() != Some(data_dir);
            message_box(
                &text::restore_previous_kept(&kept.display().to_string(), moved),
                true,
            );
        }
        Err(e @ host::BackupError::MarkerLeft(_)) => {
            tracing::error!(code = "backup.marker_left", error = %e, "restore marker left behind");
            message_box(
                &text::restore_marker_left(&data_dir.display().to_string(), &e),
                true,
            );
        }
        Err(e) => {
            tracing::error!(code = "backup.restore_failed", error = %e, "restore not applied");
            message_box(&text::restore_failed(&e), true);
        }
    }
    let db = match tauri::async_runtime::block_on(host::db::open(data_dir)) {
        Ok(db) => db,
        Err(e) => {
            tracing::error!(code = "db.unusable", error = %e, "database not opened");
            fail(&text::database_unusable(
                &data_dir.join(host::db::DB_FILE).display().to_string(),
                &e,
            ))
        }
    };
    // Release builds never read the variable.
    let fake = cfg!(dev)
        .then(|| std::env::var(FAKE_SERVICES).ok())
        .flatten();
    let twitch = fake_services(cfg!(dev), fake.as_deref());
    if fake.is_some() && twitch.is_none() {
        tracing::warn!(
            code = "dev.fake_services_ignored",
            "{FAKE_SERVICES} must be 127.0.0.1:<port> or localhost:<port>"
        );
    }
    // The fake Twitch's tokens and the fake OBS password stay in memory, never in the Credential Manager.
    type Slots = (
        Arc<dyn SecretStore>,
        Arc<dyn SecretStore>,
        Arc<dyn SecretStore>,
    );
    let (twitch_secrets, obs_secrets, bot_secrets): Slots = if twitch.is_some() {
        tracing::warn!(
            code = "dev.fake_services",
            "using the fake Twitch; secrets stay in memory"
        );
        (
            Arc::new(InMemory::with(fake_stored_token())),
            Arc::new(InMemory::default()),
            Arc::new(InMemory::default()),
        )
    } else {
        (
            CredentialManager::new(&format!("{instance}/twitch"))?,
            CredentialManager::new(&format!("{instance}/obs"))?,
            CredentialManager::new(&format!("{instance}/twitch-bot"))?,
        )
    };
    app.manage(AppState {
        admin_token: random_token()?,
        data_dir: data_dir.to_owned(),
        twitch_secrets,
        obs_secrets,
        bot_secrets,
        twitch: twitch.unwrap_or_default(),
        host_port: Mutex::new(None),
        retrying: tauri::async_runtime::Mutex::default(),
        exit_work: Mutex::default(),
        exiting: AtomicBool::default(),
        db,
        close_hint: Mutex::default(),
        chat_window_moves: OnceLock::new(),
        click_through: chat_window::ClickThrough::default(),
        hotkeys: hotkeys::State::default(),
    });
    create_tray(app.handle())?;
    let handle = app.handle().clone();
    // A folder without settings has no OBS URL yet, so a taken default port can be swapped for a free one.
    let first_run = !settings::path(data_dir).exists();
    let port = start_port(cfg!(dev), first_run, || settings::load(data_dir).port);
    let bound = tauri::async_runtime::block_on(bind_first(port, first_run, async |port| {
        host::bind(host_config(&handle, port)).await
    }));
    match bound {
        Ok(bound) => {
            if bound.port() != port || first_run {
                let chosen = bound.port();
                if let Err(e) = settings::update(data_dir, |s| s.port = chosen) {
                    tracing::error!(code = "settings.save_failed", error = %e, "port not saved");
                }
            }
            start(&handle, bound)?
        }
        Err(HostError::PortInUse(port)) => {
            tracing::warn!(code = "port.in_use", port, "asking for another port");
            open_port_page(&handle)?
        }
        Err(e) => {
            tracing::error!(code = "host.start_failed", error = %e, "host not started");
            fail(&text::host_failed(&e))
        }
    }
    Ok(())
}

/// Release builds have no console, so a panicked task would die without a trace: log where it happened. The
/// payload may hold anything (viewer input, a token), so only its type goes into the log, never its text. A panic on
/// the calling thread, the app's main one, ends the app, so `crashed` runs too.
fn log_panics(crashed: fn()) {
    let main = std::thread::current().id();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let payload = if payload.is::<&str>() || payload.is::<String>() {
            "text"
        } else {
            "other"
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
        tracing::error!(
            code = "desktop.panic",
            location = location.as_deref().unwrap_or("unknown"),
            thread = std::thread::current().name().unwrap_or("unnamed"),
            payload,
            "a task crashed"
        );
        default(info);
        if std::thread::current().id() == main {
            crashed();
        }
    }));
}

/// The app is about to end by itself: writes out the log and says so, since its windows only vanish. The box gets a
/// thread of its own, so it never runs the panicked thread's window code again. Without one there is only the log:
/// `thread::spawn` would panic again here.
fn crashed() {
    flush_logs();
    if let Ok(shown) = std::thread::Builder::new().spawn(|| message_box(text::CRASHED, true)) {
        let _ = shown.join();
    }
}

/// Shows a native error box and exits; used before any window exists.
fn fail(message: &str) -> ! {
    tracing::error!(message, "cannot start");
    flush_logs();
    message_box(message, true);
    std::process::exit(1)
}

/// A native message box; works without WebView2.
fn message_box(message: &str, is_error: bool) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MessageBoxW,
        };
        let (body, title) = (wide(message), wide(text::APP_NAME));
        // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                body.as_ptr(),
                title.as_ptr(),
                MB_OK
                    | if is_error {
                        MB_ICONERROR
                    } else {
                        MB_ICONINFORMATION
                    },
            )
        };
    }
}

/// While a confirmed restore backs up the current data and swaps it in, which takes a while for a large folder and
/// runs before any window exists, a native notice says so. Returns what closes it; its OK button only hides it early.
#[cfg(windows)]
fn restore_notice() -> impl FnOnce() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetWindowThreadProcessId, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND,
        MessageBoxW, PostMessageW, WM_CLOSE,
    };
    let done = Arc::new(AtomicBool::new(false));
    let shown = std::thread::spawn({
        let done = done.clone();
        move || {
            // A restore that ends this soon needs no notice: skipping it avoids a flash before the result box. Closing
            // wakes this wait early; parking may also wake by itself, hence the loop.
            let until = Instant::now() + Duration::from_millis(150);
            while !done.load(Ordering::SeqCst) && Instant::now() < until {
                std::thread::park_timeout(until.saturating_duration_since(Instant::now()));
            }
            if done.load(Ordering::SeqCst) {
                return;
            }
            let (body, title) = (wide(text::RESTORING), wide(text::RESTORING_TITLE));
            // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the call.
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    body.as_ptr(),
                    title.as_ptr(),
                    MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
                )
            };
        }
    });
    move || {
        done.store(true, Ordering::SeqCst);
        shown.thread().unpark();
        // Message boxes are dialogs (#32770); only this process's one with that title is closed, never another copy's
        // notice or another program's window.
        let (class, title) = (wide("#32770"), wide(text::RESTORING_TITLE));
        let me = std::process::id();
        // The box may still be opening: look for it until its thread ends (WM_CLOSE answers it like OK). Startup never
        // waits on it for long: past the limit the box stays until its OK, and starting goes on.
        let give_up = Instant::now() + Duration::from_secs(2);
        while !shown.is_finished() && Instant::now() < give_up {
            let mut window = std::ptr::null_mut();
            loop {
                // SAFETY: class and title are NUL-terminated UTF-16 buffers; `window` is null or a handle this
                // search returned, as FindWindowExW expects for its "after" argument.
                window = unsafe {
                    FindWindowExW(std::ptr::null_mut(), window, class.as_ptr(), title.as_ptr())
                };
                if window.is_null() {
                    break;
                }
                let mut pid = 0;
                // SAFETY: `window` is a handle FindWindowExW just returned; `pid` is a valid out pointer.
                unsafe { GetWindowThreadProcessId(window, &mut pid) };
                if pid == me {
                    // SAFETY: posting WM_CLOSE to a window of this process found above.
                    unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// A NUL-terminated UTF-16 copy of `s`, for Win32 calls.
#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

#[cfg(not(windows))]
fn restore_notice() -> impl FnOnce() {
    || {}
}

/// Windows 11 ships WebView2; some Windows 10 PCs lack it. Without it no window can open, but the Host, overlays
/// and tray keep running, so explain and open Microsoft's download page instead of quitting.
fn webview_available(app: &AppHandle) -> bool {
    if tauri::webview_version().is_ok() {
        return true;
    }
    tracing::error!(
        code = "desktop.webview_missing",
        "WebView2 Runtime not found"
    );
    message_box(text::WEBVIEW_MISSING, true);
    let _ = app.opener().open_url(WEBVIEW2_DOWNLOAD_URL, None::<&str>);
    false
}

/// 32 random bytes as hex; generated per launch and kept only in memory.
fn random_token() -> Result<SecretString, getrandom::Error> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        .into())
}

/// Called by the small port-change page after the user enters a new port.
/// Errors are stable codes; the page translates them.
#[tauri::command]
async fn retry_with_port(app: AppHandle, port: u16) -> Result<(), &'static str> {
    if port < host::PORT_MIN {
        return Err("port.invalid");
    }
    let state = app.state::<AppState>();
    let _one = state.retrying.lock().await;
    // `start` can fail after the Host is already serving (no admin window): a second one must not start beside it, so
    // only the window is tried again, on the port in use.
    let serving = *state.host_port.lock().unwrap();
    if let Some(port) = serving {
        open_admin_window(&app, port).or_else(start_failed)?;
        close_port_page(&app);
        return Ok(());
    }
    let bound = match host::bind(host_config(&app, port)).await {
        Ok(bound) => bound,
        Err(HostError::PortInUse(_)) => return Err("port.in_use"),
        Err(e) => {
            tracing::error!(code = "port.bind_failed", error = %e, "port not opened");
            return Err("port.bind_failed");
        }
    };
    // The Host's background work already runs: stopping here would leave it behind, and another try would start a second
    // one. As at startup, an unsaved port only means asking again next time.
    if let Err(e) = settings::update(&state.data_dir, |s| s.port = port) {
        tracing::error!(code = "settings.save_failed", error = %e, "port not saved");
    }
    start(&app, bound).or_else(start_failed)?;
    close_port_page(&app);
    Ok(())
}

/// The port page sends the user to the log for the reason.
fn start_failed(e: tauri::Error) -> Result<(), &'static str> {
    tracing::error!(code = "desktop.window_failed", error = %e, "window not opened");
    Err("port.start_failed")
}

fn close_port_page(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(PORT_PAGE) {
        let _ = w.close();
    }
}

/// 選擇 beside VTuber Plus's install folder: Windows' folder picker over the admin window, and the folder picked
/// (`None` when cancelled). It takes nothing from the page; the Host checks the folder when it is saved.
#[tauri::command]
async fn pick_vtuber_plus_folder(app: AppHandle) -> Option<String> {
    pick(&app, |dialog| dialog.blocking_pick_folder()).await
}

/// 換檔案 of an image source in 場景: Windows' file window over the admin window, and the path of the image picked
/// (`None` when cancelled). It takes nothing from the page and does not read the file; OBS does.
#[tauri::command]
async fn pick_image_file(app: AppHandle) -> Option<String> {
    pick(&app, |dialog| {
        dialog
            .add_filter(text::IMAGE_FILES, &OBS_IMAGE_EXTENSIONS)
            .blocking_pick_file()
    })
    .await
}

/// What OBS's own image source lists in its file window.
const OBS_IMAGE_EXTENSIONS: [&str; 9] = [
    "bmp", "tga", "png", "jpeg", "jpg", "jxr", "gif", "psd", "webp",
];

/// The path picked in a dialog over the admin window. The dialog blocks until it closes, so `open` runs on a blocking
/// thread, not the async one.
async fn pick(
    app: &AppHandle,
    open: fn(FileDialogBuilder<tauri::Wry>) -> Option<FilePath>,
) -> Option<String> {
    let mut dialog = app.dialog().file();
    if let Some(admin) = app.get_webview_window(ADMIN) {
        dialog = dialog.set_parent(&admin);
    }
    let picked = tauri::async_runtime::spawn_blocking(move || open(dialog))
        .await
        .ok()??;
    picked.into_path().ok().map(|p| p.display().to_string())
}

/// The admin window fetches the token once and keeps it in memory (never localStorage).
/// 開啟記錄檔資料夾: only this data folder's `logs/`; it takes no path, so the page cannot name another folder.
#[tauri::command]
fn open_logs_folder(app: AppHandle, state: State<'_, AppState>) -> Result<(), &'static str> {
    let logs = state.data_dir.join(host::paths::LOGS);
    app.opener()
        .open_path(logs.to_string_lossy(), None::<&str>)
        .map_err(|_| "admin.open_failed")
}

#[tauri::command]
fn get_admin_token(state: State<'_, AppState>) -> String {
    state.admin_token.expose_secret().to_owned()
}

/// Twitch's activation page with `code` filled in; `None` unless `code` looks like a device code (letters, digits and
/// `-`, up to 32), so the URL never leaves this fixed form.
fn twitch_activate_url(code: &str) -> Option<String> {
    let valid = (1..=32).contains(&code.len())
        && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    valid.then(|| format!("{TWITCH_ACTIVATE_URL}?device-code={code}"))
}

/// Opens Twitch's activation page in the system browser with the sign-in's code filled in; takes only the code,
/// never a URL.
#[tauri::command]
fn open_twitch_activate(app: AppHandle, code: String) -> Result<(), &'static str> {
    let url = twitch_activate_url(&code).ok_or("admin.invalid_code")?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| "admin.open_failed")
}

/// Opens the fixed releases page in the system browser for the new-version notice; takes no URL.
#[tauri::command]
fn open_download_page(app: AppHandle) -> Result<(), &'static str> {
    app.opener()
        .open_url(RELEASES_URL, None::<&str>)
        .map_err(|_| "admin.open_failed")
}

/// Opens one of the fixed Twitch pages the first-run setup links to; takes only its name, never a URL.
#[tauri::command]
fn open_twitch_page(app: AppHandle, page: String) -> Result<(), &'static str> {
    let url = TWITCH_PAGES
        .iter()
        .find(|(name, _)| *name == page)
        .map(|(_, url)| *url)
        .ok_or("admin.invalid_page")?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| "admin.open_failed")
}

/// Whether `login` is a Twitch login: lowercase letters, digits and `_`, up to 25.
fn is_twitch_login(login: &str) -> bool {
    (1..=25).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Twitch's pop-out chat of `login`; `None` unless `login` is a Twitch login, so the URL never leaves this fixed form.
fn twitch_chat_url(login: &str) -> Option<String> {
    is_twitch_login(login).then(|| format!("https://www.twitch.tv/popout/{login}/chat"))
}

/// The moderation settings in `login`'s Twitch dashboard, where AutoMod is; in the same fixed form.
fn twitch_automod_url(login: &str) -> Option<String> {
    is_twitch_login(login)
        .then(|| format!("https://dashboard.twitch.tv/u/{login}/settings/moderation"))
}

/// Opens the broadcaster's AutoMod settings in the system browser (the chat filter page); takes only a login, never a
/// URL.
#[tauri::command]
fn open_twitch_automod(app: AppHandle, login: String) -> Result<(), &'static str> {
    let url = twitch_automod_url(&login).ok_or("admin.invalid_login")?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| "admin.open_failed")
}

/// Opens the broadcaster's Twitch chat in the system browser (the chat log page's 在 Twitch 開啟); takes only a
/// login, never a URL.
#[tauri::command]
fn open_twitch_chat(app: AppHandle, login: String) -> Result<(), &'static str> {
    let url = twitch_chat_url(&login).ok_or("admin.invalid_login")?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| "admin.open_failed")
}

/// The admin window reports what happened to the close hint.
#[tauri::command]
fn close_hint(app: AppHandle, state: State<'_, AppState>, action: close_hint::Action) {
    let hide = state.close_hint.lock().unwrap().act(action);
    if let Some(dont_ask_again) = hide {
        if dont_ask_again
            && let Err(e) = settings::update(&state.data_dir, |s| s.skip_close_hint = true)
        {
            tracing::error!(code = "settings.save_failed", error = %e, "close hint choice not saved");
        }
        hide_admin_window(&app);
    }
}

/// ✕ on the admin window: hide it, or first ask the window to explain the tray (docs/architecture.md §6).
fn admin_close_requested(app: &AppHandle) {
    let state = app.state::<AppState>();
    let skip_hint = settings::load(&state.data_dir).skip_close_hint;
    let Some(id) = state.close_hint.lock().unwrap().close_requested(skip_hint) else {
        return hide_admin_window(app);
    };
    // Closing from the taskbar does not restore a minimized window; the hint must be visible to be answered.
    if let Some(w) = app.get_webview_window(ADMIN) {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    if app.emit_to(ADMIN, CLOSE_HINT_EVENT, true).is_err() {
        state
            .close_hint
            .lock()
            .unwrap()
            .act(close_hint::Action::Cancel);
        return hide_admin_window(app);
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(close_hint::TIMEOUT);
        if app
            .state::<AppState>()
            .close_hint
            .lock()
            .unwrap()
            .timed_out(id)
        {
            hide_admin_window(&app);
        }
    });
}

/// Hides the admin window and closes a hint still open in it, so it is gone when the window comes back.
fn hide_admin_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(ADMIN) {
        let _ = w.hide();
        // Hiding the window alone does not tell WebView2: the page would stay `visible` and keep its meters socket.
        let _ = w.as_ref().hide();
    }
    let _ = app.emit_to(ADMIN, CLOSE_HINT_EVENT, false);
}

fn host_config(app: &AppHandle, port: u16) -> HostConfig {
    let state = app.state::<AppState>();
    // Only apps/desktop sees cfg(dev); the Host receives the extra dev origin as runtime config.
    let extra_origins = if cfg!(dev) {
        app.config()
            .build
            .dev_url
            .as_ref()
            .map(|u| vec![u.origin().ascii_serialization()])
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    HostConfig {
        port,
        extra_origins,
        admin_token: state.admin_token.expose_secret().to_owned().into(),
        data_dir: state.data_dir.clone(),
        twitch_secrets: state.twitch_secrets.clone(),
        twitch: state.twitch.clone(),
        obs_secrets: state.obs_secrets.clone(),
        bot_secrets: state.bot_secrets.clone(),
        alert_timing: AlertTiming::default(),
        checkin_timing: CheckinTiming::default(),
        presentation_gap: PRESENTATION_GAP,
        db: state.db.clone(),
        app_version: app.package_info().version.to_string(),
        // A dev build's version says nothing about releases, and its admin window may not open the download page.
        latest_release_url: (!cfg!(dev)).then(|| integrations::releases::LATEST_RELEASE_URL.into()),
        restart: Arc::new({
            let app = app.clone();
            move || finish_with_chat(&app, true)
        }),
        chat_window_click_through: Arc::new({
            let app = app.clone();
            move |on| chat_window::set_click_through(&app, on)
        }),
        hotkeys_changed: Arc::new({
            let app = app.clone();
            move || hotkeys::sync(&app)
        }),
        console_default_port: if cfg!(dev) {
            DEV_CONSOLE_PORT
        } else {
            host::CONSOLE_DEFAULT_PORT
        },
    }
}

fn start(app: &AppHandle, bound: BoundHost) -> tauri::Result<()> {
    let port = bound.port();
    tracing::info!(port, "host listening");
    *app.state::<AppState>().host_port.lock().unwrap() = Some(port);
    *app.state::<AppState>().exit_work.lock().unwrap() = Some(bound.exit_work());
    hotkeys::start(app, bound.hotkeys());
    tauri::async_runtime::spawn(async move {
        if let Err(e) = bound.serve().await {
            tracing::error!(code = "host.stopped", error = %e, "host stopped");
        }
    });
    open_admin_window(app, port)
}

fn finish_with_chat(app: &AppHandle, restart: bool) {
    let state = app.state::<AppState>();
    if state.exiting.swap(true, Ordering::Relaxed) {
        return;
    }
    let work = state.exit_work.lock().unwrap().clone();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(work) = work {
            tracing::info!("waiting for pending writes before exit");
            work.finish(EXIT_DRAIN).await;
        }
        if restart {
            app.request_restart();
        } else {
            app.exit(0);
        }
    });
}

fn webview_data_dir(app: &AppHandle) -> PathBuf {
    // Inside the data folder, so each copy has its own WebView2 profile.
    app.state::<AppState>().data_dir.join("WebView2")
}

/// The scrollbars of every window: Fluent overlay ones, which take no width and show while scrolling. Windows sharing
/// a data folder must use the same style, or the later window fails to build.
const SCROLL_BAR_STYLE: tauri::webview::ScrollBarStyle =
    tauri::webview::ScrollBarStyle::FluentOverlay;

/// The release admin window's permissions; a test keeps them in step with capabilities/admin.json.
/// The core:event pair receives the close hint event; no core:default or core:window:*, the capability covers the whole Host origin.
const ADMIN_REMOTE_PERMISSIONS: &[&str] = &[
    "allow-get-admin-token",
    "allow-open-twitch-activate",
    "allow-open-twitch-page",
    "allow-open-download-page",
    "allow-open-twitch-chat",
    "allow-open-twitch-automod",
    "allow-open-logs-folder",
    "allow-close-hint",
    "allow-open-chat-window",
    "allow-chat-window-hotkey-taken",
    "allow-capture-hotkeys",
    "allow-pick-vtuber-plus-folder",
    "allow-pick-image-file",
    "core:event:allow-listen",
    "core:event:allow-unlisten",
];

fn open_admin_window(app: &AppHandle, port: u16) -> tauri::Result<()> {
    if !webview_available(app) {
        return Ok(());
    }
    let url = if cfg!(dev) {
        // Dev: served by Vite through devUrl (local origin, static capability in capabilities/admin.json).
        // `admin/`, not `admin/index.html`: the router's base is /admin/, so the latter would be the route /index.html.
        WebviewUrl::App("admin/".into())
    } else {
        // Release: the Host URL is a remote origin, so its capability is created for the bound port only.
        // Tauri matches IPC calls by their Origin header, which has no path; on_navigation keeps the window on /admin.
        app.add_capability(
            ADMIN_REMOTE_PERMISSIONS.iter().fold(
                CapabilityBuilder::new("admin-remote")
                    .remote(format!("http://127.0.0.1:{port}"))
                    .window(ADMIN),
                |b, p| b.permission(*p),
            ),
        )?;
        // The chat window shows a read-only page of the same origin: it may only drag and close itself.
        app.add_capability(
            CapabilityBuilder::new("chat-window-remote")
                .remote(format!("http://127.0.0.1:{port}"))
                .window(chat_window::LABEL)
                .permission("core:window:allow-start-dragging")
                .permission("core:window:allow-close"),
        )?;
        let host_url = format!("http://127.0.0.1:{port}/admin");
        WebviewUrl::External(host_url.parse().expect("valid admin URL"))
    };
    let allowed_origin = app_origin(app, port);
    WebviewWindowBuilder::new(app, ADMIN, url)
        .title(text::APP_NAME)
        .inner_size(1100.0, 720.0)
        .min_inner_size(360.0, 480.0)
        // Ctrl +/-/wheel: lets users enlarge the UI (WCAG 1.4.4).
        .zoom_hotkeys_enabled(true)
        // Tauri replaces WebView2's drag and drop handler on Windows, which stops the pages' HTML5 dragging (home
        // tiles, scene items, song queue, tab bar); the app never takes file drops on this window.
        .disable_drag_drop_handler()
        .data_directory(webview_data_dir(app))
        .scroll_bar_style(SCROLL_BAR_STYLE)
        .on_navigation(move |url| admin_navigation_allowed(url, &allowed_origin))
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .build()?;
    Ok(())
}

/// The origin the app's windows load: the Host's, or in dev the Vite origin (devUrl).
fn app_origin(app: &AppHandle, port: u16) -> String {
    if cfg!(dev) {
        app.config()
            .build
            .dev_url
            .as_ref()
            .map(|u| u.origin().ascii_serialization())
            .unwrap_or_default()
    } else {
        format!("http://127.0.0.1:{port}")
    }
}

/// Only /admin pages on the app's own origin: the Host's, or in dev the Vite origin (devUrl).
fn admin_navigation_allowed(url: &tauri::Url, origin: &str) -> bool {
    url.origin().ascii_serialization() == origin
        && (url.path() == "/admin" || url.path().starts_with("/admin/"))
}

fn open_port_page(app: &AppHandle) -> tauri::Result<()> {
    if !webview_available(app) {
        return Ok(());
    }
    WebviewWindowBuilder::new(app, PORT_PAGE, WebviewUrl::App("port/index.html".into()))
        .title(text::APP_NAME)
        .inner_size(480.0, 320.0)
        .resizable(false)
        .data_directory(webview_data_dir(app))
        .scroll_bar_style(SCROLL_BAR_STYLE)
        .build()?;
    Ok(())
}

fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", text::TRAY_OPEN, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", text::TRAY_QUIT, true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip(text::APP_NAME)
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            "quit" => finish_with_chat(app, false),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn show_main_window(app: &AppHandle) {
    let window = app
        .get_webview_window(ADMIN)
        .or_else(|| app.get_webview_window(PORT_PAGE));
    if let Some(w) = window {
        let _ = w.unminimize();
        let _ = w.as_ref().show();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // Still starting: a second copy can hand off while a restore's message box is open, before there is any state. The
    // window opens once the start goes on.
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    // No window yet (WebView2 was missing, or the port page was closed): create the one that fits now.
    let port = *state.host_port.lock().unwrap();
    let opened = match port {
        Some(port) => open_admin_window(app, port),
        None => open_port_page(app),
    };
    if let Err(e) = opened {
        tracing::error!(code = "desktop.window_failed", error = %e, "window not opened");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    use tracing_subscriber::{Layer, layer::SubscriberExt};

    struct Count(Arc<AtomicUsize>);
    impl<S: tracing::Subscriber> Layer<S> for Count {
        fn on_event(&self, _: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// How many of one trace event per quiet crate and one from the toolkit get through `RUST_LOG=env`.
    fn passed(env: Option<&str>) -> (usize, usize) {
        let quiet = Arc::new(AtomicUsize::new(0));
        let other = Arc::new(AtomicUsize::new(0));
        for (count, target) in [(&quiet, "obws::client"), (&other, "toolkit::host")] {
            let subscriber = tracing_subscriber::registry()
                .with(super::log_filter(env))
                .with(Count(count.clone()).with_filter(super::quiet_at_trace()));
            tracing::subscriber::with_default(subscriber, || match target {
                "obws::client" => {
                    tracing::trace!(target: "obws::client", "full response");
                    tracing::trace!(target: "tungstenite::protocol", "frame");
                    tracing::trace!(target: "tokio_tungstenite", "frame");
                    tracing::trace!(target: "hyper::proto::h1", "headers");
                    tracing::trace!(target: "reqwest::connect", "url");
                }
                _ => tracing::trace!(target: "toolkit::host", "detail"),
            });
        }
        (quiet.load(Ordering::SeqCst), other.load(Ordering::SeqCst))
    }

    #[test]
    fn only_a_first_run_swaps_a_taken_port_for_a_free_one() {
        use host::HostError;
        // 47810 is taken; 0 gets a free one.
        let bind = async |port: u16| match port {
            47810 => Err(HostError::PortInUse(port)),
            0 => Ok(50000),
            port => Ok(port),
        };
        let run = |port, first_run| {
            tauri::async_runtime::block_on(super::bind_first(port, first_run, bind))
        };
        assert_eq!(run(47810, true).unwrap(), 50000);
        assert!(matches!(
            run(47810, false),
            Err(HostError::PortInUse(47810))
        ));
        assert_eq!(run(47811, true).unwrap(), 47811);
    }

    #[test]
    fn trace_never_lifts_the_crates_that_print_tokens_or_frames() {
        for env in [
            "trace",
            "obws=trace",
            "obws::client=trace",
            "obws=trace,tungstenite=trace,hyper::proto=trace",
        ] {
            assert_eq!(passed(Some(env)).0, 0, "RUST_LOG={env}");
        }
        assert_eq!(passed(Some("trace")).1, 1, "other modules' trace stays");
        assert_eq!(passed(None), (0, 0), "info by default");
    }

    #[test]
    fn the_release_admin_window_gets_the_dev_permissions() {
        let dev: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/admin.json")).unwrap();
        let mut dev: Vec<&str> = dev["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        // Dev builds never check for a new version, so only release opens the download page.
        dev.push("allow-open-download-page");
        dev.sort_unstable();
        let mut release = super::ADMIN_REMOTE_PERMISSIONS.to_vec();
        release.sort_unstable();
        assert_eq!(release, dev);
    }

    #[test]
    fn a_panic_logs_where_it_happened_but_not_its_message() {
        use std::{
            io::Write,
            sync::{
                Arc, Mutex,
                atomic::{AtomicUsize, Ordering},
            },
        };
        #[derive(Clone, Default)]
        struct Buf(Arc<Mutex<Vec<u8>>>);
        impl Write for Buf {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().write(b)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let buf = Buf::default();
        let subscriber = tracing_subscriber::fmt()
            .json()
            .with_writer({
                let buf = buf.clone();
                move || buf.clone()
            })
            .finish();
        static CRASHES: AtomicUsize = AtomicUsize::new(0);
        super::log_panics(|| {
            CRASHES.fetch_add(1, Ordering::SeqCst);
        });
        // A task on another thread dies alone; only the main thread takes the app with it.
        assert!(std::thread::spawn(|| panic!("a task")).join().is_err());
        assert_eq!(CRASHES.load(Ordering::SeqCst), 0);
        let line = line!() + 2;
        let caught = tracing::subscriber::with_default(subscriber, || {
            std::panic::catch_unwind(|| panic!("secret-viewer-text"))
        });
        let _ = std::panic::take_hook();
        assert!(caught.is_err());
        assert_eq!(CRASHES.load(Ordering::SeqCst), 1);
        let log = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        assert!(log.contains("desktop.panic"), "{log}");
        assert!(log.contains(&format!("main.rs:{line}:")), "{log}");
        assert!(!log.contains("secret-viewer-text"), "{log}");
    }

    #[test]
    fn the_activation_page_takes_only_a_device_code() {
        use super::twitch_activate_url;
        assert_eq!(
            twitch_activate_url("ABCD-EFGH").as_deref(),
            Some("https://www.twitch.tv/activate?device-code=ABCD-EFGH")
        );
        assert!(twitch_activate_url("").is_none());
        assert!(twitch_activate_url(&"A".repeat(33)).is_none());
        assert!(twitch_activate_url("ABCD&redirect=https://evil.example").is_none());
        assert!(twitch_activate_url("ABCD EFGH").is_none());
    }

    #[test]
    fn fake_services_need_a_dev_build() {
        use super::fake_services;
        let fake =
            fake_services(true, Some("127.0.0.1:4467")).expect("a dev build on this machine");
        assert_eq!(fake.helix, "http://127.0.0.1:4467/helix");
        assert!(
            fake_services(false, Some("127.0.0.1:4467")).is_none(),
            "release builds ignore it"
        );
        assert!(
            fake_services(true, Some("localhost.evil.com:4467")).is_none(),
            "this machine only"
        );
        assert!(fake_services(true, None).is_none());
    }

    #[test]
    fn only_a_new_folder_of_a_dev_build_starts_on_the_dev_port() {
        use super::{DEV_DEFAULT_PORT, start_port};
        assert_eq!(start_port(true, true, || unreachable!()), DEV_DEFAULT_PORT);
        assert_eq!(start_port(true, false, || 47810), 47810);
        assert_eq!(
            start_port(false, true, || host::DEFAULT_PORT),
            host::DEFAULT_PORT
        );
        assert_eq!(start_port(false, false, || 51234), 51234);
        assert_ne!(DEV_DEFAULT_PORT, host::DEFAULT_PORT);
    }

    #[test]
    fn the_twitch_chat_url_takes_only_a_login() {
        assert_eq!(
            super::twitch_chat_url("streamer_tw01").as_deref(),
            Some("https://www.twitch.tv/popout/streamer_tw01/chat")
        );
        for bad in [
            "",
            "Streamer",
            "a/b",
            "a?b=c",
            "evil.com",
            "x".repeat(26).as_str(),
            "../admin",
        ] {
            assert_eq!(super::twitch_chat_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_automod_url_takes_only_a_login() {
        assert_eq!(
            super::twitch_automod_url("streamer_tw01").as_deref(),
            Some("https://dashboard.twitch.tv/u/streamer_tw01/settings/moderation")
        );
        for bad in ["", "Streamer", "a/b", "a?b=c", "evil.com", "../admin"] {
            assert_eq!(super::twitch_automod_url(bad), None, "{bad}");
        }
    }

    use super::admin_navigation_allowed;

    #[test]
    fn the_admin_window_stays_on_its_own_admin_pages() {
        let allowed =
            |url: &str| admin_navigation_allowed(&url.parse().unwrap(), "http://127.0.0.1:47810");
        assert!(allowed("http://127.0.0.1:47810/admin"));
        assert!(allowed("http://127.0.0.1:47810/admin/settings#backup"));
        assert!(!allowed("http://127.0.0.1:47810/overlay/chat"));
        assert!(!allowed("http://127.0.0.1:47810/administrator"));
        assert!(!allowed("http://127.0.0.1:47811/admin/"));
        assert!(!allowed("http://localhost:5173/admin/"));
        assert!(!allowed("https://evil.example/admin/"));
        assert!(!allowed("data:text/html,<script>alert(1)</script>"));
        // Dev: only the Vite origin.
        assert!(admin_navigation_allowed(
            &"http://localhost:5173/admin/".parse().unwrap(),
            "http://localhost:5173"
        ));
        assert!(!admin_navigation_allowed(
            &"http://127.0.0.1:47810/admin/".parse().unwrap(),
            "http://localhost:5173"
        ));
    }
}
