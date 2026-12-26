use super::settings_routes::MemSecrets;
use super::*;
use toolkit_core::time::{self, SignedDuration, Timestamp};

#[tokio::test]
async fn checkin_can_be_closed_and_its_dead_letters_handled() {
    let tmp = db_tempdir();
    let dir = tmp.path().to_path_buf();
    let mut config = test_config();
    config.data_dir = dir.clone();
    config.db = db::open(&dir).await.unwrap();
    keep_alive(&mut config, tmp);
    let app = host_app(config);
    let call = |method: Method, uri: &str, body: Option<serde_json::Value>| {
        let mut b = get_req(uri, "127.0.0.1:47810")
            .method(method)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
        if body.is_some() {
            b = b.header(header::CONTENT_TYPE, "application/json");
        }
        let req = b
            .body(body.map_or_else(Body::empty, |v| Body::from(v.to_string())))
            .unwrap();
        let app = app.clone();
        async move {
            let res = app.oneshot(req).await.unwrap();
            let status = res.status();
            let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
                .await
                .unwrap();
            (
                status,
                serde_json::from_slice::<serde_json::Value>(&bytes).unwrap_or_default(),
            )
        }
    };
    let close = serde_json::json!({ "enabled": false, "close": true });
    let (status, _) = call(Method::PUT, "/api/admin/modules/checkin", Some(close)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = call(Method::GET, "/api/admin/modules", None).await;
    let checkin = list
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == "checkin")
        .unwrap();
    assert_eq!(
        (&checkin["enabled"], &checkin["closed"]),
        (&false.into(), &true.into())
    );

    let enable = serde_json::json!({ "enabled": true });
    let (status, _) = call(Method::PUT, "/api/admin/modules/checkin", Some(enable)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, outbox) = call(Method::GET, "/api/admin/checkin/outbox", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        outbox,
        serde_json::json!({ "pending": 0, "oldest_pending_at": null, "dead_letters": [] })
    );
    for action in ["retry", "skip"] {
        let (status, body) = call(
            Method::POST,
            &format!("/api/admin/checkin/outbox/nope/{action}"),
            None,
        )
        .await;
        assert_eq!(
            (status, &body["code"]),
            (StatusCode::NOT_FOUND, &"outbox.not_found".into())
        );
    }
}

#[tokio::test]
async fn redemption_records_need_the_token() {
    let tmp = db_tempdir();
    let mut config = test_config();
    config.db = db::open(tmp.path()).await.unwrap();
    keep_alive(&mut config, tmp);
    let app = host_app(config);
    let req = |token: Option<&str>| {
        let b = get_req("/api/admin/redemptions", "127.0.0.1:47810");
        match token {
            Some(t) => b.header(header::AUTHORIZATION, format!("Bearer {t}")),
            None => b,
        }
        .body(Body::empty())
        .unwrap()
    };
    for token in [None, Some("nope")] {
        let res = app.clone().oneshot(req(token)).await.unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }
    let res = app.clone().oneshot(req(Some(TOKEN))).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({ "items": [], "total": 0, "failed_writes": 0 })
    );
}

#[tokio::test]
async fn the_event_feed_needs_the_token_and_starts_empty() {
    let tmp = db_tempdir();
    let mut config = test_config();
    config.db = db::open(tmp.path()).await.unwrap();
    keep_alive(&mut config, tmp);
    let app = host_app(config);
    let req = |token: Option<&str>| {
        let b = get_req("/api/admin/feed", "127.0.0.1:47810");
        match token {
            Some(t) => b.header(header::AUTHORIZATION, format!("Bearer {t}")),
            None => b,
        }
        .body(Body::empty())
        .unwrap()
    };
    let res = app.clone().oneshot(req(None)).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let res = app.clone().oneshot(req(Some(TOKEN))).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!([])
    );
}

