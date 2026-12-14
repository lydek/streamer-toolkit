//! 置頂訊息 against a fake Helix, on a served Host: the admin socket says what is pinned.
use super::sockets::{Socket, connect, latest, snapshot};
use super::*;
use crate::admin::chat_pin::POLL;
use axum::{
    Json,
    extract::{RawQuery, State as AxumState},
    response::IntoResponse,
    routing::get,
};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

/// A stored sign-in for client ID `cid`, user 42, with these scopes.
struct SignedIn(&'static str);
impl SecretStore for SignedIn {
    fn read(&self) -> Result<Option<String>, SecretStoreError> {
        Ok(Some(
            serde_json::json!({
                "client_id": "cid", "access_token": "a", "refresh_token": "r",
                "user_id": "42", "login": "me", "scopes": [self.0]
            })
            .to_string(),
        ))
    }
    fn write(&self, _: &str) -> Result<(), SecretStoreError> {
        Ok(())
    }
    fn delete(&self) -> Result<(), SecretStoreError> {
        Ok(())
    }
}

#[derive(Clone, Default)]
struct Fake {
    pinned: Arc<Mutex<Option<String>>>,
    /// Pin requests: method and query.
    calls: Arc<Mutex<Vec<(String, String)>>>,
    /// Status a pin or unpin answers with; 0: done.
    refuse: Arc<Mutex<u16>>,
    /// Statuses the next reads answer with, first first; then reads work.
    read_failures: Arc<Mutex<Vec<u16>>>,
    /// How long the next read takes.
    slow_read: Arc<Mutex<Option<Duration>>>,
    /// Reads answered, slow ones included.
    answered: Arc<AtomicUsize>,
    live: bool,
}

impl Fake {
    fn reads(&self) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.0 == "GET")
            .count()
    }

    fn changes(&self) -> Vec<(String, String)> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.0 != "GET")
            .cloned()
            .collect()
    }
}

async fn pins(
    AxumState(f): AxumState<Fake>,
    method: Method,
    RawQuery(query): RawQuery,
) -> axum::response::Response {
    let query = query.unwrap_or_default();
    f.calls
        .lock()
        .unwrap()
        .push((method.to_string(), query.clone()));
    if method == Method::GET {
        let slow = f.slow_read.lock().unwrap().take();
        if let Some(slow) = slow {
            tokio::time::sleep(slow).await;
        }
        f.answered.fetch_add(1, Ordering::SeqCst);
        let mut failures = f.read_failures.lock().unwrap();
        if !failures.is_empty() {
            return StatusCode::from_u16(failures.remove(0))
                .unwrap()
                .into_response();
        }
        drop(failures);
        let data: Vec<_> = f
            .pinned
            .lock()
            .unwrap()
            .iter()
            .map(|id| serde_json::json!({ "message_id": id, "sender_user_name": "小魚", "message": { "text": "<b>點歌</b>" } }))
            .collect();
        return Json(serde_json::json!({ "data": data })).into_response();
    }
    let refuse = *f.refuse.lock().unwrap();
    if refuse != 0 {
        return StatusCode::from_u16(refuse).unwrap().into_response();
    }
    *f.pinned.lock().unwrap() = query
        .split_once("message_id=")
        .filter(|_| method == Method::PUT)
        .map(|(_, id)| id.to_owned());
    StatusCode::NO_CONTENT.into_response()
}

