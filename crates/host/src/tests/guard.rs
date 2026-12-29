use super::*;

/// Every documented admin route, so one added later is covered without touching this test.
#[tokio::test]
async fn every_admin_route_in_the_openapi_document_requires_the_token() {
    let app = app();
    let doc = openapi::openapi();
    let mut checked = Vec::new();
    for (path, item) in doc.paths.paths.iter() {
        if !path.starts_with("/api/admin/") {
            continue;
        }
        let uri = path
            .split('/')
            .map(|s| if s.starts_with('{') { "x" } else { s })
            .collect::<Vec<_>>()
            .join("/");
        for (method, documented) in [
            (Method::GET, item.get.is_some()),
            (Method::PUT, item.put.is_some()),
            (Method::POST, item.post.is_some()),
            (Method::DELETE, item.delete.is_some()),
            (Method::PATCH, item.patch.is_some()),
        ] {
            if !documented {
                continue;
            }
            let req = get_req(&uri, "127.0.0.1:47810")
                .method(method.clone())
                .header(header::ORIGIN, "http://127.0.0.1:47810")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{}"))
                .unwrap();
            assert_eq!(
                status_on(&app, req).await,
                StatusCode::UNAUTHORIZED,
                "{method} {path}"
            );
            checked.push(format!("{method} {path}"));
        }
    }
    // The document really lists the admin API (the twitch, backup, sound and check-in groups at least).
    for route in [
        "GET /api/admin/twitch",
        "POST /api/admin/backup/restore",
        "DELETE /api/admin/sounds/{id}",
        "GET /api/admin/checkin/viewers",
    ] {
        assert!(
            checked.iter().any(|c| c == route),
            "{route} not checked: {checked:?}"
        );
    }
}