#[tokio::test]
async fn sound_library_needs_the_token_but_sound_files_do_not() {
    let app = app();
    for (token, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some(TOKEN), StatusCode::OK),
    ] {
        let b = get_req("/api/admin/sounds", "127.0.0.1:47810");
        let b = match token {
            Some(t) => b.header(header::AUTHORIZATION, format!("Bearer {t}")),
            None => b,
        };
        assert_eq!(
            status_on(&app, b.body(Body::empty()).unwrap()).await,
            expected
        );
    }
    let upload = Request::post("/api/admin/sounds?name=a.wav")
        .header(header::HOST, "127.0.0.1:47810")
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .body(Body::from(&b"RIFF\0\0\0\0WAVE"[..]))
        .unwrap();
    assert_eq!(status_on(&app, upload).await, StatusCode::UNAUTHORIZED);
    // The file route is public (overlays have no token) and answers unknown IDs with 404, not 401.
    let file = get_req(
        "/sounds/0190a5b0-0000-7000-8000-000000000000",
        "127.0.0.1:47810",
    )
    .body(Body::empty())
    .unwrap();
    assert_eq!(status_on(&app, file).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn media_library_needs_the_token_but_media_files_do_not() {
    let mut config = test_config();
    config.db = db::memory_migrated().await;
    let app = host_app(config);
    for (token, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some(TOKEN), StatusCode::OK),
    ] {
        let b = get_req("/api/admin/screen-tools/media", "127.0.0.1:47810");
        let b = match token {
            Some(t) => b.header(header::AUTHORIZATION, format!("Bearer {t}")),
            None => b,
        };
        let res = app.clone().oneshot(b.body(Body::empty()).unwrap()).await;
        assert_eq!(res.unwrap().status(), expected);
    }
    // The file route is public (the alerts overlay has no token) and answers unknown IDs with 404, not 401.
    let file = get_req(
        "/media/0190a5b0-0000-7000-8000-000000000000",
        "127.0.0.1:47810",
    )
    .body(Body::empty())
    .unwrap();
    assert_eq!(
        app.oneshot(file).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn music_library_needs_the_token_but_music_files_do_not() {
    let app = app();
    for (token, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some(TOKEN), StatusCode::OK),
    ] {
        let b = get_req("/api/admin/music", "127.0.0.1:47810");
        let b = match token {
            Some(t) => b.header(header::AUTHORIZATION, format!("Bearer {t}")),
            None => b,
        };
        assert_eq!(
            status_on(&app, b.body(Body::empty()).unwrap()).await,
            expected
        );
    }
    let upload = Request::post("/api/admin/music?name=a.wav")
        .header(header::HOST, "127.0.0.1:47810")
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .body(Body::from(&b"RIFF\0\0\0\0WAVE"[..]))
        .unwrap();
    assert_eq!(status_on(&app, upload).await, StatusCode::UNAUTHORIZED);
    // The file route is public (the music overlay has no token) and answers unknown IDs with 404, not 401.
    let file = get_req(
        "/music/0190a5b0-0000-7000-8000-000000000000",
        "127.0.0.1:47810",
    )
    .body(Body::empty())
    .unwrap();
    assert_eq!(status_on(&app, file).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn checkin_settings_need_the_token() {
    let app = app();
    for (token, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some("nope"), StatusCode::UNAUTHORIZED),
        (Some(TOKEN), StatusCode::OK),
    ] {
        let b = get_req("/api/admin/checkin/settings", "127.0.0.1:47810");
        let b = match token {
            Some(t) => b.header(header::AUTHORIZATION, format!("Bearer {t}")),
            None => b,
        };
        assert_eq!(
            status_on(&app, b.body(Body::empty()).unwrap()).await,
            expected
        );
    }
}

#[tokio::test]
async fn simulated_check_ins_are_validated() {
    let app = app();
    for (body, expected) in [
        (r#"{"userName":"Sim","stamps":10}"#, (204, None)),
        (r#"{"stamps":0}"#, (400, Some("simulate.invalid_stamps"))),
        (r#"{"stamps":11}"#, (400, Some("simulate.invalid_stamps"))),
        (
            r#"{"userName":"Sim"}"#,
            (400, Some("simulate.invalid_checkin")),
        ),
    ] {
        let req = get_req("/api/admin/simulate/checkin", "127.0.0.1:47810")
            .method(Method::POST)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        let status = res.status().as_u16();
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        let code = serde_json::from_slice::<serde_json::Value>(&bytes)
            .ok()
            .and_then(|v| v["code"].as_str().map(str::to_owned));
        assert_eq!((status, code.as_deref()), expected, "{body}");
    }
}

#[tokio::test]
async fn checkin_rewards_need_a_sign_in() {
    let req = get_req("/api/admin/checkin/rewards", "127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let res = app().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    let body = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"],
        "twitch.sign_in_required"
    );
}

#[tokio::test]
async fn adding_a_clip_needs_a_sign_in() {
    let req = get_req("/api/admin/clips", "127.0.0.1:47810")
        .method(Method::POST)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"input":"https://clips.twitch.tv/AwkwardHelplessSalamanderSwiftRage"}"#,
        ))
        .unwrap();
    let res = app().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    let body = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"],
        "twitch.sign_in_required"
    );
}

