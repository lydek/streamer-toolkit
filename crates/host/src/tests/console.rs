//! The remote console's own listener: off by default, its own router (default deny), the Host, Origin and custom
//! header checks, the session requirement and its security headers; the main listener ignores its cookies. Then
//! pairing and revoking devices.

use std::time::Duration;

use super::*;
use crate::console::{Console, ConsoleStatus};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest};
use toolkit_core::bus::EventBus;

fn folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn switch(dir: &std::path::Path, enabled: bool, port: Option<u16>) {
    settings::update(dir, |s| {
        s.console = Some(settings::ConsoleSettings { enabled, port })
    })
    .unwrap();
}

/// A console in `dir`, switched on (any free port unless `port` is given), started.
async fn start(
    dir: &std::path::Path,
    port: Option<u16>,
    bus: Arc<EventBus>,
) -> (Arc<Console>, u16) {
    switch(dir, true, port);
    let console = Console::new(dir.to_path_buf(), 47810, 0, Vec::new(), bus, Router::new());
    console.apply().await;
    let ConsoleStatus::Listening { port } = console.status() else {
        panic!("not listening: {:?}", console.status());
    };
    (console, port)
}

/// A console in its own folder, switched on, started.
async fn console_on(port: Option<u16>) -> (Arc<Console>, u16, tempfile::TempDir) {
    let dir = folder();
    let (console, port) = start(dir.path(), port, Arc::new(EventBus::default())).await;
    (console, port, dir)
}

