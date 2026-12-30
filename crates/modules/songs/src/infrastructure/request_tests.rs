//! Song requests through the service and the routes, on a real (in-memory) SQLite database.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    body::Body,
    http::{Method, Request as HttpRequest, StatusCode, header},
};
use toolkit_core::{
    commands::{Allowed, CommandTable},
    events::{ChannelPointsRedemption, ChatMessage, RedemptionChange, RedemptionStatus, Source},
    modules::{self, Modules},
    time::Timestamp,
};
use tower::ServiceExt;

use super::{Songs, db, requests::*, start};
use crate::application::{
    SongInput,
    requests::{
        COMMAND_KEY, COMMANDS, Hint, Queue, RANDOM_KEY, RequestError, Settle, Settled, Shown,
        WRITE_RETRY_DELAYS,
    },
};

/// What was sent to Twitch: (redemption ID, reward ID, fulfil).
type SentLog = Arc<Mutex<Vec<(String, String, bool)>>>;
/// What Twitch answers next, in order; `Done` once they run out.
type Answers = Arc<Mutex<std::collections::VecDeque<Settled>>>;

/// Holds each answer to Twitch until the test lets it through, once installed.
type Gate = Arc<Mutex<Option<Arc<tokio::sync::Semaphore>>>>;

/// A settle port that logs each call to `sent` and answers from `answers`.
fn settle_to(sent: SentLog, answers: Answers) -> Settle {
    let (tries, _) = tokio::sync::watch::channel(0);
    gated(sent, answers, tries, Gate::default())
}

/// [`settle_to`] that also counts each try in `tries` and, while `gate` holds a semaphore, answers only once it
/// gives a permit.
fn gated(
    sent: SentLog,
    answers: Answers,
    tries: tokio::sync::watch::Sender<usize>,
    gate: Gate,
) -> Settle {
    Arc::new(move |id, reward, fulfil| {
        sent.lock().unwrap().push((id, reward, fulfil));
        tries.send_modify(|n| *n += 1);
        let answer = answers.lock().unwrap().pop_front().unwrap_or(Settled::Done);
        let gate = gate.lock().unwrap().clone();
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.acquire().await.unwrap().forget();
            }
            answer
        })
    })
}

