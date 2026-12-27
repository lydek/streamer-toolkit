use super::*;

#[test]
fn the_fake_token_signs_in_with_every_scope() {
    let store = Arc::new(crate::secrets::InMemory::with(fake_stored_token()));
    let http = tls::https_client(tls::client_config().unwrap());
    let auth = TwitchAuth::new("any-client".into(), "http://127.0.0.1:1", http, store);
    assert_eq!(
        auth.status(),
        AuthStatus::SignedIn {
            user_id: "1000".into(),
            login: "fake_streamer".into()
        }
    );
}
use crate::{secrets::memory::MemoryStore, tls};
use axum::{
    Form, Json, Router,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use serde_json::json;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU32, Ordering},
};

/// Fake id.twitch.tv: the first token poll is pending, the second succeeds; refresh rotates or rejects.
async fn fake_oauth(refresh_status: StatusCode) -> String {
    let polls = Arc::new(AtomicU32::new(0));
    let app = Router::new()
        .route("/device", post(|| async {
            Json(json!({"device_code":"dev","user_code":"ABCD-EFGH","verification_uri":"https://www.twitch.tv/activate","expires_in":30,"interval":0}))
        }))
        .route("/token", post(move |Form(f): Form<HashMap<String, String>>| {
            let polls = polls.clone();
            async move {
                if f.get("grant_type").map(String::as_str) == Some("refresh_token") {
                    return if refresh_status.is_success() {
                        Json(json!({"access_token":"access-2","refresh_token":"refresh-2"})).into_response()
                    } else {
                        (refresh_status, Json(json!({"message":"Invalid refresh token"}))).into_response()
                    };
                }
                if polls.fetch_add(1, Ordering::SeqCst) == 0 {
                    (StatusCode::BAD_REQUEST, Json(json!({"message":"authorization_pending"}))).into_response()
                } else {
                    Json(json!({"access_token":"access-1","refresh_token":"refresh-1"})).into_response()
                }
            }
        }))
        .route("/validate", get(|| async { Json(json!({"user_id":"42","login":"streamer","scopes":crate::twitch::MVP_SCOPES})) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

fn auth(base: &str, store: Arc<MemoryStore>) -> TwitchAuth {
    TwitchAuth::new(
        "client".into(),
        base,
        tls::https_client(tls::client_config().unwrap()),
        store,
    )
}

async fn wait_signed_in(auth: &TwitchAuth) {
    for _ in 0..100 {
        if matches!(auth.status(), AuthStatus::SignedIn { .. }) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("not signed in: {:?}", auth.status());
}

#[tokio::test]
async fn device_flow_signs_in_and_persists_the_token() {
    let store = Arc::new(MemoryStore::default());
    let auth = auth(&fake_oauth(StatusCode::OK).await, store.clone());

    let login = auth.start_login(crate::twitch::MVP_SCOPES).await.unwrap();
    assert_eq!(login.user_code, "ABCD-EFGH");
    assert!(matches!(auth.status(), AuthStatus::Pending { .. }));

    wait_signed_in(&auth).await;
    assert_eq!(
        auth.status(),
        AuthStatus::SignedIn {
            user_id: "42".into(),
            login: "streamer".into()
        }
    );
    let stored = store.value.lock().unwrap().clone().unwrap();
    assert!(stored.contains("refresh-1"));
}

#[tokio::test]
async fn refresh_rotates_and_skips_a_stale_rejection() {
    let store = Arc::new(MemoryStore::default());
    let auth = auth(&fake_oauth(StatusCode::OK).await, store.clone());
    auth.start_login(&[]).await.unwrap();
    wait_signed_in(&auth).await;

    auth.refresh("access-1").await.unwrap();
    assert_eq!(auth.token().unwrap().access.expose_secret(), "access-2");
    assert!(
        store
            .value
            .lock()
            .unwrap()
            .as_deref()
            .unwrap()
            .contains("refresh-2")
    );

    // A second caller rejected with the old token must not spend the new refresh token again.
    auth.refresh("access-1").await.unwrap();
    assert_eq!(auth.token().unwrap().access.expose_secret(), "access-2");
}

#[tokio::test]
async fn a_refresh_while_twitch_is_down_or_busy_can_be_tried_again() {
    for status in [
        StatusCode::SERVICE_UNAVAILABLE,
        StatusCode::TOO_MANY_REQUESTS,
    ] {
        let store = Arc::new(MemoryStore::default());
        let auth = auth(&fake_oauth(status).await, store.clone());
        auth.start_login(&[]).await.unwrap();
        wait_signed_in(&auth).await;

        assert_eq!(auth.refresh("access-1").await, Err(AuthError::Unreachable));
        assert!(matches!(auth.status(), AuthStatus::SignedIn { .. }));
        assert!(store.value.lock().unwrap().is_some());
    }
}

#[tokio::test]
async fn rejected_refresh_signs_out_and_clears_the_store() {
    let store = Arc::new(MemoryStore::default());
    let auth = auth(&fake_oauth(StatusCode::BAD_REQUEST).await, store.clone());
    auth.start_login(&[]).await.unwrap();
    wait_signed_in(&auth).await;

    assert_eq!(
        auth.refresh("access-1").await,
        Err(AuthError::SignInRequired)
    );
    assert_eq!(auth.status(), AuthStatus::SignedOut);
    assert!(store.value.lock().unwrap().is_none());
}

#[tokio::test]
async fn refreshed_tokens_stay_in_memory_when_persisting_fails() {
    let store = Arc::new(MemoryStore::default());
    let auth = auth(&fake_oauth(StatusCode::OK).await, store.clone());
    auth.start_login(&[]).await.unwrap();
    wait_signed_in(&auth).await;

    store.fail_writes.store(true, Ordering::SeqCst);
    assert_eq!(
        auth.refresh("access-1").await,
        Err(AuthError::StorageFailed)
    );
    assert_eq!(auth.token().unwrap().access.expose_secret(), "access-2");
}

#[tokio::test]
async fn login_without_client_id_is_refused() {
    let auth = TwitchAuth::new(
        String::new(),
        "http://127.0.0.1:1",
        tls::https_client(tls::client_config().unwrap()),
        Arc::new(MemoryStore::default()),
    );
    assert_eq!(
        auth.start_login(&[]).await.unwrap_err(),
        AuthError::ClientIdRequired
    );
}

fn store_with(stored: serde_json::Value) -> Arc<MemoryStore> {
    let store = Arc::new(MemoryStore::default());
    *store.value.lock().unwrap() = Some(stored.to_string());
    store
}

#[tokio::test]
async fn stored_token_needs_the_matching_client_id() {
    let token = json!({"access_token":"a","refresh_token":"r","user_id":"42","login":"streamer","scopes":[]});
    let of = |client_id: &str| {
        let mut token = token.clone();
        token["client_id"] = json!(client_id);
        token
    };
    for (client_id, stored, signed_in) in [
        ("client", of("client"), true),
        ("client", of("other-app"), false),
        ("client", token.clone(), false), // no client_id recorded
        ("", of("client"), false),
    ] {
        let store = store_with(stored);
        let auth = TwitchAuth::new(
            client_id.into(),
            "http://127.0.0.1:1",
            tls::https_client(tls::client_config().unwrap()),
            store.clone(),
        );
        assert_eq!(auth.token().is_some(), signed_in, "client_id {client_id:?}");
        assert_eq!(auth.account().borrow().is_some(), signed_in);
        assert!(
            store.value.lock().unwrap().is_some(),
            "the entry is never deleted here"
        );
    }
}

/// Signing in again as the same user (to grant a newer scope) must still wake EventSub, so it subscribes
/// with the new token; `send_if_modified` would skip an unchanged user ID.
#[tokio::test]
async fn signing_in_again_as_the_same_user_tells_watchers() {
    let store = store_with(
        json!({"client_id":"client","access_token":"old","refresh_token":"r",
                                  "user_id":"42","login":"streamer","scopes":[]}),
    );
    let auth = auth(&fake_oauth(StatusCode::OK).await, store);
    let mut account = auth.account();
    assert_eq!(account.borrow_and_update().as_deref(), Some("42"));
    auth.start_login(crate::twitch::MVP_SCOPES).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), account.changed())
        .await
        .expect("watchers are told about the new sign-in")
        .unwrap();
    assert_eq!(account.borrow().as_deref(), Some("42"));
    wait_signed_in(&auth).await;
}

#[tokio::test]
async fn token_without_a_newer_scope_asks_to_sign_in_again() {
    let mut scopes = crate::twitch::MVP_SCOPES.to_vec();
    scopes.retain(|s| *s != "bits:read");
    let auth = TwitchAuth::new(
        "client".into(),
        "http://127.0.0.1:1",
        tls::https_client(tls::client_config().unwrap()),
        store_with(
            json!({"client_id":"client","access_token":"a","refresh_token":"r",
                          "user_id":"42","login":"streamer","scopes":scopes}),
        ),
    );
    assert_eq!(
        auth.status(),
        AuthStatus::Failed {
            code: "twitch.scopes_missing".into()
        }
    );
    assert!(auth.token().is_some(), "chat keeps using the old token");
}

#[tokio::test]
async fn logout_during_refresh_stays_signed_out() {
    let app = Router::new().route(
        "/token",
        post(|| async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            Json(json!({"access_token":"access-2","refresh_token":"refresh-2"}))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let store = store_with(
        json!({"client_id":"client","access_token":"access-1","refresh_token":"refresh-1",
               "user_id":"42","login":"streamer","scopes":[]}),
    );
    let auth = auth(&base, store.clone());

    let refreshing = tokio::spawn({
        let auth = auth.clone();
        async move { auth.refresh("access-1").await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    auth.logout().unwrap();

    assert_eq!(refreshing.await.unwrap(), Err(AuthError::SignInRequired));
    assert!(auth.token().is_none());
    assert_eq!(auth.status(), AuthStatus::SignedOut);
    assert!(
        store.value.lock().unwrap().is_none(),
        "nothing written back after logout"
    );
}

/// Fake id.twitch.tv for races: a refresh answers after `refresh_delay`; a device poll signs in at once.
async fn racing_oauth(refresh_delay: Duration) -> String {
    let app = Router::new()
        // Reads the body: a server that leaves it unread closes the connection, which the client may reuse.
        .route("/device", post(|Form(_): Form<HashMap<String, String>>| async {
            Json(json!({"device_code":"dev","user_code":"ABCD-EFGH","verification_uri":"https://www.twitch.tv/activate","expires_in":30,"interval":1}))
        }))
        .route("/token", post(move |Form(f): Form<HashMap<String, String>>| async move {
            if f.get("grant_type").map(String::as_str) == Some("refresh_token") {
                tokio::time::sleep(refresh_delay).await;
                Json(json!({"access_token":"access-2","refresh_token":"refresh-2"}))
            } else {
                Json(json!({"access_token":"access-new","refresh_token":"refresh-new"}))
            }
        }))
        .route("/validate", get(|| async { Json(json!({"user_id":"42","login":"streamer","scopes":crate::twitch::MVP_SCOPES})) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

fn signed_in_store() -> Arc<MemoryStore> {
    store_with(
        json!({"client_id":"client","access_token":"access-1","refresh_token":"refresh-1",
               "user_id":"42","login":"streamer","scopes":crate::twitch::MVP_SCOPES}),
    )
}

async fn wait_for_access(auth: &TwitchAuth, access: &str) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while auth
            .token()
            .is_none_or(|t| t.access.expose_secret() != access)
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never got {access}"));
}

#[tokio::test]
async fn a_sign_in_finishing_during_a_refresh_is_the_token_kept() {
    let store = signed_in_store();
    let auth = auth(
        &racing_oauth(Duration::from_millis(1500)).await,
        store.clone(),
    );
    // The device poll answers after its 1 s interval, while the refresh is still waiting.
    auth.start_login(&[]).await.unwrap();
    let refreshing = tokio::spawn({
        let auth = auth.clone();
        async move { auth.refresh("access-1").await }
    });
    refreshing.await.unwrap().unwrap();
    wait_for_access(&auth, "access-new").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(auth.token().unwrap().access.expose_secret(), "access-new");
    assert!(
        store
            .value
            .lock()
            .unwrap()
            .as_deref()
            .unwrap()
            .contains("refresh-new")
    );
}

/// A store whose writes take a while and say when one starts, to cancel a sign-in in the middle of its write.
struct SlowStore {
    inner: MemoryStore,
    writing: std::sync::atomic::AtomicBool,
    /// Makes every write after the first one fail.
    fail_later: bool,
}

impl crate::secrets::SecretStore for SlowStore {
    fn read(&self) -> Result<Option<String>, crate::secrets::SecretStoreError> {
        self.inner.read()
    }
    fn write(&self, value: &str) -> Result<(), crate::secrets::SecretStoreError> {
        self.writing.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(300));
        let written = self.inner.write(value);
        if self.fail_later {
            self.inner.fail_writes.store(true, Ordering::SeqCst);
        }
        written
    }
    fn delete(&self) -> Result<(), crate::secrets::SecretStoreError> {
        self.inner.delete()
    }
}

#[tokio::test]
async fn cancelling_a_sign_in_while_its_token_is_written_leaves_the_earlier_one_stored() {
    for earlier in [Some("refresh-1"), None] {
        let inner = MemoryStore::default();
        if earlier.is_some() {
            *inner.value.lock().unwrap() = signed_in_store().value.lock().unwrap().clone();
        }
        let store = Arc::new(SlowStore {
            inner,
            writing: false.into(),
            fail_later: false,
        });
        let auth = TwitchAuth::new(
            "client".into(),
            &racing_oauth(Duration::ZERO).await,
            tls::https_client(tls::client_config().unwrap()),
            store.clone(),
        );
        let mut account = auth.account();
        auth.start_login(&[]).await.unwrap();
        until("the token write", || store.writing.load(Ordering::SeqCst)).await;
        auth.cancel_login();
        tokio::time::sleep(Duration::from_millis(800)).await;

        let stored = store.inner.value.lock().unwrap().clone();
        match earlier {
            Some(refresh) => {
                let stored = stored.expect("the earlier token stays stored");
                assert!(stored.contains(refresh) && !stored.contains("refresh-new"));
                assert_eq!(auth.token().unwrap().access.expose_secret(), "access-1");
                assert_eq!(account.borrow_and_update().as_deref(), Some("42"));
            }
            None => {
                assert!(
                    stored.is_none(),
                    "a cancelled sign-in leaves nothing stored"
                );
                assert!(auth.token().is_none());
                assert_eq!(*account.borrow_and_update(), None);
            }
        }
    }
}

#[tokio::test]
async fn a_cancelled_sign_in_is_removed_when_the_earlier_token_cannot_be_put_back() {
    let inner = MemoryStore::default();
    *inner.value.lock().unwrap() = signed_in_store().value.lock().unwrap().clone();
    let store = Arc::new(SlowStore {
        inner,
        writing: false.into(),
        fail_later: true,
    });
    let auth = TwitchAuth::new(
        "client".into(),
        &racing_oauth(Duration::ZERO).await,
        tls::https_client(tls::client_config().unwrap()),
        store.clone(),
    );
    auth.start_login(&[]).await.unwrap();
    until("the token write", || store.writing.load(Ordering::SeqCst)).await;
    auth.cancel_login();
    // Three failed tries of 300 ms each, then the delete.
    until("the cancelled token is removed", || {
        store.inner.value.lock().unwrap().is_none()
    })
    .await;

    assert_eq!(
        auth.token().unwrap().access.expose_secret(),
        "access-1",
        "this run stays signed in"
    );
}

#[tokio::test]
async fn a_refresh_survives_a_sign_in_started_meanwhile() {
    let store = signed_in_store();
    let auth = auth(
        &racing_oauth(Duration::from_millis(300)).await,
        store.clone(),
    );
    let refreshing = tokio::spawn({
        let auth = auth.clone();
        async move { auth.refresh("access-1").await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    auth.start_login(&[]).await.unwrap();
    // The spent refresh token is replaced, not lost while the new sign-in waits for approval.
    assert_eq!(refreshing.await.unwrap(), Ok(()));
    assert_eq!(auth.token().unwrap().access.expose_secret(), "access-2");
    assert!(matches!(auth.status(), AuthStatus::Pending { .. }));
    wait_for_access(&auth, "access-new").await;
    assert!(
        store
            .value
            .lock()
            .unwrap()
            .as_deref()
            .unwrap()
            .contains("refresh-new")
    );
}

#[tokio::test]
async fn a_refresh_finishes_when_its_caller_goes_away() {
    let store = signed_in_store();
    let auth = auth(
        &racing_oauth(Duration::from_millis(300)).await,
        store.clone(),
    );
    let refreshing = tokio::spawn({
        let auth = auth.clone();
        async move { auth.refresh("access-1").await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    refreshing.abort();
    wait_for_access(&auth, "access-2").await;
    until("the new pair stored", || {
        store
            .value
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|v| v.contains("refresh-2"))
    })
    .await;
}

#[tokio::test]
async fn a_response_over_the_size_cap_is_an_invalid_response() {
    let padding = "a".repeat(MAX_BODY + 1);
    let app = Router::new().route(
        "/validate",
        get(move || {
            let padding = padding.clone();
            async move { Json(json!({"user_id":"42","login":"streamer","scopes":[],"pad":padding})) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let auth = auth(&base, signed_in_store());
    assert_eq!(auth.revalidate().await, Err(AuthError::InvalidResponse));
}

#[tokio::test]
async fn logout_reports_a_token_it_could_not_delete() {
    let store = signed_in_store();
    let auth = auth("http://127.0.0.1:1", store.clone());
    store.fail_deletes.store(true, Ordering::SeqCst);
    assert_eq!(auth.logout(), Err(AuthError::StorageFailed));
    assert!(auth.token().is_none(), "signed out in memory all the same");
    assert_eq!(auth.status(), AuthStatus::SignedOut);
}

#[tokio::test(start_paused = true)]
async fn a_request_without_an_answer_fails_as_unreachable() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    // Accepts and never answers.
    tokio::spawn(async move {
        let mut held = Vec::new();
        loop {
            held.push(listener.accept().await.unwrap());
        }
    });
    let auth = auth(&base, Arc::new(MemoryStore::default()));
    let started = tokio::time::Instant::now();
    assert_eq!(
        auth.start_login(&[]).await.unwrap_err(),
        AuthError::Unreachable
    );
    assert!(started.elapsed() >= REQUEST_TIMEOUT);
}

/// Fake id.twitch.tv for sign-in attempts: each `/device` gets the next device code (`dev1`, `dev2`, …) and
/// can be held or refused; `/token` stays pending and counts the polls per device code.
#[derive(Clone, Default)]
struct Attempts {
    devices: Arc<AtomicU32>,
    polls: Arc<std::sync::Mutex<HashMap<String, u32>>>,
    /// `/device` answers only once this is notified.
    hold: Option<Arc<tokio::sync::Notify>>,
    /// Notified as each `/device` request arrives.
    arrived: Arc<tokio::sync::Notify>,
    /// What `/device` answers from the second request on.
    refuse_after_first: Option<StatusCode>,
    expires_in: u64,
    interval: u64,
}

impl Attempts {
    fn polls(&self, device_code: &str) -> u32 {
        self.polls
            .lock()
            .unwrap()
            .get(device_code)
            .copied()
            .unwrap_or(0)
    }
}

async fn attempts_oauth(a: Attempts) -> String {
    let device = {
        let a = a.clone();
        move || {
            let a = a.clone();
            async move {
                a.arrived.notify_one();
                if let Some(hold) = &a.hold {
                    hold.notified().await;
                }
                let n = a.devices.fetch_add(1, Ordering::SeqCst) + 1;
                if let Some(status) = a.refuse_after_first.filter(|_| n > 1) {
                    return status.into_response();
                }
                Json(
                    json!({"device_code": format!("dev{n}"), "user_code": format!("CODE-{n}"),
                    "verification_uri": "https://www.twitch.tv/activate",
                    "expires_in": a.expires_in, "interval": a.interval}),
                )
                .into_response()
            }
        }
    };
    let token = move |Form(f): Form<HashMap<String, String>>| {
        let a = a.clone();
        async move {
            let code = f.get("device_code").cloned().unwrap_or_default();
            *a.polls.lock().unwrap().entry(code).or_default() += 1;
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"message":"authorization_pending"})),
            )
        }
    };
    let app = Router::new()
        .route("/device", post(device))
        .route("/token", post(token));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

/// One answer of the scripted fake id.twitch.tv.
#[derive(Clone, Copy)]
enum Reply {
    Pending,
    Refused,
    /// A Twitch outage with a page instead of JSON.
    Outage,
    /// 429.
    Busy,
    /// Headers go out, then the connection drops.
    Cut,
    Tokens,
    Identity,
}

fn reply(r: Reply) -> axum::response::Response {
    match r {
        Reply::Pending => (
            StatusCode::BAD_REQUEST,
            Json(json!({"message":"authorization_pending"})),
        )
            .into_response(),
        Reply::Refused => (
            StatusCode::BAD_REQUEST,
            Json(json!({"message":"authorization_declined"})),
        )
            .into_response(),
        Reply::Outage => (StatusCode::SERVICE_UNAVAILABLE, "<html>down</html>").into_response(),
        Reply::Busy => StatusCode::TOO_MANY_REQUESTS.into_response(),
        Reply::Cut => axum::body::Body::from_stream(futures_util::stream::once(async {
            Err::<Bytes, _>(std::io::Error::other("cut"))
        }))
        .into_response(),
        Reply::Tokens => {
            Json(json!({"access_token":"access-1","refresh_token":"refresh-1"})).into_response()
        }
        Reply::Identity => {
            Json(json!({"user_id":"42","login":"streamer","scopes":crate::twitch::MVP_SCOPES}))
                .into_response()
        }
    }
}

/// Fake id.twitch.tv that answers `/token` polls and `/validate` with the next reply of each script; the
/// last reply repeats.
async fn scripted_oauth(token: Vec<Reply>, validate: Vec<Reply>) -> String {
    fn next(script: &std::sync::Mutex<Vec<Reply>>) -> axum::response::Response {
        let mut script = script.lock().unwrap();
        let r = if script.len() > 1 {
            script.remove(0)
        } else {
            script[0]
        };
        reply(r)
    }
    let token = Arc::new(std::sync::Mutex::new(token));
    let validate = Arc::new(std::sync::Mutex::new(validate));
    let app = Router::new()
        .route("/device", post(|Form(_): Form<HashMap<String, String>>| async {
            Json(json!({"device_code":"dev","user_code":"ABCD-EFGH","verification_uri":"https://www.twitch.tv/activate","expires_in":30,"interval":0}))
        }))
        .route("/token", post(move |Form(_): Form<HashMap<String, String>>| async move { next(&token) }))
        .route("/validate", get(move || async move { next(&validate) }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

#[tokio::test]
async fn a_sign_in_keeps_waiting_through_temporary_errors() {
    use Reply::*;
    let store = Arc::new(MemoryStore::default());
    let auth = auth(
        &scripted_oauth(
            vec![Outage, Cut, Busy, Pending, Tokens],
            vec![Cut, Outage, Busy, Identity],
        )
        .await,
        store.clone(),
    );
    auth.start_login(crate::twitch::MVP_SCOPES).await.unwrap();
    until("signed in", || {
        matches!(auth.status(), AuthStatus::SignedIn { .. })
    })
    .await;
    assert!(
        store
            .value
            .lock()
            .unwrap()
            .as_deref()
            .unwrap()
            .contains("refresh-1")
    );
}

#[tokio::test]
async fn a_refused_sign_in_still_fails() {
    use Reply::*;
    let auth = auth(
        &scripted_oauth(vec![Pending, Refused], vec![Identity]).await,
        Arc::new(MemoryStore::default()),
    );
    auth.start_login(&[]).await.unwrap();
    until("the refusal", || {
        matches!(auth.status(), AuthStatus::Failed { .. })
    })
    .await;
    assert_eq!(
        auth.status(),
        AuthStatus::Failed {
            code: "twitch.sign_in_refused".into()
        }
    );
}

/// Waits (up to 10 s) until `done`.
async fn until(what: &str, done: impl Fn() -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
}

fn pending_code(auth: &TwitchAuth) -> Option<String> {
    match auth.status() {
        AuthStatus::Pending { user_code, .. } => Some(user_code),
        _ => None,
    }
}

#[tokio::test]
async fn a_logout_while_twitch_answers_the_device_request_wins() {
    let hold = Arc::new(tokio::sync::Notify::new());
    let fake = Attempts {
        hold: Some(hold.clone()),
        expires_in: 30,
        ..Attempts::default()
    };
    let auth = auth(
        &attempts_oauth(fake.clone()).await,
        Arc::new(MemoryStore::default()),
    );
    let started = tokio::spawn({
        let auth = auth.clone();
        async move { auth.start_login(&[]).await }
    });
    fake.arrived.notified().await;
    auth.logout().unwrap();
    hold.notify_one();
    assert!(matches!(
        started.await.unwrap(),
        Err(AuthError::SignInExpired)
    ));
    assert_eq!(auth.status(), AuthStatus::SignedOut);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(fake.polls("dev1"), 0, "never polled");
}

#[tokio::test]
async fn a_newer_sign_in_stops_the_older_one_and_a_failed_one_leaves_no_old_code() {
    let fake = Attempts {
        expires_in: 30,
        ..Attempts::default()
    };
    let auth = auth(
        &attempts_oauth(fake.clone()).await,
        Arc::new(MemoryStore::default()),
    );
    auth.start_login(&[]).await.unwrap();
    until("a first poll", || fake.polls("dev1") >= 1).await;
    auth.start_login(&[]).await.unwrap();
    assert_eq!(pending_code(&auth).as_deref(), Some("CODE-2"));
    let first = fake.polls("dev1");
    until("the newer sign-in polling twice", || {
        fake.polls("dev2") >= 2
    })
    .await;
    assert!(
        fake.polls("dev1") <= first + 1,
        "the older sign-in stopped asking (one poll may already have been on its way)"
    );

    // A newer sign-in whose device request fails: the older code is not left showing. Only a refusal blames the
    // Client ID; a busy or broken Twitch can be asked again.
    for (status, error) in [
        (StatusCode::BAD_REQUEST, AuthError::SignInRefused),
        (StatusCode::TOO_MANY_REQUESTS, AuthError::Unreachable),
        (StatusCode::SERVICE_UNAVAILABLE, AuthError::Unreachable),
    ] {
        let refusing = Attempts {
            refuse_after_first: Some(status),
            expires_in: 30,
            ..Attempts::default()
        };
        let auth = super::tests::auth(
            &attempts_oauth(refusing).await,
            Arc::new(MemoryStore::default()),
        );
        auth.start_login(&[]).await.unwrap();
        assert_eq!(pending_code(&auth).as_deref(), Some("CODE-1"));
        assert_eq!(auth.start_login(&[]).await.unwrap_err(), error, "{status}");
        assert_eq!(pending_code(&auth), None);
    }
}

#[tokio::test]
async fn an_expired_code_is_never_polled_and_a_huge_lifetime_is_capped() {
    // Expires before the first poll would go out.
    let fake = Attempts {
        expires_in: 1,
        interval: 5,
        ..Attempts::default()
    };
    let auth = auth(
        &attempts_oauth(fake.clone()).await,
        Arc::new(MemoryStore::default()),
    );
    auth.start_login(&[]).await.unwrap();
    until("the code to expire", || {
        matches!(auth.status(), AuthStatus::Failed { .. })
    })
    .await;
    assert_eq!(fake.polls("dev1"), 0);
    assert_eq!(
        auth.status(),
        AuthStatus::Failed {
            code: "twitch.sign_in_expired".into()
        }
    );

    let huge = Attempts {
        expires_in: u64::MAX,
        ..Attempts::default()
    };
    let auth = super::tests::auth(
        &attempts_oauth(huge.clone()).await,
        Arc::new(MemoryStore::default()),
    );
    auth.start_login(&[]).await.unwrap();
    until("a poll", || huge.polls("dev1") >= 1).await;
    assert_eq!(pending_code(&auth).as_deref(), Some("CODE-1"));
    assert_eq!(code_lifetime(u64::MAX), DEVICE_CODE_LIFETIME);
    assert_eq!(code_lifetime(5), Duration::from_secs(5));
}