/// A served Host signed in with `scope`, its router for requests and its port for the admin socket.
async fn host(_name: &str, fake: &Fake, scope: &'static str) -> (Router, u16) {
    let live = fake.live;
    let twitch = Router::new()
        .route("/chat/pins", axum::routing::any(pins))
        .route(
            "/streams",
            get(move || async move {
                let data = if live {
                    serde_json::json!([{ "id": "s1", "type": "live", "started_at": "2026-11-29T10:00:00Z", "viewer_count": 3 }])
                } else {
                    serde_json::json!([])
                };
                Json(serde_json::json!({ "data": data }))
            }),
        )
        // Signing in again gives account 77; any token refresh is turned down, which signs out.
        .route(
            "/device",
            axum::routing::post(|| async {
                Json(serde_json::json!({ "device_code": "dev", "user_code": "ABCD-EFGH",
                    "verification_uri": "https://www.twitch.tv/activate", "expires_in": 30, "interval": 0 }))
            }),
        )
        .route(
            "/token",
            axum::routing::post(|body: String| async move {
                if body.contains("grant_type=refresh_token") {
                    return StatusCode::BAD_REQUEST.into_response();
                }
                Json(serde_json::json!({ "access_token": "b", "refresh_token": "r2" })).into_response()
            }),
        )
        .route(
            "/validate",
            get(|| async {
                let scopes: Vec<&str> = integrations::twitch::MVP_SCOPES
                    .iter()
                    .copied()
                    .chain(["moderator:manage:chat_messages"])
                    .collect();
                Json(serde_json::json!({ "user_id": "77", "login": "other", "scopes": scopes }))
            }),
        )
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let helix = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, twitch).await.unwrap() });

    let tmp = db_tempdir();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| s.twitch_client_id = "cid".into()).unwrap();
    let mut config = test_config();
    config.db = db::open(&dir).await.unwrap();
    config.data_dir = dir;
    keep_alive(&mut config, tmp);
    config.twitch_secrets = Arc::new(SignedIn(scope));
    config.twitch.oauth = helix.clone();
    config.twitch.helix = helix;
    let app = host_app(config);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let served = app.clone();
    tokio::spawn(async move { axum::serve(listener, served).await.unwrap() });
    (app, port)
}

async fn admin_socket(port: u16) -> Socket {
    use futures_util::SinkExt;
    let mut socket = connect(port, "/ws/admin").await;
    socket
        .send(tokio_tungstenite::tungstenite::Message::text(TOKEN))
        .await
        .unwrap();
    socket
}

/// The read count once no read has started or been under way for twice the poll interval, so the reads a start-up
/// or a connection asked for have ended.
async fn quiet(fake: &Fake) -> usize {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut seen = (fake.reads(), tokio::time::Instant::now());
    loop {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let reads = fake.reads();
        if reads != seen.0 || fake.answered.load(Ordering::SeqCst) != reads {
            seen = (reads, tokio::time::Instant::now());
        } else if seen.1.elapsed() >= POLL * 2 {
            return reads;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "reads never stopped"
        );
    }
}

/// Polls `done` until it holds, for at most 5 s.
async fn until(what: &str, done: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never: {what}"));
}

/// The next `chat.pinned` on `socket`: the pinned message's ID, or `None` for nothing pinned.
async fn next_pin(socket: &mut Socket) -> Option<String> {
    let event = latest(socket, &serde_json::Value::Null, "chat.pinned").await;
    event["payload"]["pinned"]["messageId"]
        .as_str()
        .map(str::to_owned)
}

/// The status and error code of a pin (`PUT`) or unpin (`DELETE`).
async fn change(app: &Router, method: Method, id: &str) -> (StatusCode, String) {
    let (uri, body) = if method == Method::PUT {
        (
            "/api/admin/chat/pin".to_owned(),
            Body::from(serde_json::json!({ "message_id": id }).to_string()),
        )
    } else {
        (format!("/api/admin/chat/pin/{id}"), Body::empty())
    };
    let req = get_req(&uri, "127.0.0.1:47810")
        .method(method)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(body)
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let body = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    (status, body["code"].as_str().unwrap_or_default().to_owned())
}