struct Fixture {
    songs: Arc<Songs>,
    requests: Arc<Requests>,
    said: Arc<Mutex<Vec<String>>>,
    sent: SentLog,
    answers: Answers,
    /// Calls to Twitch so far.
    tries: tokio::sync::watch::Receiver<usize>,
    gate: Gate,
    /// The settle port given to `requests`; each retrying settlement holds a clone until it ends.
    settle: Settle,
    /// What each change told the Host, in order.
    queues: Arc<Mutex<Vec<Queue>>>,
    /// Hints shown, in order.
    hints: Arc<Mutex<Vec<Hint>>>,
    /// Viewers' requests that entered the queue.
    requested: Arc<std::sync::atomic::AtomicUsize>,
    modules: Arc<Modules>,
    commands: Arc<CommandTable>,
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
    let queues: Arc<Mutex<Vec<Queue>>> = Arc::default();
    let (to, told) = (said.clone(), queues.clone());
    let hints: Arc<Mutex<Vec<Hint>>> = Arc::default();
    let hinted = hints.clone();
    let requested: Arc<std::sync::atomic::AtomicUsize> = Arc::default();
    let entered = requested.clone();
    let (sent, answers): (SentLog, Answers) = (Arc::default(), Arc::default());
    let (count, tries) = tokio::sync::watch::channel(0);
    let gate = Gate::default();
    let settle = gated(sent.clone(), answers.clone(), count, gate.clone());
    let songs = start(pool.clone());
    let commands = Arc::new(CommandTable::load(dir.clone(), COMMANDS.to_vec()));
    let requests = start_requests(
        &songs,
        modules.clone(),
        commands.clone(),
        dir.clone(),
        Arc::new(move |text| to.lock().unwrap().push(text)),
        Arc::new(move |queue: Option<Queue>| {
            told.lock().unwrap().push(queue.expect("the queue is read"))
        }),
        settle.clone(),
        Arc::new(move |hint| hinted.lock().unwrap().push(hint)),
        Arc::new(move || {
            entered.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }),
    );
    // One viewer asks for many songs in these tests; the limit has a test of its own.
    toolkit_core::settings::update(&dir, |s| s.songs.rules.per_viewer = 20).unwrap();
    Fixture {
        songs,
        requests,
        said,
        sent,
        answers,
        tries,
        gate,
        settle,
        queues,
        hints,
        requested,
        modules,
        commands,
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

    /// 唱完了 on the song being sung, if any.
    async fn finish(&self) -> Result<(), RequestError> {
        let board = self.requests.board().await.unwrap();
        let id = board.singing.map(|r| r.id).unwrap_or_default();
        self.requests.finish(&id).await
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
    assert_eq!(f.queues.lock().unwrap().len(), 2);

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
    // The @ of an account does not count toward its length, and alone it names nobody.
    let d = f.song("D", "", None).await;
    let e = f.song("E", "", None).await;
    let longest = "f".repeat(25);
    for (song, typed) in [(&d, format!("@{longest}")), (&e, " @ ".into())] {
        f.requests.request_by_hand(song, Some(typed)).await.unwrap();
    }
    let added = f.requests.board().await.unwrap().queued.split_off(3);
    assert_eq!(added[0].viewer_name.as_deref(), Some(longest.as_str()));
    assert_eq!(added[1].viewer_name, None);
    for r in added {
        f.requests.remove(&r.id).await.unwrap();
    }

    let ids = f.queued_ids().await;
    // No song being sung: 唱完了 has nothing to finish; any queued one may start.
    assert!(matches!(f.finish().await, Err(RequestError::NotAllowed)));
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
    f.finish().await.unwrap();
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
    f.finish().await.unwrap();
    assert_eq!(
        f.board().await,
        (None, vec![], vec!["A".into(), "B".into()])
    );

    // A restart reads the same queue.
    let again = start_requests(
        &start(f.pool.clone()),
        f.modules.clone(),
        Arc::new(CommandTable::load(f.dir.clone(), COMMANDS.to_vec())),
        f.dir.clone(),
        Arc::new(|_| {}),
        Arc::new(|_| {}),
        settle_to(Arc::default(), Arc::default()),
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
    let finish = serde_json::json!({ "id": id });
    for (method, uri, body, status) in [
        (
            Method::POST,
            "/api/admin/song-requests/finish".to_owned(),
            Some(finish.clone()),
            StatusCode::CONFLICT,
        ),
        (
            Method::POST,
            format!("/api/admin/song-requests/{id}/start"),
            None,
            StatusCode::NO_CONTENT,
        ),
        (
            Method::POST,
            "/api/admin/song-requests/finish".to_owned(),
            Some(finish.clone()),
            StatusCode::NO_CONTENT,
        ),
        (
            Method::DELETE,
            format!("/api/admin/song-requests/{id}"),
            None,
            StatusCode::NOT_FOUND,
        ),
    ] {
        let res = app.clone().oneshot(call(method, &uri, body)).await.unwrap();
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
async fn a_viewers_request_is_told_once_it_enters_the_queue_and_the_streamers_own_is_not() {
    use std::sync::atomic::Ordering;
    let f = fixture().await;
    f.song("小幸運", "田馥甄", None).await;
    let sunny = f.song("晴天", "周杰倫", None).await;
    let told = || f.requested.load(Ordering::SeqCst);
    f.chat("!點歌 小幸運", Source::Twitch);
    f.replies(1).await;
    assert_eq!(told(), 1);
    // Waiting for review: told once approved.
    f.chat("!點歌 沒有這首歌", Source::Twitch);
    f.replies(2).await;
    assert_eq!(told(), 1);
    let review = f.review_ids().await;
    f.requests
        .accept_review(&review[0], "沒有這首歌", "")
        .await
        .unwrap();
    assert_eq!(told(), 2);
    f.requests.request_by_hand(&sunny, None).await.unwrap();
    assert_eq!(told(), 2);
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
    assert_eq!(first["redemption_id"], serde_json::Value::Null);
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
    f.finish().await.unwrap();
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

const SONG_REWARD: &str = "song-reward";
const RANDOM_REWARD: &str = "random-reward";

impl Fixture {
    /// Sets the 點歌 and 隨機點歌 rewards.
    fn use_rewards(&self) {
        toolkit_core::settings::update(&self.dir, |s| {
            s.songs.rules.reward_id = Some(SONG_REWARD.into());
            s.songs.rules.random_reward_id = Some(RANDOM_REWARD.into());
        })
        .unwrap();
    }

    /// A new, unfulfilled redemption of `reward` by `viewer` typing `input`; whether this module took it.
    fn redeem(
        &self,
        viewer: (&str, &str, &str),
        id: &str,
        reward: &str,
        input: &str,
        source: Source,
    ) -> bool {
        self.redeem_as(viewer, id, reward, input, source, RedemptionChange::Added)
    }

    fn redeem_as(
        &self,
        (user_id, login, name): (&str, &str, &str),
        id: &str,
        reward: &str,
        input: &str,
        source: Source,
        change: RedemptionChange,
    ) -> bool {
        let r = ChannelPointsRedemption {
            id: id.into(),
            change,
            user_id: user_id.into(),
            user_login: login.into(),
            user_name: name.into(),
            reward_id: reward.into(),
            reward_title: "點歌".into(),
            reward_cost: 100,
            user_input: input.into(),
            status: RedemptionStatus::Unfulfilled,
            redeemed_at: "2026-12-05T10:00:00Z".into(),
        };
        self.requests.receive_redemption(&r, source)
    }

    /// Redemption `id` of `reward` completed (`fulfilled`) or refunded on Twitch, outside this module.
    fn settle_elsewhere(&self, id: &str, reward: &str, fulfilled: bool, source: Source) -> bool {
        let r = ChannelPointsRedemption {
            id: id.into(),
            change: RedemptionChange::Updated,
            user_id: "7".into(),
            user_login: "fish".into(),
            user_name: "小魚".into(),
            reward_id: reward.into(),
            reward_title: "點歌".into(),
            reward_cost: 100,
            user_input: String::new(),
            status: if fulfilled {
                RedemptionStatus::Fulfilled
            } else {
                RedemptionStatus::Canceled
            },
            redeemed_at: "2026-12-05T10:00:00Z".into(),
        };
        self.requests.receive_redemption(&r, source)
    }

    /// Waits until Twitch has been called `n` times.
    async fn tried(&self, n: usize) {
        tokio::time::timeout(
            Duration::from_secs(5),
            self.tries.clone().wait_for(|tries| *tries >= n),
        )
        .await
        .unwrap_or_else(|_| panic!("never {n} tries: {:?}", self.sent.lock().unwrap()))
        .unwrap();
    }

    /// Waits until no settlement is being sent or retried: every clone of the settle port they held is gone. Only
    /// `requests` and the fixture hold it then.
    async fn idle(&self) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while Arc::strong_count(&self.settle) > 2 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("settlements still under way");
    }

    /// Holds every answer from Twitch until the returned semaphore gives a permit.
    fn hold_answers(&self) -> Arc<tokio::sync::Semaphore> {
        let gate = Arc::new(tokio::sync::Semaphore::new(0));
        *self.gate.lock().unwrap() = Some(gate.clone());
        gate
    }

    /// Calls to Twitch so far, sorted (they run side by side).
    fn sent_now(&self) -> Vec<(String, String, bool)> {
        let mut sent = self.sent.lock().unwrap().clone();
        sent.sort();
        sent
    }

    async fn drop_trigger(&self, name: &str) {
        sqlx::query(sqlx::AssertSqlSafe(format!("DROP TRIGGER {name}")))
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// Waits for `expected` calls to Twitch, then gives them sorted (they run side by side).
    async fn sent(&self, expected: usize) -> Vec<(String, String, bool)> {
        for _ in 0..200 {
            if self.sent.lock().unwrap().len() >= expected {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
        let mut sent = self.sent.lock().unwrap().clone();
        sent.sort();
        sent
    }

    /// A settlement's state and error, once it is no longer pending.
    async fn settlement(&self, redemption: &str) -> (String, Option<String>) {
        for _ in 0..200 {
            let row: Option<(String, Option<String>)> = sqlx::query_as(
                "SELECT state, error FROM songs_settlements WHERE redemption_id = ?",
            )
            .bind(redemption)
            .fetch_optional(&self.pool)
            .await
            .unwrap();
            if let Some(row) = row
                && row.0 != "pending"
            {
                return row;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("{redemption} not settled");
    }
}

fn settled(id: &str, fulfil: bool) -> (String, String, bool) {
    (id.into(), SONG_REWARD.into(), fulfil)
}

#[tokio::test]
async fn channel_point_requests_queue_and_are_refunded_on_every_way_out_but_sung() {
    let f = fixture().await;
    f.use_rewards();
    toolkit_core::settings::update(&f.dir, |s| s.songs.rules.blocked = vec!["troll".into()])
        .unwrap();
    for title in ["A", "B", "C", "D"] {
        f.song(title, "", None).await;
    }
    let fish = ("7", "fish", "小魚");
    for (who, id, input) in [
        (fish, "r1", "A"),
        (fish, "r2", "B"),
        (fish, "r3", "C"),
        (fish, "r4", "抖音歌"),
        (fish, "r5", ""),
        (("8", "troll", "路人"), "r6", "D"),
        (fish, "r7", "新的歌"),
    ] {
        let n = f.said.lock().unwrap().len();
        assert!(f.redeem(who, id, SONG_REWARD, input, Source::Twitch));
        f.replies(n + 1).await;
    }
    let said = f.said.lock().unwrap().clone();
    assert_eq!(said[0], "小魚 點了「A」，排在第 1 首");
    assert_eq!(said[3], "小魚「抖音歌」等實況主確認後再排入");
    assert_eq!(said[4], "小魚 歌單裡找不到「」");
    assert_eq!(said[5], "路人 現在不能點歌");
    // Refused ones are refunded at once.
    assert_eq!(
        f.sent(2).await,
        [settled("r5", false), settled("r6", false)]
    );
    let b = f.requests.board().await.unwrap();
    let points: Vec<_> = b
        .queued
        .iter()
        .map(|r| r.redemption.as_ref().map(|x| x.id.as_str()))
        .collect();
    assert_eq!(points, [Some("r1"), Some("r2"), Some("r3")]);
    // The home page's event feed links to a review by its redemption.
    let reviews: Vec<_> = b.reviews.into_iter().map(ReviewView::from).collect();
    let reviews = serde_json::to_value(reviews).unwrap();
    assert_eq!(reviews[0]["redemption_id"], "r4");
    assert_eq!(reviews[1]["redemption_id"], "r7");

    // Twitch delivers a redemption again: nothing changes.
    assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Twitch));
    assert!(f.redeem(fish, "r5", SONG_REWARD, "", Source::Twitch));
    assert_eq!(f.replies(8).await.len(), 7);
    assert_eq!(f.board().await.1, ["A", "B", "C"]);

    // Skipping a review refunds it; accepting one keeps its redemption.
    let reviews = f.review_ids().await;
    f.requests.skip_review(&reviews[0]).await.unwrap();
    f.requests
        .accept_review(&reviews[1], "新的歌", "")
        .await
        .unwrap();
    // Removing a queued request, and the one being sung, refunds them; only 唱完了 fulfils.
    let ids = f.queued_ids().await;
    f.requests.remove(&ids[1]).await.unwrap();
    f.requests.start(&ids[0]).await.unwrap();
    f.finish().await.unwrap();
    let singing = f.requests.board().await.unwrap().singing.unwrap();
    assert_eq!(singing.title, "C");
    f.requests.remove(&singing.id).await.unwrap();
    assert_eq!(
        f.sent(6).await,
        [
            settled("r1", true),
            settled("r2", false),
            settled("r3", false),
            settled("r4", false),
            settled("r5", false),
            settled("r6", false),
        ]
    );
    for id in ["r1", "r2", "r3", "r4", "r5", "r6"] {
        assert_eq!(f.settlement(id).await, ("done".into(), None), "{id}");
    }
    let b = f.requests.board().await.unwrap();
    assert_eq!(b.queued.len(), 1);
    assert_eq!(b.queued[0].title, "新的歌");
    assert_eq!(
        b.queued[0].redemption.as_ref().map(|x| x.id.as_str()),
        Some("r7")
    );
}

#[tokio::test]
async fn the_song_being_sung_tells_since_when_and_what_it_cost() {
    let f = fixture().await;
    f.use_rewards();
    f.song("A", "", None).await;
    let by_hand = f.song("B", "", None).await;
    let fish = ("7", "fish", "小魚");
    assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Twitch));
    f.replies(1).await;
    // The cost is kept through a review too.
    assert!(f.redeem(fish, "r2", SONG_REWARD, "新的歌", Source::Twitch));
    f.replies(2).await;
    let review = f.review_ids().await;
    f.requests
        .accept_review(&review[0], "新的歌", "")
        .await
        .unwrap();
    f.requests.request_by_hand(&by_hand, None).await.unwrap();

    let view = async || {
        let r = f.requests.board().await.unwrap().singing.unwrap();
        serde_json::to_value(RequestView::from(r)).unwrap()
    };
    let queued = f.requests.board().await.unwrap().queued;
    assert!(queued.iter().all(|r| r.started_at.is_none()));
    let before = Timestamp::now();
    f.requests.start(&queued[0].id).await.unwrap();
    for (title, cost) in [("A", Some(100)), ("新的歌", Some(100)), ("B", None)] {
        let r = view().await;
        assert_eq!(r["title"], title);
        assert_eq!(r["cost"], serde_json::json!(cost), "{title}");
        // 唱完了 starts the next one, which counts from then.
        let started: Timestamp = r["started_at"].as_str().unwrap().parse().unwrap();
        assert!(started >= before && started <= Timestamp::now(), "{title}");
        f.finish().await.unwrap();
    }
}

#[tokio::test]
async fn random_requests_pick_an_open_song_and_are_refunded_when_none_is_left() {
    let f = fixture().await;
    f.use_rewards();
    toolkit_core::settings::update(&f.dir, |s| s.songs.rules.same_song_days = 0).unwrap();
    let closed = f.category("待練勿點", false).await;
    f.song("練習中", "", Some(&closed)).await;
    f.song("晴天", "周杰倫", None).await;
    let fish = ("7", "fish", "小魚");

    f.chat("!隨機點歌", Source::Twitch);
    assert_eq!(f.replies(1).await, ["小魚 抽到「晴天」，排在第 1 首"]);
    let b = f.requests.board().await.unwrap();
    assert!(b.queued[0].random && b.queued[0].redemption.is_none());
    assert_eq!(f.queues.lock().unwrap().len(), 1);

    // The only open song is queued, so a random redemption finds nothing and is refunded.
    assert!(f.redeem(fish, "r1", RANDOM_REWARD, "", Source::Twitch));
    assert_eq!(f.replies(2).await[1], "小魚 現在沒有能抽的歌");
    assert_eq!(
        f.sent(1).await,
        [("r1".into(), RANDOM_REWARD.into(), false)]
    );
    assert_eq!(f.queues.lock().unwrap().len(), 1);

    // Removed, it still waits its days after a random pick.
    let id = f.queued_ids().await.remove(0);
    f.requests.remove(&id).await.unwrap();
    f.chat("!隨機點歌", Source::Twitch);
    assert_eq!(f.replies(3).await[2], "小魚 現在沒有能抽的歌");
    toolkit_core::settings::update(&f.dir, |s| s.songs.rules.random_days = 0).unwrap();
    assert!(f.redeem(fish, "r2", RANDOM_REWARD, "", Source::Twitch));
    assert_eq!(f.replies(4).await[3], "小魚 抽到「晴天」，排在第 1 首");
    let b = f.requests.board().await.unwrap();
    assert!(b.queued[0].random);
    assert_eq!(
        b.queued[0].redemption.as_ref().map(|x| x.id.as_str()),
        Some("r2")
    );
}

#[tokio::test]
async fn simulated_updated_and_other_redemptions_never_queue() {
    let f = fixture().await;
    f.use_rewards();
    f.song("A", "", None).await;
    let fish = ("7", "fish", "小魚");
    // Song rewards stay this module's to settle, even when they queue nothing.
    assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Simulation));
    assert!(f.redeem(fish, "r2", RANDOM_REWARD, "", Source::Simulation));
    assert!(f.redeem_as(
        fish,
        "r3",
        SONG_REWARD,
        "A",
        Source::Twitch,
        RedemptionChange::Updated
    ));
    assert!(!f.redeem(fish, "r4", "other-reward", "A", Source::Twitch));
    f.modules.set_enabled(modules::SONGS, false).unwrap();
    assert!(f.redeem(fish, "r5", SONG_REWARD, "A", Source::Twitch));
    assert!(f.replies(1).await.is_empty());
    assert!(f.sent(1).await.is_empty());
    assert_eq!(f.board().await.1, Vec::<String>::new());
    let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM songs_settlements")
        .fetch_one(&f.pool)
        .await
        .unwrap();
    assert_eq!(kept, 0);
}

#[tokio::test]
async fn redemptions_settled_elsewhere_let_go_of_their_requests_and_are_never_sent_again() {
    let f = fixture().await;
    f.use_rewards();
    for title in ["A", "B"] {
        f.song(title, "", None).await;
    }
    let fish = ("7", "fish", "小魚");
    assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Twitch));
    assert!(f.redeem(fish, "r2", SONG_REWARD, "zzz", Source::Twitch));
    assert!(f.redeem(fish, "r3", SONG_REWARD, "B", Source::Twitch));
    f.replies(3).await;
    let changes = f.queues.lock().unwrap().len();

    // Simulated updates change nothing.
    f.settle_elsewhere("r1", SONG_REWARD, true, Source::Simulation);
    // The reward is changed since: r1 is still found by its ID.
    toolkit_core::settings::update(&f.dir, |s| {
        s.songs.rules.reward_id = Some("new-reward".into())
    })
    .unwrap();
    assert!(!f.settle_elsewhere("r1", SONG_REWARD, true, Source::Twitch));
    assert!(!f.settle_elsewhere("r2", SONG_REWARD, false, Source::Twitch));
    f.use_rewards();
    for _ in 0..200 {
        let b = f.requests.board().await.unwrap();
        if b.queued[0].redemption.is_none() && b.reviews[0].0.redemption.is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let b = f.requests.board().await.unwrap();
    assert!(b.queued[0].redemption.is_none(), "r1 let go");
    assert!(b.reviews[0].0.redemption.is_none(), "r2 let go");
    assert!(b.queued[1].redemption.is_some(), "r3 kept");
    assert!(f.queues.lock().unwrap().len() > changes, "the page is told");
    assert_eq!(f.settlement("r1").await, ("done".into(), None));
    assert_eq!(f.settlement("r2").await, ("done".into(), None));

    // Removed, skipped or sung: nothing goes to Twitch for them. Sent again by Twitch: never queued again.
    let (a, review) = (b.queued[0].id.clone(), b.reviews[0].0.id.clone());
    f.requests.remove(&a).await.unwrap();
    f.requests.skip_review(&review).await.unwrap();
    assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Twitch));
    assert!(f.sent(1).await.is_empty());
    assert_eq!(f.board().await.1, ["B"]);

    // Fulfilled before it was seen here, or sung already: nothing new is kept.
    let ids = f.queued_ids().await;
    f.requests.start(&ids[0]).await.unwrap();
    f.finish().await.unwrap();
    assert_eq!(f.sent(1).await, [settled("r3", true)]);
    f.settle_elsewhere("r3", SONG_REWARD, true, Source::Twitch);
    f.settle_elsewhere("r8", SONG_REWARD, true, Source::Twitch);
    f.settle_elsewhere("r9", "other-reward", false, Source::Twitch);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(f.board().await.2, ["B"]);
    let kept: Vec<String> =
        sqlx::query_scalar("SELECT redemption_id FROM songs_settlements ORDER BY redemption_id")
            .fetch_all(&f.pool)
            .await
            .unwrap();
    assert_eq!(kept, ["r1", "r2", "r3"]);

    // Refunded on Twitch before the redemption itself came: its song never queues.
    f.settle_elsewhere("r10", SONG_REWARD, false, Source::Twitch);
    until_kept(&f, "r10").await;
    assert!(f.redeem(fish, "r10", SONG_REWARD, "A", Source::Twitch));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(f.queued_ids().await.is_empty());
    assert_eq!(
        f.sent(1).await,
        [settled("r3", true)],
        "nothing to give back"
    );
}

/// Waits until the outcome of redemption `id` is stored.
async fn until_kept(f: &Fixture, id: &str) {
    for _ in 0..200 {
        let kept: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM songs_settlements WHERE redemption_id = ?)",
        )
        .bind(id)
        .fetch_one(&f.pool)
        .await
        .unwrap();
        if kept {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("{id} not stored");
}

#[tokio::test]
async fn a_random_request_draws_another_song_in_its_place() {
    let f = fixture().await;
    f.use_rewards();
    let (a, b, c) = (
        f.song("A", "", None).await,
        f.song("B", "", None).await,
        f.song("C", "", None).await,
    );
    let counts = || async {
        sqlx::query_as::<_, (String, i64)>(
            "SELECT title, request_count FROM songs_songs ORDER BY title",
        )
        .fetch_all(&f.pool)
        .await
        .unwrap()
    };
    f.requests.request_by_hand(&c, None).await.unwrap();
    assert!(f.redeem(
        ("7", "fish", "小魚"),
        "r1",
        RANDOM_REWARD,
        "",
        Source::Twitch
    ));
    f.replies(1).await;
    let told = || f.requested.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        told(),
        1,
        "the viewer's random request, not the streamer's own"
    );
    let before = f.requests.board().await.unwrap().queued;
    let (hand, drawn) = (before[0].clone(), before[1].clone());
    assert!(drawn.random);
    let other = if drawn.song_id.as_deref() == Some(a.as_str()) {
        "B"
    } else {
        "A"
    };