#[tokio::test]
async fn recent_alerts_list_a_simulated_one_and_replay_it_with_the_token() {
    let app = host_app(test_config());
    let req = |method: Method, path: &str, body: Option<&'static str>, token: bool| {
        let mut b = get_req(path, "127.0.0.1:47810")
            .method(method)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::CONTENT_TYPE, "application/json");
        if token {
            b = b.header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
        }
        b.body(body.map_or_else(Body::empty, Body::from)).unwrap()
    };
    let sim = req(
        Method::POST,
        "/api/admin/simulate/alert",
        Some(r#"{"kind":"follow","userName":"Fan"}"#),
        true,
    );
    assert_eq!(
        app.clone().oneshot(sim).await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    let res = app
        .clone()
        .oneshot(req(Method::GET, "/api/admin/alerts/recent", None, true))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
    let recent: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(recent[0]["payload"]["userName"], "Fan");
    assert_eq!(recent[0]["source"], "simulation");
    let id = recent[0]["id"].as_str().unwrap().to_owned();

    let replay = format!("/api/admin/alerts/recent/{id}/replay");
    let res = app
        .clone()
        .oneshot(req(Method::POST, &replay, None, true))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let gone = req(
        Method::POST,
        "/api/admin/alerts/recent/nope/replay",
        None,
        true,
    );
    assert_eq!(
        app.clone().oneshot(gone).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    for (method, path) in [
        (Method::GET, "/api/admin/alerts/recent"),
        (Method::POST, replay.as_str()),
    ] {
        assert_eq!(
            app.clone()
                .oneshot(req(method, path, None, false))
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
}

#[tokio::test]
async fn simulated_alert_answers_bad_bodies_with_an_error_code() {
    let send = |body: &'static str| {
        get_req("/api/admin/simulate/alert", "127.0.0.1:47810")
            .method(Method::POST)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap()
    };
    for (body, code) in [
        (r#"{"kind":"nope"}"#, Some("simulate.invalid_alert")),
        (
            r#"{"kind":"raid","amount":"many"}"#,
            Some("simulate.invalid_alert"),
        ),
        (
            r#"{"kind":"raid","amount":0}"#,
            Some("simulate.invalid_amount"),
        ),
        (r#"{"kind":"raid","amount":5}"#, None),
    ] {
        let res = app().oneshot(send(body)).await.unwrap();
        match code {
            Some(code) => {
                assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{body}");
                let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
                    .await
                    .unwrap();
                let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(json["code"], code, "{body}");
            }
            None => assert_eq!(res.status(), StatusCode::NO_CONTENT, "{body}"),
        }
    }
}

#[tokio::test]
async fn skipping_clearing_and_stopping_the_queue_need_the_token() {
    let post = |path: &str, token: bool| {
        let mut b = get_req(path, "127.0.0.1:47810")
            .method(Method::POST)
            .header(header::ORIGIN, "http://127.0.0.1:47810");
        if token {
            b = b.header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
        }
        b.body(Body::empty()).unwrap()
    };
    let body = |res: axum::response::Response| async move {
        let bytes = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
    };
    let res = app()
        .oneshot(post("/api/admin/queue/clear", true))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(body(res).await, serde_json::json!({"cancelled": 0}));
    let res = app()
        .oneshot(post("/api/admin/queue/stop", true))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        body(res).await,
        serde_json::json!({"stopped": false, "cancelled": 0})
    );
    let res = app()
        .oneshot(post("/api/admin/queue/skip", true))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(body(res).await, serde_json::json!({"skipped": false}));
    // One overlay's queue by name; a name that is no overlay is refused, not taken as all of them.
    for path in [
        "/api/admin/queue/skip?stage=alerts",
        "/api/admin/queue/clear?stage=sound",
    ] {
        assert_eq!(status(post(path, true)).await, StatusCode::OK, "{path}");
    }
    for path in [
        "/api/admin/queue/skip?stage=nope",
        "/api/admin/queue/clear?stage=nope",
    ] {
        let res = app().oneshot(post(path, true)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{path}");
        assert_eq!(
            body(res).await,
            serde_json::json!({"code": "queue.invalid_stage"}),
            "{path}"
        );
    }
    for path in [
        "/api/admin/queue/skip",
        "/api/admin/queue/clear",
        "/api/admin/queue/stop",
    ] {
        assert_eq!(status(post(path, false)).await, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn overlay_test_values_need_the_token() {
    let post = |path: &str, token: bool| {
        let mut b = get_req(path, "127.0.0.1:47810")
            .method(Method::POST)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::CONTENT_TYPE, "application/json");
        if token {
            b = b.header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
        }
        b.body(Body::from(r#"{"overlay":"counter"}"#)).unwrap()
    };
    for path in [
        "/api/admin/simulate/overlay-test",
        "/api/admin/music/player/test",
    ] {
        assert_eq!(
            status(post(path, false)).await,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
        assert_ne!(
            status(post(path, true)).await,
            StatusCode::UNAUTHORIZED,
            "{path}"
        );
    }
}

#[tokio::test]
async fn overlay_counts_need_the_token() {
    let res = app()
        .oneshot(
            get_req("/api/admin/overlays", "127.0.0.1:47810")
                .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({"chat": 0, "alerts": 0, "checkin": 0, "sound": 0, "bgm": 0, "counter": 0, "marathon": 0, "break": 0, "warnings": 0, "leaderboard": 0, "polls": 0, "clip": 0, "credits": 0, "songs": 0, "mic-avatar": 0, "other": 0})
    );
    let unauthorized = get_req("/api/admin/overlays", "127.0.0.1:47810")
        .body(Body::empty())
        .unwrap();
    assert_eq!(status(unauthorized).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_stream_summary_adds_up_the_latest_session_and_needs_the_token() {
    let mut config = test_config();
    config.db = db::memory_migrated().await;
    let pool = config.db.clone();
    let app = host_app(config);
    let req = |token: bool| {
        let mut b = get_req("/api/admin/stream/summary", "127.0.0.1:47810");
        if token {
            b = b.header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
        }
        b.body(Body::empty()).unwrap()
    };
    let body = |res: axum::response::Response| async move {
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
    };
    assert_eq!(
        body(app.clone().oneshot(req(true)).await.unwrap()).await,
        serde_json::Value::Null,
        "before the first stream"
    );

    // A stream that ended after this Host started, one follow and one redemption in it; an older stream's
    // follow and a redemption before the start do not count.
    let started = "2026-11-19T10:00:00.000000Z";
    let ended = time::micros(Timestamp::now() + SignedDuration::from_hours(1));
    sqlx::query(
        "INSERT INTO stream_sessions (id, twitch_stream_id, started_at, ended_at, peak_viewers, title) VALUES              ('old', 'a', '2026-11-18T10:00:00.000000Z', '2026-11-18T12:00:00.000000Z', 9, '雜談'), ('s1', 'b', ?, ?, 58, '歌回')",
    )
    .bind(started)
    .bind(ended)
    .execute(&pool)
    .await
    .unwrap();
    for sql in [
        "INSERT INTO activity_events (id, twitch_message_id, kind, session_id, occurred_at) VALUES              ('1', 'm1', 'follow', 's1', '2026-11-19T10:05:00.000000Z'),              ('2', 'm2', 'follow', 'old', '2026-11-18T10:05:00.000000Z')",
        "INSERT INTO redemption_records (id, twitch_redemption_id, user_id, user_login, user_name, reward_id,              reward_title, reward_cost, user_input, status, redeemed_at, updated_at) VALUES              ('1', 't1', 'u', 'u', 'u', 'r', 'r', 1, '', 'unfulfilled', '2026-11-19T10:30:00.000000Z', 'x'),              ('2', 't2', 'u', 'u', 'u', 'r', 'r', 1, '', 'unfulfilled', '2026-11-19T09:30:00.000000Z', 'x')",
        "INSERT INTO chat_messages (id, twitch_message_id, session_id, user_id, payload, first_chat, sent_at) VALUES              ('1', 'c1', 's1', 'u', '{}', 1, '2026-11-19T10:06:00.000000Z'),              ('2', 'c2', 'old', 'u', '{}', 1, '2026-11-18T10:06:00.000000Z')",
        // Finished before the start, during the stream (two), and one still being sung.
        "INSERT INTO songs_requests (id, title, state, position, requested_at, finished_at) VALUES \
             ('1', 'A', 'sung', 1, 'x', '2026-11-19T09:59:59.000000Z'), \
             ('2', 'B', 'sung', 2, 'x', '2026-11-19T10:00:00.000000Z'), \
             ('3', 'C', 'sung', 3, 'x', '2026-11-19T10:40:00.000000Z'), \
             ('4', 'D', 'removed', 4, 'x', '2026-11-19T10:41:00.000000Z'), \
             ('5', 'E', 'singing', 5, 'x', NULL)",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let summary = body(app.clone().oneshot(req(true)).await.unwrap()).await;
    assert_eq!(summary["startedAt"], "2026-11-19T10:00:00.000Z");
    assert_eq!(summary["endedSinceLaunch"], true);
    assert_eq!(summary["peakViewers"], 58);
    assert_eq!(summary["follows"], 1);
    assert_eq!(summary["subs"], 0);
    assert_eq!(summary["alerts"], 1);
    assert_eq!(summary["redemptions"], 1);
    assert_eq!(summary["chatMessages"], 1);
    assert_eq!(summary["firstChats"], 1);
    assert_eq!(summary["songsSung"], 2);
    assert_eq!(summary["title"], "歌回");
    assert_eq!(
        status(req(false)).await,
        StatusCode::UNAUTHORIZED,
        "the token is required"
    );
}

#[tokio::test]
async fn a_rehearsal_script_records_nothing_whatever_its_source_says() {
    let mut config = test_config();
    let pool = db::memory_migrated().await;
    config.db = pool.clone();
    let app = host_app(config);
    let post = |uri: &str, body: serde_json::Value| {
        Request::post(uri)
            .header(header::HOST, "127.0.0.1:47810")
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let script = serde_json::json!({ "steps": [
        { "type": "chat", "at": 0, "userName": "小魚", "text": "!打卡", "source": "twitch" },
        { "type": "alert", "at": 10, "kind": "raid", "userName": "Raider", "amount": 50, "source": "twitch" },
        { "type": "checkin", "at": 20, "userName": "小魚", "stamps": 3 },
        { "type": "stop", "at": 30 }
    ]})
    .to_string();
    let res = app
        .clone()
        .oneshot(post(
            "/api/admin/simulate/script",
            serde_json::json!({ "speed": "burst", "script": script }),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    for sql in [
        "SELECT COUNT(*) FROM checkin_records",
        "SELECT COUNT(*) FROM checkin_viewers",
        "SELECT COUNT(*) FROM activity_events",
        "SELECT COUNT(*) FROM chat_messages",
        "SELECT COUNT(*) FROM redemption_records",
        "SELECT COUNT(*) FROM viewers",
    ] {
        let n: i64 = sqlx::query_scalar(sql).fetch_one(&pool).await.unwrap();
        assert_eq!(n, 0, "{sql}");
    }

    let broken = "{\n  \"steps\": [\n    {\"type\": \"chat\", \"at\": 0 }\n  ]\n}";
    let res = app
        .clone()
        .oneshot(post(
            "/api/admin/simulate/script",
            serde_json::json!({ "speed": "normal", "script": broken }),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        (&body["code"], &body["step"]),
        (&"rehearsal.invalid".into(), &1.into()),
        "a chat step without text"
    );

    // A script of the largest size, all quotes, doubles once escaped in the body; it is still read and checked.
    let quotes = "\"".repeat(crate::rehearsal::MAX_SCRIPT_BYTES);
    for (script, status, code) in [
        (quotes, StatusCode::BAD_REQUEST, "rehearsal.invalid"),
        (
            "x".repeat(crate::rehearsal::MAX_SCRIPT_BYTES + 1),
            StatusCode::PAYLOAD_TOO_LARGE,
            "rehearsal.too_large",
        ),
    ] {
        let res = app
            .clone()
            .oneshot(post(
                "/api/admin/simulate/script",
                serde_json::json!({ "speed": "normal", "script": script }),
            ))
            .await
            .unwrap();
        assert_eq!(res.status(), status);
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["code"], code);
        if code == "rehearsal.invalid" {
            assert_eq!(body["line"], 1, "the script itself was checked");
        }
    }

    let res = app
        .oneshot(post(
            "/api/admin/simulate/script/stop",
            serde_json::json!({}),
        ))
        .await
        .unwrap();
    assert_eq!(
        res.status(),
        StatusCode::NOT_FOUND,
        "nothing is running any more"
    );
}

#[tokio::test]
async fn the_leaderboard_ranks_each_module_s_records_without_bots() {
    let mut config = test_config();
    let pool = db::memory_migrated().await;
    config.db = pool.clone();
    let now = Timestamp::now();
    let at = |mins: i64| time::micros(now - SignedDuration::from_mins(mins));
    for (id, login, name, bits) in [
        ("a1", "fish", "小魚", 100),
        ("a2", "fish", "小魚", 50),
        ("a3", "berry", "莓莓", 120),
        ("a4", "nightbot", "Nightbot", 9999),
        ("a5", "kiwi", "Kiwi", 10),
    ] {
        sqlx::query(
            "INSERT INTO activity_events (id, twitch_message_id, kind, user_id, user_login, user_name, bits, occurred_at) \
             VALUES (?, ?, 'cheer', ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(format!("m-{id}"))
        .bind(format!("u-{login}"))
        .bind(login)
        .bind(name)
        .bind(bits)
        .bind(at(if id == "a5" { 45 } else { 1 }))
        .execute(&pool)
        .await
        .unwrap();
    }
    for (i, login) in ["fish", "fish", "berry", "nightbot", "nightbot", "nightbot"]
        .iter()
        .enumerate()
    {
        sqlx::query("INSERT INTO chat_messages (id, twitch_message_id, user_id, payload, sent_at) VALUES (?, ?, ?, ?, ?)")
            .bind(format!("c{i}"))
            .bind(format!("t{i}"))
            .bind(format!("u-{login}"))
            .bind(serde_json::json!({ "userLogin": login, "userName": login.to_uppercase() }).to_string())
            .bind(at(1))
            .execute(&pool)
            .await
            .unwrap();
    }
    let app = host_app(config);
    let fetch = || async {
        let res = app
            .clone()
            .oneshot(
                get_req("/api/admin/leaderboard", "127.0.0.1:47810")
                    .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(res.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        move |board: &str, period: &str| {
            body["boards"]
                .as_array()
                .unwrap()
                .iter()
                .find(|b| b["board"] == board && b["period"] == period)
                .unwrap()["entries"]
                .clone()
        }
    };
    let board = fetch().await;
    assert_eq!(
        board("bits", "all"),
        serde_json::json!([
            { "name": "小魚", "value": 150 },
            { "name": "莓莓", "value": 120 },
            { "name": "Kiwi", "value": 10 }
        ]),
        "the bot's bits are left out"
    );
    assert_eq!(
        board("chat", "month"),
        serde_json::json!([{ "name": "FISH", "value": 2 }, { "name": "BERRY", "value": 1 }])
    );
    assert_eq!(
        board("bits", "stream"),
        serde_json::json!([]),
        "this launch began after them, with no stream yet"
    );
    assert_eq!(board("gifts", "all"), serde_json::json!([]));

    // The latest stream ended half an hour ago; only Kiwi's cheer was during it.
    sqlx::query(
        "INSERT INTO stream_sessions (id, twitch_stream_id, started_at, ended_at) VALUES ('s1', 't1', ?, ?)",
    )
    .bind(at(60))
    .bind(at(30))
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        fetch().await("bits", "stream"),
        serde_json::json!([{ "name": "Kiwi", "value": 10 }]),
        "what came after the latest stream ended is not counted for it"
    );
}

#[tokio::test]
async fn the_leaderboard_leaves_the_signed_in_broadcaster_out_of_every_board() {
    let tmp = tempfile::tempdir().unwrap();
    settings::update(tmp.path(), |s| s.twitch_client_id = "abc".into()).unwrap();
    let pool = db::memory_migrated().await;
    // A minute from now, so this launch's 本場 counts them too.
    let at = time::micros(Timestamp::now() + SignedDuration::from_mins(1));
    // The broadcaster (user 42) chatted, cheered and checked in under an older login than the one signed in now.
    for (user, login) in [("42", "oldname"), ("7", "fish")] {
        sqlx::query(
            "INSERT INTO activity_events (id, twitch_message_id, kind, user_id, user_login, user_name, bits, count, \
             occurred_at) VALUES ('b-' || ?1, 'b-' || ?1, 'cheer', ?3, ?1, ?1, 5, NULL, ?2), \
             ('g-' || ?1, 'g-' || ?1, 'gift', ?3, ?1, ?1, NULL, 5, ?2)",
        )
        .bind(login)
        .bind(&at)
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO chat_messages (id, twitch_message_id, user_id, payload, sent_at) VALUES (?1, ?1, ?4, ?2, ?3)")
            .bind(login)
            .bind(serde_json::json!({ "userLogin": login, "userName": login }).to_string())
            .bind(&at)
            .bind(user)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO checkin_viewers (id, twitch_user_id, user_login, user_name, created_at, updated_at) \
             VALUES (?1, ?3, ?1, ?1, ?2, ?2)",
        )
        .bind(login)
        .bind(&at)
        .bind(user)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO checkin_records (id, viewer_id, business_day, occurred_at, trigger_kind, recorded_at) \
             VALUES (?1, ?1, '2026-12-09', ?2, 'chat', ?2)",
        )
        .bind(login)
        .bind(&at)
        .execute(&pool)
        .await
        .unwrap();
    }
    let signed_in = r#"{"client_id":"abc","access_token":"a","refresh_token":"r","user_id":"42","login":"streamer","scopes":[]}"#;
    for (token, expected) in [
        (Some(signed_in), vec!["fish"]),
        (None, vec!["fish", "oldname"]),
    ] {
        let secrets = Arc::new(MemSecrets::default());
        *secrets.0.lock().unwrap() = token.map(Into::into);
        let mut config = test_config();
        config.data_dir = tmp.path().to_path_buf();
        config.db = pool.clone();
        config.twitch_secrets = secrets;
        let req = get_req("/api/admin/leaderboard", "127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .body(Body::empty())
            .unwrap();
        let res = host_app(config).oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let boards = body["boards"].as_array().unwrap();
        assert_eq!(boards.len(), 12);
        for board in boards {
            let mut names: Vec<&str> = board["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["name"].as_str().unwrap())
                .collect();
            names.sort_unstable();
            assert_eq!(names, expected, "{} {}", board["board"], board["period"]);
        }
    }
}

#[tokio::test]
async fn credits_need_the_token() {
    let mut config = test_config();
    config.db = db::memory_migrated().await;
    let app = host_app(config);
    let req = |token: bool| {
        let mut b = get_req("/api/admin/credits", "127.0.0.1:47810");
        if token {
            b = b.header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
        }
        b.body(Body::empty()).unwrap()
    };
    let res = app.clone().oneshot(req(false)).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let res = app.oneshot(req(true)).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
    assert_eq!(&bytes[..], b"null", "before the first stream");
}

#[tokio::test]
async fn shoutout_suggestions_list_up_to_50_past_channels_after_leaving_out_the_raiders() {
    let mut config = test_config();
    config.db = db::memory_migrated().await;
    let pool = config.db.clone();
    sqlx::query(
        "INSERT INTO stream_sessions (id, twitch_stream_id, started_at, ended_at) VALUES          ('s1', 't1', '2026-11-30T09:00:00.000000Z', '2026-11-30T12:00:00.000000Z'),          ('s2', 't2', '2026-12-01T09:00:00.000000Z', NULL)",
    )
    .execute(&pool)
    .await
    .unwrap();
    // Cat raided this stream; its shoutout in s1 is the latest of 53, so 50 of the other 52 fill the list.
    sqlx::query(
        "INSERT INTO activity_events (id, twitch_message_id, kind, user_id, user_login, user_name, viewers, gifted,          session_id, occurred_at) VALUES ('a1', 'm1', 'raid', 'cat', 'cat', 'Cat', 2, 0, 's2',          '2026-12-01T10:00:00.000000Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    for i in 0..=52 {
        let channel = if i == 52 {
            "cat".to_string()
        } else {
            format!("c{i:02}")
        };
        sqlx::query(
            "INSERT INTO clip_shoutouts (id, session, at, channel_id, channel_login, channel_name)              VALUES (?, 's1', '2026-11-30T10:00:00.000Z', ?, ?, ?)",
        )
        .bind(format!("01{i:02}"))
        .bind(&channel)
        .bind(&channel)
        .bind(&channel)
        .execute(&pool)
        .await
        .unwrap();
    }
    let app = host_app(config);
    let req = get_req("/api/admin/shoutouts/suggestions", "127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap();
    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        body["raiders"],
        serde_json::json!([{ "login": "cat", "name": "Cat", "viewers": 2 }])
    );
    let past: Vec<&str> = body["past"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["login"].as_str().unwrap())
        .collect();
    let expected: Vec<String> = (2..=51).rev().map(|i| format!("c{i:02}")).collect();
    assert_eq!(past, expected, "latest first, without Cat, cut at 50");
}

#[tokio::test]
async fn shoutout_suggestions_put_this_streams_raiders_not_shouted_out_first() {
    let mut config = test_config();
    config.db = db::memory_migrated().await;
    let pool = config.db.clone();
    // s2 is the latest stream. Owl raided it twice and was shouted out in it; Cat raided it and was shouted out
    // only in s1, so Cat is a raider, not a past channel; Dog was shouted out in s1 only.
    for sql in [
        "INSERT INTO stream_sessions (id, twitch_stream_id, started_at, ended_at) VALUES \
         ('s1', 't1', '2026-11-30T09:00:00.000000Z', '2026-11-30T12:00:00.000000Z'), \
         ('s2', 't2', '2026-12-01T09:00:00.000000Z', NULL)",
        "INSERT INTO activity_events (id, twitch_message_id, kind, user_id, user_login, user_name, viewers, gifted,          session_id, occurred_at) VALUES          ('a1', 'm1', 'raid', '1', 'owl', '貓頭鷹', 5, 0, 's2', '2026-12-01T10:00:00.000000Z'),          ('a2', 'm2', 'raid', '2', 'cat', '貓', 7, 0, 's2', '2026-12-01T10:05:00.000000Z'),          ('a3', 'm3', 'raid', '1', 'owl', '貓頭鷹', 3, 0, 's2', '2026-12-01T10:10:00.000000Z'),          ('a4', 'm4', 'raid', '3', 'dog', 'Dog', 9, 0, 's1', '2026-11-30T10:00:00.000000Z')",
        "INSERT INTO clip_shoutouts (id, session, at, channel_id, channel_login, channel_name) VALUES          ('01a', 's1', '2026-11-30T10:01:00.000Z', '3', 'dog', 'Dog'),          ('01b', 's1', '2026-11-30T10:02:00.000Z', '2', 'cat', '貓'),          ('01c', 's2', '2026-12-01T10:11:00.000Z', '1', 'owl', '貓頭鷹')",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    let app = host_app(config);
    let req = |token: bool| {
        let mut b = get_req("/api/admin/shoutouts/suggestions", "127.0.0.1:47810");
        if token {
            b = b.header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
        }
        b.body(Body::empty()).unwrap()
    };
    let res = app.clone().oneshot(req(false)).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let res = app.oneshot(req(true)).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(res.into_body(), 4096).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        serde_json::json!({
            "raiders": [{ "login": "cat", "name": "貓", "viewers": 7 }],
            "past": [
                { "login": "owl", "name": "貓頭鷹", "count": 1, "lastAt": "2026-12-01T10:11:00.000Z" },
                { "login": "dog", "name": "Dog", "count": 1, "lastAt": "2026-11-30T10:01:00.000Z" },
            ],
        })
    );
}
