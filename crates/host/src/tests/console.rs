//! The remote console's own listener: off by default, its own router (default deny), the Host, Origin and custom
//! header checks, the session requirement and its security headers; the main listener ignores its cookies.

use std::time::Duration;

use super::*;
use crate::console::{Console, ConsoleStatus};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

/// A console in its own folder, switched on (any free port unless `port` is given), started.
async fn console_on(name: &str, port: Option<u16>) -> (Arc<Console>, u16, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("st-console-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    settings::update(&dir, |s| {
        s.console = Some(settings::ConsoleSettings {
            enabled: true,
            port,
        })
    })
    .unwrap();
    let console = Console::new(dir.clone(), 47810, 0, Vec::new());
    console.apply().await;
    let ConsoleStatus::Listening { port } = console.status() else {
        panic!("not listening: {:?}", console.status());
    };
    (console, port, dir)
}

/// A raw HTTP/1.1 request; the status and the head (lowercased) of the answer.
async fn send(port: u16, method: &str, path: &str, headers: &[(&str, &str)]) -> (u16, String) {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: 0\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut res = String::new();
    stream.read_to_string(&mut res).await.unwrap();
    let status = res[9..12].parse().unwrap();
    let head = res.split("\r\n\r\n").next().unwrap().to_lowercase();
    (status, head)
}

fn host(port: u16) -> String {
    format!("127.0.0.1:{port}")
}

#[tokio::test]
async fn off_by_default() {
    let dir = std::env::temp_dir().join(format!("st-console-off-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let console = Console::new(dir, 47810, 0, Vec::new());
    console.apply().await;
    assert_eq!(console.status(), ConsoleStatus::Off);
}

#[tokio::test]
async fn the_page_has_strict_headers_and_no_cors() {
    let (_console, port, _) = console_on("page", None).await;
    let (status, head) = send(port, "GET", "/", &[("Host", &host(port))]).await;
    assert_eq!(status, 200);
    assert!(
        head.contains("content-security-policy: default-src 'none'"),
        "{head}"
    );
    assert!(head.contains("frame-ancestors 'none'"), "{head}");
    assert!(head.contains("cache-control: no-store"), "{head}");
    assert!(head.contains("x-content-type-options: nosniff"), "{head}");
    assert!(head.contains("referrer-policy: no-referrer"), "{head}");
    assert!(!head.contains("access-control-allow"), "{head}");
}

#[tokio::test]
async fn a_wrong_host_or_a_missing_origin_or_header_is_refused() {
    let (_console, port, _) = console_on("checks", None).await;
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
    let all = [("Host", h.as_str()), ("Origin", origin.as_str()), ("X-Toolkit-Console", "1")];
    assert_eq!(send(port, "POST", "/api/console/session", &all).await.0, 401);
}

#[tokio::test]
async fn without_a_session_nothing_but_the_page_answers_and_the_admin_token_counts_for_nothing() {
    let (_console, port, _) = console_on("session", None).await;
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
    let (_console, port, _) = console_on("routes", None).await;
    let h = host(port);
    for path in [
        "/admin/",
        "/overlay/chat/",
        "/templates/chat/template.html",
        "/assets/index.js",
        "/media/x",
        "/sounds/x",
        "/api/admin/twitch",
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
    let dir = std::env::temp_dir().join(format!("st-console-busy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let console = Console::new(dir.clone(), 47810, 0, Vec::new());
    for (port, code) in [
        (busy, "console.port_in_use"),
        (80, "console.port_invalid"),
        (47810, "console.port_invalid"),
    ] {
        settings::update(&dir, |s| {
            s.console = Some(settings::ConsoleSettings {
                enabled: true,
                port: Some(port),
            })
        })
        .unwrap();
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

    let (console, port, dir) = console_on("stop", None).await;
    settings::update(&dir, |s| {
        s.console = Some(settings::ConsoleSettings::default())
    })
    .unwrap();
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
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["state"],
        "off"
    );
}