    // Only a queued request picked at random can be drawn again.
    assert!(matches!(
        f.requests.redraw(&hand.id).await,
        Err(RequestError::NotAllowed)
    ));
    assert!(matches!(
        f.requests.redraw("missing").await,
        Err(RequestError::NotFound)
    ));

    // The only song left to draw: never the same one, nor C (queued).
    f.requests.set_key_shift(&drawn.id, 2).await.unwrap();
    f.requests.redraw(&drawn.id).await.unwrap();
    assert_eq!(told(), 1, "drawing again is the same request");
    let after = f.requests.board().await.unwrap().queued;
    assert_eq!(after[1].key_shift, 0, "the KEY was for the song drawn away");
    assert_eq!(after[1].id, drawn.id);
    assert_eq!(after[1].title, other);
    assert_eq!(after[1].position, drawn.position);
    assert_eq!(after[1].viewer_name, drawn.viewer_name);
    assert_eq!(after[1].redemption, drawn.redemption);
    // The credits find each stream's requesters by the request time.
    assert_eq!(after[1].requested_at, drawn.requested_at);
    assert!(after[1].random);
    // The song drawn away counts one request less, and is not counted as picked at random: it is drawn back.
    let mut expected = vec![
        ("A".to_owned(), 0),
        ("B".to_owned(), 0),
        ("C".to_owned(), 1),
    ];
    expected.iter_mut().find(|(t, _)| t == other).unwrap().1 = 1;
    assert_eq!(counts().await, expected);
    f.requests.redraw(&drawn.id).await.unwrap();
    assert_eq!(
        f.requests.board().await.unwrap().queued[1].title,
        drawn.title
    );