#[tokio::test]
async fn a_message_is_pinned_replaced_and_unpinned_and_changes_made_elsewhere_follow() {
    let fake = Fake {
        live: true,
        ..Fake::default()
    };
    let (app, port) = host("pin", &fake, "moderator:manage:chat_messages").await;
    let mut socket = admin_socket(port).await;
    snapshot(&mut socket).await;

    for id in ["m-1", "m-2"] {
        assert_eq!(
            change(&app, Method::PUT, id).await.0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(next_pin(&mut socket).await.as_deref(), Some(id));
    }
    assert_eq!(
        change(&app, Method::DELETE, "m-2").await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(next_pin(&mut socket).await, None);
    let ids = "broadcaster_id=42&moderator_id=42&message_id=";
    assert_eq!(
        fake.changes(),
        [("PUT", "m-1"), ("PUT", "m-2"), ("DELETE", "m-2")]
            .map(|(method, id)| (method.to_owned(), format!("{ids}{id}")))
    );

    // Pinned and unpinned on Twitch itself: found by the reading while live.
    *fake.pinned.lock().unwrap() = Some("m-3".into());
    assert_eq!(next_pin(&mut socket).await.as_deref(), Some("m-3"));
    // A window that opens later starts with it.
    let mut late = admin_socket(port).await;
    let first = snapshot(&mut late).await;
    let shown = &first["payload"]["chat.pinned"][0]["payload"]["pinned"];
    assert_eq!(shown["userName"], "小魚");
    assert_eq!(shown["text"], "<b>點歌</b>");
    *fake.pinned.lock().unwrap() = None;
    assert_eq!(next_pin(&mut socket).await, None);
}

#[tokio::test]
async fn twitch_refusing_is_told_apart_and_nothing_is_shown_as_pinned() {
    let fake = Fake::default();
    let (app, port) = host("refused", &fake, "moderator:manage:chat_messages").await;
    let mut socket = admin_socket(port).await;
    snapshot(&mut socket).await;

    for (twitch, status, code) in [
        (404, StatusCode::NOT_FOUND, "chat.pin_not_found"),
        (409, StatusCode::CONFLICT, "chat.pin_already"),
        (429, StatusCode::TOO_MANY_REQUESTS, "twitch.rate_limited"),
        (403, StatusCode::BAD_GATEWAY, "chat.pin_refused"),
    ] {
        *fake.refuse.lock().unwrap() = twitch;
        for method in [Method::PUT, Method::DELETE] {
            assert_eq!(
                change(&app, method, "m-1").await,
                (status, code.to_owned()),
                "{twitch}"
            );
        }
    }
    assert_eq!(
        change(&app, Method::PUT, "m 1&x").await,
        (StatusCode::BAD_REQUEST, "chat.pin_invalid".to_owned())
    );
    let mut late = admin_socket(port).await;
    let first = snapshot(&mut late).await;
    assert!(first["payload"]["chat.pinned"][0]["payload"]["pinned"].is_null());

    // Offline: nothing is read on a timer, over three times the live poll interval.
    let before = quiet(&fake).await;
    tokio::time::sleep(POLL * 3).await;
    assert_eq!(fake.reads(), before);
}

#[tokio::test]
async fn without_the_scope_nothing_is_sent_or_read() {
    let fake = Fake {
        live: true,
        ..Fake::default()
    };
    let (app, port) = host("scope", &fake, "user:write:chat").await;
    let mut socket = admin_socket(port).await;
    snapshot(&mut socket).await;
    for method in [Method::PUT, Method::DELETE] {
        assert_eq!(
            change(&app, method, "m-1").await,
            (StatusCode::FORBIDDEN, "twitch.scope_required".to_owned())
        );
    }
    // Long enough for a read after a failure (one poll interval) and the one after it.
    tokio::time::sleep(POLL * 3).await;
    assert!(fake.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn offline_a_failed_read_is_tried_again() {
    let fake = Fake::default();
    *fake.pinned.lock().unwrap() = Some("m-9".into());
    *fake.read_failures.lock().unwrap() = vec![503, 503];
    let (_app, port) = host("retry", &fake, "moderator:manage:chat_messages").await;
    let mut socket = admin_socket(port).await;
    snapshot(&mut socket).await;
    assert_eq!(next_pin(&mut socket).await.as_deref(), Some("m-9"));
}

#[tokio::test]
async fn offline_being_signed_out_by_a_read_or_turning_twitch_off_clears_the_pin() {
    for (name, off) in [("expired", false), ("unused", true)] {
        let fake = Fake::default();
        *fake.pinned.lock().unwrap() = Some("m-9".into());
        let (app, port) = host(name, &fake, "moderator:manage:chat_messages").await;
        let mut socket = admin_socket(port).await;
        let first = snapshot(&mut socket).await;
        // The snapshot may already have it.
        let shown = latest(&mut socket, &first, "chat.pinned").await;
        assert_eq!(shown["payload"]["pinned"]["messageId"], "m-9");
        // Let the reads the start-up causes finish.
        quiet(&fake).await;
        if off {
            let req = get_req("/api/admin/services", "127.0.0.1:47810")
                .method(Method::PUT)
                .header(header::ORIGIN, "http://127.0.0.1:47810")
                .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"unused":["twitch"],"parked":[]}"#))
                .unwrap();
            let res = app.clone().oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::NO_CONTENT);
        } else {
            // The next read gets a 401 and the refresh is turned down: signed out, while that read is under way.
            *fake.read_failures.lock().unwrap() = vec![401];
            admin_socket(port).await;
        }
        assert_eq!(next_pin(&mut socket).await, None, "{name}");
    }
}

#[tokio::test]
async fn signing_in_as_another_account_drops_the_old_pin_even_when_the_read_fails() {
    let fake = Fake::default();
    *fake.pinned.lock().unwrap() = Some("m-9".into());
    let (app, port) = host("switch", &fake, "moderator:manage:chat_messages").await;
    let mut socket = admin_socket(port).await;
    let first = snapshot(&mut socket).await;
    let shown = latest(&mut socket, &first, "chat.pinned").await;
    assert_eq!(shown["payload"]["pinned"]["messageId"], "m-9");

    *fake.read_failures.lock().unwrap() = vec![503; 100];
    let req = get_req("/api/admin/twitch/login", "127.0.0.1:47810")
        .method(Method::POST)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"scopes":["moderator:manage:chat_messages"]}"#,
        ))
        .unwrap();
    assert_eq!(app.oneshot(req).await.unwrap().status(), StatusCode::OK);
    assert_eq!(next_pin(&mut socket).await, None);
}

