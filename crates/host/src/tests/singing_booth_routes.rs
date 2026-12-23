use super::*;
use axum::{
    Json,
    http::Method,
    routing::{get, post},
};
use std::sync::Mutex;

/// The fake booth's calls: (path, body).
type Seen = Arc<Mutex<Vec<(String, serde_json::Value)>>>;

/// A booth with 晴天 ready, 天后 downloaded but not prepared, and a download of another video queued.
async fn fake_booth(seen: Seen) -> String {
    let record = |path: &'static str| {
        let seen = seen.clone();
        post(move |Json(body): Json<serde_json::Value>| async move {
            seen.lock().unwrap().push((path.into(), body));
            Json(serde_json::json!({ "id": "new000song", "job": "j9" }))
        })
    };
    let app = Router::new()
        .route(
            "/api/songs",
            get(|| async {
                Json(serde_json::json!([
                    { "id": "sunny00001", "title": "晴天 (Live)", "source_url": "https://www.youtube.com/watch?v=sunny000001",
                      "steps": { "import": true, "separate": true } },
                    { "id": "queen00001", "title": "天后", "artist": "陳勢安", "steps": { "import": true, "separate": false } },
                    { "id": "other00001", "title": "YouTube 影片（排隊下載）", "dl_state": "queued",
                      "source_url": "https://www.youtube.com/watch?v=other000001", "steps": {} }
                ]))
            }),
        )
        .route(
            "/api/status",
            get(|| async { Json(serde_json::json!({ "version": "2", "jobs": [] })) }),
        )
        .route("/api/youtube", record("/api/youtube"))
        .route("/api/songs/queen00001/process", record("/process"))
        .route("/api/remote/open", record("/api/remote/open"))
        .route("/api/open-app", record("/api/open-app"))
        .route(
            "/api/youtube/resolve",
            post(|Json(body): Json<serde_json::Value>| async move {
                let items: Vec<_> = body["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|line| {
                        let title = match line.as_str().unwrap() {
                            "周杰倫 晴天" => "周杰倫 Jay Chou【晴天】MV",
                            "陳勢安 天后" => "天后 cover",
                            _ => return serde_json::json!({ "input": line, "error": "找不到符合的影片" }),
                        };
                        serde_json::json!({ "input": line, "url": "https://www.youtube.com/watch?v=sunny000001",
                                            "title": title, "channel": "某頻道" })
                    })
                    .collect();
                Json(serde_json::json!({ "items": items }))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    addr.to_string()
}

/// `call` with a body as it is, which need not be JSON.
async fn call_raw(app: &Router, uri: &str, body: &str) -> (StatusCode, serde_json::Value) {
    let req = get_req(uri, "127.0.0.1:47810")
        .method(Method::POST)
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let req = get_req(uri, "127.0.0.1:47810")
        .method(method)
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn the_queue_shows_each_accompaniment_and_prepares_and_opens_songs_in_the_booth() {
    let tmp = db_tempdir();
    let mut config = test_config();
    config.db = db::open(tmp.path()).await.unwrap();
    let pool = config.db.clone();
    keep_alive(&mut config, tmp);
    let app = host_app(config);
    let seen: Seen = Arc::default();
    let booth = fake_booth(seen.clone()).await;

    // Not on this machine: refused, and the address stays.
    for bad in [
        "192.168.1.2:8765",
        "example.com:80",
        "127.0.0.1",
        "127.0.0.1:+8765",
    ] {
        let (status, body) = call(
            &app,
            Method::PUT,
            "/api/admin/singing-booth",
            Some(serde_json::json!({ "address": bad })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(body["code"], "singing_booth.invalid_address");
    }
    let (status, saved) = call(
        &app,
        Method::PUT,
        "/api/admin/singing-booth",
        Some(serde_json::json!({ "address": format!(" {booth} ") })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["address"], booth.as_str());

    let mut ids = vec![];
    for (title, artist, link) in [
        ("晴天", "周杰倫", "https://youtu.be/sunny000001"),
        ("天后", "陳勢安", ""),
        (
            "告白氣球",
            "周杰倫",
            "https://www.youtube.com/watch?v=balloon0001",
        ),
        ("小幸運", "田馥甄", ""),
    ] {
        let (status, song) = call(
            &app,
            Method::POST,
            "/api/admin/song-list/songs",
            Some(serde_json::json!({ "title": title, "artist": artist, "youtube_url": link })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{song}");
        let (status, _) = call(
            &app,
            Method::POST,
            "/api/admin/song-requests",
            Some(serde_json::json!({ "song_id": song["id"] })),
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let (_, board) = call(&app, Method::GET, "/api/admin/song-requests", None).await;
    for r in board["queued"].as_array().unwrap() {
        ids.push(r["id"].as_str().unwrap().to_owned());
    }
    // Nothing being sung yet.
    let (status, body) = call(&app, Method::POST, "/api/admin/singing-booth/open", None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "singing_booth.nothing_singing");
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/api/admin/song-requests/{}/start", ids[0]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (_, overview) = call(&app, Method::GET, "/api/admin/singing-booth", None).await;
    assert_eq!(
        overview,
        serde_json::json!({ "address": booth, "connected": true, "requests": [
            { "id": ids[0], "state": "ready" },
            { "id": ids[1], "state": "failed" },
            { "id": ids[2], "state": "missing" },
            { "id": ids[3], "state": "no_link" },
        ] })
    );

    let (status, body) = call(
        &app,
        Method::POST,
        "/api/admin/singing-booth/prepare",
        Some(serde_json::json!({ "ids": ids })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, serde_json::json!({ "refused": [] }));
    let (status, _) = call(&app, Method::POST, "/api/admin/singing-booth/open", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, Method::POST, "/api/admin/singing-booth/window", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/admin/singing-booth/prepare",
        Some(serde_json::json!({ "ids": vec!["x"; 21] })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Only what needed it, in queue order: the failed one prepared again, the missing one from its link; ready and
    // unlinked ones not.
    assert_eq!(
        *seen.lock().unwrap(),
        [
            ("/process".to_owned(), serde_json::json!({})),
            (
                "/api/youtube".to_owned(),
                serde_json::json!({ "url": "https://www.youtube.com/watch?v=balloon0001" })
            ),
            (
                "/api/remote/open".to_owned(),
                serde_json::json!({ "id": "sunny00001", "key": 0 })
            ),
            ("/api/open-app".to_owned(), serde_json::json!({})),
        ]
    );
    seen.lock().unwrap().clear();

    // The song being sung, asked for by its request or by an empty body, opens at the KEY kept on it.
    let open = |id: &str, song: &serde_json::Value| serde_json::json!({ "request_id": id, "song_id": song });
    let (_, board) = call(&app, Method::GET, "/api/admin/song-requests", None).await;
    let sunny = board["singing"]["song_id"].clone();
    let (queen, lucky) = (
        board["queued"][0]["song_id"].clone(),
        board["queued"][2]["song_id"].clone(),
    );
    let (status, _) = call(
        &app,
        Method::PUT,
        &format!("/api/admin/song-requests/{}/key", ids[0]),
        Some(serde_json::json!({ "key_shift": 3 })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let path = "/api/admin/singing-booth/open";
    let (status, _) = call(&app, Method::POST, path, Some(open(&ids[0], &sunny))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, Method::POST, path, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let at_3 = (
        "/api/remote/open".to_owned(),
        serde_json::json!({ "id": "sunny00001", "key": 3 }),
    );
    assert_eq!(*seen.lock().unwrap(), [at_3.clone(), at_3]);
    seen.lock().unwrap().clear();

    // Refused, and nothing is opened or prepared (`seen` keeps only the calls that change the booth; reading its
    // library is fine): bodies that are not a request,
    for body in [
        "{",
        "null",
        "{}",
        "[]",
        r#"{"request_id":"x"}"#,
        r#"{"request_id":1,"song_id":null}"#,
        r#"{"request_id":"x","song_id":5}"#,
    ] {
        let (status, res) = call_raw(&app, path, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(res["code"], "singing_booth.invalid", "{body}");
    }
    // one whose accompaniment is not ready,
    let (status, res) = call(&app, Method::POST, path, Some(open(&ids[1], &queen))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(res["code"], "singing_booth.not_ready");
    // one drawn again since the page showed it,
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/admin/song-list/songs",
        Some(serde_json::json!({ "title": "倒數", "artist": "鄧紫棋", "youtube_url": "" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    sqlx::query("UPDATE songs_requests SET random = 1 WHERE id = ?")
        .bind(&ids[3])
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = call(
        &app,
        Method::POST,
        &format!("/api/admin/song-requests/{}/redraw", ids[3]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // and ones no longer queued or singing: sung (天后 started next), removed, or never there.
    let (_, now) = call(&app, Method::GET, "/api/admin/song-requests", None).await;
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/admin/song-requests/finish",
        Some(serde_json::json!({ "id": now["singing"]["id"] })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(
        &app,
        Method::DELETE,
        &format!("/api/admin/song-requests/{}", ids[2]),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for (id, song) in [
        (ids[3].as_str(), &lucky),
        (ids[0].as_str(), &sunny),
        (ids[2].as_str(), &board["queued"][1]["song_id"]),
        ("missing", &serde_json::Value::Null),
    ] {
        let (status, res) = call(&app, Method::POST, path, Some(open(id, song))).await;
        assert_eq!(status, StatusCode::CONFLICT, "{id}");
        assert_eq!(res["code"], "singing_booth.request_gone", "{id}");
    }
    assert!(seen.lock().unwrap().is_empty());

    // A queued request opens at its own KEY, and the queue stays as it was.
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/admin/song-requests",
        Some(serde_json::json!({ "song_id": sunny })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, before) = call(&app, Method::GET, "/api/admin/song-requests", None).await;
    let again = before["queued"].as_array().unwrap().last().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_ne!(again, ids[0]);
    let (status, _) = call(&app, Method::POST, path, Some(open(&again, &sunny))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, after) = call(&app, Method::GET, "/api/admin/song-requests", None).await;
    assert_eq!(after["singing"], before["singing"]);
    assert_eq!(after["queued"], before["queued"]);
    assert_eq!(
        *seen.lock().unwrap(),
        [(
            "/api/remote/open".to_owned(),
            serde_json::json!({ "id": "sunny00001", "key": 0 })
        )]
    );
}

#[tokio::test]
async fn a_booth_that_is_not_running_is_shown_not_connected() {
    let app = app();
    let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = free.local_addr().unwrap().to_string();
    drop(free);
    let (status, _) = call(
        &app,
        Method::PUT,
        "/api/admin/singing-booth",
        Some(serde_json::json!({ "address": addr })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, overview) = call(&app, Method::GET, "/api/admin/singing-booth", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overview["connected"], false);
    assert_eq!(overview["requests"], serde_json::json!([]));
    for path in ["prepare", "open", "window"] {
        let body = (path == "prepare").then(|| serde_json::json!({ "ids": [] }));
        let (status, body) = call(
            &app,
            Method::POST,
            &format!("/api/admin/singing-booth/{path}"),
            body,
        )
        .await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}");
        assert_eq!(body["code"], "singing_booth.unreachable");
    }
}

#[tokio::test]
async fn links_are_found_through_the_booth_and_marked_sure_only_when_title_and_artist_match() {
    let app = app();
    let seen: Seen = Arc::default();
    let booth = fake_booth(seen).await;
    let (status, _) = call(
        &app,
        Method::PUT,
        "/api/admin/singing-booth",
        Some(serde_json::json!({ "address": booth })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        &app,
        Method::POST,
        "/api/admin/singing-booth/find-links",
        Some(serde_json::json!({ "songs": [
            { "id": "a", "title": "晴天", "artist": "周杰倫" },
            { "id": "b", "title": "天后", "artist": "陳勢安" },
            { "id": "c", "title": "新歌練習中", "artist": "" },
        ] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let video = |title: &str| serde_json::json!({ "url": "https://www.youtube.com/watch?v=sunny000001", "title": title, "channel": "某頻道" });
    assert_eq!(
        body,
        serde_json::json!({ "found": [
            { "id": "a", "video": video("周杰倫 Jay Chou【晴天】MV"), "sure": true },
            // 陳勢安 is in neither the title nor the channel.
            { "id": "b", "video": video("天后 cover"), "sure": false },
            { "id": "c", "video": null, "sure": false },
        ] })
    );
    for bad in [
        serde_json::json!({ "songs": [] }),
        serde_json::json!({ "songs": vec![serde_json::json!({ "id": "a", "title": "x" }); 6] }),
        serde_json::json!({ "songs": [{ "id": "a", "title": " " }] }),
        serde_json::json!({ "songs": [{ "id": "a", "title": "x".repeat(101) }] }),
    ] {
        let (status, body) = call(
            &app,
            Method::POST,
            "/api/admin/singing-booth/find-links",
            Some(bad),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "singing_booth.invalid");
    }
}

#[tokio::test]
async fn failed_downloads_are_retried_from_their_link_and_the_booths_refusals_are_told() {
    let tmp = db_tempdir();
    let mut config = test_config();
    config.db = db::open(tmp.path()).await.unwrap();
    keep_alive(&mut config, tmp);
    let app = host_app(config);
    let seen: Seen = Arc::default();
    let record = seen.clone();
    // 晴天's download failed (refused again: already queued); 天后's was cancelled before the booth kept its link.
    let booth = Router::new()
        .route(
            "/api/songs",
            get(|| async {
                Json(serde_json::json!([
                    { "id": "sunny00001", "title": "晴天", "dl_state": "failed",
                      "source_url": "https://www.youtube.com/watch?v=sunny000001", "steps": {} },
                    { "id": "queen00001", "title": "天后", "dl_state": "cancelled", "source_url": "", "steps": {} }
                ]))
            }),
        )
        .route(
            "/api/status",
            get(|| async { Json(serde_json::json!({ "jobs": [] })) }),
        )
        .route(
            "/api/youtube",
            post(move |Json(body): Json<serde_json::Value>| async move {
                let sunny = body["url"] == "https://www.youtube.com/watch?v=sunny000001";
                record.lock().unwrap().push(("/api/youtube".into(), body));
                if sunny {
                    (
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({ "error": "這首歌已經在下載佇列裡：晴天" })),
                    )
                } else {
                    (StatusCode::OK, Json(serde_json::json!({ "id": "queen00001", "job": "j1" })))
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, booth).await.unwrap() });
    let (status, saved) = call(
        &app,
        Method::PUT,
        "/api/admin/singing-booth",
        Some(serde_json::json!({ "address": addr })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["address"], addr.as_str());

    for (title, link) in [("晴天", ""), ("天后", "https://youtu.be/queen000001")] {
        let (_, song) = call(
            &app,
            Method::POST,
            "/api/admin/song-list/songs",
            Some(serde_json::json!({ "title": title, "artist": "", "youtube_url": link })),
        )
        .await;
        call(
            &app,
            Method::POST,
            "/api/admin/song-requests",
            Some(serde_json::json!({ "song_id": song["id"] })),
        )
        .await;
    }
    let (_, board) = call(&app, Method::GET, "/api/admin/song-requests", None).await;
    let ids: Vec<String> = board["queued"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect();
    call(
        &app,
        Method::POST,
        &format!("/api/admin/song-requests/{}/start", ids[0]),
        None,
    )
    .await;

    let (status, body) = call(
        &app,
        Method::POST,
        "/api/admin/singing-booth/prepare",
        Some(serde_json::json!({ "ids": ids })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        serde_json::json!({ "refused": [{ "id": ids[0], "reason": "這首歌已經在下載佇列裡：晴天" }] })
    );
    // The booth's own link first; the song list's when the booth kept none.
    assert_eq!(
        *seen.lock().unwrap(),
        [
            (
                "/api/youtube".to_owned(),
                serde_json::json!({ "url": "https://www.youtube.com/watch?v=sunny000001" })
            ),
            (
                "/api/youtube".to_owned(),
                serde_json::json!({ "url": "https://youtu.be/queen000001" })
            ),
        ]
    );
    // 晴天 is being sung but its accompaniment is not ready.
    let (status, body) = call(&app, Method::POST, "/api/admin/singing-booth/open", None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], "singing_booth.not_ready");
}