    // Nothing else to draw: the request stays as it was.
    let last = if other == "A" { &a } else { &b };
    f.requests.request_by_hand(last, None).await.unwrap();
    assert!(matches!(
        f.requests.redraw(&drawn.id).await,
        Err(RequestError::NothingToPick)
    ));
    assert_eq!(
        f.requests.board().await.unwrap().queued[1].title,
        drawn.title
    );
    let changes = f.queues.lock().unwrap().len();

    // Sung: the original redemption is completed.
    f.requests.remove(&hand.id).await.unwrap();
    f.requests.start(&drawn.id).await.unwrap();
    f.finish().await.unwrap();
    assert!(f.queues.lock().unwrap().len() > changes);
    assert_eq!(f.sent(1).await, [("r1".into(), RANDOM_REWARD.into(), true)]);
}

#[tokio::test]
async fn a_settlement_being_retried_stops_when_settled_elsewhere() {
    let f = fixture().await;
    f.use_rewards();
    let fish = ("7", "fish", "小魚");
    // Twitch stays busy for every try (6 in all), and each answer waits for the test.
    f.answers
        .lock()
        .unwrap()
        .extend((0..6).map(|_| Settled::Failed("rewards.unreachable".into())));
    let gate = f.hold_answers();
    // Nothing to pick: refunded, and Twitch is busy.
    assert!(f.redeem(fish, "r1", RANDOM_REWARD, "", Source::Twitch));
    f.tried(1).await;
    f.settle_elsewhere("r1", RANDOM_REWARD, false, Source::Twitch);
    assert_eq!(f.settlement("r1").await, ("done".into(), None));
    // The try under way answers "busy"; after it, none goes out.
    let tries = *f.tries.borrow();
    gate.add_permits(6);
    f.idle().await;
    assert_eq!(*f.tries.borrow(), tries);
    assert_eq!(f.settlement("r1").await, ("done".into(), None));
}