#[tokio::test]
async fn signing_out_during_a_read_clears_at_once_and_the_late_answer_is_dropped() {
    let fake = Fake::default();
    *fake.pinned.lock().unwrap() = Some("m-9".into());
    let (app, port) = host("late", &fake, "moderator:manage:chat_messages").await;
    let mut socket = admin_socket(port).await;
    let first = snapshot(&mut socket).await;
    let shown = latest(&mut socket, &first, "chat.pinned").await;
    assert_eq!(shown["payload"]["pinned"]["messageId"], "m-9");
    // Start-up reads done, and a poll interval since the last connection, so the next one reads again.
    let before = quiet(&fake).await;

    *fake.slow_read.lock().unwrap() = Some(Duration::from_secs(2));
    *fake.pinned.lock().unwrap() = Some("m-late".into());
    admin_socket(port).await;
    until("the slow read started", || fake.reads() > before).await;
    let req = get_req("/api/admin/twitch/logout", "127.0.0.1:47810")
        .method(Method::POST)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
        .body(Body::empty())
        .unwrap();
    assert!(app.oneshot(req).await.unwrap().status().is_success());
    let cleared = tokio::time::timeout(Duration::from_secs(1), next_pin(&mut socket)).await;
    assert_eq!(cleared.expect("before the read ends"), None);
    // The late answer arrives; dropping it publishes nothing, so give it a poll interval to show if it would.
    until("the slow read answered", || {
        fake.answered.load(Ordering::SeqCst) == fake.reads()
    })
    .await;
    let later = tokio::time::timeout(POLL, next_pin(&mut socket)).await;
    assert!(later.is_err(), "the late answer is not shown: {later:?}");
}

#[tokio::test]
async fn connections_close_together_read_the_pin_once_but_a_pin_change_or_a_later_one_reads_again()
{
    let fake = Fake::default();
    *fake.pinned.lock().unwrap() = Some("m-0".into());
    let (app, port) = host("connects", &fake, "moderator:manage:chat_messages").await;
    let mut socket = admin_socket(port).await;
    let first = snapshot(&mut socket).await;
    latest(&mut socket, &first, "chat.pinned").await;
    let mut others = Vec::new();
    for _ in 0..3 {
        others.push(admin_socket(port).await);
    }
    // A connection that does not read still starts with the pin shown.
    let first = snapshot(&mut others[0]).await;
    assert_eq!(
        first["payload"]["chat.pinned"][0]["payload"]["pinned"]["messageId"],
        "m-0"
    );
    // So far one read; the count of 2 after the next pin is the check that they asked for none (a read they
    // asked for would come before the pin's own).
    assert_eq!(fake.reads(), 1);

    // Its own pin is read again at once.
    assert_eq!(
        change(&app, Method::PUT, "m-1").await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(next_pin(&mut socket).await.as_deref(), Some("m-1"));
    assert_eq!(fake.reads(), 2);

    // A connection after the gap reads again, so a pin changed elsewhere shows.
    tokio::time::sleep(POLL).await;
    *fake.pinned.lock().unwrap() = Some("m-2".into());
    others.push(admin_socket(port).await);
    assert_eq!(next_pin(&mut socket).await.as_deref(), Some("m-2"));
    assert_eq!(fake.reads(), 3);
}