/// A raw HTTP/1.1 request; the status, the head (lowercased) and the body of the answer.
async fn request(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String, String) {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let mut req = format!(
        "{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut res = String::new();
    stream.read_to_string(&mut res).await.unwrap();
    let status = res[9..12].parse().unwrap();
    let (head, body) = res.split_once("\r\n\r\n").unwrap_or((&res, ""));
    let head = head.to_lowercase();
    assert!(
        !head.contains("access-control-"),
        "no page of another origin reads the console: {head}"
    );
    (status, head, body.to_owned())
}

async fn send(port: u16, method: &str, path: &str, headers: &[(&str, &str)]) -> (u16, String) {
    let (status, head, _) = request(port, method, path, headers, "").await;
    (status, head)
}

fn host(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

/// `POST /pair` as the page sends it.
async fn pair(port: u16, code: &str, name: &str) -> (u16, String, String) {
    let (h, origin) = (host(port), format!("http://{}", host(port)));
    let body = serde_json::json!({ "code": code, "name": name }).to_string();
    let headers = [
        ("Host", h.as_str()),
        ("Origin", origin.as_str()),
        ("X-Toolkit-Console", "1"),
        ("Content-Type", "application/json"),
    ];
    request(port, "POST", "/pair", &headers, &body).await
}

/// The `name=value` of the session cookie an answer sets.
fn cookie_of(head: &str) -> String {
    let line = head
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .expect("a cookie");
    line.split(';').next().unwrap().to_owned()
}

fn code(console: &Console) -> String {
    console.devices().start_code(|| true).unwrap().code
}

/// Pairs a device; its cookie.
async fn paired(console: &Console, port: u16, name: &str) -> String {
    let (status, head, body) = pair(port, &code(console), name).await;
    assert_eq!(status, 200, "{body}");
    cookie_of(&head)
}

async fn session(port: u16, cookie: &str) -> (u16, String) {
    let h = host(port);
    let (status, _, body) = request(
        port,
        "GET",
        "/api/console/session",
        &[("Host", &h), ("Cookie", cookie)],
        "",
    )
    .await;
    (status, body)
}

async fn admin(
    console: &Arc<Console>,
    method: &str,
    uri: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let req = Request::builder().method(method).uri(uri);
    let req = match body {
        Some(b) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    };
    let res = crate::console::admin_routes(console.clone())
        .oneshot(req.unwrap())
        .await
        .unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 64 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn off_by_default() {
    let tmp = folder();
    let console = Console::new(
        tmp.path().to_path_buf(),
        47810,
        0,
        Vec::new(),
        Arc::new(EventBus::default()),
        Router::new(),
    );
    console.apply().await;
    assert_eq!(console.status(), ConsoleStatus::Off);
}

#[tokio::test]
async fn the_page_has_strict_headers_and_no_cors() {
    let (_console, port, _dir) = console_on(None).await;
    // The page and the files it names: its script among them, never another page's.
    let (_, _, html) = request(port, "GET", "/", &[("Host", &host(port))], "").await;
    assert!(!html.contains("<script>"), "no inline script: {html}");
    let script = html
        .split("src=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("the page's script")
        .to_owned();
    assert!(script.starts_with("/assets/console-"), "{script}");
    let other = crate::Web::iter()
        .find(|p| p.starts_with("assets/admin-") && p.ends_with(".js"))
        .expect("the admin UI's script");
    assert_eq!(
        send(port, "GET", &format!("/{other}"), &[("Host", &host(port))])
            .await
            .0,
        404,
        "the admin UI's code is not served here"
    );
    for path in ["/", script.as_str()] {
        let (status, head) = send(port, "GET", path, &[("Host", &host(port))]).await;
        assert_eq!(status, 200, "{path}");
        assert!(
            head.contains("content-security-policy: default-src 'none'"),
            "{head}"
        );
        assert!(head.contains("frame-ancestors 'none'"), "{head}");
        assert!(head.contains("cache-control: no-store"), "{head}");
        assert!(head.contains("x-content-type-options: nosniff"), "{head}");
        assert!(head.contains("referrer-policy: no-referrer"), "{head}");
    }
}

/// All of 127.0.0.0/8 is this computer, so 127.0.0.2 stands for its other addresses: only a listener on all of them
/// answers there.
#[tokio::test]
async fn it_listens_on_127_0_0_1_alone() {
    let (_console, port, _dir) = console_on(None).await;
    let connect = |ip: &'static str| {
        tokio::time::timeout(
            Duration::from_millis(500),
            tokio::net::TcpStream::connect((ip, port)),
        )
    };
    assert!(matches!(connect("127.0.0.1").await, Ok(Ok(_))));
    assert!(!matches!(connect("127.0.0.2").await, Ok(Ok(_))));
}

#[tokio::test]
async fn a_wrong_host_or_a_missing_origin_or_header_is_refused() {
    let (_console, port, _dir) = console_on(None).await;
    let h = host(port);
    let origin = format!("http://{h}");
    assert_eq!(
        send(port, "GET", "/", &[("Host", "evil.example:80")])
            .await
            .0,
        403
    );
    assert_eq!(
        send(port, "GET", "/", &[("Host", "127.0.0.1:47810")])
            .await
            .0,
        403,
        "the main port's Host"
    );
    // State-changing: the Origin, then the custom header.
    assert_eq!(send(port, "POST", "/pair", &[("Host", &h)]).await.0, 403);
    assert_eq!(
        send(port, "POST", "/pair", &[("Host", &h), ("Origin", "null")])
            .await
            .0,
        403
    );
    assert_eq!(
        send(
            port,
            "POST",
            "/pair",
            &[("Host", &h), ("Origin", "http://127.0.0.1:47810")]
        )
        .await
        .0,
        403,
        "the main port's pages may not change console state"
    );
    assert_eq!(
        send(port, "POST", "/pair", &[("Host", &h), ("Origin", &origin)])
            .await
            .0,
        403
    );
    // Every check passed: only the session is missing.
    let all = [
        ("Host", h.as_str()),
        ("Origin", origin.as_str()),
        ("X-Toolkit-Console", "1"),
    ];
    assert_eq!(
        send(port, "POST", "/api/console/session", &all).await.0,
        401
    );
}

#[tokio::test]
async fn without_a_session_nothing_but_the_page_answers_and_the_admin_token_counts_for_nothing() {
    let (_console, port, _dir) = console_on(None).await;
    let h = host(port);
    assert_eq!(
        send(port, "GET", "/api/console/session", &[("Host", &h)])
            .await
            .0,
        401
    );
    let bearer = format!("Bearer {TOKEN}");
    assert_eq!(
        send(
            port,
            "GET",
            "/api/console/session",
            &[("Host", &h), ("Authorization", &bearer)]
        )
        .await
        .0,
        401
    );
    let forged = format!("st_console_{port}=00");
    assert_eq!(session(port, &forged).await.0, 401);
    // The WebSocket is refused before it upgrades.
    let mut req = format!("ws://{h}/ws/console")
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert(header::ORIGIN, format!("http://{h}").parse().unwrap());
    let refused = tokio_tungstenite::connect_async(req).await.unwrap_err();
    assert!(refused.to_string().contains("401"), "{refused}");
}

#[tokio::test]
async fn the_admin_ui_overlays_templates_and_admin_api_do_not_exist_here() {
    let (_console, port, _dir) = console_on(None).await;
    let h = host(port);
    for path in [
        "/admin/",
        "/overlay/chat/",
        "/templates/chat/template.html",
        "/templates/chat/default/style.css",
        "/templates/draft/chat/0190a1b2-0000-7000-8000-000000000001/template.html",
        "/assets/index.js",
        "/console/index.html",
        "/media/x",
        "/sounds/x",
        "/api/admin/twitch",
        "/api/admin/console/devices",
        "/api/health",
        "/ws/overlay",
    ] {
        // No session: 401 before the route; the route itself is not there either way.
        let status = send(port, "GET", path, &[("Host", &h)]).await.0;
        assert!(matches!(status, 401 | 404), "{path}: {status}");
    }
}

#[tokio::test]
async fn a_port_in_use_or_invalid_is_said_and_switching_off_stops_it() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy = taken.local_addr().unwrap().port();
    let dir = folder();
    let console = Console::new(
        dir.path().to_path_buf(),
        47810,
        0,
        Vec::new(),
        Arc::new(EventBus::default()),
        Router::new(),
    );
    for (port, code) in [
        (busy, "console.port_in_use"),
        (80, "console.port_invalid"),
        (47810, "console.port_invalid"),
    ] {
        switch(dir.path(), true, Some(port));
        console.apply().await;
        assert_eq!(
            console.status(),
            ConsoleStatus::Failed {
                port,
                code: code.into()
            }
        );
    }
    drop(taken);

    let (console, port, dir) = console_on(None).await;
    switch(dir.path(), false, None);
    console.apply().await;
    assert_eq!(console.status(), ConsoleStatus::Off);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_err(),
        "no longer listening"
    );
}

#[tokio::test]
async fn the_main_listener_ignores_console_cookies() {
    let res = app()
        .oneshot(
            get_req("/api/admin/twitch", "127.0.0.1:47810")
                .header(header::COOKIE, "st_console_47820=anything")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_admin_api_says_whether_the_console_listens() {
    let res = app()
        .oneshot(
            get_req("/api/admin/console", "127.0.0.1:47810")
                .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), 1024).await.unwrap();
    let view = serde_json::from_slice::<serde_json::Value>(&body).unwrap();
    assert_eq!(view["enabled"], false);
    assert_eq!(view["status"]["state"], "off");
}

#[tokio::test]
async fn a_device_pairs_once_with_the_code_and_its_session_names_it() {
    let (console, port, dir) = console_on(None).await;
    let code = code(&console);
    let (status, head, body) = pair(
        port,
        &format!("{} {}", &code[..4], &code[4..]),
        "  OBS \u{202E}停\u{200B}駐 ",
    )
    .await;
    assert_eq!(status, 200, "{body}");
    for part in [
        format!("set-cookie: st_console_{port}="),
        "httponly".into(),
        "samesite=strict".into(),
        "path=/".into(),
        "max-age=34560000".into(),
    ] {
        assert!(head.contains(&part), "{part}: {head}");
    }
    let cookie = cookie_of(&head);
    let (status, body) = session(port, &cookie).await;
    assert_eq!(status, 200);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap()["name"],
        "OBS 停駐"
    );
    // Used once, gone.
    assert_eq!(pair(port, &code, "Phone").await.0, 401);
    // Only the hash is kept.
    let saved = std::fs::read_to_string(dir.path().join("paired-devices.json")).unwrap();
    let value = cookie.split_once('=').unwrap().1;
    assert!(!saved.contains(value), "{saved}");
    assert!(
        saved.contains(&crate::console::devices_hash(value)),
        "{saved}"
    );
}

#[tokio::test]
async fn every_failed_pairing_looks_the_same() {
    let (console, port, _dir) = console_on(None).await;
    let wrong = |code: &str| {
        if code == "00000000" {
            "11111111"
        } else {
            "00000000"
        }
        .to_owned()
    };
    let mut answers = Vec::new();
    // No code at all.
    answers.push(pair(port, "12345678", "a").await);
    // Replaced by a newer one.
    let first = code(&console);
    let second = code(&console);
    if first != second {
        answers.push(pair(port, &first, "a").await);
    }
    // Cancelled.
    console.devices().cancel_code();
    answers.push(pair(port, &second, "a").await);
    // Five wrong attempts void it.
    let guessed = code(&console);
    for _ in 0..5 {
        answers.push(pair(port, &wrong(&guessed), "a").await);
    }
    answers.push(pair(port, &guessed, "a").await);
    // Expired: only this code is short-lived, so the cases above are refused for their own reasons.
    let late = console
        .devices()
        .start_code_lasting(|| true, Duration::from_millis(100))
        .unwrap()
        .code;
    tokio::time::sleep(Duration::from_millis(150)).await;
    answers.push(pair(port, &late, "a").await);
    for (status, head, body) in &answers {
        assert_eq!(*status, 401);
        assert!(!head.contains("set-cookie"));
        assert_eq!(body, &answers[0].2);
    }
    assert!(answers[0].2.contains("console.pair_failed"));
    assert!(console.devices().list().is_empty());
}

#[tokio::test]
async fn two_devices_racing_for_one_code_pair_only_one() {
    let (console, port, _dir) = console_on(None).await;
    let code = code(&console);
    let (a, b) = tokio::join!(pair(port, &code, "a"), pair(port, &code, "b"));
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(statuses, [200, 401]);
    assert_eq!(console.devices().list().len(), 1);
}

#[tokio::test]
async fn pair_takes_only_small_json_and_checks_the_name_first() {
    let (console, port, _dir) = console_on(None).await;
    let (h, origin) = (host(port), format!("http://{}", host(port)));
    let code = code(&console);
    let headers = |content_type| {
        [
            ("Host", h.clone()),
            ("Origin", origin.clone()),
            ("X-Toolkit-Console", "1".into()),
            ("Content-Type", content_type),
        ]
    };
    let form = headers("text/plain".to_owned());
    let form: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let body = serde_json::json!({ "code": code, "name": "a" }).to_string();
    assert_eq!(request(port, "POST", "/pair", &form, &body).await.0, 415);
    let json = headers("application/json".to_owned());
    let json: Vec<(&str, &str)> = json.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let big = serde_json::json!({ "code": code, "name": "a".repeat(2000) }).to_string();
    assert_eq!(request(port, "POST", "/pair", &json, &big).await.0, 413);
    for name in ["", "   ", "a\nb", &"x".repeat(41)] {
        let (status, _, body) = pair(port, &code, name).await;
        assert_eq!(status, 400, "{name:?}");
        assert!(body.contains("console.name_invalid"), "{body}");
    }
    // None of that used the code up.
    assert_eq!(pair(port, &code, "OBS").await.0, 200);
}

#[tokio::test]
async fn a_revoked_device_is_refused_at_once_and_its_socket_closes() {
    let (console, port, _dir) = console_on(None).await;
    let cookie = paired(&console, port, "OBS").await;
    let other = paired(&console, port, "Phone").await;
    let h = host(port);
    let mut req = format!("ws://{h}/ws/console")
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert(header::ORIGIN, format!("http://{h}").parse().unwrap());
    req.headers_mut()
        .insert(header::COOKIE, cookie.parse().unwrap());
    let (mut socket, res) = tokio_tungstenite::connect_async(req).await.unwrap();
    assert_eq!(guard::cors_header(res.headers()), None);
    assert_eq!(next_json(&mut socket).await["type"], "snapshot");

    let id = console.devices().list()[0].id.clone();
    let (status, _) = admin(
        &console,
        "DELETE",
        &format!("/api/admin/console/devices/{id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let next = tokio::time::timeout(
        Duration::from_secs(2),
        futures_util::StreamExt::next(&mut socket),
    )
    .await
    .expect("closed in time");
    assert!(
        matches!(
            next,
            None | Some(Ok(tungstenite::Message::Close(_))) | Some(Err(_))
        ),
        "{next:?}"
    );
    let answer = session(port, &cookie).await;
    assert_eq!(answer.0, 401, "{}", answer.1);
    assert_eq!(session(port, &other).await.0, 200, "the other device stays");
    let (status, body) = admin(
        &console,
        "DELETE",
        &format!("/api/admin/console/devices/{id}"),
        None,
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("console.device_not_found"))
    );

    // Revoking all voids the code too.
    let waiting = code(&console);
    let (status, _) = admin(&console, "DELETE", "/api/admin/console/devices", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(session(port, &other).await.0, 401);
    assert_eq!(pair(port, &waiting, "Late").await.0, 401);
}

#[tokio::test]
async fn devices_survive_a_restart_but_not_90_idle_days() {
    let port = {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().port()
    };
    let dir = folder();
    let (first, _) = start(dir.path(), Some(port), Arc::new(EventBus::default())).await;
    let cookie = paired(&first, port, "OBS").await;
    switch(dir.path(), false, Some(port));
    first.apply().await;
    drop(first);

    let (second, _) = start(dir.path(), Some(port), Arc::new(EventBus::default())).await;
    let answer = session(port, &cookie).await;
    assert_eq!(answer.0, 200, "{}", answer.1);
    switch(dir.path(), false, Some(port));
    second.apply().await;
    drop(second);

    let path = dir.path().join("paired-devices.json");
    let mut saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let long_ago = toolkit_core::time::Timestamp::now()
        .checked_sub(Duration::from_secs(91 * 24 * 60 * 60))
        .unwrap();
    saved["devices"][0]["lastUsedAt"] = toolkit_core::time::millis(long_ago).into();
    std::fs::write(&path, saved.to_string()).unwrap();
    let (third, _) = start(dir.path(), Some(port), Arc::new(EventBus::default())).await;
    let answer = session(port, &cookie).await;
    assert_eq!(answer.0, 401, "{}", answer.1);
    assert!(third.devices().list().is_empty());
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(kept["devices"], serde_json::json!([]));
}

#[tokio::test]
async fn an_unreadable_device_file_means_no_devices() {
    let dir = folder();
    std::fs::create_dir_all(dir.path()).unwrap();
    std::fs::write(dir.path().join("paired-devices.json"), "not json").unwrap();
    let (console, port) = start(dir.path(), None, Arc::new(EventBus::default())).await;
    assert!(console.devices().list().is_empty());
    paired(&console, port, "OBS").await;
    assert_eq!(console.devices().list().len(), 1);
}

#[tokio::test]
async fn ten_devices_at_most() {
    let dir = folder();
    let now = toolkit_core::time::millis(toolkit_core::time::Timestamp::now());
    let devices: Vec<_> = (0..10)
        .map(|i| serde_json::json!({ "id": format!("d{i}"), "name": "x", "createdAt": now, "lastUsedAt": now, "hash": format!("{i}") }))
        .collect();
    std::fs::create_dir_all(dir.path()).unwrap();
    std::fs::write(
        dir.path().join("paired-devices.json"),
        serde_json::json!({ "devices": devices }).to_string(),
    )
    .unwrap();
    let (console, _) = start(dir.path(), None, Arc::new(EventBus::default())).await;
    // Saved before any port was recorded: kept, not revoked as paired elsewhere.
    assert_eq!(console.devices().list().len(), 10);
    let (status, body) = admin(&console, "POST", "/api/admin/console/pairing", None).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("console.devices_full"))
    );
    let (status, _) = admin(&console, "DELETE", "/api/admin/console/devices/d3", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = admin(&console, "POST", "/api/admin/console/pairing", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["code"].as_str().map(str::len), Some(8));
    assert!(body["expiresAt"].is_string());
}

#[tokio::test]
async fn pairing_needs_a_listening_console() {
    let tmp = folder();
    let console = Console::new(
        tmp.path().to_path_buf(),
        47810,
        0,
        Vec::new(),
        Arc::new(EventBus::default()),
        Router::new(),
    );
    console.apply().await;
    let (status, body) = admin(&console, "POST", "/api/admin/console/pairing", None).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("console.off"))
    );
}

