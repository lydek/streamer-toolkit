//! Song requests through the service and the routes, on a real (in-memory) SQLite database.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use axum::{
    body::Body,
    http::{Method, Request as HttpRequest, StatusCode, header},
};
use toolkit_core::{
    commands::CommandTable,
    events::{ChatMessage, Source},
    modules::{self, Modules},
};
use tower::ServiceExt;

use super::{Songs, db, requests::*, start};
use crate::application::{
    SongInput,
    requests::{COMMANDS, RequestError},
};

struct Fixture {
    songs: Arc<Songs>,
    requests: Arc<Requests>,
    said: Arc<Mutex<Vec<String>>>,
    changes: Arc<AtomicUsize>,
    modules: Arc<Modules>,
    pool: sqlx::SqlitePool,
    dir: PathBuf,
    _tmp: tempfile::TempDir,
}

async fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let pool = db::tests::pool().await;
    let modules = Arc::new(Modules::load(dir.clone()));
    let said: Arc<Mutex<Vec<String>>> = Arc::default();
    let changes: Arc<AtomicUsize> = Arc::default();
    let (to, count) = (said.clone(), changes.clone());
    let requests = start_requests(
        pool.clone(),
        modules.clone(),
        Arc::new(CommandTable::load(dir.clone(), COMMANDS.to_vec())),
        dir.clone(),
        Arc::new(move |text| to.lock().unwrap().push(text)),
        Arc::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
        }),
    );
    // One viewer asks for many songs in these tests; the limit has a test of its own.
    toolkit_core::settings::update(&dir, |s| s.songs.rules.per_viewer = 20).unwrap();
    Fixture {
        songs: start(pool.clone()),
        requests,
        said,
        changes,
        modules,
        pool,
        dir,
        _tmp: tmp,
    }
}

impl Fixture {
    async fn category(&self, name: &str, requestable: bool) -> String {
        self.songs
            .save_category(None, name, requestable)
            .await
            .unwrap()
            .id
    }

    async fn song(&self, title: &str, artist: &str, category: Option<&str>) -> String {
        let input = SongInput {
            title: title.into(),
            artist: artist.into(),
            category_id: category.map(Into::into),
            youtube_url: String::new(),
        };
        self.songs.save_song(None, input).await.unwrap().id
    }

    fn chat(&self, text: &str, source: Source) {
        self.chat_as(("7", "fish", "小魚"), text, source);
    }

    /// Chat from the viewer `(user ID, login, display name)`.
    fn chat_as(&self, (id, login, name): (&str, &str, &str), text: &str, source: Source) {
        let m = ChatMessage {
            id: uuid::Uuid::now_v7().to_string(),
            broadcaster_id: "42".into(),
            user_id: id.into(),
            user_login: login.into(),
            user_name: name.into(),
            color: None,
            text: text.into(),
            fragments: vec![],
            badges: vec![],
            highlighted: false,
            bits: 0,
            reply: None,
            twitch_badges: vec![],
            shared_from: None,
            sent_at: "2026-11-28T10:00:00Z".into(),
        };
        self.requests.receive_chat(&m, source);
    }