#[tokio::test]
async fn settlements_retry_while_twitch_is_busy_and_resume_after_a_restart() {
    let f = fixture().await;
    f.use_rewards();
    let fish = ("7", "fish", "小魚");
    f.answers
        .lock()
        .unwrap()
        .extend([Settled::Failed("rewards.unreachable".into()), Settled::Done]);
    assert!(f.redeem(fish, "r1", SONG_REWARD, "", Source::Twitch));
    assert_eq!(f.settlement("r1").await, ("done".into(), None));
    f.idle().await;
    assert_eq!(f.sent_now(), [settled("r1", false), settled("r1", false)]);

    f.answers
        .lock()
        .unwrap()
        .push_back(Settled::Refused("rewards.not_ours".into()));
    assert!(f.redeem(fish, "r2", SONG_REWARD, "", Source::Twitch));
    assert_eq!(
        f.settlement("r2").await,
        ("failed".into(), Some("rewards.not_ours".into()))
    );

    // Twitch unreachable through every retry: still pending, sent again at the next start.
    f.answers.lock().unwrap().extend(std::iter::repeat_n(
        Settled::Failed("rewards.unreachable".into()),
        6,
    ));
    assert!(f.redeem(fish, "r0", SONG_REWARD, "", Source::Twitch));
    f.tried(9).await;
    f.idle().await;
    assert_eq!(f.sent_now().len(), 9);
    let state: String =
        sqlx::query_scalar("SELECT state FROM songs_settlements WHERE redemption_id = 'r0'")
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert_eq!(state, "pending");

    // Decided by the last run but not sent: sent at startup.
    sqlx::query(
        "INSERT INTO songs_settlements (redemption_id, reward_id, fulfil, decided_at) \
         VALUES ('r3', 'song-reward', 1, '2026-12-05T10:00:00Z')",
    )
    .execute(&f.pool)
    .await
    .unwrap();
    f.requests.resume().await;
    assert_eq!(f.settlement("r3").await, ("done".into(), None));
    assert_eq!(f.settlement("r0").await, ("done".into(), None));
    f.tried(11).await;
    f.idle().await;
    let sent = f.sent_now();
    assert_eq!(sent.len(), 11);
    assert!(sent.contains(&settled("r3", true)));
    assert_eq!(sent.iter().filter(|s| s.0 == "r0").count(), 7);
}

#[tokio::test]
async fn taking_over_a_reward_repoints_the_song_rewards_and_the_ids_are_checked() {
    use toolkit_core::settings::SongRules;

    let f = fixture().await;
    f.use_rewards();
    assert_eq!(
        f.requests.repoint_reward(SONG_REWARD, "new-1"),
        (true, false, Ok(()))
    );
    assert_eq!(
        f.requests.repoint_reward(RANDOM_REWARD, "new-2"),
        (false, true, Ok(()))
    );
    assert_eq!(
        f.requests.repoint_reward("other", "new-3"),
        (false, false, Ok(()))
    );
    let rules = toolkit_core::settings::load(&f.dir).songs.rules;
    assert_eq!(rules.reward_id.as_deref(), Some("new-1"));
    assert_eq!(rules.random_reward_id.as_deref(), Some("new-2"));

    let (rules, replies) = f.requests.rules();
    let bad: [fn(&mut SongRules); 5] = [
        |r| r.reward_id = Some("a b".into()),
        |r| r.reward_id = Some(String::new()),
        |r| r.reward_id = Some("x".repeat(65)),
        |r| r.random_reward_id = r.reward_id.clone(),
        |r| r.random_days = 366,
    ];
    for change in bad {
        let mut changed = rules.clone();
        change(&mut changed);
        assert!(matches!(
            f.requests.set_rules(changed, replies.clone()),
            Err(RequestError::InvalidRules)
        ));
    }
    let mut changed = rules.clone();
    changed.random_reward_id = None;
    let (saved, _) = f.requests.set_rules(changed, replies).unwrap();
    assert_eq!(saved.random_reward_id, None);
}

#[tokio::test]
async fn a_new_redemption_that_cannot_be_stored_is_refunded_and_a_known_one_never_is() {
    let f = fixture().await;
    f.use_rewards();
    f.song("A", "", None).await;
    f.song("B", "", None).await;
    let fish = ("7", "fish", "小魚");
    assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Twitch));
    f.replies(1).await;

    // Storing the request fails: the new redemption gets its points back.
    sqlx::query(
        "CREATE TRIGGER no_requests BEFORE INSERT ON songs_requests BEGIN SELECT RAISE(ABORT, 'full disk'); END",
    )
    .execute(&f.pool)
    .await
    .unwrap();
    assert!(f.redeem(fish, "r2", SONG_REWARD, "B", Source::Twitch));
    // Once the write retries give up.
    let retries = WRITE_RETRY_DELAYS.iter().sum();
    tokio::time::sleep(retries).await;
    assert_eq!(f.settlement("r2").await, ("done".into(), None));
    assert_eq!(f.sent(1).await, [settled("r2", false)]);
    sqlx::query("DROP TRIGGER no_requests")
        .execute(&f.pool)
        .await
        .unwrap();

    // Telling whether a redemption came already fails: r1, queued, is left alone.
    sqlx::query("ALTER TABLE songs_reviews RENAME TO songs_reviews_away")
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Twitch));
    tokio::time::sleep(retries).await;
    assert_eq!(f.sent(2).await.len(), 1);
    sqlx::query("ALTER TABLE songs_reviews_away RENAME TO songs_reviews")
        .execute(&f.pool)
        .await
        .unwrap();
    // Past the next try, which finds it queued.
    assert_eq!(f.sent(2).await.len(), 1);
    let kept: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM songs_settlements WHERE redemption_id = 'r1'")
            .fetch_one(&f.pool)
            .await
            .unwrap();
    assert_eq!(kept, 0);
    assert_eq!(f.board().await.1, ["A"]);
}

#[tokio::test]
async fn the_overlay_is_told_the_song_being_sung_and_the_next_five_in_order() {
    let f = fixture().await;
    let shown = |title: &str, viewer: Option<&str>| Shown {
        title: title.into(),
        artist: String::new(),
        viewer: viewer.map(Into::into),
    };
    let last = || f.queues.lock().unwrap().last().cloned().unwrap();
    // At startup, before anything changes.
    f.requests.announce().await;
    assert_eq!(last(), Queue::default());

    let mut ids = vec![];
    for i in 1..=7 {
        let id = f.song(&format!("歌 {i}"), "", None).await;
        let viewer = (i == 1).then(|| "<b>小魚</b>".to_owned());
        f.requests.request_by_hand(&id, viewer).await.unwrap();
        ids.push(id);
    }
    assert_eq!(last().next.len(), 5);
    let queued = f.queued_ids().await;
    f.requests.start(&queued[0]).await.unwrap();
    assert_eq!(
        last(),
        Queue {
            // Viewers' words go as they are; the overlay shows them as text.
            singing: Some(shown("歌 1", Some("<b>小魚</b>"))),
            next: (2..=6).map(|i| shown(&format!("歌 {i}"), None)).collect(),
        }
    );
    let mut order = f.queued_ids().await;
    order.reverse();
    f.requests.reorder(&order).await.unwrap();
    assert_eq!(last().next[0], shown("歌 7", None));
    f.finish().await.unwrap();
    assert_eq!(last().singing, Some(shown("歌 7", None)));
    for id in f.queued_ids().await {
        f.requests.remove(&id).await.unwrap();
    }
    f.finish().await.unwrap();
    assert_eq!(last(), Queue::default());
    // Requests from chat and reviews tell it too.
    let before = f.queues.lock().unwrap().len();
    f.chat("!點歌 歌 3", Source::Twitch);
    f.replies(1).await;
    assert_eq!(f.queues.lock().unwrap().len(), before + 1);
    assert_eq!(last().next, [shown("歌 3", Some("小魚"))]);
}

