//! The live event sockets on a served Host: `/ws/admin` opens only after the first message carries the admin token;
//! `/ws/overlay` needs none and sends each overlay kind only what its page reads; a page without a known kind gets no socket.

use std::time::Duration;

use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message as WsMessage, client::IntoClientRequest},
};

pub(super) type Socket = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

/// Serves the whole Host router on a free port; requests still name the configured port, as the guard expects.
async fn serve() -> u16 {
    serve_router(app()).await
}

/// As [`serve`], with every table in place (the boards read records), and the database.
async fn serve_migrated() -> (u16, db::SqlitePool) {
    let mut config = test_config();
    let pool = db::memory_migrated().await;
    config.db = pool.clone();
    (serve_router(host_app(config)).await, pool)
}

async fn serve_router(app: Router) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await });
    port
}

pub(super) async fn connect(port: u16, path: &str) -> Socket {
    let mut req = format!("ws://127.0.0.1:{port}{path}")
        .into_client_request()
        .unwrap();
    let headers = req.headers_mut();
    headers.insert(header::HOST, "127.0.0.1:47810".parse().unwrap());
    headers.insert(header::ORIGIN, "http://localhost:5173".parse().unwrap());
    let (socket, res) = tokio_tungstenite::connect_async(req).await.unwrap();
    assert_eq!(guard::cors_header(res.headers()), None, "{path}");
    socket
}

/// The next frame, or `None` once the socket is closed.
async fn next(socket: &mut Socket) -> Option<WsMessage> {
    tokio::time::timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("a frame or the close in time")
        .and_then(Result::ok)
}

async fn overlay_counts(port: u16) -> serde_json::Value {
    let res = http(port, "GET", "/api/admin/overlays", "").await;
    serde_json::from_str(&res).unwrap()
}

/// A plain HTTP/1.1 request with the admin token, read to the end (no HTTP client among the Host's dependencies).
async fn http(port: u16, method: &str, path: &str, json: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:47810\r\nOrigin: http://localhost:5173\r\n\
         Authorization: Bearer {TOKEN}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{json}",
        json.len()
    );
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut res = String::new();
    stream.read_to_string(&mut res).await.unwrap();
    res.split_once("\r\n\r\n").unwrap().1.to_owned()
}

#[tokio::test]
async fn the_right_token_first_opens_the_stream() {
    let port = serve().await;
    let mut socket = connect(port, "/ws/admin").await;
    socket.send(WsMessage::text(TOKEN)).await.unwrap();
    let Some(WsMessage::Text(first)) = next(&mut socket).await else {
        panic!("a snapshot first");
    };
    let snapshot: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert_eq!(snapshot["type"], "snapshot");
    let counts = overlay_counts(port).await;
    assert!(
        counts.as_object().unwrap().values().all(|n| n == 0),
        "the admin window is no overlay: {counts}"
    );
}

#[tokio::test]
async fn a_wrong_token_gets_nothing_and_a_close() {
    let port = serve().await;
    let mut socket = connect(port, "/ws/admin").await;
    socket.send(WsMessage::text("not-the-token")).await.unwrap();
    assert!(
        matches!(next(&mut socket).await, Some(WsMessage::Close(_)) | None),
        "no snapshot before the token checks out"
    );
}

#[tokio::test]
async fn no_token_in_time_gets_nothing_and_a_close() {
    let port = serve().await;
    let mut socket = connect(port, "/ws/admin").await;
    assert!(matches!(
        next(&mut socket).await,
        Some(WsMessage::Close(_)) | None
    ));
}

#[tokio::test]
async fn the_overlay_socket_still_needs_no_token() {
    let port = serve().await;
    let mut socket = connect(port, "/ws/overlay?kind=chat").await;
    let Some(WsMessage::Text(first)) = next(&mut socket).await else {
        panic!("a snapshot first");
    };
    assert!(first.contains("\"snapshot\""));
}