    /// Waits for the chat requests sent so far to be answered.
    async fn replies(&self, expected: usize) -> Vec<String> {
        for _ in 0..200 {
            if self.said.lock().unwrap().len() >= expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // Long enough for one more to show up if it should not.
        tokio::time::sleep(Duration::from_millis(20)).await;
        self.said.lock().unwrap().clone()
    }

    async fn board(&self) -> (Option<String>, Vec<String>, Vec<String>) {
        let b = self.requests.board().await.unwrap();
        (
            b.singing.map(|r| r.title),
            b.queued.into_iter().map(|r| r.title).collect(),
            b.sung.into_iter().map(|r| r.title).collect(),
        )
    }

    async fn queued_ids(&self) -> Vec<String> {
        let b = self.requests.board().await.unwrap();
        b.queued.into_iter().map(|r| r.id).collect()
    }
}

#[tokio::test]
async fn chat_requests_queue_what_matches_once_and_the_bot_says_why_not() {
    let f = fixture().await;
    let open = f.category("華語", true).await;
    let closed = f.category("待練勿點", false).await;
    f.song("晴天", "周杰倫", Some(&open)).await;
    f.song("Lemon", "米津玄師", None).await;
    f.song("Lemon", "別人", None).await;
    f.song("新歌", "", Some(&closed)).await;

    f.chat("!點歌 周杰倫 晴天", Source::Twitch);
    assert_eq!(f.replies(1).await.len(), 1);
    for text in [
        "!點歌 lemon",
        "!點歌 不存在 {觀眾}",
        "!點歌 新歌",
        "!點歌 晴天",
    ] {
        f.chat(text, Source::Twitch);
        let n = f.said.lock().unwrap().len();
        f.replies(n + 1).await;
    }
    // Neither simulated chat, an empty request nor the command's name inside a sentence queue anything.
    f.chat("!點歌 Lemon 米津玄師", Source::Simulation);
    f.chat("!點歌", Source::Twitch);
    f.chat("我想 !點歌 Lemon 米津玄師", Source::Twitch);
    assert_eq!(
        f.replies(6).await,
        [
            "小魚 點了「晴天」，排在第 1 首",
            "小魚 有好幾首「lemon」，請加上歌手",
            "小魚「不存在 {觀眾}」等實況主確認後再排入",
            "小魚「新歌」現在不開放點",
            "小魚「晴天」已經在待唱了",
        ]
    );
    assert_eq!(f.board().await, (None, vec!["晴天".into()], vec![]));
    let (songs, _) = f.songs.list().await.unwrap();
    let counts: Vec<_> = songs
        .iter()
        .map(|s| (s.title.as_str(), s.request_count))
        .collect();
    assert!(counts.contains(&("晴天", 1)));
    // Queued once, and one waits for review.
    assert_eq!(f.changes.load(Ordering::SeqCst), 2);

    // While the module is off, chat is ignored and what is queued stays.
    f.modules.set_enabled(modules::SONGS, false).unwrap();
    f.chat("!點歌 Lemon 米津玄師", Source::Twitch);
    assert_eq!(f.replies(6).await.len(), 5);
    assert_eq!(f.board().await.1, ["晴天"]);
}

#[tokio::test]
async fn a_full_queue_takes_no_more() {
    let f = fixture().await;
    for i in 0..100 {
        let id = f.song(&format!("歌 {i}"), "", None).await;
        f.requests.request_by_hand(&id, None).await.unwrap();
    }
    let last = f.song("最後", "", None).await;
    assert!(matches!(
        f.requests.request_by_hand(&last, None).await,
        Err(RequestError::QueueFull)
    ));
    f.chat("!點歌 最後", Source::Twitch);
    assert_eq!(f.replies(1).await, ["小魚 待唱已經滿了，晚點再點"]);
}

#[tokio::test]
async fn requests_move_only_as_the_state_table_allows_and_survive_a_restart() {
    let f = fixture().await;
    let closed = f.category("待練勿點", false).await;
    let a = f.song("A", "", Some(&closed)).await;
    let b = f.song("B", "", None).await;
    let c = f.song("C", "", None).await;
    // By hand, closed categories do not matter; nothing is posted.
    f.requests
        .request_by_hand(&a, Some(" 橘子 ".into()))
        .await
        .unwrap();
    f.requests.request_by_hand(&b, None).await.unwrap();
    f.requests.request_by_hand(&c, None).await.unwrap();
    assert!(matches!(
        f.requests.request_by_hand(&b, None).await,
        Err(RequestError::AlreadyQueued)
    ));
    assert!(matches!(
        f.requests.request_by_hand(&b, Some("名".repeat(26))).await,
        Err(RequestError::Invalid)
    ));
    assert!(f.said.lock().unwrap().is_empty());
    let board = f.requests.board().await.unwrap();
    assert_eq!(board.queued[0].viewer_name.as_deref(), Some("橘子"));

    let ids = f.queued_ids().await;
    // No song being sung: 唱完了 has nothing to finish; any queued one may start.
    assert!(matches!(
        f.requests.finish().await,
        Err(RequestError::NotAllowed)
    ));
    f.requests.start(&ids[1]).await.unwrap();
    assert!(matches!(
        f.requests.start(&ids[0]).await,
        Err(RequestError::NotAllowed)
    ));
    assert_eq!(
        f.board().await,
        (Some("B".into()), vec!["A".into(), "C".into()], vec![])
    );

    // 唱完了: B is sung (and its last sung time set), the first queued one starts.
    f.requests.finish().await.unwrap();
    assert_eq!(
        f.board().await,
        (Some("A".into()), vec!["C".into()], vec!["B".into()])
    );
    let (songs, _) = f.songs.list().await.unwrap();
    assert!(
        songs
            .iter()
            .find(|s| s.id == b)
            .unwrap()
            .last_sung_at
            .is_some()
    );
    assert!(
        songs
            .iter()
            .find(|s| s.id == a)
            .unwrap()
            .last_sung_at
            .is_none()
    );

    // Removed is final; sung ones are no longer active.
    f.requests.remove(&ids[2]).await.unwrap();
    assert!(matches!(
        f.requests.remove(&ids[2]).await,
        Err(RequestError::NotFound)
    ));
    assert!(matches!(
        f.requests.start(&ids[1]).await,
        Err(RequestError::NotFound)
    ));
    f.requests.finish().await.unwrap();
    assert_eq!(
        f.board().await,
        (None, vec![], vec!["A".into(), "B".into()])
    );

    // A restart reads the same queue.
    let again = start_requests(
        f.pool.clone(),
        f.modules.clone(),
        Arc::new(CommandTable::load(f.dir.clone(), COMMANDS.to_vec())),
        f.dir.clone(),
        Arc::new(|_| {}),
        Arc::new(|| {}),
    );
    let titles: Vec<_> = again
        .board()
        .await
        .unwrap()
        .sung
        .into_iter()
        .map(|r| r.title)
        .collect();
    assert_eq!(titles, ["A", "B"]);
}

#[tokio::test]
async fn the_queue_is_reordered_only_with_every_queued_request_once() {
    let f = fixture().await;
    for title in ["A", "B", "C"] {
        let id = f.song(title, "", None).await;
        f.requests.request_by_hand(&id, None).await.unwrap();
    }
    let ids = f.queued_ids().await;
    f.requests
        .reorder(&[ids[2].clone(), ids[0].clone(), ids[1].clone()])
        .await
        .unwrap();
    assert_eq!(f.board().await.1, ["C", "A", "B"]);
    for wrong in [
        vec![ids[0].clone(), ids[1].clone()],
        vec![ids[0].clone(), ids[0].clone(), ids[1].clone()],
        vec![ids[0].clone(), ids[1].clone(), "x".into()],
    ] {
        assert!(matches!(
            f.requests.reorder(&wrong).await,
            Err(RequestError::Invalid)
        ));
    }
    // Removing one keeps the others' order; a new one goes last.
    f.requests.remove(&ids[0]).await.unwrap();
    let d = f.song("D", "", None).await;
    f.requests.request_by_hand(&d, None).await.unwrap();
    assert_eq!(f.board().await.1, ["C", "B", "D"]);
}

#[tokio::test]
async fn the_page_reads_and_changes_the_queue_through_the_routes() {
    let f = fixture().await;
    let song = f.song("晴天", "周杰倫", None).await;
    let app = request_routes(f.requests.clone());
    let call = |method: Method, uri: &str, body: Option<serde_json::Value>| {
        let b = HttpRequest::builder().method(method).uri(uri);
        match body {
            Some(json) => b
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json.to_string())),
            None => b.body(Body::empty()),
        }
        .unwrap()
    };
    let res = app
        .clone()
        .oneshot(call(
            Method::POST,
            "/api/admin/song-requests",
            Some(serde_json::json!({ "song_id": song, "viewer": "橘子" })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = app
        .clone()
        .oneshot(call(
            Method::POST,
            "/api/admin/song-requests",
            Some(serde_json::json!({ "song_id": song })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    let res = app
        .clone()
        .oneshot(call(Method::GET, "/api/admin/song-requests", None))
        .await
        .unwrap();
    let body = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap();
    let board: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(board["queued"][0]["title"], "晴天");
    assert_eq!(board["queued"][0]["viewer"], "橘子");
    assert_eq!(board["singing"], serde_json::Value::Null);
    let id = board["queued"][0]["id"].as_str().unwrap().to_owned();
    for (method, uri, status) in [
        (
            Method::POST,
            "/api/admin/song-requests/finish".to_owned(),
            StatusCode::CONFLICT,
        ),
        (
            Method::POST,
            format!("/api/admin/song-requests/{id}/start"),
            StatusCode::NO_CONTENT,
        ),
        (
            Method::POST,
            "/api/admin/song-requests/finish".to_owned(),
            StatusCode::NO_CONTENT,
        ),
        (
            Method::DELETE,
            format!("/api/admin/song-requests/{id}"),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let res = app.clone().oneshot(call(method, &uri, None)).await.unwrap();
        assert_eq!(res.status(), status, "{uri}");
    }
    let res = app
        .clone()
        .oneshot(call(
            Method::PUT,
            "/api/admin/song-requests/order",
            Some(serde_json::json!({ "ids": ["x"] })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

impl Fixture {
    /// The reviews: their words, suggested title and score.
    async fn reviews(&self) -> Vec<(String, Option<String>, u8)> {
        let b = self.requests.board().await.unwrap();
        b.reviews
            .into_iter()
            .map(|(r, s)| (r.words, s.map(|s| s.title), r.score))
            .collect()
    }

    async fn review_ids(&self) -> Vec<String> {
        let b = self.requests.board().await.unwrap();
        b.reviews.into_iter().map(|(r, _)| r.id).collect()
    }
}

#[tokio::test]
async fn sure_fuzzy_matches_queue_and_unsure_ones_wait_for_review() {
    let f = fixture().await;
    let closed = f.category("待練勿點", false).await;
    f.song("Lemon", "米津玄師", None).await;
    f.song("告白氣球", "周杰倫", None).await;
    f.song("新歌", "", Some(&closed)).await;

    f.chat("!點歌 米津玄師 れもん", Source::Twitch);
    f.replies(1).await;
    f.chat("!點歌 告白汽球", Source::Twitch);
    f.replies(2).await;
    f.chat("!點歌 那首很紅的抖音歌", Source::Twitch);
    f.replies(3).await;
    // A closed song is never suggested, even when close.
    f.chat("!點歌 新哥", Source::Twitch);
    assert_eq!(
        f.replies(4).await,
        [
            "小魚 點了「Lemon」，排在第 1 首",
            "小魚「告白汽球」等實況主確認後再排入",
            "小魚「那首很紅的抖音歌」等實況主確認後再排入",
            "小魚「新哥」等實況主確認後再排入",
        ]
    );
    assert_eq!(f.board().await.1, ["Lemon"]);
    let reviews = f.reviews().await;
    assert_eq!(reviews[0].0, "告白汽球");
    assert_eq!(reviews[0].1.as_deref(), Some("告白氣球"));
    assert!((50..100).contains(&reviews[0].2), "{}", reviews[0].2);
    assert_eq!(
        reviews[1..],
        [
            ("那首很紅的抖音歌".to_owned(), None, 0),
            ("新哥".to_owned(), None, 0)
        ]
    );

    // Fuzzy matching off: nothing but an exact title queues.
    toolkit_core::settings::update(&f.dir, |s| s.songs.rules.fuzzy = false).unwrap();
    f.chat("!點歌 告白氣球 周杰倫", Source::Twitch);
    f.replies(5).await;
    f.chat("!點歌 れもん", Source::Twitch);
    let said = f.replies(6).await;
    assert_eq!(said[4], "小魚 點了「告白氣球」，排在第 2 首");
    assert_eq!(said[5], "小魚「れもん」等實況主確認後再排入");
    assert_eq!(f.reviews().await[3], ("れもん".to_owned(), None, 0));
}

#[tokio::test]
async fn each_review_action_updates_the_queue_and_the_list() {
    let f = fixture().await;
    let closed = f.category("待練勿點", false).await;
    f.song("告白氣球", "周杰倫", None).await;
    f.song("新歌", "", Some(&closed)).await;
    for words in ["告白汽球", "抖音歌", "新哥", "不要的"] {
        let n = f.said.lock().unwrap().len();
        f.chat(&format!("!點歌 {words}"), Source::Twitch);
        f.replies(n + 1).await;
    }
    let ids = f.review_ids().await;
    assert_eq!(ids.len(), 4);

    // 加入: the suggested song, for the viewer, counted on the song.
    f.requests
        .accept_review(&ids[0], "告白氣球", "周杰倫")
        .await
        .unwrap();
    // 加入歌單: a song not on the list joins it, uncategorised, and is queued.
    f.requests
        .accept_review(&ids[1], " 抖音神曲 ", "某人")
        .await
        .unwrap();
    // 搜尋改選: another song on the list, even a closed one (the streamer decided).
    f.requests.accept_review(&ids[2], "新歌", "").await.unwrap();
    // 略過: nothing is queued.
    f.requests.skip_review(&ids[3]).await.unwrap();

    let board = f.requests.board().await.unwrap();
    assert!(board.reviews.is_empty());
    let queued: Vec<_> = board
        .queued
        .iter()
        .map(|r| (r.title.as_str(), r.viewer_name.as_deref(), r.by_hand))
        .collect();
    assert_eq!(
        queued,
        [
            ("告白氣球", Some("小魚"), false),
            ("抖音神曲", Some("小魚"), false),
            ("新歌", Some("小魚"), false),
        ]
    );
    let (songs, _) = f.songs.list().await.unwrap();
    let added = songs.iter().find(|s| s.title == "抖音神曲").unwrap();
    assert_eq!(
        (
            added.artist.as_str(),
            &added.category_id,
            added.request_count
        ),
        ("某人", &None, 1)
    );
    assert_eq!(
        songs
            .iter()
            .find(|s| s.title == "告白氣球")
            .unwrap()
            .request_count,
        1
    );

    // A review handled already, a bad title or a song already queued change nothing.
    assert!(matches!(
        f.requests.skip_review(&ids[3]).await,
        Err(RequestError::NotFound)
    ));
    assert!(matches!(
        f.requests
            .accept_review(&ids[0], "告白氣球", "周杰倫")
            .await,
        Err(RequestError::NotFound)
    ));
    f.chat("!點歌 告白汽球", Source::Twitch);
    f.replies(5).await;
    let id = f.review_ids().await.remove(0);
    assert!(matches!(
        f.requests.accept_review(&id, "  ", "").await,
        Err(RequestError::Invalid)
    ));
    assert!(matches!(
        f.requests.accept_review(&id, "告白氣球", "周杰倫").await,
        Err(RequestError::AlreadyQueued)
    ));
    assert_eq!(f.review_ids().await, [id]);
}

#[tokio::test]
async fn reviews_stop_at_their_limit() {
    let f = fixture().await;
    for i in 0..50 {
        let id = i.to_string();
        f.chat_as(
            (&id, "someone", "某人"),
            &format!("!點歌 沒有這首 {i}"),
            Source::Twitch,
        );
        f.replies(i + 1).await;
    }
    f.chat("!點歌 再一首", Source::Twitch);
    assert_eq!(f.replies(51).await[50], "小魚 歌單裡找不到「再一首」");
    assert_eq!(f.review_ids().await.len(), 50);
}

#[tokio::test]
async fn the_page_handles_reviews_through_the_routes() {
    let f = fixture().await;
    f.song("告白氣球", "周杰倫", None).await;
    f.chat("!點歌 告白汽球", Source::Twitch);
    f.replies(1).await;
    f.chat("!點歌 抖音歌", Source::Twitch);
    f.replies(2).await;
    let app = request_routes(f.requests.clone());
    let res = app
        .clone()
        .oneshot(
            HttpRequest::get("/api/admin/song-requests")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap();
    let board: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let first = &board["reviews"][0];
    assert_eq!(first["words"], "告白汽球");
    assert_eq!(first["viewer"], "小魚");
    assert_eq!(first["song"]["title"], "告白氣球");
    assert_eq!(first["song"]["artist"], "周杰倫");
    assert_eq!(board["reviews"][1]["song"], serde_json::Value::Null);
    assert_eq!(board["reviews"][1]["score"], 0);
    let (a, b) = (
        first["id"].as_str().unwrap().to_owned(),
        board["reviews"][1]["id"].as_str().unwrap().to_owned(),
    );
    let accept = |id: &str, body: serde_json::Value| {
        HttpRequest::post(format!("/api/admin/song-requests/reviews/{id}/accept"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let res = app
        .clone()
        .oneshot(accept(&a, serde_json::json!({ "title": "x".repeat(101) })))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let res = app
        .clone()
        .oneshot(accept(
            &a,
            serde_json::json!({ "title": "告白氣球", "artist": "周杰倫" }),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let skip = || {
        HttpRequest::delete(format!("/api/admin/song-requests/reviews/{b}"))
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(
        app.clone().oneshot(skip()).await.unwrap().status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.clone().oneshot(skip()).await.unwrap().status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(f.board().await.1, ["告白氣球"]);
}

#[tokio::test]
async fn the_rules_refuse_requests_from_chat_and_say_why() {
    let f = fixture().await;
    toolkit_core::settings::update(&f.dir, |s| {
        s.songs.rules.per_viewer = 2;
        s.songs.rules.same_song_days = 3;
        s.songs.rules.blocked = vec!["Troll".into(), "小黑".into()];
    })
    .unwrap();
    let a = f.song("A", "", None).await;
    f.song("B", "", None).await;
    f.song("C", "", None).await;
    f.song("D", "", None).await;
    // A was sung yesterday.
    f.requests.request_by_hand(&a, None).await.unwrap();
    let id = f.queued_ids().await.remove(0);
    f.requests.start(&id).await.unwrap();
    f.requests.finish().await.unwrap();
    sqlx::query("UPDATE songs_songs SET last_sung_at = ? WHERE id = ?")
        .bind(db::time(
            toolkit_core::time::Timestamp::now()
                - toolkit_core::time::SignedDuration::from_hours(25),
        ))
        .bind(&a)
        .execute(&f.pool)
        .await
        .unwrap();

    let fish = ("7", "fish", "小魚");
    for (who, text) in [
        (("8", "troll", "路人"), "!點歌 B"),
        (("9", "someone", "小黑"), "!點歌 B"),
        (fish, "!點歌 A"),
        (fish, "!點歌 B"),
        (fish, "!點歌 抖音歌"),
        // Queued and waiting for review count: two already.
        (fish, "!點歌 C"),
    ] {
        let n = f.said.lock().unwrap().len();
        f.chat_as(who, text, Source::Twitch);
        f.replies(n + 1).await;
    }
    assert_eq!(
        *f.said.lock().unwrap(),
        [
            "路人 現在不能點歌",
            "小黑 現在不能點歌",
            "小魚「A」最近唱過，2 天後才能再點",
            "小魚 點了「B」，排在第 1 首",
            "小魚「抖音歌」等實況主確認後再排入",
            "小魚 你點的歌還沒唱完，唱完再點",
        ]
    );
    assert_eq!(f.board().await.1, ["B"]);

    // The streamer's own requests follow no rule.
    f.requests.request_by_hand(&a, None).await.unwrap();
    // A rule changed applies from now on; what is queued stays.
    toolkit_core::settings::update(&f.dir, |s| s.songs.rules.per_viewer = 3).unwrap();
    f.chat_as(fish, "!點歌 C", Source::Twitch);
    f.replies(7).await;
    toolkit_core::settings::update(&f.dir, |s| s.songs.rules.per_viewer = 1).unwrap();
    f.chat_as(fish, "!點歌 D", Source::Twitch);
    let said = f.replies(8).await;
    assert_eq!(said[6], "小魚 點了「C」，排在第 3 首");
    assert_eq!(said[7], "小魚 你點的歌還沒唱完，唱完再點");
    assert_eq!(f.board().await.1, ["B", "A", "C"]);
}

#[tokio::test]
async fn the_rules_page_reads_and_saves_rules_and_replies_within_their_limits() {
    let f = fixture().await;
    let app = request_routes(f.requests.clone());
    let put = |body: serde_json::Value| {
        HttpRequest::put("/api/admin/song-rules")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let res = app
        .clone()
        .oneshot(
            HttpRequest::get("/api/admin/song-rules")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap();
    let mut saved: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(saved["rules"]["fuzzy"], true);
    assert_eq!(saved["replies"]["blocked"], "{觀眾} 現在不能點歌");

    saved["rules"]["per_viewer"] = 3.into();
    saved["rules"]["blocked"] = serde_json::json!([" @Troll ", "troll", "小黑"]);
    saved["replies"]["queued"] = "".into();
    let res = app.clone().oneshot(put(saved.clone())).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap();
    let back: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        back["rules"]["blocked"],
        serde_json::json!(["Troll", "小黑"])
    );
    let stored = toolkit_core::settings::load(&f.dir).songs;
    assert_eq!(stored.rules.per_viewer, 3);
    assert_eq!(stored.replies.queued, "", "an empty reply posts nothing");

    for (field, bad) in [
        ("per_viewer", serde_json::json!(0)),
        ("per_viewer", serde_json::json!(21)),
        ("same_song_days", serde_json::json!(366)),
        ("blocked", serde_json::json!(["x".repeat(26)])),
        ("blocked", serde_json::json!(["@"])),
    ] {
        let mut body = saved.clone();
        body["rules"][field] = bad;
        let res = app.clone().oneshot(put(body)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{field}");
    }
    let mut body = saved.clone();
    body["replies"]["full"] = "字".repeat(501).into();
    let res = app.clone().oneshot(put(body)).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let res = app
        .clone()
        .oneshot(put(serde_json::json!({ "rules": 1 })))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        toolkit_core::settings::load(&f.dir).songs.rules.per_viewer,
        3
    );
}

#[tokio::test]
async fn an_empty_reply_posts_nothing_and_the_request_is_still_queued() {
    let f = fixture().await;
    f.song("A", "", None).await;
    toolkit_core::settings::update(&f.dir, |s| s.songs.replies.queued = String::new()).unwrap();
    f.chat("!點歌 A", Source::Twitch);
    assert!(f.replies(1).await.is_empty());
    assert_eq!(f.board().await.1, ["A"]);
}