#[tokio::test]
async fn a_new_port_revokes_every_device_and_voids_the_code() {
    let (console, port, _dir) = console_on(None).await;
    let cookie = paired(&console, port, "OBS").await;
    // The same port (the default) only switches it on again: devices stay.
    let (status, view) = admin(
        &console,
        "PUT",
        "/api/admin/console",
        Some(serde_json::json!({ "enabled": true, "port": 0 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(console.devices().list().len(), 1);
    let answer = session(port, &cookie).await;
    assert_eq!(answer.0, 200, "{}", answer.1);

    for bad in [80, 47810] {
        let (status, body) = admin(
            &console,
            "PUT",
            "/api/admin/console",
            Some(serde_json::json!({ "enabled": true, "port": bad })),
        )
        .await;
        assert_eq!(
            (status, body["code"].as_str()),
            (StatusCode::BAD_REQUEST, Some("console.port_invalid")),
            "{bad}"
        );
    }
    assert_eq!(
        console.devices().list().len(),
        1,
        "a refused port changes nothing"
    );

    let waiting = code(&console);
    let moved = {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().port()
    };
    let (status, view) = admin(
        &console,
        "PUT",
        "/api/admin/console",
        Some(serde_json::json!({ "enabled": true, "port": moved })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{view}");
    assert_eq!(view["port"], moved);
    assert_eq!(
        view["status"],
        serde_json::json!({ "state": "listening", "port": moved })
    );
    assert!(console.devices().list().is_empty());
    assert_eq!(pair(moved, &waiting, "Late").await.0, 401);
}

#[tokio::test]
async fn the_admin_window_hears_of_devices_without_their_hashes() {
    let dir = folder();
    let bus = Arc::new(EventBus::default());
    let (console, port) = start(dir.path(), None, bus.clone()).await;
    paired(&console, port, "OBS").await;
    let snapshot: serde_json::Value = serde_json::from_str(&bus.subscribe().0).unwrap();
    let event = &snapshot["payload"]["console.devices"][0];
    assert_eq!(event["payload"]["devices"][0]["name"], "OBS");
    assert!(!event.to_string().contains("hash"), "{event}");
}

#[tokio::test]
async fn a_device_revoked_while_its_socket_upgrades_is_not_watched() {
    let (console, port, _dir) = console_on(None).await;
    paired(&console, port, "OBS").await;
    let id = console.devices().list()[0].id.clone();
    assert!(crate::console::watch_device(console.devices(), &id).is_some());
    // Revoked after the session check passed but before the socket subscribed.
    console.devices().revoke(&id).unwrap();
    assert!(crate::console::watch_device(console.devices(), &id).is_none());
}

fn free_port() -> u16 {
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    free.local_addr().unwrap().port()
}

#[tokio::test]
async fn a_connection_kept_from_a_stopped_listener_gets_nothing_more() {
    let (console, port, dir) = console_on(None).await;
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let get = format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", host(port));
    // Reads one answer on a kept-alive connection: its status, or none when the connection ends first.
    async fn answer(stream: &mut tokio::net::TcpStream) -> Option<u16> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = stream.read(&mut chunk).await.unwrap_or(0);
            if n == 0 {
                return None;
            }
            buf.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&buf).to_string();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let length: usize = head
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("content-length: ")
                            .map(|v| v.parse().unwrap())
                    })
                    .unwrap_or(0);
                if body.len() >= length {
                    return head[9..12].parse().ok();
                }
            }
        }
    }
    stream.write_all(get.as_bytes()).await.unwrap();
    assert_eq!(answer(&mut stream).await, Some(200));
    switch(dir.path(), false, None);
    console.apply().await;
    // Closed, or refused if the connection outlived the listener.
    let _ = stream.write_all(get.as_bytes()).await;
    let after = answer(&mut stream).await;
    assert!(matches!(after, None | Some(503)), "{after:?}");
}