#[tokio::test]
async fn an_overlay_socket_without_a_known_kind_is_refused() {
    let port = serve().await;
    for path in ["/ws/overlay", "/ws/overlay?kind=", "/ws/overlay?kind=nope"] {
        let mut req = format!("ws://127.0.0.1:{port}{path}")
            .into_client_request()
            .unwrap();
        let headers = req.headers_mut();
        headers.insert(header::HOST, "127.0.0.1:47810".parse().unwrap());
        headers.insert(header::ORIGIN, "http://localhost:5173".parse().unwrap());
        let Err(tokio_tungstenite::tungstenite::Error::Http(res)) =
            tokio_tungstenite::connect_async(req).await
        else {
            panic!("{path} is not refused");
        };
        assert_eq!(res.status(), 400, "{path}");
    }
    // The one kind whose name is not its variant's in kebab case, and one that is.
    for path in ["/ws/overlay?kind=chatwindow", "/ws/overlay?kind=mic-avatar"] {
        connect(port, path).await;
    }
}

#[tokio::test]
async fn an_overlay_that_stops_reading_no_longer_counts_as_open() {
    let bus = Arc::new(toolkit_core::bus::EventBus::default());
    let connections = Arc::new(crate::overlay::OverlayConnections::default());
    let state = crate::overlay::OverlayState {
        bus: bus.clone(),
        connections: connections.clone(),
    };
    let router = Router::new()
        .route("/ws/overlay", axum::routing::get(crate::overlay::ws))
        .with_state(state);
    let port = serve_router(router).await;
    let mut socket = connect(port, "/ws/overlay?kind=chat").await;
    assert_eq!(snapshot(&mut socket).await["type"], "snapshot");
    let open = || connections.count(crate::overlay::OverlayKind::Chat);
    assert_eq!(open(), 1);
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
    let dropped = tokio::time::timeout(Duration::from_secs(10), async {
        while open() > 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    assert!(dropped.is_ok(), "the stuck overlay still counts as open");
}

/// The snapshot a socket gets first, as JSON.
pub(super) async fn snapshot(socket: &mut Socket) -> serde_json::Value {
    let Some(WsMessage::Text(first)) = next(socket).await else {
        panic!("a snapshot first");
    };
    serde_json::from_str(&first).unwrap()
}

/// The next event's type, or `None` when nothing comes within a moment.
async fn next_type(socket: &mut Socket) -> Option<String> {
    let frame = tokio::time::timeout(Duration::from_millis(500), socket.next())
        .await
        .ok()??;
    let WsMessage::Text(text) = frame.ok()? else {
        return None;
    };
    let event: serde_json::Value = serde_json::from_str(&text).unwrap();
    event["type"].as_str().map(str::to_owned)
}

#[tokio::test]
async fn only_the_chat_overlay_and_the_admin_window_get_chat() {
    let port = serve().await;
    let chat = r#"{"text":"hi","userName":"Tester"}"#;
    http(port, "POST", "/api/admin/simulate/chat", chat).await;

    let mut admin = connect(port, "/ws/admin").await;
    admin.send(WsMessage::text(TOKEN)).await.unwrap();
    let mut sockets = vec![("admin", admin)];
    for (name, path) in [
        ("chat", "/ws/overlay?kind=chat"),
        ("alerts", "/ws/overlay?kind=alerts"),
    ] {
        sockets.push((name, connect(port, path).await));
    }
    for (name, socket) in &mut sockets {
        let snapshot = snapshot(socket).await;
        let messages = snapshot["payload"]["chat.message"]
            .as_array()
            .unwrap()
            .len();
        let gets_chat = matches!(*name, "admin" | "chat");
        assert_eq!(
            messages,
            usize::from(gets_chat),
            "{name}: the key stays, empty when not sent"
        );
    }

    http(port, "POST", "/api/admin/simulate/chat", chat).await;
    for (name, socket) in &mut sockets {
        // Other events (the presentation queue, say) may come first.
        let mut got = Vec::new();
        while let Some(event_type) = next_type(socket).await {
            got.push(event_type);
        }
        let gets_chat = matches!(*name, "admin" | "chat");
        assert_eq!(
            got.iter().any(|t| t == "chat.message"),
            gets_chat,
            "{name}: {got:?}"
        );
    }
}

/// The latest retained `event_type` in `snapshot`, or the next such event when the snapshot came before it.
pub(super) async fn latest(
    socket: &mut Socket,
    snapshot: &serde_json::Value,
    event_type: &str,
) -> serde_json::Value {
    if let Some(last) = snapshot["payload"][event_type]
        .as_array()
        .and_then(|l| l.last())
    {
        return last.clone();
    }
    loop {
        let Some(WsMessage::Text(text)) = next(socket).await else {
            panic!("no {event_type}");
        };
        let event: serde_json::Value = serde_json::from_str(&text).unwrap();
        if event["type"] == event_type {
            return event;
        }
    }
}

#[tokio::test]
async fn the_twitch_status_goes_to_the_admin_window_only() {
    let port = serve().await;
    let mut admin = connect(port, "/ws/admin").await;
    admin.send(WsMessage::text(TOKEN)).await.unwrap();
    let first = snapshot(&mut admin).await;
    let status = latest(&mut admin, &first, "twitch.status").await;
    assert_eq!(status["payload"]["status"]["state"], "signed_out");
    assert_eq!(status["payload"]["client_id"], "");
    for path in ["/ws/overlay?kind=alerts", "/ws/overlay?kind=chat"] {
        let mut overlay = connect(port, path).await;
        let first = snapshot(&mut overlay).await;
        assert!(
            first["payload"]["twitch.status"]
                .as_array()
                .is_none_or(Vec::is_empty),
            "{path}: {first}"
        );
    }
}

#[tokio::test]
async fn overlay_connections_reach_the_admin_window_as_they_change() {
    let port = serve().await;
    let mut admin = connect(port, "/ws/admin").await;
    admin.send(WsMessage::text(TOKEN)).await.unwrap();
    let first = snapshot(&mut admin).await;
    assert_eq!(
        latest(&mut admin, &first, "overlay.connections").await["payload"]["chat"],
        0
    );
    let mut chat = connect(port, "/ws/overlay?kind=chat").await;
    // Its own snapshot carries no counts: they are admin only.
    let own = snapshot(&mut chat).await;
    assert!(
        own["payload"]["overlay.connections"]
            .as_array()
            .is_none_or(Vec::is_empty)
    );
    let opened = latest(&mut admin, &serde_json::Value::Null, "overlay.connections").await;
    assert_eq!(opened["payload"]["chat"], 1);
    drop(chat);
    let closed = latest(&mut admin, &serde_json::Value::Null, "overlay.connections").await;
    assert_eq!(closed["payload"]["chat"], 0);
}

#[tokio::test]
async fn the_on_stream_warnings_follow_the_chat_overlay_and_the_module_switch() {
    let port = serve().await;
    let mut admin = connect(port, "/ws/admin").await;
    admin.send(WsMessage::text(TOKEN)).await.unwrap();
    let first = snapshot(&mut admin).await;
    let down = |e: &serde_json::Value| e["payload"]["chatOverlayDown"].clone();
    // Off, the warnings see nothing wrong.
    http(
        port,
        "PUT",
        "/api/admin/modules/warnings",
        r#"{"enabled":false}"#,
    )
    .await;
    let mut w = latest(&mut admin, &first, "screen.warnings").await;
    while down(&w) != false {
        w = latest(&mut admin, &serde_json::Value::Null, "screen.warnings").await;
    }
    // Turned on with no chat overlay in OBS: the warning shows at once, with no clock ticking.
    http(
        port,
        "PUT",
        "/api/admin/modules/warnings",
        r#"{"enabled":true}"#,
    )
    .await;
    let on = latest(&mut admin, &serde_json::Value::Null, "screen.warnings").await;
    assert_eq!(down(&on), true);
    let chat = connect(port, "/ws/overlay?kind=chat").await;
    let opened = latest(&mut admin, &serde_json::Value::Null, "screen.warnings").await;
    assert_eq!(down(&opened), false);
    drop(chat);
    let closed = latest(&mut admin, &serde_json::Value::Null, "screen.warnings").await;
    assert_eq!(down(&closed), true);
}

/// Whether an `obs.meters` message comes before the socket goes quiet.
async fn meters_soon(socket: &mut Socket) -> bool {
    while let Some(t) = next_type(socket).await {
        if t == "obs.meters" {
            return true;
        }
    }
    false
}

#[tokio::test]
async fn an_admin_socket_gets_the_meters_once_it_asks_and_an_overlay_never() {
    let port = serve().await;
    let mut admin = connect(port, "/ws/admin").await;
    admin.send(WsMessage::text(TOKEN)).await.unwrap();
    snapshot(&mut admin).await;
    assert!(!meters_soon(&mut admin).await, "nothing before asking");
    let subscribe = r#"{"action":"subscribe","topic":"obs.meters"}"#;
    admin.send(WsMessage::text(subscribe)).await.unwrap();
    assert!(
        meters_soon(&mut admin).await,
        "the levels (none without OBS) come once asked"
    );
    // Unchanged levels are not sent again.
    assert!(!meters_soon(&mut admin).await, "nothing new without OBS");

    let mut overlay = connect(port, "/ws/overlay?kind=alerts").await;
    snapshot(&mut overlay).await;
    overlay.send(WsMessage::text(subscribe)).await.unwrap();
    assert!(
        !meters_soon(&mut overlay).await,
        "an overlay socket cannot ask"
    );
}

#[tokio::test]
async fn the_leaderboard_is_worked_out_only_once_something_shows_it() {
    let (port, pool) = serve_migrated().await;
    let mut admin = connect(port, "/ws/admin").await;
    admin.send(WsMessage::text(TOKEN)).await.unwrap();
    let first = snapshot(&mut admin).await;
    assert!(
        first["payload"]["leaderboard.update"]
            .as_array()
            .is_none_or(Vec::is_empty),
        "nothing shows the boards: not worked out at start"
    );
    // Nor after a chat message, however long the quiet moment after it.
    let chat = r#"{"text":"hi","userName":"Tester"}"#;
    http(port, "POST", "/api/admin/simulate/chat", chat).await;
    let until = tokio::time::Instant::now() + Duration::from_millis(2500);
    while tokio::time::Instant::now() < until {
        if let Some(t) = next_type(&mut admin).await {
            assert_ne!(t, "leaderboard.update", "nor later");
        }
    }
    let subscribe = r#"{"action":"subscribe","topic":"leaderboard"}"#;
    admin.send(WsMessage::text(subscribe)).await.unwrap();
    let boards = latest(&mut admin, &serde_json::Value::Null, "leaderboard.update").await;
    assert_eq!(boards["payload"]["boards"].as_array().unwrap().len(), 12);
    // The chat message's record lands only now (still in its write batch when the page opened): the queued
    // message gets the boards worked out once more.
    sqlx::query(
        "INSERT INTO activity_events (id, twitch_message_id, kind, user_id, user_login, user_name, bits, occurred_at)          VALUES ('c1', 'm1', 'cheer', 'u1', 'fish', '小魚', 100, '2026-11-19T10:30:00.000000Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let again = tokio::time::timeout(
        Duration::from_secs(3),
        latest(&mut admin, &serde_json::Value::Null, "leaderboard.update"),
    )
    .await
    .expect("worked out again within 3 s");
    assert!(again.to_string().contains("小魚"), "{again}");

    // An overlay socket cannot say it shows the page; the leaderboard overlay itself counts.
    let (fresh, _) = serve_migrated().await;
    let mut other = connect(fresh, "/ws/overlay?kind=chat").await;
    snapshot(&mut other).await;
    other.send(WsMessage::text(subscribe)).await.unwrap();
    let mut watcher = connect(fresh, "/ws/admin").await;
    watcher.send(WsMessage::text(TOKEN)).await.unwrap();
    snapshot(&mut watcher).await;
    while let Some(t) = next_type(&mut watcher).await {
        assert_ne!(
            t, "leaderboard.update",
            "a chat overlay does not show the boards"
        );
    }
    let mut overlay = connect(fresh, "/ws/overlay?kind=leaderboard").await;
    let own = snapshot(&mut overlay).await;
    latest(&mut overlay, &own, "leaderboard.update").await;
}

#[tokio::test]
async fn the_leaderboard_is_worked_out_again_for_each_watcher_that_comes() {
    let (port, pool) = serve_migrated().await;
    let bits = |event: &serde_json::Value| {
        event["payload"]["boards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["board"] == "bits" && b["period"] == "all")
            .unwrap()["entries"]
            .clone()
    };
    let mut page = connect(port, "/ws/admin").await;
    page.send(WsMessage::text(TOKEN)).await.unwrap();
    snapshot(&mut page).await;
    let subscribe = r#"{"action":"subscribe","topic":"leaderboard"}"#;
    page.send(WsMessage::text(subscribe)).await.unwrap();
    let first = latest(&mut page, &serde_json::Value::Null, "leaderboard.update").await;
    assert_eq!(bits(&first), serde_json::json!([]));
    // The page closes; then a record changes with no event to say so (as a check-in page edit would).
    drop(page);
    tokio::time::sleep(Duration::from_millis(200)).await;
    sqlx::query(
        "INSERT INTO activity_events (id, twitch_message_id, kind, user_id, user_login, user_name, bits, occurred_at)          VALUES ('c1', 'm1', 'cheer', 'u1', 'fish', '小魚', 100, '2026-11-19T10:30:00.000000Z')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut overlay = connect(port, "/ws/overlay?kind=leaderboard").await;
    let own = snapshot(&mut overlay).await;
    assert_eq!(
        bits(&latest(&mut overlay, &own, "leaderboard.update").await),
        serde_json::json!([]),
        "the kept one first"
    );
    let fresh = latest(&mut overlay, &serde_json::Value::Null, "leaderboard.update").await;
    assert_eq!(
        bits(&fresh),
        serde_json::json!([{"name": "小魚", "value": 100}])
    );
}

#[tokio::test]
async fn a_chat_burst_answers_at_once_and_sends_each_message_from_another_viewer() {
    let port = serve().await;
    let mut admin = connect(port, "/ws/admin").await;
    admin.send(WsMessage::text(TOKEN)).await.unwrap();
    snapshot(&mut admin).await;

    http(
        port,
        "POST",
        "/api/admin/simulate/chat",
        r#"{"text":"start","count":3}"#,
    )
    .await;
    let mut names = Vec::new();
    while let Ok(Some(Ok(WsMessage::Text(text)))) =
        tokio::time::timeout(Duration::from_millis(500), admin.next()).await
    {
        let event: serde_json::Value = serde_json::from_str(&text).unwrap();
        if event["type"] == "chat.message" {
            assert_eq!(event["source"], "simulation");
            names.push(event["payload"]["userName"].as_str().unwrap().to_owned());
        }
    }
    assert_eq!(names.len(), 3, "{names:?}");
    names.dedup();
    assert_eq!(names.len(), 3, "each from another viewer");

    for count in [0, 21] {
        let answer = http(
            port,
            "POST",
            "/api/admin/simulate/chat",
            &format!(r#"{{"text":"x","count":{count}}}"#),
        )
        .await;
        assert!(
            answer.contains("simulate.invalid_count"),
            "{count}: {answer}"
        );
    }
}

#[tokio::test]
async fn the_admin_socket_says_which_rehearsal_runs() {
    /// The `running` of the next `rehearsal.state`, skipping what else the Host sends.
    async fn running(socket: &mut Socket) -> serde_json::Value {
        loop {
            let Some(WsMessage::Text(frame)) = next(socket).await else {
                panic!("a rehearsal.state event");
            };
            let event: serde_json::Value = serde_json::from_str(&frame).unwrap();
            if event["type"] == "rehearsal.state" {
                return event["payload"]["running"].clone();
            }
        }
    }
    async fn run(port: u16, name: &str, at: u64) {
        let script = serde_json::json!({ "steps": [{ "type": "stop", "at": at }] }).to_string();
        let body = serde_json::json!({ "speed": "normal", "script": script, "name": name });
        http(
            port,
            "POST",
            "/api/admin/simulate/script",
            &body.to_string(),
        )
        .await;
    }
    let port = serve().await;
    let mut socket = connect(port, "/ws/admin").await;
    socket.send(WsMessage::text(TOKEN)).await.unwrap();
    snapshot(&mut socket).await;

    run(port, &"長".repeat(101), 60_000).await;
    let first = running(&mut socket).await;
    assert_eq!(first["name"], "長".repeat(100));
    assert!(first["ends_at"].is_string());

    // A window opened now (or after F5) is told by its snapshot; the name loses its outer spaces.
    run(port, "  second  ", 60_000).await;
    assert_eq!(running(&mut socket).await["name"], "second");
    let mut late = connect(port, "/ws/admin").await;
    late.send(WsMessage::text(TOKEN)).await.unwrap();
    let state = snapshot(&mut late).await["payload"]["rehearsal.state"].clone();
    assert_eq!(state[0]["payload"]["running"]["name"], "second");

    // Replacing a run never says nothing runs; stopping does.
    http(port, "POST", "/api/admin/simulate/script/stop", "").await;
    assert!(running(&mut socket).await.is_null());
    assert!(running(&mut late).await.is_null());

    // So does reaching the last step, after which there is nothing to stop.
    run(port, "short", 50).await;
    assert_eq!(running(&mut socket).await["name"], "short");
    assert!(running(&mut socket).await.is_null());
    let res = http(port, "POST", "/api/admin/simulate/script/stop", "").await;
    assert!(res.contains("rehearsal.not_running"), "{res}");
}
