use super::*;
use integrations::secrets::SecretStoreError;
use tower::ServiceExt;

mod backup_routes;
mod bot_account;
mod chat_filter_routes;
mod chat_moderation;
mod chat_pin;
mod chat_routes;
mod console;
mod error_codes;
mod feature_routes;
mod guard;
mod hotkeys;
mod obs_source_routes;
mod performance_routes;
mod profiles;
mod settings_routes;
mod signed_out_start;
mod singing_booth_routes;
mod sockets;
mod template_routes;
mod twitch_write_routes;
mod viewer_routes;
mod vtuber_plus_routes;

#[test]
fn the_fake_twitch_must_be_on_this_machine() {
    let fake = TwitchEndpoints::fake("127.0.0.1:4467").expect("this machine");
    assert_eq!(fake.oauth, "http://127.0.0.1:4467/oauth2");
    assert_eq!(fake.helix, "http://127.0.0.1:4467/helix");
    assert_eq!(fake.eventsub, "ws://127.0.0.1:4467/eventsub");
    assert_eq!(fake.irc, "ws://127.0.0.1:4467/irc");
    assert!(TwitchEndpoints::fake("localhost:4467").is_some());
    for bad in [
        "localhost.evil.com:4467",
        "evil.com:4467",
        "10.0.0.2:4467",
        "127.0.0.1",
        "127.0.0.1:0",
        "127.0.0.1:x",
        "http://127.0.0.1:4467",
        "",
    ] {
        assert!(TwitchEndpoints::fake(bad).is_none(), "{bad}");
    }
}

#[tokio::test]
async fn a_taken_port_is_told_apart_and_port_0_gets_a_free_one_the_host_answers_on() {
    let other = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let taken = other.local_addr().unwrap().port();
    let on = |port| HostConfig {
        port,
        ..test_config()
    };
    assert!(matches!(bind(on(taken)).await, Err(HostError::PortInUse(p)) if p == taken));

    let bound = bind(on(0)).await.unwrap();
    let port = bound.port();
    assert!(port != 0 && port != taken);
    let ask = async |host: String| {
        let req = get_req("/api/health", &host).body(Body::empty()).unwrap();
        status_on(&bound.router, req).await
    };
    assert_eq!(ask(format!("127.0.0.1:{port}")).await, StatusCode::OK);
    assert_eq!(ask("127.0.0.1:0".into()).await, StatusCode::FORBIDDEN);
}

#[test]
fn a_port_windows_keeps_for_itself_counts_as_taken() {
    use std::io::ErrorKind;
    assert!(port_taken(ErrorKind::AddrInUse));
    assert!(port_taken(ErrorKind::PermissionDenied));
    assert!(!port_taken(ErrorKind::AddrNotAvailable));
}

#[tokio::test]
async fn closing_waits_for_the_results_of_redemptions_but_not_forever() {
    use std::time::{Duration, Instant};
    let (_app, work, _) = router_with_handles(test_config()).unwrap();
    let write = work
        .played
        .spawn(tokio::time::sleep(Duration::from_millis(100)));
    work.finish(Duration::from_secs(10)).await;
    assert!(write.is_finished());

    work.played.spawn(std::future::pending::<()>());
    let started = Instant::now();
    work.finish(Duration::from_millis(200)).await;
    assert!(started.elapsed() < Duration::from_secs(5));
}

const TOKEN: &str = "test-admin-token";

struct NoSecrets;
impl SecretStore for NoSecrets {
    fn read(&self) -> Result<Option<String>, SecretStoreError> {
        Ok(None)
    }
    fn write(&self, _: &str) -> Result<(), SecretStoreError> {
        Ok(())
    }
    fn delete(&self) -> Result<(), SecretStoreError> {
        Ok(())
    }
}

fn app() -> Router {
    host_app(test_config())
}