#[tokio::test]
async fn devices_paired_on_another_port_are_revoked_when_the_console_moves_without_asking() {
    let (old, new) = (free_port(), free_port());
    let dir = folder();
    let (first, _) = start(dir.path(), Some(old), Arc::new(EventBus::default())).await;
    let cookie = paired(&first, old, "OBS").await;
    switch(dir.path(), false, Some(old));
    first.apply().await;
    drop(first);
    // A restored settings.json with another port, never through the admin API.
    let (second, _) = start(dir.path(), Some(new), Arc::new(EventBus::default())).await;
    assert!(second.devices().list().is_empty());
    switch(dir.path(), false, Some(new));
    second.apply().await;
    drop(second);
    // Moving back does not bring the device back.
    start(dir.path(), Some(old), Arc::new(EventBus::default())).await;
    assert_eq!(session(old, &cookie).await.0, 401);
}

#[tokio::test]
async fn switching_off_voids_a_shown_code_and_refuses_new_ones() {
    let (console, _, dir) = console_on(None).await;
    let shown = code(&console);
    switch(dir.path(), false, None);
    console.apply().await;
    assert!(console.devices().pair(&shown, "OBS").is_err());
    let (status, body) = admin(&console, "POST", "/api/admin/console/pairing", None).await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::CONFLICT, Some("console.off"))
    );
}