#[tokio::test]
async fn admin_api_requires_the_token() {
    let app = app();
    let no_token = get_req("/api/admin/twitch", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(status_on(&app, no_token).await, StatusCode::UNAUTHORIZED);

    let wrong = get_req("/api/admin/twitch", "127.0.0.1:47810")
        .header(header::AUTHORIZATION, "Bearer nope")
        .body(Body::empty())
        .unwrap();
    assert_eq!(status_on(&app, wrong).await, StatusCode::UNAUTHORIZED);

    let ok = get_req("/api/admin/twitch", "127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(ok).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
    let overview: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        overview["eventsub_connected"], false,
        "signed out: no EventSub session"
    );
    assert_eq!(
        overview["irc_connected"], false,
        "signed out: first chats fall back to the toolkit's first sighting"
    );
}

#[tokio::test]
async fn port_zero_binds_a_free_port_and_allows_it() {
    let mut config = test_config();
    config.port = 0;
    let bound = bind(config).await.unwrap();
    let port = bound.port();
    assert_ne!(port, 0);
    let address = bound.listener.local_addr().unwrap().ip();
    assert_eq!(
        address,
        std::net::Ipv4Addr::LOCALHOST,
        "only this computer reaches it"
    );
    let res = bound
        .router
        .oneshot(
            get_req("/api/health", &format!("127.0.0.1:{port}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        res.status(),
        StatusCode::OK,
        "the Host allowlist uses the bound port"
    );
}

fn ws_req(origin: Option<&str>) -> Request {
    let mut b = get_req("/ws/overlay?kind=chat", "127.0.0.1:47810")
        .header(header::UPGRADE, "websocket")
        .header(header::CONNECTION, "upgrade")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==");
    if let Some(o) = origin {
        b = b.header(header::ORIGIN, o);
    }
    b.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn rejects_foreign_host_header() {
    let req = get_req("/api/health", "evil.example:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(status(req).await, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn accepts_loopback_host_header() {
    let app = app();
    for host in ["127.0.0.1:47810", "localhost:47810"] {
        let req = get_req("/api/health", host).body(Body::empty()).unwrap();
        assert_eq!(status_on(&app, req).await, StatusCode::OK, "{host}");
    }
}

#[tokio::test]
async fn websocket_requires_allowed_origin() {
    let app = app();
    assert_eq!(status_on(&app, ws_req(None)).await, StatusCode::FORBIDDEN);
    assert_eq!(
        status_on(&app, ws_req(Some("null"))).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status_on(&app, ws_req(Some("https://evil.example"))).await,
        StatusCode::FORBIDDEN
    );
    assert_ne!(
        status_on(&app, ws_req(Some("http://127.0.0.1:47810"))).await,
        StatusCode::FORBIDDEN
    );
    assert_ne!(
        status_on(&app, ws_req(Some("http://localhost:5173"))).await,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn state_changing_request_requires_origin() {
    let req = get_req("/api/health", "127.0.0.1:47810")
        .method(Method::POST)
        .body(Body::empty())
        .unwrap();
    assert_eq!(status(req).await, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn admin_gets_csp_and_spa_fallback() {
    let app = app();
    for uri in ["/admin", "/admin/settings"] {
        let res = app
            .clone()
            .oneshot(get_req(uri, "127.0.0.1:47810").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK, "{uri}");
        // Same-origin pages could reach the admin IPC capability if framed: only the previewed overlays may be.
        let framed = ["127.0.0.1", "localhost"].map(|host| {
            [
                "chat",
                "alerts",
                "checkin",
                "break",
                "warnings",
                "leaderboard",
                "polls",
                "songs",
                "counter",
                "marathon",
            ]
            .map(|page| format!("http://{host}:47810/overlay/{page}/"))
            .join(" ")
        });
        assert_eq!(
            res.headers()[header::CONTENT_SECURITY_POLICY],
            format!("{ADMIN_CSP}; frame-src {}", framed.join(" "))
        );
        assert_eq!(
            res.headers()[header::REFERRER_POLICY],
            "no-referrer",
            "{uri}"
        );
    }
    assert!(!ADMIN_CSP.contains("frame-src"));
    for directive in [
        "default-src 'none'",
        "media-src 'self'",
        "object-src 'none'",
        "base-uri 'none'",
        "form-action 'self'",
        "frame-ancestors 'none'",
    ] {
        assert!(ADMIN_CSP.contains(directive), "{directive}");
    }
}

#[tokio::test]
async fn overlay_gets_overlay_csp_and_assets_get_cors() {
    let app = app();
    let connect = "connect-src 'self' ws://127.0.0.1:47810 ws://localhost:47810";
    let overlay_csp = format!("{OVERLAY_CSP}; {connect}; frame-src 'none'; frame-ancestors 'self'");
    for directive in [
        "default-src 'none'",
        "script-src 'self'",
        "img-src 'self' data: https://static-cdn.jtvnw.net;",
        "font-src 'self' data:;",
        "object-src 'none'",
        "base-uri 'none'",
    ] {
        assert!(OVERLAY_CSP.contains(directive), "{directive}");
    }
    for page in [
        "/overlay/chat",
        "/overlay/alerts",
        "/overlay/checkin",
        "/overlay/sound",
        "/overlay/bgm",
        "/overlay/counter",
        "/overlay/marathon",
        "/overlay/break",
        "/overlay/warnings",
        "/overlay/leaderboard",
        "/overlay/credits",
        "/overlay/mic-avatar",
    ] {
        let res = app
            .clone()
            .oneshot(
                get_req(page, "127.0.0.1:47810")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK, "{page}");
        assert_eq!(
            res.headers()[header::CONTENT_SECURITY_POLICY],
            overlay_csp.as_str(),
            "{page}"
        );
    }

    // The health bar overlay is gone.
    let res = app
        .clone()
        .oneshot(
            get_req("/overlay/health/", "127.0.0.1:47810")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    let res = app
        .clone()
        .oneshot(
            get_req("/overlay/clip", "127.0.0.1:47810")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()[header::CONTENT_SECURITY_POLICY],
        format!(
            "{OVERLAY_CSP}; {connect}; frame-src https://clips.twitch.tv; frame-ancestors 'none'"
        )
        .as_str()
    );

    // 桌面置頂聊天室 drags and closes its window over Tauri IPC; no other overlay may.
    let res = app
        .clone()
        .oneshot(
            get_req("/overlay/chat-window", "127.0.0.1:47810")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()[header::CONTENT_SECURITY_POLICY],
        format!(
            "{OVERLAY_CSP}; {connect} ipc: http://ipc.localhost; frame-src 'none'; frame-ancestors 'none'"
        )
        .as_str()
    );

    let asset = Web::iter()
        .find(|p| p.starts_with("assets/"))
        .expect("built assets");
    let res = app
        .clone()
        .oneshot(
            get_req(&format!("/{asset}"), "127.0.0.1:47810")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
}

/// Only the build's assets and the templates may be read from another origin (the tests above and `template_routes`).
/// The sockets' handshakes are checked in `sockets::connect`.
#[tokio::test]
async fn the_api_and_the_pages_send_no_cors() {
    let app = app();
    for uri in [
        "/api/health",
        "/api/admin/general",
        "/admin/",
        "/overlay/chat/",
    ] {
        let res = app
            .clone()
            .oneshot(
                get_req(uri, "127.0.0.1:47810")
                    .header(header::ORIGIN, "http://127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK, "{uri}");
        assert_eq!(cors_header(res.headers()), None, "{uri}");
    }
}

/// The first CORS header among `headers`.
pub(super) fn cors_header(headers: &header::HeaderMap) -> Option<&header::HeaderName> {
    headers
        .keys()
        .find(|h| h.as_str().starts_with("access-control-"))
}

/// The routes outside the admin API, each with what it answers. A path that exists answers a method it does not serve
/// with 405, where a lost route would fall through to the static files (404); none needs the token, and the token
/// changes nothing.
#[tokio::test]
async fn public_routes_answer_the_same_with_or_without_the_token() {
    let app = app();
    use StatusCode as S;
    let file = |path| {
        [
            (Method::GET, path, S::NOT_FOUND),
            (Method::POST, path, S::METHOD_NOT_ALLOWED),
        ]
    };
    let routes = [
        vec![
            (Method::GET, "/api/health", S::OK),
            (Method::POST, "/api/health", S::METHOD_NOT_ALLOWED),
            // Not upgrades, but answered by the socket handlers.
            (Method::GET, "/ws/overlay", S::BAD_REQUEST),
            (Method::GET, "/ws/admin", S::BAD_REQUEST),
            (Method::GET, "/admin", S::OK),
            (Method::GET, "/overlay/chat", S::OK),
            (Method::GET, "/console", S::NOT_FOUND),
            (Method::GET, "/nope", S::NOT_FOUND),
        ],
        file("/checkin/x.png").to_vec(),
        file("/sounds/x").to_vec(),
        file("/music/x").to_vec(),
        file("/media/x").to_vec(),
        file("/templates/checkin/x/index.html").to_vec(),
        file("/templates/chat/x/index.html").to_vec(),
        file("/templates/built-in/chat/x/index.html").to_vec(),
        file("/templates/alerts/x/index.html").to_vec(),
        file("/templates/built-in/alerts/x/index.html").to_vec(),
    ]
    .concat();
    for (method, uri, expected) in routes {
        for token in [None, Some(TOKEN)] {
            let mut req = get_req(uri, "127.0.0.1:47810")
                .method(method.clone())
                .header(header::ORIGIN, "http://127.0.0.1:47810");
            if let Some(token) = token {
                req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
            }
            assert_eq!(
                status_on(&app, req.body(Body::empty()).unwrap()).await,
                expected,
                "{method} {uri}, token: {}",
                token.is_some()
            );
        }
    }
}

/// With the token, each documented admin path answers a method it does not document with 405: the route is there,
/// behind the token check (without the token the same request is 401), not lost to the static files (404).
#[tokio::test]
async fn every_admin_route_is_served_behind_the_token() {
    let app = app();
    let doc = openapi::openapi();
    for (path, item) in doc.paths.paths.iter() {
        if !path.starts_with("/api/admin/") {
            continue;
        }
        let uri = path
            .split('/')
            .map(|s| if s.starts_with('{') { "x" } else { s })
            .collect::<Vec<_>>()
            .join("/");
        let Some(method) = [
            (Method::GET, item.get.is_some()),
            (Method::PUT, item.put.is_some()),
            (Method::POST, item.post.is_some()),
            (Method::DELETE, item.delete.is_some()),
            (Method::PATCH, item.patch.is_some()),
        ]
        .into_iter()
        .find_map(|(m, documented)| (!documented).then_some(m)) else {
            continue;
        };
        for (token, expected) in [
            (None, StatusCode::UNAUTHORIZED),
            (Some(TOKEN), StatusCode::METHOD_NOT_ALLOWED),
        ] {
            let mut req = get_req(&uri, "127.0.0.1:47810")
                .method(method.clone())
                .header(header::ORIGIN, "http://127.0.0.1:47810");
            if let Some(token) = token {
                req = req.header(header::AUTHORIZATION, format!("Bearer {token}"));
            }
            assert_eq!(
                status_on(&app, req.body(Body::empty()).unwrap()).await,
                expected,
                "{method} {path}, token: {}",
                token.is_some()
            );
        }
    }
}
