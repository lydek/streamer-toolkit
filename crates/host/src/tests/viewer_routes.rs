//! 觀眾清單 routes: search, filter and paging over the viewer directory, and the role sync against a fake Helix.
use super::*;
use axum::{Json, extract::Query, routing::get};
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicU16, Ordering},
    },
};

/// A stored sign-in for client ID `cid`, user 42, with these scopes.
struct SignedIn(&'static [&'static str]);
impl SecretStore for SignedIn {
    fn read(&self) -> Result<Option<String>, SecretStoreError> {
        Ok(Some(
            serde_json::json!({
                "client_id": "cid", "access_token": "a", "refresh_token": "r",
                "user_id": "42", "login": "me", "scopes": self.0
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

const SCOPES: &[&str] = &[
    "moderation:read",
    "channel:read:vips",
    "channel:read:subscriptions",
];

#[derive(Clone, Default)]
struct Channel {
    /// Status the subscriber list answers with; 0: the list.
    subscriptions_status: Arc<AtomicU16>,
    broadcaster_type: Arc<Mutex<String>>,
}

async fn fake_helix(channel: Channel) -> String {
    let kind = channel.broadcaster_type.clone();
    let status = channel.subscriptions_status.clone();
    let list = |ids: &[&str]| {
        serde_json::json!({ "data": ids.iter().map(|id| serde_json::json!({ "user_id": id })).collect::<Vec<_>>(),
                            "pagination": {} })
    };
    let app = axum::Router::new()
        .route(
            "/users",
            get(move || {
                let kind = kind.lock().unwrap().clone();
                async move { Json(serde_json::json!({ "data": [{ "id": "42", "broadcaster_type": kind }] })) }
            }),
        )
        // Two pages, to follow the cursor.
        .route(
            "/moderation/moderators",
            get(move |Query(q): Query<HashMap<String, String>>| async move {
                assert_eq!(q["broadcaster_id"], "42");
                Json(match q.get("after").map(String::as_str) {
                    None => serde_json::json!({ "data": [{ "user_id": "1" }], "pagination": { "cursor": "a+b=" } }),
                    Some(after) => {
                        assert_eq!(after, "a+b=", "the cursor arrives as it was given");
                        list(&["2", "999"])
                    }
                })
            }),
        )
        .route(
            "/channels/vips",
            get(move || async move { Json(list(&["3"])) }),
        )
        .route(
            "/subscriptions",
            get(move || {
                let status = status.load(Ordering::SeqCst);
                async move {
                    match status {
                        0 => Ok(Json(list(&["1", "4"]))),
                        code => Err(StatusCode::from_u16(code).unwrap()),
                    }
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

/// A signed-in Host whose directory holds viewers 1–5 (1 seen longest ago), viewer 5 an old VIP and viewer 2 the broadcaster.
async fn app_with_viewers(channel: &Channel, scopes: &'static [&'static str]) -> Router {
    app_with_viewers_db(channel, scopes).await.0
}

/// [`app_with_viewers`] with its database, for a test that stores more.
async fn app_with_viewers_db(
    channel: &Channel,
    scopes: &'static [&'static str],
) -> (Router, sqlx::SqlitePool) {
    let tmp = db_tempdir();
    let dir = tmp.path().to_path_buf();
    toolkit_core::settings::update(&dir, |s| s.twitch_client_id = "cid".into()).unwrap();
    let mut config = test_config();
    config.db = db::open(&dir).await.unwrap();
    for (id, login, name, vip, broadcaster) in [
        ("1", "mod_one", "阿凱", false, false),
        ("2", "mod_two", "Berry", false, true),
        ("3", "vip_one", "小魚", false, false),
        ("4", "sub_one", "橘子", false, false),
        ("5", "old_vip", "old_vip", true, false),
    ] {
        sqlx::query(
            "INSERT INTO viewers (twitch_user_id, login, display_name, vip, broadcaster, first_seen_at, last_seen_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(login)
        .bind(name)
        .bind(vip)
        .bind(broadcaster)
        .bind(format!("2026-11-0{id}T10:00:00.000000Z"))
        .bind(format!("2026-11-0{id}T10:00:00.000000Z"))
        .execute(&config.db)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO chat_messages (id, twitch_message_id, user_id, payload, sent_at) \
         VALUES ('a', 'm1', '1', ?, strftime('%Y-%m-%dT%H:%M:%f000Z', 'now'))",
    )
    .bind(
        serde_json::json!({
            "userId": "1", "userLogin": "mod_one", "userName": "阿凱", "color": null,
            "text": "嗨", "fragments": [], "badges": [], "highlighted": false
        })
        .to_string(),
    )
    .execute(&config.db)
    .await
    .unwrap();
    config.data_dir = dir;
    keep_alive(&mut config, tmp);
    config.twitch_secrets = Arc::new(SignedIn(scopes));
    config.twitch.helix = fake_helix(channel.clone()).await;
    let db = config.db.clone();
    (host_app(config), db)
}

async fn call(app: &Router, method: Method, uri: &str) -> (StatusCode, serde_json::Value) {
    send(app, method, uri, None).await
}

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let mut req = get_req(uri, "127.0.0.1:47810")
        .method(method)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
    if body.is_some() {
        req = req.header(header::CONTENT_TYPE, "application/json");
    }
    let req = req
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let body = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or_default())
}

fn ids(list: &serde_json::Value) -> Vec<&str> {
    list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["twitch_user_id"].as_str().unwrap())
        .collect()
}

/// The roles of viewer `id` as the list gives them: moderator, VIP, subscriber.
fn roles(list: &serde_json::Value, id: &str) -> [bool; 3] {
    let v = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["twitch_user_id"] == id)
        .unwrap();
    ["moderator", "vip", "subscriber"].map(|k| v[k].as_bool().unwrap())
}

#[tokio::test]
async fn the_list_searches_filters_and_pages_together_most_recently_seen_first() {
    let app = app_with_viewers(&Channel::default(), SCOPES).await;
    let get_list = async |query: &str| {
        let (status, body) = call(&app, Method::GET, &format!("/api/admin/viewers{query}")).await;
        assert_eq!(status, StatusCode::OK, "{query}");
        body
    };
    let all = get_list("").await;
    assert_eq!(ids(&all), ["5", "4", "3", "2", "1"]);
    assert_eq!((&all["matching"], &all["total"]), (&5.into(), &5.into()));
    assert_eq!(all["show_checkins"], true);
    // Per-viewer counts are on the counters page only.
    assert!(all.get("counter_name").is_none());
    assert!(all["items"][0].get("count").is_none());

    let second = get_list("?limit=2&offset=2").await;
    assert_eq!(ids(&second), ["3", "2"]);
    assert_eq!(second["matching"], 5);

    // By login or name, ASCII letters ignoring case; `_` is not a wildcard.
    let mods = get_list("?search=MOD_&limit=1&offset=1").await;
    assert_eq!(ids(&mods), ["1"]);
    assert_eq!((&mods["matching"], &mods["total"]), (&2.into(), &5.into()));
    assert_eq!(ids(&get_list("?search=%E5%B0%8F").await), ["3"]);
    assert_eq!(ids(&get_list("?search=d%25").await), Vec::<&str>::new());

    assert_eq!(ids(&get_list("?role=vip").await), ["5"]);
    let broadcaster = get_list("?role=broadcaster").await;
    assert_eq!(ids(&broadcaster), ["2"]);
    assert_eq!(broadcaster["items"][0]["broadcaster"], true);
    assert_eq!(all["items"][0]["broadcaster"], false);
    assert_eq!(
        ids(&get_list("?role=vip&search=mod").await),
        Vec::<&str>::new()
    );

    for bad in [
        "?role=admin",
        "?limit=0",
        "?limit=201",
        "?offset=-1",
        "?sort=counter",
        "?order=up",
    ] {
        let (status, body) = call(&app, Method::GET, &format!("/api/admin/viewers{bad}")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(body["code"], "viewers.invalid_query", "{bad}");
    }
}

#[tokio::test]
async fn the_list_sorts_by_each_column_in_both_directions() {
    let (app, db) = app_with_viewers_db(&Channel::default(), SCOPES).await;
    // Viewer 2 checked in three times, viewer 4 once, the rest never.
    for (id, total) in [("2", 3), ("4", 1)] {
        sqlx::query(
            "INSERT INTO checkin_viewers (id, twitch_user_id, user_login, user_name, created_at, updated_at, baseline_total) \
             VALUES (?1, ?1, ?1, ?1, '2026-11-01T00:00:00Z', '2026-11-01T00:00:00Z', ?2)",
        )
        .bind(id)
        .bind(total)
        .execute(&db)
        .await
        .unwrap();
    }
    for (query, expected) in [
        ("", ["5", "4", "3", "2", "1"]),
        ("?sort=last_seen&order=desc", ["5", "4", "3", "2", "1"]),
        ("?sort=last_seen&order=asc", ["1", "2", "3", "4", "5"]),
        // Berry, old_vip, 小魚, 橘子, 阿凱: ASCII letters ignoring case, then by code point.
        ("?sort=viewer&order=asc", ["2", "5", "3", "4", "1"]),
        ("?sort=viewer&order=desc", ["1", "4", "3", "5", "2"]),
        ("?sort=checkins", ["2", "4", "5", "3", "1"]),
        ("?sort=checkins&order=asc", ["5", "3", "1", "4", "2"]),
    ] {
        let (status, body) = call(&app, Method::GET, &format!("/api/admin/viewers{query}")).await;
        assert_eq!(status, StatusCode::OK, "{query}");
        assert_eq!(ids(&body), expected, "{query}");
        assert_eq!(body["matching"], 5, "{query}");
    }
    // The order is over all viewers, not within a page.
    let path = "/api/admin/viewers?sort=checkins&order=desc&limit=2&offset=1";
    let (_, body) = call(&app, Method::GET, path).await;
    assert_eq!(ids(&body), ["4", "5"]);
    let (status, _) = call(&app, Method::GET, "/api/admin/viewers?limit=200").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn new_since_lists_the_viewers_first_seen_from_then_on_and_tells_who_chatted_first() {
    let (app, db) = app_with_viewers_db(&Channel::default(), SCOPES).await;
    // 3 wrote their first message before the time asked for, 4 after it, and 5 one only in a partner channel's Shared
    // Chat. Now, not in November: the Host deletes messages past their retention.
    let now = toolkit_core::time::micros(toolkit_core::time::Timestamp::now());
    for (n, id, at, shared) in [
        ("b", "3", "2026-11-03T09:00:00.000000Z", None),
        ("c", "4", now.as_str(), None),
        ("d", "5", now.as_str(), Some("9")),
    ] {
        sqlx::query(
            "INSERT INTO chat_messages (id, twitch_message_id, user_id, payload, first_chat, sent_at) \
             VALUES (?1, ?1, ?2, ?3, 1, ?4)",
        )
        .bind(n)
        .bind(id)
        .bind(serde_json::json!({ "sharedFrom": shared }).to_string())
        .bind(at)
        .execute(&db)
        .await
        .unwrap();
    }
    // Seen again later: still first seen on the 3rd.
    sqlx::query("UPDATE viewers SET last_seen_at = '2026-11-09T00:00:00.000000Z' WHERE twitch_user_id = '3'")
        .execute(&db)
        .await
        .unwrap();
    // The time as a browser writes it, in the streamer's own offset.
    let path = "/api/admin/viewers?sort=first_seen&new_since=2026-11-03T18:00:00.000%2B08:00";
    let (status, body) = call(&app, Method::GET, path).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(ids(&body), ["5", "4", "3"]);
    assert_eq!((&body["matching"], &body["total"]), (&3.into(), &5.into()));
    assert_eq!(
        body["items"][2]["first_seen_at"],
        "2026-11-03T10:00:00.000Z"
    );
    let first = |i: usize| body["items"][i]["first_chat"].as_bool().unwrap();
    assert_eq!([first(0), first(1), first(2)], [false, true, false]);

    let (status, body) = call(&app, Method::GET, "/api/admin/viewers?new_since=today").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "viewers.invalid_query");
}

#[tokio::test]
async fn with_check_ins_off_a_sort_by_them_falls_back_to_last_seen_and_keeps_the_direction() {
    let (app, _db) = app_with_viewers_db(&Channel::default(), SCOPES).await;
    let off = Some(serde_json::json!({ "enabled": false }));
    let (status, _) = send(&app, Method::PUT, "/api/admin/modules/checkin", off).await;
    assert!(status.is_success(), "{status}");
    for (query, expected) in [
        ("?sort=checkins", ["5", "4", "3", "2", "1"]),
        ("?sort=checkins&order=asc", ["1", "2", "3", "4", "5"]),
    ] {
        let (status, body) = call(&app, Method::GET, &format!("/api/admin/viewers{query}")).await;
        assert_eq!(status, StatusCode::OK, "{query}");
        assert_eq!(ids(&body), expected, "{query}");
    }
}

#[tokio::test]
async fn a_sync_sets_the_roles_the_lists_give_and_a_failed_one_changes_nothing() {
    let channel = Channel::default();
    *channel.broadcaster_type.lock().unwrap() = "affiliate".into();
    let app = app_with_viewers(&channel, SCOPES).await;

    channel.subscriptions_status.store(500, Ordering::SeqCst);
    let (status, body) = call(&app, Method::POST, "/api/admin/viewers/sync").await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(body["code"], "twitch.request_refused");
    let (_, list) = call(&app, Method::GET, "/api/admin/viewers").await;
    assert_eq!(roles(&list, "5"), [false, true, false], "as before");
    assert_eq!(roles(&list, "1"), [false, false, false]);

    channel.subscriptions_status.store(0, Ordering::SeqCst);
    let (status, body) = call(&app, Method::POST, "/api/admin/viewers/sync").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // 999 is on a list but was never seen: not added.
    assert_eq!(body["viewers"], 5);
    let (_, list) = call(&app, Method::GET, "/api/admin/viewers").await;
    assert_eq!(roles(&list, "1"), [true, false, true]);
    assert_eq!(roles(&list, "2"), [true, false, false]);
    assert_eq!(roles(&list, "3"), [false, true, false]);
    assert_eq!(roles(&list, "4"), [false, false, true]);
    assert_eq!(roles(&list, "5"), [false, false, false], "no longer a VIP");

    // Neither affiliate nor partner: no subscriber list to read, so a refusing one does not matter.
    channel.broadcaster_type.lock().unwrap().clear();
    channel.subscriptions_status.store(400, Ordering::SeqCst);
    let (status, _) = call(&app, Method::POST, "/api/admin/viewers/sync").await;
    assert_eq!(status, StatusCode::OK);
    let (_, list) = call(&app, Method::GET, "/api/admin/viewers").await;
    assert_eq!(roles(&list, "4"), [false, false, false]);

    let app = app_with_viewers(&channel, &["moderation:read", "channel:read:subscriptions"]).await;
    let (status, body) = call(&app, Method::POST, "/api/admin/viewers/sync").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "twitch.scope_required");
}

#[tokio::test]
async fn a_back_fill_and_a_deduction_show_in_the_details_and_the_histories() {
    let app = app_with_viewers(&Channel::default(), SCOPES).await;
    let details = async |id: &str| {
        let (status, body) = call(&app, Method::GET, &format!("/api/admin/viewers/{id}")).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    };
    let before = details("1").await;
    assert_eq!(before["first_seen_at"], "2026-11-01T10:00:00.000Z");
    assert_eq!(before["broadcaster"], false);
    assert_eq!(details("2").await["broadcaster"], true);
    assert_eq!(before["checkin"]["viewer_id"], serde_json::Value::Null);
    assert_eq!(before["checkin"]["total"], 0);
    assert_eq!(before["history"], serde_json::json!([]));

    // Never checked in: the check-in module's viewer is made on the way to the first back-fill, once.
    let ensure = "/api/admin/viewers/1/checkin-viewer";
    let (status, made) = call(&app, Method::POST, ensure).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    assert_eq!(call(&app, Method::POST, ensure).await.1, made);
    let checkin = format!(
        "/api/admin/checkin/viewers/{}",
        made["id"].as_str().unwrap()
    );
    let day = serde_json::json!({ "dates": ["2026-11-02"] });
    for added in [1, 0] {
        let (_, body) = send(
            &app,
            Method::POST,
            &format!("{checkin}/check-ins"),
            Some(day.clone()),
        )
        .await;
        assert_eq!(body["added"], added);
    }
    let (status, _) = send(
        &app,
        Method::POST,
        &format!("{checkin}/deductions"),
        Some(serde_json::json!({ "amount": 1, "reason": "換獎品" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let after = details("1").await;
    assert_eq!(after["checkin"]["viewer_id"], made["id"]);
    assert_eq!(
        (
            &after["checkin"]["total"],
            &after["checkin"]["available"],
            &after["checkin"]["stamps"]
        ),
        (&1.into(), &0.into(), &1.into())
    );
    let history = &after["history"];
    assert_eq!(history.as_array().unwrap().len(), 2);
    assert_eq!(
        (
            &history[0]["kind"],
            &history[0]["amount"],
            &history[0]["reason"]
        ),
        (&"deduction".into(), &1.into(), &"換獎品".into())
    );
    assert_eq!(
        (&history[1]["kind"], &history[1]["business_day"]),
        (&"check_in".into(), &"2026-11-02".into())
    );
    assert_eq!(history[1]["backfilled"], true);
    assert_eq!(
        &call(&app, Method::GET, "/api/admin/viewers/history")
            .await
            .1,
        history
    );
    assert_eq!(
        details("2").await["history"],
        serde_json::json!([]),
        "only their own"
    );
    let (_, list) = call(&app, Method::GET, "/api/admin/viewers").await;
    assert_eq!(list["items"][4]["checkins"], 1);

    // Today's check-in is told apart whatever day the Host counts it on.
    let (_, today) = send(
        &app,
        Method::POST,
        &format!("{checkin}/check-ins"),
        Some(serde_json::json!({ "dates": [] })),
    )
    .await;
    assert_eq!(today["added"], 1);
    assert_eq!(details("1").await["history"][0]["backfilled"], false);

    let close = serde_json::json!({ "enabled": false, "close": true });
    let (status, _) = send(&app, Method::PUT, "/api/admin/modules/checkin", Some(close)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(details("1").await["checkin"], serde_json::Value::Null);

    for (method, uri) in [
        (Method::GET, "/api/admin/viewers/404404"),
        (Method::POST, "/api/admin/viewers/404404/checkin-viewer"),
    ] {
        let (status, body) = call(&app, method, uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(body["code"], "viewers.not_found", "{uri}");
    }
}

#[tokio::test]
async fn a_history_lists_only_the_latest_100_changes_newest_first() {
    let app = app_with_viewers(&Channel::default(), SCOPES).await;
    // 105 changes by hand: marked, unmarked, marked …
    for i in 0..105 {
        let body = serde_json::json!({ "test": i % 2 == 0 });
        let (status, _) = send(&app, Method::PUT, "/api/admin/viewers/3/test", Some(body)).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{i}");
    }
    let (_, details) = call(&app, Method::GET, "/api/admin/viewers/3").await;
    let (_, everyone) = call(&app, Method::GET, "/api/admin/viewers/history").await;
    for history in [&details["history"], &everyone] {
        let history = history.as_array().unwrap();
        assert_eq!(history.len(), 100);
        // The 105th change (index 104, marked) is first; the 5 oldest are the ones left out.
        assert_eq!(history[0]["kind"], "marked_test");
        assert_eq!(history[1]["kind"], "unmarked_test");
        assert_eq!(history[99]["kind"], "unmarked_test");
    }
}

#[tokio::test]
async fn a_test_account_leaves_the_rankings_and_deleting_keeps_the_check_ins() {
    let app = app_with_viewers(&Channel::default(), SCOPES).await;
    let get_json = async |uri: &str| {
        let (status, body) = call(&app, Method::GET, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        body
    };
    let (_, made) = call(&app, Method::POST, "/api/admin/viewers/1/checkin-viewer").await;
    let check_ins = format!(
        "/api/admin/checkin/viewers/{}/check-ins",
        made["id"].as_str().unwrap()
    );
    send(
        &app,
        Method::POST,
        &check_ins,
        Some(serde_json::json!({ "dates": ["2026-11-02"] })),
    )
    .await;
    let ranked = async || {
        let board = get_json("/api/admin/leaderboard").await;
        board["boards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["board"] == "checkins" && b["period"] == "all")
            .unwrap()["entries"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(ranked().await, 1);

    let mark = async |id: &str, test: bool| {
        let uri = format!("/api/admin/viewers/{id}/test");
        send(
            &app,
            Method::PUT,
            &uri,
            Some(serde_json::json!({ "test": test })),
        )
        .await
        .0
    };
    assert_eq!(mark("1", true).await, StatusCode::NO_CONTENT);
    assert_eq!(
        mark("1", true).await,
        StatusCode::NO_CONTENT,
        "again: no change"
    );
    assert_eq!(ranked().await, 0);
    assert_eq!(ids(&get_json("/api/admin/viewers?role=test").await), ["1"]);
    assert_eq!(get_json("/api/admin/viewers/1").await["test"], true);
    assert_eq!(mark("1", false).await, StatusCode::NO_CONTENT);
    assert_eq!(ranked().await, 1);
    let history = get_json("/api/admin/viewers/history").await;
    let kinds: Vec<_> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["unmarked_test", "marked_test", "check_in"]);

    assert_eq!(mark("1", true).await, StatusCode::NO_CONTENT);
    let (status, _) = call(&app, Method::DELETE, "/api/admin/viewers/1").await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(get_json("/api/admin/viewers").await["total"], 4);
    // The check-in stays, counted again now that nothing marks them; the list's history of them is gone.
    let checkins = get_json("/api/admin/checkin/viewers").await;
    assert_eq!(checkins["items"][0]["total"], 1);
    assert_eq!(ranked().await, 1);
    let history = get_json("/api/admin/viewers/history").await;
    assert_eq!(history.as_array().unwrap().len(), 1);
    assert_eq!(history[0]["kind"], "check_in");

    let (status, body) = call(&app, Method::DELETE, "/api/admin/viewers/1").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "viewers.not_found");
    assert_eq!(mark("1", true).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn custom_groups_tag_filter_and_are_kept_while_switched_off() {
    let app = app_with_viewers(&Channel::default(), SCOPES).await;
    let get_json = async |uri: &str| {
        let (status, body) = call(&app, Method::GET, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        body
    };
    let switch = async |on: bool| {
        let body = serde_json::json!({ "enabled": on, "close": true });
        let (status, _) = send(&app, Method::PUT, "/api/admin/modules/roles", Some(body)).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    };
    let add = async |name: &str, color: &str| {
        let body = serde_json::json!({ "name": name, "color": color });
        send(&app, Method::POST, "/api/admin/viewers/groups", Some(body)).await
    };
    switch(true).await;
    let (status, artist) = add("繪師", "#F472B6").await;
    assert_eq!(status, StatusCode::CREATED, "{artist}");
    assert_eq!(artist["color"], "#f472b6");
    let id = artist["id"].as_str().unwrap().to_owned();
    for (name, color, status, code) in [
        (" ", "#000000", 400, "viewers.invalid_group_name"),
        ("繪師", "#000000", 409, "viewers.group_name_taken"),
        ("VIP", "#000000", 409, "viewers.group_name_taken"),
        ("新", "red", 400, "viewers.invalid_color"),
    ] {
        let (got, body) = add(name, color).await;
        assert_eq!(
            (got.as_u16(), body["code"].as_str()),
            (status, Some(code)),
            "{name}"
        );
    }
    // Twenty at most.
    for n in 2..=20 {
        assert_eq!(
            add(&format!("組{n}"), "#000000").await.0,
            StatusCode::CREATED,
            "{n}"
        );
    }
    assert_eq!(
        add("第21組", "#000000").await.1["code"],
        "viewers.too_many_groups"
    );

    let membership = format!("/api/admin/viewers/1/groups/{id}");
    for _ in 0..2 {
        assert_eq!(
            call(&app, Method::PUT, &membership).await.0,
            StatusCode::NO_CONTENT
        );
    }
    let (status, body) = call(
        &app,
        Method::PUT,
        &format!("/api/admin/viewers/404404/groups/{id}"),
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("viewers.group_not_found"))
    );

    let tags =
        async || get_json("/api/admin/chat/messages").await[0]["payload"]["customRoles"].clone();
    assert_eq!(
        tags().await,
        serde_json::json!([{ "id": id, "name": "繪師", "color": "#f472b6" }])
    );

    // A new login and name keep the viewer in the group: membership goes by the user ID.
    let rename = serde_json::json!({ "name": "畫師", "color": "#000001", "show_in_chat": false });
    let one = format!("/api/admin/viewers/groups/{id}");
    assert_eq!(
        send(&app, Method::PUT, &one, Some(rename)).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(tags().await, serde_json::Value::Null, "hidden in chat");
    let groups = get_json("/api/admin/viewers/groups").await;
    assert_eq!(
        (
            &groups[0]["name"],
            &groups[0]["members"],
            &groups[0]["show_in_chat"]
        ),
        (&"畫師".into(), &1.into(), &false.into())
    );
    let list = get_json(&format!("/api/admin/viewers?group={id}")).await;
    assert_eq!(ids(&list), ["1"]);
    assert_eq!(list["items"][0]["group_ids"], serde_json::json!([id]));
    assert_eq!(list["groups"].as_array().unwrap().len(), 20);
    let details = get_json("/api/admin/viewers/1").await;
    assert_eq!(
        (
            &details["groups"][0]["name"],
            &details["groups"][0]["member"]
        ),
        (&"畫師".into(), &true.into())
    );
    assert_eq!(
        (
            &details["history"][0]["kind"],
            &details["history"][0]["group"]
        ),
        (&"joined".into(), &"繪師".into())
    );

    let shown = serde_json::json!({ "name": "畫師", "color": "#000001", "show_in_chat": true });
    assert_eq!(
        send(&app, Method::PUT, &one, Some(shown)).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(tags().await[0]["name"], "畫師");

    switch(false).await;
    assert_eq!(tags().await, serde_json::Value::Null, "switched off");
    let list = get_json(&format!("/api/admin/viewers?group={id}")).await;
    assert_eq!(list["groups"], serde_json::Value::Null);
    assert_eq!(list["matching"], 5, "no group filter while off");
    assert_eq!(list["items"][4]["group_ids"], serde_json::json!([]));
    assert_eq!(
        get_json("/api/admin/viewers/1").await["groups"],
        serde_json::Value::Null
    );
    switch(true).await;
    assert_eq!(get_json("/api/admin/viewers/groups").await[0]["members"], 1);

    assert_eq!(
        call(&app, Method::DELETE, &membership).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        get_json("/api/admin/viewers/1").await["history"][0]["kind"],
        "left"
    );
    assert_eq!(
        call(&app, Method::PUT, &membership).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        call(&app, Method::DELETE, &one).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        get_json("/api/admin/viewers/1").await["groups"]
            .as_array()
            .unwrap()
            .len(),
        19
    );
    assert_eq!(
        get_json(&format!("/api/admin/viewers?group={id}")).await["matching"],
        0
    );
    assert_eq!(
        call(&app, Method::DELETE, &one).await.1["code"],
        "viewers.group_not_found"
    );
}
