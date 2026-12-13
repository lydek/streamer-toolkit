use super::*;
use axum::http::header;
use toolkit_core::presentation::Presenter;

/// An earlier stream `old` and the latest `s1` (ended at 12:00, or live), each with something to thank for.
// One tuple per stored event reads more plainly than a struct made only for this seed.
#[allow(clippy::type_complexity)]
async fn seed(pool: &SqlitePool, live: bool) {
    sqlx::query(
        "INSERT INTO stream_sessions (id, twitch_stream_id, started_at, ended_at) VALUES \
         ('old', 't0', '2026-11-20T10:00:00.000000Z', '2026-11-20T12:00:00.000000Z'), \
         ('s1', 't1', '2026-11-21T10:00:00.000000Z', ?)",
    )
    .bind((!live).then_some("2026-11-21T12:00:00.000000Z"))
    .execute(pool)
    .await
    .unwrap();
    // (kind, name, bits, viewers, gifted, session)
    let events: [(&str, Option<&str>, Option<u32>, Option<u32>, bool, &str); 12] = [
        ("raid", Some("nightowl_tw"), None, Some(12), false, "s1"),
        ("subscribe", Some("阿凱"), None, None, false, "s1"),
        ("resubscribe", Some("莓莓"), None, None, false, "s1"),
        ("gift", Some("橘子"), None, None, false, "s1"),
        ("subscribe", Some("收到禮物"), None, None, true, "s1"),
        ("gift", None, None, None, false, "s1"),
        ("cheer", Some("莓莓"), Some(100), None, false, "s1"),
        ("cheer", Some("阿凱"), Some(1000), None, false, "s1"),
        ("cheer", Some("阿凱"), Some(100), None, false, "s1"),
        ("cheer", None, Some(50), None, false, "s1"),
        ("follow", Some("<b>新朋友</b>"), None, None, false, "s1"),
        ("follow", Some("上一場"), None, None, false, "old"),
    ];
    for (i, (kind, name, bits, viewers, gifted, session)) in events.into_iter().enumerate() {
        let day = if session == "old" { 20 } else { 21 };
        sqlx::query(
            "INSERT INTO activity_events (id, twitch_message_id, kind, user_name, bits, viewers, gifted, session_id, \
             occurred_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(i.to_string())
        .bind(format!("m{i}"))
        .bind(kind)
        .bind(name)
        .bind(bits)
        .bind(viewers)
        .bind(gifted)
        .bind(session)
        .bind(format!("2026-11-{day}T10:{i:02}:00.000000Z"))
        .execute(pool)
        .await
        .unwrap();
    }
    for (i, (name, at)) in [
        ("小魚", "2026-11-21T10:30:00.000000Z"),
        ("橘子", "2026-11-21T10:31:00.000000Z"),
        ("小魚", "2026-11-21T10:32:00.000000Z"),
        ("上一場", "2026-11-20T10:30:00.000000Z"),
        ("下播後", "2026-11-21T13:00:00.000000Z"),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query(
            "INSERT INTO redemption_records (id, twitch_redemption_id, user_id, user_login, user_name, reward_id, \
             reward_title, reward_cost, user_input, status, redeemed_at, updated_at) \
             VALUES (?, ?, '1', 'x', ?, 'w', '喝水', 100, '', 'unfulfilled', ?, ?)",
        )
        .bind(i.to_string())
        .bind(format!("r{i}"))
        .bind(name)
        .bind(at)
        .bind(at)
        .execute(pool)
        .await
        .unwrap();
    }
    // (viewer, by_hand, state, at)
    for (i, (viewer, by_hand, state, at)) in [
        ("小魚", false, "sung", "2026-11-21T10:40:00.000000Z"),
        ("實況主點的", true, "sung", "2026-11-21T10:41:00.000000Z"),
        ("取消的", false, "removed", "2026-11-21T10:42:00.000000Z"),
        ("下播後", false, "queued", "2026-11-21T13:00:00.000000Z"),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query(
            "INSERT INTO songs_requests (id, title, viewer_id, viewer_name, by_hand, state, position, requested_at) \
             VALUES (?, 'song', ?, ?, ?, ?, ?, ?)",
        )
        .bind(i.to_string())
        .bind(format!("v{i}"))
        .bind(viewer)
        .bind(by_hand)
        .bind(state)
        .bind(i as i64)
        .bind(at)
        .execute(pool)
        .await
        .unwrap();
    }
    // (user_id, login, name, messages, at hour)
    let chatters = [
        ("1", "fish", "小魚", 4, 10),
        ("2", "kai", "阿凱", 3, 10),
        ("3", "nightbot", "Nightbot", 9, 10),
        ("4", "mei", "莓莓", 2, 11),
        ("5", "orange", "橘子", 1, 11),
        ("6", "late", "下播後", 9, 13),
    ];
    let mut id = 0;
    for (user, login, name, messages, hour) in chatters {
        for m in 0..messages {
            id += 1;
            sqlx::query(
                "INSERT INTO chat_messages (id, twitch_message_id, user_id, payload, sent_at) VALUES (?, ?, ?, ?, ?)",
            )
            .bind(id.to_string())
            .bind(format!("c{id}"))
            .bind(user)
            .bind(format!(r#"{{"userLogin":"{login}","userName":"{name}"}}"#))
            .bind(format!("2026-11-21T{hour}:{m:02}:00.000000Z"))
            .execute(pool)
            .await
            .unwrap();
        }
    }
}

fn names(list: &[CreditName]) -> Vec<(&str, Option<u64>)> {
    list.iter().map(|c| (c.name.as_str(), c.value)).collect()
}

#[tokio::test]
async fn the_latest_stream_lists_each_kind_from_its_own_module() {
    let pool = crate::db::memory_migrated().await;
    assert_eq!(
        credits(&pool, None, None).await.unwrap(),
        None,
        "no stream yet"
    );
    seed(&pool, false).await;
    let c = credits(&pool, None, None).await.unwrap().unwrap();
    assert_eq!(
        (c.started_at.as_str(), c.ended_at.as_deref()),
        ("2026-11-21T10:00:00.000Z", Some("2026-11-21T12:00:00.000Z"))
    );
    assert_eq!(names(&c.raids), [("nightowl_tw", Some(12))]);
    assert_eq!(
        names(&c.subs),
        [("阿凱", None), ("莓莓", None), ("橘子", None)],
        "gifters, not the viewers they gifted to; no anonymous gifter"
    );
    assert_eq!(names(&c.bits), [("莓莓", Some(100)), ("阿凱", Some(1100))]);
    assert_eq!(
        names(&c.follows),
        [("<b>新朋友</b>", None)],
        "names stay raw text"
    );
    assert_eq!(names(&c.redemptions), [("小魚", None), ("橘子", None)]);
    assert_eq!(
        names(&c.songs),
        [("小魚", None)],
        "no streamer's pick, no removed request"
    );
    assert_eq!(
        names(&c.chatters),
        [("小魚", Some(4)), ("阿凱", Some(3)), ("莓莓", Some(2))],
        "chat bots left out"
    );
    // nightowl_tw, 阿凱, 莓莓, 橘子, <b>新朋友</b>, 小魚
    assert_eq!(c.total, 6);
}

#[tokio::test]
async fn the_broadcaster_is_not_thanked_for_chatting() {
    let pool = crate::db::memory_migrated().await;
    seed(&pool, false).await;
    let c = credits(&pool, Some("1"), None).await.unwrap().unwrap();
    assert_eq!(
        names(&c.chatters),
        [("阿凱", Some(3)), ("莓莓", Some(2)), ("橘子", Some(1))],
        "the most active, after the streamer's own user ID is left out"
    );
    let c = credits(&pool, Some("1"), Some("2")).await.unwrap().unwrap();
    assert_eq!(
        names(&c.chatters),
        [("莓莓", Some(2)), ("橘子", Some(1))],
        "the bot account is not thanked either"
    );
}

#[tokio::test]
async fn test_accounts_are_thanked_for_nothing() {
    let pool = crate::db::memory_migrated().await;
    seed(&pool, false).await;
    sqlx::query("UPDATE activity_events SET user_id = '2' WHERE user_name = '阿凱'")
        .execute(&pool)
        .await
        .unwrap();
    // Redemptions and 小魚's chat are user '1', 阿凱 is '2', and the song request is by user 'v0'.
    for id in ["1", "2", "v0"] {
        sqlx::query(
            "INSERT INTO viewers (twitch_user_id, login, display_name, is_test, first_seen_at, last_seen_at) \
             VALUES (?, 'x', 'x', 1, '2026-11-01T00:00:00.000000Z', '2026-11-01T00:00:00.000000Z')",
        )
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    }
    let c = credits(&pool, None, None).await.unwrap().unwrap();
    assert_eq!(names(&c.subs), [("莓莓", None), ("橘子", None)]);
    assert_eq!(names(&c.bits), [("莓莓", Some(100))]);
    assert_eq!(names(&c.redemptions), []);
    assert_eq!(names(&c.songs), []);
    assert_eq!(names(&c.chatters), [("莓莓", Some(2)), ("橘子", Some(1))]);
}

#[tokio::test]
async fn a_live_stream_counts_until_now() {
    let pool = crate::db::memory_migrated().await;
    seed(&pool, true).await;
    let c = credits(&pool, None, None).await.unwrap().unwrap();
    assert_eq!(c.ended_at, None);
    assert_eq!(names(&c.redemptions).last(), Some(&("下播後", None)));
    assert_eq!(names(&c.songs).last(), Some(&("下播後", None)));
    assert_eq!(names(&c.chatters)[0], ("下播後", Some(9)));
}

#[tokio::test]
async fn playing_sends_the_list_to_the_overlay_once_and_needs_a_stream() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    let tmp = tempfile::tempdir().unwrap();
    let pool = crate::db::memory_migrated().await;
    let bus = Arc::new(EventBus::default());
    let app = routes(CreditsState {
        pool: pool.clone(),
        presenter: Presenter::start(std::time::Duration::ZERO, |_| true),
        bus: bus.clone(),
        data_dir: tmp.path().to_path_buf(),
        broadcaster: Arc::new(|| None),
        bot: Default::default(),
    });
    let play = |body: &str| {
        Request::post("/api/admin/credits/play")
            .header("content-type", "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let (_, mut rx) = bus.subscribe();

    let res = app
        .clone()
        .oneshot(play(r#"{"mode":"end"}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT, "no stream yet");
    let res = app
        .clone()
        .oneshot(play(r#"{"mode":"credits"}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert!(rx.try_recv().is_err(), "nothing played");

    seed(&pool, false).await;
    let res = app
        .clone()
        .oneshot(play(r#"{"mode":"rolling"}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let played: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap(),
    )
    .unwrap();
    let event: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(
        played, event["payload"]["credits"],
        "answers with the list it played"
    );
    assert_eq!(event["type"], "credits.play");
    assert_eq!(event["payload"]["mode"], "rolling");
    assert_eq!(
        event["payload"]["credits"]["raids"][0]["name"],
        "nightowl_tw"
    );
    assert_eq!(
        event["payload"]["background"],
        serde_json::Value::Null,
        "no backgrounds: a plain color"
    );
    let typed: CreditsPlayEvent = serde_json::from_value(event.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(typed).unwrap(),
        event,
        "the schema type matches the bus"
    );
    let (snapshot, _) = bus.subscribe();
    assert!(!snapshot.contains("credits.play"), "never replayed");
}

#[tokio::test]
async fn backgrounds_are_pictures_under_the_limit_and_each_play_picks_one() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let pool = crate::db::memory_migrated().await;
    seed(&pool, false).await;
    let bus = Arc::new(EventBus::default());
    let state = CreditsState {
        pool,
        presenter: Presenter::start(std::time::Duration::ZERO, |_| true),
        bus: bus.clone(),
        data_dir: dir.clone(),
        broadcaster: Arc::new(|| None),
        bot: Default::default(),
    };
    let app = routes(state.clone()).merge(file_routes(dir.clone()));
    let send = |method: &str, uri: &str, body: Vec<u8>| {
        Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/octet-stream")
            .body(Body::from(body))
            .unwrap()
    };
    let json = |res: Response| async move {
        let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()
    };
    let png = b"\x89PNG\r\n\x1a\n...".to_vec();

    for (uri, body, status, code) in [
        (
            "/api/admin/credits/backgrounds?name=a.svg",
            b"<svg>".to_vec(),
            StatusCode::BAD_REQUEST,
            "credits.unsupported_image",
        ),
        (
            "/api/admin/credits/backgrounds?name=a.jpg",
            png.clone(),
            StatusCode::BAD_REQUEST,
            "credits.unsupported_image",
        ),
        (
            "/api/admin/credits/backgrounds",
            png.clone(),
            StatusCode::BAD_REQUEST,
            "credits.unsupported_image",
        ),
        (
            "/api/admin/credits/backgrounds?name=a.png",
            [png.clone(), vec![0; backgrounds::MAX_BYTES]].concat(),
            StatusCode::PAYLOAD_TOO_LARGE,
            "credits.image_too_large",
        ),
    ] {
        let res = app.clone().oneshot(send("POST", uri, body)).await.unwrap();
        assert_eq!(res.status(), status, "{uri}");
        assert_eq!(json(res).await["code"], code, "{uri}");
    }
    assert!(!dir.join("credits").exists(), "nothing stored");

    let res = app
        .clone()
        .oneshot(send(
            "POST",
            "/api/admin/credits/backgrounds?name=Photo.PNG",
            png.clone(),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let stored = json(res).await;
    let name = stored["name"].as_str().unwrap().to_owned();
    assert!(name.ends_with(".png"));
    assert_eq!(stored["url"], format!("/media/credits/{name}"));
    let res = app
        .clone()
        .oneshot(send("GET", "/api/admin/credits/backgrounds", vec![]))
        .await
        .unwrap();
    assert_eq!(json(res).await, serde_json::json!([stored]));

    // The overlay reads it as an image, never sniffed; nothing else in the folder is served.
    let res = app
        .clone()
        .oneshot(send("GET", &format!("/media/credits/{name}"), vec![]))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(res.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    std::fs::write(dir.join("credits").join("notes.txt"), "x").unwrap();
    for uri in [
        "/media/credits/notes.txt",
        "/media/credits/..%2Fsettings.json",
    ] {
        let res = app.clone().oneshot(send("GET", uri, vec![])).await.unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND, "{uri}");
    }

    let (_, mut rx) = bus.subscribe();
    state.play(CreditsMode::End).await.unwrap();
    let event: serde_json::Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
    assert_eq!(event["payload"]["background"], stored["url"]);

    let delete = |name: &str| {
        send(
            "DELETE",
            &format!("/api/admin/credits/backgrounds/{name}"),
            vec![],
        )
    };
    let res = app.clone().oneshot(delete("notes.txt")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let res = app.clone().oneshot(delete(&name)).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = app.clone().oneshot(delete(&name)).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(backgrounds::list(&dir), []);
}