/// Waits for the hints asked for so far to be checked.
async fn hints_after(f: &Fixture, expected: usize) -> Vec<(String, u32)> {
    let now = toolkit_core::time::Timestamp::now();
    for _ in 0..100 {
        if f.hints.lock().unwrap().len() >= expected {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // Long enough for one more to show up if it should not.
    tokio::time::sleep(Duration::from_millis(30)).await;
    let hints = f.hints.lock().unwrap();
    // Whole days ago, to check which time was sent; the overlay counts calendar days.
    hints
        .iter()
        .map(|h| {
            (
                h.title.clone(),
                (now.duration_since(h.sung_at).as_secs() / 86_400) as u32,
            )
        })
        .collect()
}

#[tokio::test]
async fn chat_naming_a_song_sung_before_hints_when_it_was_sung_once_a_minute() {
    let f = fixture().await;
    let lemon = f.song("Lemon", "米津玄師", None).await;
    let sunny = f.song("晴天", "周杰倫", None).await;
    f.song("小幸運", "田馥甄", None).await;
    // Lemon sung 2 days ago (still in its 3-day cooldown, so `!點歌 Lemon` is refused), 晴天 sung and queued again.
    for id in [&lemon, &sunny] {
        f.requests.request_by_hand(id, None).await.unwrap();
        f.requests.start(&f.queued_ids().await[0]).await.unwrap();
        f.finish().await.unwrap();
    }
    sqlx::query("UPDATE songs_songs SET last_sung_at = ? WHERE id = ?")
        .bind(db::time(
            toolkit_core::time::Timestamp::now() - Duration::from_secs(2 * 86_400 + 60),
        ))
        .bind(&lemon)
        .execute(&f.pool)
        .await
        .unwrap();
    f.requests.request_by_hand(&sunny, None).await.unwrap();

    f.chat("今天可以唱 lemon 嗎", Source::Twitch);
    assert_eq!(hints_after(&f, 1).await, [("Lemon".to_owned(), 2)]);
    // Not again within the minute; never for a song queued or singing, one never sung, or a request command.
    for line in [
        "lemon!!",
        "想聽晴天",
        "小幸運",
        "!點歌 Lemon",
        "!隨機點歌 lemon",
    ] {
        f.chat(line, Source::Twitch);
    }
    assert_eq!(hints_after(&f, 2).await.len(), 1);
    // Simulated chat and chat with hints off never hint.
    tokio::time::sleep(Duration::from_millis(300)).await;
    f.chat("lemon", Source::Simulation);
    toolkit_core::settings::update(&f.dir, |s| s.songs.rules.hints = false).unwrap();
    f.chat("lemon", Source::Twitch);
    assert_eq!(hints_after(&f, 2).await.len(), 1);
    // Back on, after the minute: hinted again.
    toolkit_core::settings::update(&f.dir, |s| s.songs.rules.hints = true).unwrap();
    f.chat("lemon", Source::Twitch);
    assert_eq!(hints_after(&f, 2).await.len(), 2);
    // A song sung today is 0 days ago.
    f.requests.remove(&f.queued_ids().await[0]).await.unwrap();
    f.chat("晴天", Source::Twitch);
    assert_eq!(hints_after(&f, 3).await[2], ("晴天".to_owned(), 0));
}

#[tokio::test]
async fn a_request_command_its_sender_may_not_use_never_hints() {
    let f = fixture().await;
    for (title, artist) in [("Lemon", "米津玄師"), ("晴天", "周杰倫")] {
        let id = f.song(title, artist, None).await;
        f.requests.request_by_hand(&id, None).await.unwrap();
        f.requests.start(&f.queued_ids().await[0]).await.unwrap();
        f.finish().await.unwrap();
    }
    for key in [COMMAND_KEY, RANDOM_KEY] {
        let mut entry = f.commands.get(key);
        entry.allowed = Allowed::Moderator;
        f.commands.set(key, entry, |_| {}).unwrap();
    }

    f.chat("!點歌 Lemon", Source::Twitch);
    f.chat("!隨機點歌 lemon", Source::Twitch);
    // Ordinary chat still hints, so the commands above were read and passed over.
    f.chat("想聽晴天", Source::Twitch);
    assert_eq!(hints_after(&f, 1).await, [("晴天".to_owned(), 0)]);
    assert!(f.queued_ids().await.is_empty());
}

#[tokio::test]
async fn upcoming_lists_the_song_being_sung_first_with_each_songs_link() {
    let f = fixture().await;
    let link = "https://youtu.be/dQw4w9WgXcQ";
    let linked = f
        .songs
        .save_song(
            None,
            SongInput {
                title: "晴天".into(),
                artist: "周杰倫".into(),
                category_id: None,
                youtube_url: link.into(),
            },
        )
        .await
        .unwrap()
        .id;
    let plain = f.song("小幸運", "", None).await;
    f.requests.request_by_hand(&plain, None).await.unwrap();
    f.requests.request_by_hand(&linked, None).await.unwrap();
    let queued = f.queued_ids().await;
    f.requests.start(&queued[1]).await.unwrap();
    f.requests.set_key_shift(&queued[0], -2).await.unwrap();
    f.requests.set_key_shift(&queued[1], 3).await.unwrap();
    let upcoming = f.requests.upcoming().await.unwrap();
    let seen: Vec<_> = upcoming
        .iter()
        .map(|u| (u.title.as_str(), u.youtube_url.as_deref(), u.singing))
        .collect();
    assert_eq!(seen, [("晴天", Some(link), true), ("小幸運", None, false)]);
    assert_eq!(upcoming[0].id, queued[1]);
    let keys: Vec<_> = upcoming
        .iter()
        .map(|u| (u.song_id.as_deref(), u.key_shift))
        .collect();
    assert_eq!(
        keys,
        [(Some(linked.as_str()), 3), (Some(plain.as_str()), -2)]
    );
}

#[tokio::test]
async fn a_request_keeps_its_own_key_while_queued_or_sung_and_a_refusal_changes_nothing() {
    let f = fixture().await;
    let (a, b) = (
        f.song("晴天", "", None).await,
        f.song("小幸運", "", None).await,
    );
    f.requests.request_by_hand(&a, None).await.unwrap();
    f.requests.request_by_hand(&b, None).await.unwrap();
    let ids = f.queued_ids().await;
    let keys = async || {
        let board = f.requests.board().await.unwrap();
        let mut all: Vec<_> = board
            .singing
            .into_iter()
            .chain(board.queued)
            .chain(board.sung)
            .collect();
        all.sort_by(|x, y| x.title.cmp(&y.title));
        all.into_iter()
            .map(|r| (r.title, r.key_shift))
            .collect::<Vec<_>>()
    };
    let notices = || f.queues.lock().unwrap().len();

    let before = notices();
    f.requests.set_key_shift(&ids[0], 6).await.unwrap();
    assert_eq!(notices(), before + 1, "the page is told");
    f.requests.start(&ids[0]).await.unwrap();
    f.requests.set_key_shift(&ids[0], -6).await.unwrap();
    assert_eq!(
        keys().await,
        [("小幸運".to_owned(), 0), ("晴天".to_owned(), -6)]
    );

    let before = notices();
    for wrong in [7, -7, i8::MIN, i8::MAX] {
        assert!(matches!(
            f.requests.set_key_shift(&ids[0], wrong).await,
            Err(RequestError::InvalidKey)
        ));
    }
    assert!(matches!(
        f.requests.set_key_shift("missing", 1).await,
        Err(RequestError::NotFound)
    ));
    assert_eq!(notices(), before, "a refusal tells nobody");
    // Sung, and removed: neither changes any more.
    f.finish().await.unwrap();
    f.requests.remove(&ids[1]).await.unwrap();
    let before = notices();
    for id in &ids {
        assert!(matches!(
            f.requests.set_key_shift(id, 1).await,
            Err(RequestError::Finished)
        ));
    }
    assert_eq!(notices(), before, "a refusal tells nobody");
    assert_eq!(
        keys().await,
        [("晴天".to_owned(), -6)],
        "the sung one keeps the KEY it was sung in"
    );

    // The song's next request starts in its own key.
    f.requests.request_by_hand(&a, None).await.unwrap();
    assert_eq!(f.requests.board().await.unwrap().queued[0].key_shift, 0);
}

#[tokio::test]
async fn the_page_sets_a_requests_key_through_the_route() {
    let f = fixture().await;
    let song = f.song("晴天", "", None).await;
    f.requests.request_by_hand(&song, None).await.unwrap();
    let id = f.queued_ids().await[0].clone();
    let app = request_routes(f.requests.clone());
    let put = |id: &str, body: &str| {
        HttpRequest::builder()
            .method(Method::PUT)
            .uri(format!("/api/admin/song-requests/{id}/key"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap()
    };
    let code = async |res: axum::response::Response| {
        let body = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let res = app
        .clone()
        .oneshot(put(&id, r#"{"key_shift":-3}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    for body in [
        r#"{"key_shift":7}"#,
        r#"{"key_shift":1.5}"#,
        r#"{"key_shift":"2"}"#,
        "{}",
        "null",
        "{",
    ] {
        let res = app.clone().oneshot(put(&id, body)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(code(res).await, "songs.invalid_key", "{body}");
    }
    let res = app
        .clone()
        .oneshot(put("missing", r#"{"key_shift":1}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let res = app
        .clone()
        .oneshot(
            HttpRequest::builder()
                .method(Method::GET)
                .uri("/api/admin/song-requests")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let body = axum::body::to_bytes(res.into_body(), 1 << 20)
        .await
        .unwrap();
    let board: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        board["queued"][0]["key_shift"], -3,
        "the refusals left it as it was"
    );

    f.requests.remove(&id).await.unwrap();
    let res = app
        .clone()
        .oneshot(put(&id, r#"{"key_shift":1}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    assert_eq!(code(res).await, "songs.request_finished");
}

#[tokio::test]
async fn a_second_press_of_finished_leaves_the_song_that_just_started() {
    let f = fixture().await;
    for title in ["A", "B"] {
        let id = f.song(title, "", None).await;
        f.requests.request_by_hand(&id, None).await.unwrap();
    }
    let ids = f.queued_ids().await;
    f.requests.start(&ids[0]).await.unwrap();
    f.requests.finish(&ids[0]).await.unwrap();
    assert!(matches!(
        f.requests.finish(&ids[0]).await,
        Err(RequestError::NotAllowed)
    ));
    assert_eq!(
        f.board().await,
        (Some("B".into()), vec![], vec!["A".into()])
    );
}

/// A redemption of the song reward, set to skip the queue: Twitch fulfills it on arrival.
fn fulfilled(id: &str, input: &str) -> ChannelPointsRedemption {
    ChannelPointsRedemption {
        id: id.into(),
        change: RedemptionChange::Added,
        user_id: "7".into(),
        user_login: "fish".into(),
        user_name: "小魚".into(),
        reward_id: SONG_REWARD.into(),
        reward_title: "點歌".into(),
        reward_cost: 100,
        user_input: input.into(),
        status: RedemptionStatus::Fulfilled,
        redeemed_at: "2026-12-05T10:00:00Z".into(),
    }
}

#[tokio::test]
async fn a_reward_that_skips_the_queue_still_queues_its_song_and_nothing_goes_to_twitch() {
    let f = fixture().await;
    f.use_rewards();
    f.song("A", "", None).await;
    assert!(
        f.requests
            .receive_redemption(&fulfilled("r1", "A"), Source::Twitch)
    );
    f.replies(1).await;
    assert_eq!(f.board().await.1, ["A"]);
    // Delivered again, and one that finds nothing.
    f.requests
        .receive_redemption(&fulfilled("r1", "A"), Source::Twitch);
    f.requests
        .receive_redemption(&fulfilled("r2", "zzz"), Source::Twitch);
    f.replies(2).await;
    let ids = f.queued_ids().await;
    assert_eq!(ids.len(), 1);
    f.requests.start(&ids[0]).await.unwrap();
    f.finish().await.unwrap();
    assert!(f.sent(0).await.is_empty());
}

#[tokio::test]
async fn a_refund_is_sent_even_when_neither_it_nor_the_request_can_be_stored() {
    let f = fixture().await;
    f.use_rewards();
    f.song("A", "", None).await;
    for table in ["songs_requests", "songs_settlements"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE TRIGGER no_{table} BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT, 'full disk'); END"
        )))
        .execute(&f.pool)
        .await
        .unwrap();
    }
    assert!(f.redeem(
        ("7", "fish", "小魚"),
        "r1",
        SONG_REWARD,
        "A",
        Source::Twitch
    ));
    // Nothing waits for its retries (1.4 seconds in all): the queue takes other changes meanwhile.
    let other = f.song("B", "", None).await;
    tokio::time::timeout(
        Duration::from_secs(1),
        f.requests.request_by_hand(&other, None),
    )
    .await
    .expect("the queue is not held")
    .unwrap_err();
    tokio::time::sleep(WRITE_RETRY_DELAYS.iter().sum()).await;
    assert_eq!(f.sent(1).await, [settled("r1", false)]);

    // Told again before the refund could be stored: its points are back, so its song never queues.
    let again = || {
        let fish = ("7", "fish", "小魚");
        assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Twitch));
    };
    f.drop_trigger("no_songs_requests").await;
    again();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(f.queued_ids().await.is_empty());
    f.drop_trigger("no_songs_settlements").await;
    until_kept(&f, "r1").await;
    again();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(f.queued_ids().await.is_empty());
    assert_eq!(f.sent(1).await, [settled("r1", false)]);
}

#[tokio::test]
async fn a_refund_made_on_twitch_counts_even_while_the_database_cannot_keep_it() {
    let f = fixture().await;
    f.use_rewards();
    f.song("A", "", None).await;
    sqlx::query("CREATE TRIGGER full BEFORE INSERT ON songs_settlements BEGIN SELECT RAISE(ABORT, 'full disk'); END")
        .execute(&f.pool)
        .await
        .unwrap();
    f.settle_elsewhere("r1", SONG_REWARD, false, Source::Twitch);
    tokio::time::sleep(Duration::from_millis(50)).await;
    let fish = ("7", "fish", "小魚");
    assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Twitch));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(f.queued_ids().await.is_empty());
    f.drop_trigger("full").await;
    until_kept(&f, "r1").await;
    assert!(f.sent(0).await.is_empty(), "nothing to give back");
}

#[tokio::test]
async fn a_refund_neither_stored_nor_sent_goes_out_after_the_next_sign_in() {
    let f = fixture().await;
    f.use_rewards();
    sqlx::query("CREATE TRIGGER full BEFORE INSERT ON songs_settlements BEGIN SELECT RAISE(ABORT, 'full disk'); END")
        .execute(&f.pool)
        .await
        .unwrap();
    f.answers
        .lock()
        .unwrap()
        .push_back(Settled::Waiting("twitch.sign_in_required".into()));
    assert!(f.redeem(
        ("7", "fish", "小魚"),
        "r1",
        SONG_REWARD,
        "zzz",
        Source::Twitch
    ));
    // One write that works keeps the review from taking it in.
    sqlx::query("CREATE TRIGGER full_reviews BEFORE INSERT ON songs_reviews BEGIN SELECT RAISE(ABORT, 'full disk'); END")
        .execute(&f.pool)
        .await
        .unwrap();
    tokio::time::sleep(WRITE_RETRY_DELAYS.iter().sum()).await;
    assert_eq!(
        f.sent(2).await,
        [settled("r1", false), settled("r1", false)]
    );
}

// Its song may be queued by then, so the answer of an earlier round does not count.
#[tokio::test]
async fn a_refund_is_not_sent_while_the_database_cannot_tell_whether_the_redemption_is_known() {
    let f = fixture().await;
    f.use_rewards();
    for table in ["songs_reviews", "songs_settlements"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE TRIGGER no_{table} BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT, 'full disk'); END"
        )))
        .execute(&f.pool)
        .await
        .unwrap();
    }
    f.answers
        .lock()
        .unwrap()
        .push_back(Settled::Failed("twitch.unavailable".into()));
    let fish = ("7", "fish", "小魚");
    assert!(f.redeem(fish, "r1", SONG_REWARD, "zzz", Source::Twitch));
    tokio::time::sleep(WRITE_RETRY_DELAYS.iter().sum()).await;
    assert_eq!(f.sent(1).await, [settled("r1", false)]);
    let rename = async |from: &str, to: &str| {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "ALTER TABLE {from} RENAME TO {to}"
        )))
        .execute(&f.pool)
        .await
        .unwrap();
    };
    rename("songs_reviews", "songs_reviews_away").await;
    // Several more tries.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(f.sent(1).await.len(), 1);
    rename("songs_reviews_away", "songs_reviews").await;
    assert_eq!(f.sent(2).await.len(), 2);
}