/// The whole Host in its own folder with the console on (any free port): the admin app, the console port and the
/// cookie of a device paired through the admin API.
async fn host_with_console() -> (Router, u16, String) {
    let dir = folder();
    switch(dir.path(), true, None);
    let mut config = HostConfig {
        data_dir: dir.path().to_path_buf(),
        db: db::memory_migrated().await,
        ..test_config()
    };
    keep_alive(&mut config, dir);
    let app = host_app(config);
    // The listener starts in the background.
    let mut port = None;
    for _ in 0..250 {
        let view = admin_api(&app, Method::GET, "/api/admin/console").await;
        if view["status"]["state"] == "listening" {
            port = view["status"]["port"].as_u64();
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let port = port.expect("the console listens") as u16;
    let code = admin_api(&app, Method::POST, "/api/admin/console/pairing").await["code"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, head, body) = pair(port, &code, "OBS").await;
    assert_eq!(status, 200, "{body}");
    (app, port, cookie_of(&head))
}

/// An admin API call on the main listener, with the token; the JSON answer (null when empty).
async fn admin_api(app: &Router, method: Method, uri: &str) -> serde_json::Value {
    let res = app
        .clone()
        .oneshot(
            get_req(uri, "127.0.0.1:47810")
                .method(method)
                .header(header::ORIGIN, "http://127.0.0.1:47810")
                .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let bytes = axum::body::to_bytes(res.into_body(), 64 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
}

/// A console call as the page makes it, with the device's cookie: the status and the body.
async fn action(port: u16, cookie: &str, method: &str, path: &str, body: &str) -> (u16, String) {
    let (h, origin) = (host(port), format!("http://{}", host(port)));
    let headers = [
        ("Host", h.as_str()),
        ("Origin", origin.as_str()),
        ("X-Toolkit-Console", "1"),
        ("Content-Type", "application/json"),
        ("Cookie", cookie),
    ];
    let (status, _, body) = request(port, method, path, &headers, body).await;
    (status, body)
}

#[tokio::test]
async fn the_console_offers_the_listed_actions_and_nothing_else() {
    let (_app, port, cookie) = host_with_console().await;
    // Each reaches its module's handler: an answer of its own, never the router's empty 404 or 405.
    for (method, path, body) in [
        ("GET", "/api/console/sounds", ""),
        ("POST", "/api/console/sounds/stop", ""),
        ("POST", "/api/console/sounds/nope/play", ""),
        ("POST", "/api/console/queue/skip", ""),
        ("POST", "/api/console/queue/stop", ""),
        ("PUT", "/api/console/obs/scene", r#"{"scene":"Live"}"#),
        ("POST", "/api/console/music/player", r#"{"action":"pause"}"#),
        ("POST", "/api/console/counters/nope/add", r#"{"delta":1}"#),
        (
            "POST",
            "/api/console/counters/marathon/pause",
            r#"{"paused":true}"#,
        ),
        (
            "POST",
            "/api/console/counters/marathon/add",
            r#"{"minutes":5}"#,
        ),
        ("POST", "/api/console/screen-tools/break/hide", ""),
        ("POST", "/api/console/chat/send", r#"{"text":"hi"}"#),
    ] {
        let (status, answer) = action(port, &cookie, method, path, body).await;
        assert!(
            !matches!(status, 401 | 403 | 405) && (status != 404 || !answer.is_empty()),
            "{method} {path}: {status} {answer}"
        );
        assert!(
            !answer.contains("token") && !answer.contains("client_id"),
            "{path}: {answer}"
        );
    }
    // Play before any playlist was chosen says so.
    let (status, answer) = action(
        port,
        &cookie,
        "POST",
        "/api/console/music/player",
        r#"{"action":"play"}"#,
    )
    .await;
    assert_eq!(
        (status, answer.contains("music.no_playlist")),
        (400, true),
        "{answer}"
    );
    // The music player takes play, pause and next only.
    for refused in [
        r#"{"action":"stop"}"#,
        r#"{"action":"play","playlist":"x"}"#,
        r#"{"action":"seek","position_ms":1}"#,
    ] {
        let (status, answer) =
            action(port, &cookie, "POST", "/api/console/music/player", refused).await;
        assert_eq!(
            (status, answer.contains("music.invalid")),
            (400, true),
            "{refused}"
        );
    }
    // What the admin window may do beyond that is not here.
    for (method, path) in [
        ("POST", "/api/console/queue/clear"),
        ("DELETE", "/api/console/sounds/nope"),
        ("PUT", "/api/console/sounds/volume"),
        ("POST", "/api/console/sounds"),
        ("PUT", "/api/console/music/player/options"),
        ("POST", "/api/console/music/player/test"),
        ("POST", "/api/console/counters"),
        ("POST", "/api/console/counters/nope/reset"),
        ("PUT", "/api/console/screen-tools/break"),
        ("GET", "/api/console/obs"),
        ("PUT", "/api/console/obs/studio"),
        ("GET", "/api/console/chat/messages"),
        ("POST", "/api/admin/chat/send"),
        ("DELETE", "/api/console/chat/messages/nope"),
        ("POST", "/api/console/chat/bans"),
        ("DELETE", "/api/admin/chat/messages/nope"),
        ("POST", "/api/admin/chat/bans"),
        ("GET", "/api/admin/sounds"),
    ] {
        let (status, answer) = action(port, &cookie, method, path, "{}").await;
        assert!(
            matches!(status, 404 | 405) && answer.is_empty(),
            "{method} {path}: {status} {answer}"
        );
    }
    // Without the session, not even the listed ones.
    let (status, _) = action(
        port,
        "st_console_0=nope",
        "POST",
        "/api/console/queue/skip",
        "",
    )
    .await;
    assert_eq!(status, 401);
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// The next message on a socket, as JSON.
async fn next_json(socket: &mut Socket) -> serde_json::Value {
    let msg = tokio::time::timeout(
        Duration::from_secs(3),
        futures_util::StreamExt::next(socket),
    )
    .await
    .expect("a message in time")
    .unwrap()
    .unwrap();
    serde_json::from_str(msg.to_text().unwrap()).unwrap()
}

#[tokio::test]
async fn a_page_that_stops_reading_is_dropped_instead_of_holding_the_stream() {
    let dir = folder();
    let bus = Arc::new(EventBus::default());
    let (console, port) = start(dir.path(), None, bus.clone()).await;
    let cookie = paired(&console, port, "OBS").await;
    let h = host(port);
    let mut req = format!("ws://{h}/ws/console")
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert(header::ORIGIN, format!("http://{h}").parse().unwrap());
    req.headers_mut()
        .insert(header::COOKIE, cookie.parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    assert_eq!(next_json(&mut socket).await["type"], "snapshot");
    // The page reads nothing from here on, while events keep coming until its buffers are full.
    let filler = "x".repeat(512 * 1024);
    for n in 0..100 {
        bus.publish(toolkit_core::bus::Event {
            id: format!("e{n}"),
            event_type: "chat.message",
            version: 1,
            occurred_at: String::new(),
            source: toolkit_core::events::Source::System,
            payload: serde_json::json!({ "text": filler }),
        });
    }
    // Past the send timeout the Host has dropped the socket, so reading what was buffered ends.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let ended = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(Ok(message)) = futures_util::StreamExt::next(&mut socket).await {
            if matches!(message, tungstenite::Message::Close(_)) {
                break;
            }
        }
    })
    .await;
    assert!(ended.is_ok(), "the stream still holds the stuck page");
}

#[tokio::test]
async fn the_event_stream_sends_only_the_listed_events_and_no_twitch_details() {
    let (_app, port, cookie) = host_with_console().await;
    let h = host(port);
    let mut req = format!("ws://{h}/ws/console")
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert(header::ORIGIN, format!("http://{h}").parse().unwrap());
    req.headers_mut()
        .insert(header::COOKIE, cookie.parse().unwrap());
    let (mut socket, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    let snapshot = next_json(&mut socket).await;
    assert_eq!(snapshot["type"], "snapshot");
    for t in snapshot["payload"].as_object().unwrap().keys() {
        assert!(crate::console::console_event(t), "{t} in the snapshot");
    }
    let twitch = &snapshot["payload"]["twitch.status"][0]["payload"];
    let mut keys: Vec<&String> = twitch.as_object().expect("twitch.status").keys().collect();
    keys.sort();
    assert_eq!(keys, ["eventsub_connected", "irc_connected", "status"]);
    assert_eq!(twitch["status"].as_object().unwrap().len(), 1);

    // A listed event the page's own action causes arrives live.
    let (status, _) = action(
        port,
        &cookie,
        "POST",
        "/api/console/screen-tools/break/hide",
        "",
    )
    .await;
    assert_eq!(status, 200);
    loop {
        let event = next_json(&mut socket).await;
        assert!(
            crate::console::console_event(event["type"].as_str().unwrap()),
            "{event}"
        );
        if event["type"] == "screen.break" {
            break;
        }
    }
}

#[test]
fn live_events_are_sent_only_when_listed_and_twitch_status_is_reduced() {
    for listed in [
        "stream.status",
        "obs.state",
        "chat.message",
        "bgm.player",
        "screen.break",
    ] {
        assert!(crate::console::console_event(listed), "{listed}");
    }
    for unlisted in [
        "template.status",
        "overlay.connections",
        "console.devices",
        "alert",
        "checkin.stamped",
        "obs.meters",
        "a.new.event",
    ] {
        assert!(!crate::console::console_event(unlisted), "{unlisted}");
    }
    let reduced = crate::console::console_reduced(serde_json::json!({
        "type": "twitch.status",
        "payload": {
            "client_id": "cid", "scopes": ["chat:read"], "chat_missed_writes": 2,
            "status": { "state": "signed_in", "user_id": "42", "login": "me" },
            "eventsub_connected": true, "irc_connected": false
        }
    }));
    assert_eq!(
        reduced["payload"],
        serde_json::json!({ "status": { "state": "signed_in" }, "eventsub_connected": true, "irc_connected": false })
    );
}

#[tokio::test]
async fn the_main_listener_does_not_serve_the_console_page() {
    let app = app();
    for path in ["/console/", "/console/index.html"] {
        let res = app
            .clone()
            .oneshot(
                get_req(path, "127.0.0.1:47810")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn a_paired_device_cannot_delete_viewers_or_touch_the_chat_filter() {
    let (console, port, _dir) = console_on(None).await;
    let cookie = paired(&console, port, "手機").await;
    let (h, origin) = (host(port), format!("http://{}", host(port)));
    let headers = [
        ("Host", h.as_str()),
        ("Origin", origin.as_str()),
        ("Cookie", cookie.as_str()),
        ("X-Toolkit-Console", "1"),
    ];
    for (method, path) in [
        ("DELETE", "/api/admin/viewers/1"),
        ("PUT", "/api/admin/viewers/1/test"),
        ("PUT", "/api/admin/chat-filter"),
        ("POST", "/api/admin/chat-filter/actions/1/undo"),
    ] {
        assert_eq!(send(port, method, path, &headers).await.0, 404, "{path}");
    }
}

#[tokio::test]
async fn a_paired_console_has_no_template_routes() {
    let (_app, port, cookie) = host_with_console().await;
    let h = host(port);
    for path in [
        "/templates/chat/template.html",
        "/templates/chat/default/style.css",
        "/templates/alerts/banner/style.css",
        "/templates/draft/chat/0190a1b2-0000-7000-8000-000000000001/template.html",
        "/templates/draft/alerts/0190a1b2-0000-7000-8000-000000000001/style.css",
        "/templates/checkin/0190a1b2-0000-7000-8000-000000000001/index.html",
    ] {
        let (status, _, body) =
            request(port, "GET", path, &[("Host", &h), ("Cookie", &cookie)], "").await;
        assert_eq!(status, 404, "{path}: {body}");
    }
}