/// The Host built from `config`. Every request also holds `config.restart` until it is answered, so the folders
/// `keep_alive` tied to it outlive the Router while a request is still running (`oneshot` drops the Router before the
/// handler runs, and the extractors drop the request's extensions).
fn host_app(config: HostConfig) -> Router {
    let folders = config.restart.clone();
    router(config).unwrap().layer(axum::middleware::from_fn(
        move |req: axum::extract::Request, next: axum::middleware::Next| {
            let folders = folders.clone();
            async move {
                let res = next.run(req).await;
                drop(folders);
                res
            }
        },
    ))
}

/// Ties `tmp` to `config`: the folder is deleted once the Host built with `host_app` and its requests are gone.
fn keep_alive(config: &mut HostConfig, tmp: tempfile::TempDir) {
    let restart = config.restart.clone();
    config.restart = Arc::new(move || {
        let _ = &tmp;
        restart()
    });
}

const DB_FOLDER_PREFIX: &str = "st-host-db-";

/// A folder for a database file. The Host's tasks keep the file open until the test's runtime is gone, after the
/// folder is dropped, and Windows cannot delete an open file; so the first call in each process also removes such
/// folders left more than an hour ago.
pub(crate) fn db_tempdir() -> tempfile::TempDir {
    static SWEEP: std::sync::Once = std::sync::Once::new();
    SWEEP.call_once(|| {
        let Some(hour_ago) =
            std::time::SystemTime::now().checked_sub(std::time::Duration::from_secs(3600))
        else {
            return;
        };
        for entry in std::fs::read_dir(std::env::temp_dir())
            .into_iter()
            .flatten()
            .flatten()
        {
            // The name first: %TEMP% can hold tens of thousands of other entries.
            if !entry
                .file_name()
                .to_string_lossy()
                .starts_with(DB_FOLDER_PREFIX)
            {
                continue;
            }
            let old = entry
                .metadata()
                .is_ok_and(|m| m.is_dir() && m.modified().is_ok_and(|t| t < hour_ago));
            if old {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    });
    tempfile::Builder::new()
        .prefix(DB_FOLDER_PREFIX)
        .tempdir()
        .unwrap()
}

fn test_config() -> HostConfig {
    let tmp = tempfile::tempdir().unwrap();
    let data_dir = tmp.path().to_path_buf();
    // Records are kept forever, so the clean-up on start never deletes test rows whose fixed dates have aged.
    toolkit_core::settings::update(&data_dir, |s| {
        s.record_retention = Some(toolkit_core::settings::RecordRetention::Forever)
    })
    .unwrap();
    let mut config = HostConfig {
        port: 47810,
        extra_origins: vec!["http://localhost:5173".into()],
        admin_token: TOKEN.into(),
        data_dir,
        twitch_secrets: Arc::new(NoSecrets),
        twitch: TwitchEndpoints {
            oauth: "http://127.0.0.1:1".into(),
            helix: "http://127.0.0.1:1".into(),
            eventsub: "ws://127.0.0.1:1".into(),
            irc: "ws://127.0.0.1:1".into(),
        },
        obs_secrets: Arc::new(NoSecrets),
        bot_secrets: Arc::new(NoSecrets),
        alert_timing: AlertTiming::default(),
        checkin_timing: CheckinTiming::default(),
        presentation_gap: PRESENTATION_GAP,
        db: db::memory(),
        app_version: "0.0.0-test".into(),
        latest_release_url: None,
        restart: Arc::new(|| {}),
        chat_window_click_through: Arc::new(|_| {}),
        hotkeys_changed: Arc::new(|| {}),
        console_default_port: 0,
    };
    keep_alive(&mut config, tmp);
    config
}

fn get_req(uri: &str, host: &str) -> axum::http::request::Builder {
    Request::builder().uri(uri).header(header::HOST, host)
}

async fn status(req: Request) -> StatusCode {
    status_on(&app(), req).await
}

/// Building a Host is most of a request's cost, so a test whose requests change nothing sends them all to one.
async fn status_on(app: &Router, req: Request) -> StatusCode {
    app.clone().oneshot(req).await.unwrap().status()
}