#[tokio::test]
async fn a_refund_twitch_refuses_is_not_sent_again_while_it_cannot_be_stored() {
    let f = fixture().await;
    f.use_rewards();
    for table in ["songs_reviews", "songs_settlements"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE TRIGGER no_{table} BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT, 'full disk'); END"
        )))
        .execute(&f.pool)
        .await
        .unwrap();
    }
    f.answers
        .lock()
        .unwrap()
        .push_back(Settled::Refused("twitch.not_found".into()));
    let fish = ("7", "fish", "小魚");
    assert!(f.redeem(fish, "r1", SONG_REWARD, "zzz", Source::Twitch));
    tokio::time::sleep(WRITE_RETRY_DELAYS.iter().sum()).await;
    assert_eq!(f.sent(1).await, [settled("r1", false)]);
    // Several more tries of the database, none of Twitch.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(f.sent(1).await.len(), 1);
}

#[tokio::test]
async fn a_song_paid_with_a_reward_that_skips_the_queue_is_queued_once_the_database_works_again() {
    let f = fixture().await;
    f.use_rewards();
    f.song("A", "", None).await;
    sqlx::query("CREATE TRIGGER full BEFORE INSERT ON songs_requests BEGIN SELECT RAISE(ABORT, 'full disk'); END")
        .execute(&f.pool)
        .await
        .unwrap();
    f.requests
        .receive_redemption(&fulfilled("r1", "A"), Source::Twitch);
    tokio::time::sleep(Duration::from_millis(300)).await;
    // Nothing half kept: known only together with its request.
    let settlements: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM songs_settlements")
        .fetch_one(&f.pool)
        .await
        .unwrap();
    assert_eq!(settlements, 0);
    sqlx::query("DROP TRIGGER full")
        .execute(&f.pool)
        .await
        .unwrap();
    f.replies(1).await;
    assert_eq!(f.board().await.1, ["A"]);
    assert_eq!(f.settlement("r1").await, ("done".into(), None));
    assert!(f.sent(0).await.is_empty());
}

#[tokio::test]
async fn a_settlement_on_its_way_is_not_sent_beside_itself() {
    let f = fixture().await;
    f.use_rewards();
    f.song("A", "", None).await;
    assert!(f.redeem(
        ("7", "fish", "小魚"),
        "r1",
        SONG_REWARD,
        "A",
        Source::Twitch
    ));
    f.replies(1).await;
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    *f.gate.lock().unwrap() = Some(gate.clone());
    f.answers
        .lock()
        .unwrap()
        .push_back(Settled::Waiting("twitch.sign_in_required".into()));
    let ids = f.queued_ids().await;
    f.requests.remove(&ids[0]).await.unwrap();
    assert_eq!(f.sent(1).await.len(), 1);
    // Signed in while the first try is still out: not a second one beside it, but another once it says no.
    f.requests.resume().await;
    f.requests.resume().await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(f.sent(1).await.len(), 1);
    gate.add_permits(10);
    assert_eq!(f.settlement("r1").await, ("done".into(), None));
    assert_eq!(f.sent(2).await.len(), 2);
}

#[tokio::test]
async fn refunds_wait_for_a_sign_in_and_refused_ones_are_listed_until_dealt_with() {
    let f = fixture().await;
    f.use_rewards();
    for title in ["A", "B"] {
        f.song(title, "", None).await;
    }
    let fish = ("7", "fish", "小魚");
    assert!(f.redeem(fish, "r1", SONG_REWARD, "A", Source::Twitch));
    assert!(f.redeem(fish, "r2", SONG_REWARD, "B", Source::Twitch));
    f.replies(2).await;
    let ids = f.queued_ids().await;

    f.answers
        .lock()
        .unwrap()
        .push_back(Settled::Waiting("twitch.sign_in_required".into()));
    f.requests.remove(&ids[0]).await.unwrap();
    assert_eq!(f.sent(1).await.len(), 1);
    assert!(f.requests.board().await.unwrap().unsettled.is_empty());
    // Signed in again: what waited goes out.
    f.requests.resume().await;
    assert_eq!(
        f.sent(2).await,
        [settled("r1", false), settled("r1", false)]
    );
    assert_eq!(f.settlement("r1").await, ("done".into(), None));

    let refuse = || {
        f.answers
            .lock()
            .unwrap()
            .push_back(Settled::Refused("rewards.not_ours".into()))
    };
    refuse();
    f.requests.remove(&ids[1]).await.unwrap();
    assert_eq!(f.settlement("r2").await.0, "failed");
    // Told again once refused: the removal itself was told before Twitch answered.
    let told = f.queues.lock().unwrap().len();
    refuse();
    // One that never got into the queue still says who and what.
    toolkit_core::settings::update(&f.dir, |s| s.songs.rules.blocked = vec!["fish".into()])
        .unwrap();
    assert!(f.redeem(fish, "r3", SONG_REWARD, "一首歌", Source::Twitch));
    assert_eq!(f.settlement("r3").await.0, "failed");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(f.queues.lock().unwrap().len() > told);
    let listed: Vec<_> = f
        .requests
        .board()
        .await
        .unwrap()
        .unsettled
        .into_iter()
        .map(|u| (u.redemption_id, u.fulfil, u.viewer, u.asked))
        .collect();
    let one = |id: &str, asked: &str| {
        (
            id.to_owned(),
            false,
            Some("小魚".to_owned()),
            Some(asked.to_owned()),
        )
    };
    assert_eq!(listed, [one("r3", "一首歌"), one("r2", "B")]);
    // Only what the page showed goes.
    f.requests.dismiss_unsettled(&["r2".into()]).await.unwrap();
    let left = f.requests.board().await.unwrap().unsettled;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].redemption_id, "r3");
}

#[tokio::test]
async fn a_review_accepted_into_a_full_queue_adds_no_song() {
    let f = fixture().await;
    f.song("小幸運", "田馥甄", None).await;
    f.chat("!點歌 沒有這首歌", Source::Twitch);
    f.replies(1).await;
    for i in 0..crate::domain::requests::QUEUE_MAX {
        let id = f.song(&format!("歌 {i}"), "", None).await;
        f.requests.request_by_hand(&id, None).await.unwrap();
    }
    let count = async || {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM songs_songs")
            .fetch_one(&f.pool)
            .await
            .unwrap()
    };
    let before = count().await;
    let review = f.review_ids().await;
    assert!(matches!(
        f.requests.accept_review(&review[0], "沒有這首歌", "").await,
        Err(RequestError::QueueFull)
    ));
    assert_eq!(count().await, before);
}
