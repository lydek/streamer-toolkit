//! Writing to Twitch (直播資訊, sending chat) against a fake Helix, signed in from a stored token.
use super::*;
use axum::{
    Json,
    extract::{Query, State as AxumState},
    routing::get,
};
use std::{collections::HashMap, sync::Mutex};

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

#[derive(Clone, Default)]
struct Fake {
    patches: Arc<Mutex<Vec<serde_json::Value>>>,
    searches: Arc<Mutex<Vec<String>>>,
    /// Status the PATCH answers with.
    patch_status: Arc<Mutex<u16>>,
    sent: Arc<Mutex<Vec<serde_json::Value>>>,
    /// Whether Twitch says a sent message went out.
    is_sent: Arc<Mutex<bool>>,
    /// Status a sent message is refused with; 0: accepted.
    send_refused: Arc<Mutex<u16>>,
    /// The reason given with a message that did not go out.
    drop_reason: Arc<Mutex<serde_json::Value>>,
    /// Reward requests: method, query, body.
    rewards: Arc<Mutex<Vec<(String, String, serde_json::Value)>>>,
    /// Status reward changes answer with; 0: done.
    reward_status: Arc<Mutex<u16>>,
    /// A second reward the toolkit made, and whether it is paused.
    second_own: Arc<Mutex<Option<bool>>>,
    /// More rewards on the channel besides the two (made in the dashboard).
    extra_rewards: Arc<Mutex<usize>>,
    /// Reward list reads so far.
    reward_reads: Arc<Mutex<usize>>,
    /// Status reward list reads answer with; 0: the list.
    list_status: Arc<Mutex<u16>>,
    /// The dashboard reward is paused.
    dash_paused: Arc<Mutex<bool>>,
    /// Redemption status changes: query, body.
    redemptions: Arc<Mutex<Vec<(String, serde_json::Value)>>>,
    /// Status they answer with; 0: done.
    redemption_status: Arc<Mutex<u16>>,
    /// The status a redemption read back has; unset: Twitch does not have it.
    redemption_found: Arc<Mutex<Option<&'static str>>>,
    /// Poll requests: method, body.
    polls: Arc<Mutex<Vec<(String, serde_json::Value)>>>,
    /// Prediction requests: method, body.
    predictions: Arc<Mutex<Vec<(String, serde_json::Value)>>>,
    /// Raid requests: method, query.
    raids: Arc<Mutex<Vec<(String, String)>>>,
    /// Status raid requests answer with; 0: done.
    raid_status: Arc<Mutex<u16>>,
}

/// A Helix prediction; `status` as Helix spells it.
fn helix_prediction(status: &str, winner: Option<&str>) -> serde_json::Value {
    serde_json::json!({
        "id": "d1", "broadcaster_id": "42", "title": "吃雞？", "status": status,
        "winning_outcome_id": winner, "prediction_window": 120,
        "outcomes": [
            { "id": "o1", "title": "能", "users": 2, "channel_points": 300, "color": "BLUE", "top_predictors": null },
            { "id": "o2", "title": "不能", "users": 1, "channel_points": 100, "color": "PINK", "top_predictors": null }
        ],
        "created_at": "2026-11-27T10:00:00Z", "ended_at": null, "locked_at": null
    })
}

/// A Helix poll; `status` as Helix spells it.
fn helix_poll(status: &str) -> serde_json::Value {
    serde_json::json!({
        "id": "p1", "broadcaster_id": "42", "title": "下一首？", "status": status, "duration": 120,
        "choices": [
            { "id": "c1", "title": "晴天", "votes": 3, "channel_points_votes": 0, "bits_votes": 0 },
            { "id": "c2", "title": "小幸運", "votes": 1, "channel_points_votes": 0, "bits_votes": 0 }
        ],
        "started_at": "2026-11-27T10:00:00Z", "ended_at": null
    })
}

/// A Helix custom reward; `r-own` is the toolkit's, `r-dash` was made in the Twitch dashboard.
fn helix_reward(id: &str, title: &str) -> serde_json::Value {
    serde_json::json!({
        "broadcaster_id": "42", "id": id, "title": title, "prompt": "", "cost": 100,
        "background_color": "#9146FF", "is_enabled": true, "is_paused": false,
        "is_user_input_required": false, "should_redemptions_skip_request_queue": false,
        "global_cooldown_setting": { "is_enabled": true, "global_cooldown_seconds": 300 },
        "max_per_stream_setting": { "is_enabled": false, "max_per_stream": 0 },
        "max_per_user_per_stream_setting": { "is_enabled": true, "max_per_user_per_stream": 3 },
        "image": null, "default_image": {}
    })
}

async fn reward_request(
    f: Fake,
    method: Method,
    query: Option<String>,
    body: Option<serde_json::Value>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let query = query.unwrap_or_default();
    if method == Method::GET {
        *f.reward_reads.lock().unwrap() += 1;
        let status = *f.list_status.lock().unwrap();
        if status != 0 {
            return StatusCode::from_u16(status).unwrap().into_response();
        }
        let mut data = vec![helix_reward("r-own", "每日打卡")];
        if let Some(paused) = *f.second_own.lock().unwrap() {
            let mut second = helix_reward("r-two", "喝水");
            second["is_paused"] = paused.into();
            data.push(second);
        }
        if !query.contains("only_manageable_rewards=true") {
            let mut dash = helix_reward("r-dash", "Hydrate!");
            dash["is_paused"] = (*f.dash_paused.lock().unwrap()).into();
            data.push(dash);
            for n in 0..*f.extra_rewards.lock().unwrap() {
                data.push(helix_reward(&format!("r-{n}"), &format!("extra {n}")));
            }
        }
        return Json(serde_json::json!({ "data": data })).into_response();
    }
    let body = body.unwrap_or_default();
    let made = (method == Method::POST)
        .then(|| helix_reward("r-new", body["title"].as_str().unwrap_or_default()));
    f.rewards
        .lock()
        .unwrap()
        .push((method.to_string(), query, body));
    match *f.reward_status.lock().unwrap() {
        0 => Json(serde_json::json!({ "data": [made.unwrap_or_else(|| helix_reward("r-own", "每日打卡"))] }))
            .into_response(),
        status => StatusCode::from_u16(status).unwrap().into_response(),
    }
}

async fn fake_helix(fake: Fake) -> String {
    let app = Router::new()
        // Viewer `7` follows; nobody else does (the broadcaster, `42`, never can).
        .route(
            "/channels/followers",
            get(|Query(q): Query<HashMap<String, String>>| async move {
                assert_eq!(q["broadcaster_id"], "42");
                let data = match q["user_id"].as_str() {
                    "7" => serde_json::json!([{ "user_id": "7", "followed_at": "2025-01-02T03:04:05Z" }]),
                    _ => serde_json::json!([]),
                };
                Json(serde_json::json!({ "total": 1, "data": data }))
            }),
        )
        .route(
            "/channels",
            get(|| async {
                Json(serde_json::json!({ "data": [{
                    "broadcaster_id": "42", "title": "唱歌", "game_id": "26936", "game_name": "Music",
                    "tags": ["中文"], "broadcaster_language": "zh", "content_classification_labels": []
                }] }))
            })
            .patch(|AxumState(f): AxumState<Fake>, Json(body): Json<serde_json::Value>| async move {
                f.patches.lock().unwrap().push(body);
                StatusCode::from_u16(*f.patch_status.lock().unwrap()).unwrap()
            }),
        )
        .route(
            "/search/categories",
            get(|AxumState(f): AxumState<Fake>, Query(q): Query<HashMap<String, String>>| async move {
                f.searches.lock().unwrap().push(q["query"].clone());
                Json(serde_json::json!({ "data": [{ "id": "26936", "name": "Music", "box_art_url": "" }] }))
            }),
        )
        .route(
            "/chat/messages",
            axum::routing::post(|AxumState(f): AxumState<Fake>, Json(body): Json<serde_json::Value>| async move {
                use axum::response::IntoResponse;
                f.sent.lock().unwrap().push(body);
                let refused = *f.send_refused.lock().unwrap();
                if refused != 0 {
                    return StatusCode::from_u16(refused).unwrap().into_response();
                }
                let is_sent = *f.is_sent.lock().unwrap();
                let why = f.drop_reason.lock().unwrap().clone();
                Json(serde_json::json!({ "data": [{ "message_id": "m1", "is_sent": is_sent, "drop_reason": why }] }))
                    .into_response()
            }),
        )
        .route(
            "/channel_points/custom_rewards",
            axum::routing::any(
                |AxumState(f): AxumState<Fake>,
                 method: Method,
                 axum::extract::RawQuery(q): axum::extract::RawQuery,
                 body: Option<Json<serde_json::Value>>| async move {
                    reward_request(f, method, q, body.map(|Json(b)| b)).await
                },
            ),
        )
        .route(
            "/channel_points/custom_rewards/redemptions",
            axum::routing::patch(
                |AxumState(f): AxumState<Fake>,
                 axum::extract::RawQuery(q): axum::extract::RawQuery,
                 Json(body): Json<serde_json::Value>| async move {
                    use axum::response::IntoResponse;
                    let status = body["status"].clone();
                    // Echo the redemption and reward asked for, as Twitch does.
                    let param = |key: &str| {
                        q.as_deref()
                            .unwrap_or_default()
                            .split('&')
                            .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
                            .unwrap_or_default()
                            .to_owned()
                    };
                    let (id, reward) = (param("id"), param("reward_id"));
                    f.redemptions
                        .lock()
                        .unwrap()
                        .push((q.unwrap_or_default(), body));
                    match *f.redemption_status.lock().unwrap() {
                        0 => Json(serde_json::json!({ "data": [{
                            "broadcaster_id": "42", "id": id, "user_id": "7", "user_login": "fish",
                            "user_name": "小魚", "user_input": "", "status": status,
                            "redeemed_at": "2026-11-26T12:00:00Z",
                            "reward": { "id": reward, "title": "每日打卡", "prompt": "", "cost": 100 }
                        }] }))
                        .into_response(),
                        code => StatusCode::from_u16(code).unwrap().into_response(),
                    }
                },
            )
            .get(|AxumState(f): AxumState<Fake>| async move {
                let found = f.redemption_found.lock().unwrap().map(|status| {
                    serde_json::json!({
                        "broadcaster_id": "42", "id": "rd-2", "user_id": "7", "user_login": "fish",
                        "user_name": "小魚", "user_input": "", "status": status,
                        "redeemed_at": "2026-11-26T12:00:00Z",
                        "reward": { "id": "r-own", "title": "每日打卡", "prompt": "", "cost": 100 }
                    })
                });
                Json(serde_json::json!({ "data": found.into_iter().collect::<Vec<_>>() }))
            }),
        )
        .route(
            "/polls",
            axum::routing::any(
                |AxumState(f): AxumState<Fake>,
                 method: Method,
                 body: Option<Json<serde_json::Value>>| async move {
                    let body = body.map(|Json(b)| b).unwrap_or_default();
                    let status = if body["status"] == "TERMINATED" { "TERMINATED" } else { "ACTIVE" };
                    f.polls.lock().unwrap().push((method.to_string(), body));
                    Json(serde_json::json!({ "data": [helix_poll(status)] }))
                },
            ),
        )
        .route(
            "/predictions",
            axum::routing::any(
                |AxumState(f): AxumState<Fake>,
                 method: Method,
                 body: Option<Json<serde_json::Value>>| async move {
                    let body = body.map(|Json(b)| b).unwrap_or_default();
                    let status = body["status"].as_str().unwrap_or("ACTIVE").to_owned();
                    let winner = body["winning_outcome_id"].as_str().map(str::to_owned);
                    f.predictions.lock().unwrap().push((method.to_string(), body));
                    Json(serde_json::json!({ "data": [helix_prediction(&status, winner.as_deref())] }))
                },
            ),
        )
        // Every login is a channel (the broadcaster's is `me`, `42`) except `nobody`.
        .route(
            "/users",
            get(|Query(q): Query<HashMap<String, String>>| async move {
                let data = match q["login"].as_str() {
                    "nobody" => serde_json::json!([]),
                    "me" => serde_json::json!([{ "id": "42", "login": "me", "display_name": "Me" }]),
                    login => serde_json::json!([{ "id": "77", "login": login, "display_name": "鋼琴貓" }]),
                };
                Json(serde_json::json!({ "data": data }))
            }),
        )
        // Two followed channels are live: `77` (the one every raid here goes to) and `88`.
        .route(
            "/streams/followed",
            get(|Query(q): Query<HashMap<String, String>>| async move {
                assert_eq!(q["user_id"], "42");
                Json(serde_json::json!({ "data": [
                    { "user_id": "88", "user_login": "nightowl_tw", "user_name": "夜貓", "game_name": "Just Chatting", "viewer_count": 32 },
                    { "user_id": "77", "user_login": "pianocat", "user_name": "鋼琴貓", "game_name": "", "viewer_count": 9 },
                ] }))
            }),
        )
        .route(
            "/raids",
            axum::routing::any(
                |AxumState(f): AxumState<Fake>,
                 method: Method,
                 axum::extract::RawQuery(q): axum::extract::RawQuery| async move {
                    use axum::response::IntoResponse;
                    f.raids
                        .lock()
                        .unwrap()
                        .push((method.to_string(), q.unwrap_or_default()));
                    match (*f.raid_status.lock().unwrap(), method) {
                        (0, Method::DELETE) => StatusCode::NO_CONTENT.into_response(),
                        (0, _) => Json(serde_json::json!({ "data": [{
                            "created_at": "2026-11-30T12:00:00Z", "is_mature": false
                        }] }))
                        .into_response(),
                        (code, _) => StatusCode::from_u16(code).unwrap().into_response(),
                    }
                },
            ),
        )
        .route(
            "/clips",
            get(|| async {
                Json(serde_json::json!({ "data": [{
                    "id": "AwkwardHelplessSalamanderSwiftRage", "title": "clip", "broadcaster_id": "42",
                    "broadcaster_name": "me", "duration": 30.0
                }] }))
            }),
        )
        .with_state(fake);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

async fn signed_in_app(name: &str, fake: &Fake) -> Router {
    signed_in_with(
        name,
        fake,
        &["channel:manage:broadcast", "channel:manage:redemptions"],
    )
    .await
}

async fn signed_in_with(name: &str, fake: &Fake, scopes: &'static [&'static str]) -> Router {
    signed_in_prepared(name, fake, scopes, |_| {}).await
}

/// `prepare` changes the settings before the Host starts.
async fn signed_in_prepared(
    _name: &str,
    fake: &Fake,
    scopes: &'static [&'static str],
    prepare: impl FnOnce(&mut settings::Settings),
) -> Router {
    signed_in_slots(fake, scopes, Arc::new(NoSecrets), prepare).await
}

async fn signed_in_slots(
    fake: &Fake,
    scopes: &'static [&'static str],
    bot: Arc<dyn SecretStore>,
    prepare: impl FnOnce(&mut settings::Settings),
) -> Router {
    host_app(signed_in_config(fake, scopes, bot, prepare).await)
}

async fn signed_in_config(
    fake: &Fake,
    scopes: &'static [&'static str],
    bot: Arc<dyn SecretStore>,
    prepare: impl FnOnce(&mut settings::Settings),
) -> HostConfig {
    let tmp = db_tempdir();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| {
        s.twitch_client_id = "cid".into();
        prepare(s);
    })
    .unwrap();
    let mut config = test_config();
    // A real database, so the records written through Twitch's answers can be read back.
    config.db = db::open(&dir).await.unwrap();
    config.data_dir = dir;
    keep_alive(&mut config, tmp);
    config.twitch_secrets = Arc::new(SignedIn(scopes));
    config.bot_secrets = bot;
    config.twitch.helix = fake_helix(fake.clone()).await;
    config
}

fn req(method: Method, uri: &str, body: Option<serde_json::Value>) -> Request {
    let b = get_req(uri, "127.0.0.1:47810")
        .method(method)
        .header(header::ORIGIN, "http://127.0.0.1:47810")
        .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"));
    match body {
        Some(json) => b
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json.to_string())),
        None => b.body(Body::empty()),
    }
    .unwrap()
}

async fn json(res: axum::response::Response) -> serde_json::Value {
    let body = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
    serde_json::from_slice(&body).unwrap_or_default()
}

#[tokio::test]
async fn reads_the_channel_and_writes_what_was_changed() {
    let fake = Fake {
        patch_status: Arc::new(Mutex::new(204)),
        ..Fake::default()
    };
    let app = signed_in_app("rw", &fake).await;

    let got = app
        .clone()
        .oneshot(req(Method::GET, "/api/admin/stream-info", None))
        .await
        .unwrap();
    assert_eq!(got.status(), StatusCode::OK);
    assert_eq!(
        json(got).await,
        serde_json::json!({ "title": "唱歌", "category": { "id": "26936", "name": "Music" }, "tags": ["中文"], "language": "zh" })
    );

    let body = serde_json::json!({ "title": "週二點歌夜", "category_id": "26936", "tags": ["中文", "唱歌"], "language": "zh" });
    let res = app
        .clone()
        .oneshot(req(Method::PUT, "/api/admin/stream-info", Some(body)))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        fake.patches.lock().unwrap().as_slice(),
        [
            serde_json::json!({ "title": "週二點歌夜", "game_id": "26936", "tags": ["中文", "唱歌"], "broadcaster_language": "zh" })
        ]
    );
}

#[tokio::test]
async fn over_twitch_limits_is_refused_here_and_a_missing_scope_says_so() {
    let fake = Fake {
        patch_status: Arc::new(Mutex::new(403)),
        ..Fake::default()
    };
    let app = signed_in_app("limits", &fake).await;
    for body in [
        serde_json::json!({ "title": "x".repeat(141), "category_id": "", "tags": [], "language": "zh" }),
        serde_json::json!({ "title": "ok", "category_id": "", "tags": vec!["t"; 11], "language": "zh" }),
        serde_json::json!({ "title": "ok", "category_id": "abc", "tags": [], "language": "zh" }),
    ] {
        let res = app
            .clone()
            .oneshot(req(Method::PUT, "/api/admin/stream-info", Some(body)))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        assert_eq!(json(res).await["code"], "stream_info.invalid");
    }
    assert!(fake.patches.lock().unwrap().is_empty());

    let body =
        serde_json::json!({ "title": "ok", "category_id": "", "tags": [], "language": "zh" });
    let res = app
        .oneshot(req(Method::PUT, "/api/admin/stream-info", Some(body)))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(res).await["code"], "twitch.scope_required");
}

#[tokio::test]
async fn categories_are_searched_by_name() {
    let fake = Fake::default();
    let app = signed_in_app("search", &fake).await;
    let res = app
        .oneshot(req(
            Method::GET,
            "/api/admin/stream-info/categories?query=Just%20Chatting",
            None,
        ))
        .await
        .unwrap();
    assert_eq!(
        json(res).await,
        serde_json::json!([{ "id": "26936", "name": "Music" }])
    );
    assert_eq!(fake.searches.lock().unwrap().as_slice(), ["Just Chatting"]);
}

#[tokio::test]
async fn chat_is_sent_as_the_streamer_and_a_dropped_message_says_so() {
    let fake = Fake {
        is_sent: Arc::new(Mutex::new(true)),
        ..Fake::default()
    };
    let app = signed_in_app("chat", &fake).await;
    let send = |text: &str| {
        req(
            Method::POST,
            "/api/admin/chat/send",
            Some(serde_json::json!({ "text": text })),
        )
    };

    let res = app.clone().oneshot(send("  大家好  ")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json(res).await, serde_json::json!({ "message_id": "m1" }));
    assert_eq!(
        fake.sent.lock().unwrap().as_slice(),
        [serde_json::json!({ "broadcaster_id": "42", "sender_id": "42", "message": "大家好" })]
    );

    for text in ["   ", &"字".repeat(501)] {
        let res = app.clone().oneshot(send(text)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        assert_eq!(json(res).await["code"], "chat.send_invalid");
    }
    assert_eq!(fake.sent.lock().unwrap().len(), 1);

    *fake.is_sent.lock().unwrap() = false;
    let res = app.clone().oneshot(send("again")).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json(res).await["code"], "chat.send_dropped");

    // Twitch refuses the message itself: said as such, not as a Twitch outage.
    *fake.send_refused.lock().unwrap() = 400;
    let res = app.oneshot(send("again")).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(res).await["code"], "chat.send_refused");
}

#[tokio::test]
async fn rewards_are_listed_with_the_ones_the_toolkit_made_marked() {
    let fake = Fake::default();
    let app = signed_in_app("rewards-list", &fake).await;
    let list = || req(Method::GET, "/api/admin/rewards", None);
    let reads = || *fake.reward_reads.lock().unwrap();

    // A channel without channel points: Twitch refuses the list, which is not about whose reward it is. A refusal
    // is not kept.
    *fake.list_status.lock().unwrap() = 403;
    let res = app.clone().oneshot(list()).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(json(res).await["code"], "twitch.request_refused");
    *fake.list_status.lock().unwrap() = 0;

    let res = app.clone().oneshot(list()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let rewards = json(res).await;
    assert_eq!(rewards[0]["id"], "r-own");
    assert_eq!(rewards[0]["manageable"], true);
    assert_eq!(rewards[0]["cooldown_seconds"], 300);
    assert_eq!(rewards[0]["max_per_stream"], serde_json::Value::Null);
    assert_eq!(rewards[0]["max_per_user_per_stream"], 3);
    assert_eq!(rewards[1]["id"], "r-dash");
    assert_eq!(rewards[1]["manageable"], false);

    // Read again within 30 s: the same answer, Twitch not asked.
    let before = reads();
    let res = app.clone().oneshot(list()).await.unwrap();
    assert_eq!(json(res).await, rewards);
    assert_eq!(reads(), before);

    // A reward edited here: read again at once.
    let res = app
        .clone()
        .oneshot(req(
            Method::PATCH,
            "/api/admin/rewards/r-own",
            Some(serde_json::json!({ "cost": 50 })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let before = reads();
    app.clone().oneshot(list()).await.unwrap();
    assert!(reads() > before, "read after an edit");

    // A change in the Twitch dashboard shows up after 30 s.
    let before = reads();
    tokio::time::pause();
    tokio::time::advance(std::time::Duration::from_secs(30)).await;
    tokio::time::resume();
    app.oneshot(list()).await.unwrap();
    assert!(reads() > before, "read after 30 s");
}

#[tokio::test]
async fn a_reward_is_enabled_or_paused_only_with_the_scope_and_when_it_is_ours() {
    let fake = Fake::default();
    let app = signed_in_app("rewards-toggle", &fake).await;
    let patch = |id: &str, body: serde_json::Value| {
        req(
            Method::PATCH,
            &format!("/api/admin/rewards/{id}"),
            Some(body),
        )
    };

    let res = app
        .clone()
        .oneshot(patch("r-own", serde_json::json!({ "is_paused": true })))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        fake.rewards.lock().unwrap().as_slice(),
        [(
            "PATCH".to_owned(),
            "broadcaster_id=42&id=r-own".to_owned(),
            serde_json::json!({ "is_paused": true })
        )]
    );

    // Nothing to change, or an ID that could break the URL: refused here.
    for (id, body) in [
        ("r-own", serde_json::json!({})),
        ("r%26id%3Dx", serde_json::json!({ "is_enabled": false })),
    ] {
        let res = app.clone().oneshot(patch(id, body)).await.unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        assert_eq!(json(res).await["code"], "rewards.invalid");
    }
    assert_eq!(fake.rewards.lock().unwrap().len(), 1);

    // Twitch refuses a reward made in its dashboard.
    *fake.reward_status.lock().unwrap() = 403;
    let res = app
        .oneshot(patch("r-dash", serde_json::json!({ "is_enabled": false })))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(res).await["code"], "rewards.not_ours");

    // Without the scope nothing is sent.
    let fake = Fake::default();
    let app = signed_in_with("rewards-no-scope", &fake, &["channel:read:redemptions"]).await;
    let res = app
        .oneshot(patch("r-own", serde_json::json!({ "is_enabled": false })))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(res).await["code"], "twitch.scope_required");
    assert!(fake.rewards.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_reward_is_added_unless_the_title_is_taken_or_the_channel_is_full() {
    let fake = Fake::default();
    let app = signed_in_app("rewards-create", &fake).await;
    let create = |body: serde_json::Value| req(Method::POST, "/api/admin/rewards", Some(body));

    let res = app
        .clone()
        .oneshot(create(
            serde_json::json!({ "title": "喝水提醒", "cost": 200, "cooldown_seconds": 600 }),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json(res).await, serde_json::json!({ "id": "r-new" }));
    // One read: the titles and the count need no manageable list.
    assert_eq!(*fake.reward_reads.lock().unwrap(), 1);
    assert_eq!(
        fake.rewards.lock().unwrap().as_slice(),
        [(
            "POST".to_owned(),
            "broadcaster_id=42".to_owned(),
            serde_json::json!({
                "title": "喝水提醒", "cost": 200,
                "is_global_cooldown_enabled": true, "global_cooldown_seconds": 600
            })
        )]
    );

    // Twitch ignores case when it refuses a second reward with the same title: told here, nothing sent.
    let res = app
        .clone()
        .oneshot(create(
            serde_json::json!({ "title": "HYDRATE!", "cost": 1 }),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    assert_eq!(json(res).await["code"], "rewards.duplicate_title");
    // No cost: not a reward.
    let res = app
        .clone()
        .oneshot(create(serde_json::json!({ "title": "x" })))
        .await
        .unwrap();
    assert_eq!(json(res).await["code"], "rewards.invalid");
    // 50 rewards already.
    *fake.extra_rewards.lock().unwrap() = 48;
    let res = app
        .oneshot(create(serde_json::json!({ "title": "新的", "cost": 1 })))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    assert_eq!(json(res).await["code"], "rewards.limit");
    assert_eq!(fake.rewards.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_reward_is_edited_or_deleted_on_twitch() {
    let fake = Fake::default();
    let app = signed_in_app("rewards-edit", &fake).await;
    let edit = |body: serde_json::Value| req(Method::PATCH, "/api/admin/rewards/r-own", Some(body));

    // Its own title again is fine; another reward's is not.
    let res = app
        .clone()
        .oneshot(edit(
            serde_json::json!({ "title": "每日打卡", "max_per_stream": 0 }),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = app
        .clone()
        .oneshot(edit(serde_json::json!({ "title": "hydrate!" })))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    assert_eq!(json(res).await["code"], "rewards.duplicate_title");

    let res = app
        .oneshot(req(Method::DELETE, "/api/admin/rewards/r-own", None))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let sent: Vec<_> = fake
        .rewards
        .lock()
        .unwrap()
        .iter()
        .map(|(m, q, b)| (m.clone(), q.clone(), b.clone()))
        .collect();
    assert_eq!(
        sent,
        [
            (
                "PATCH".to_owned(),
                "broadcaster_id=42&id=r-own".to_owned(),
                serde_json::json!({ "title": "每日打卡", "is_max_per_stream_enabled": false })
            ),
            (
                "DELETE".to_owned(),
                "broadcaster_id=42&id=r-own".to_owned(),
                serde_json::Value::Null
            ),
        ]
    );
}

#[tokio::test]
async fn a_dashboard_reward_is_taken_over_and_what_used_it_moves_to_the_new_one() {
    let fake = Fake::default();
    let app = signed_in_prepared(
        "rewards-takeover",
        &fake,
        &["channel:manage:redemptions"],
        |s| {
            s.checkin.reward_id = Some("r-dash".into());
            s.songs.rules.random_reward_id = Some("r-dash".into());
            s.sound.library.push(settings::SoundEntry {
                id: "s1".into(),
                label: "喝水".into(),
                volume: 80,
                format: "mp3".into(),
                duration_ms: None,
                ..Default::default()
            });
            s.sound.slots.insert("reward.r-dash".into(), "s1".into());
        },
    )
    .await;
    *fake.dash_paused.lock().unwrap() = true;
    let take_over = |id: &str, title: &str| {
        req(
            Method::POST,
            &format!("/api/admin/rewards/{id}/takeover"),
            Some(serde_json::json!({ "title": title })),
        )
    };

    let res = app
        .clone()
        .oneshot(req(
            Method::POST,
            "/api/admin/avatar/interactions",
            Some(serde_json::json!({
                "name": "喝水",
                "steps": [{ "kind": "expression", "face": "joy" }],
                "triggers": [{ "kind": "reward", "reward_id": "r-dash", "title": "Hydrate!" }]
            })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // The original's title is still taken while it exists.
    let res = app
        .clone()
        .oneshot(take_over("r-dash", "Hydrate!"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    assert_eq!(json(res).await["code"], "rewards.duplicate_title");
    // The toolkit's own reward needs no takeover.
    let res = app.clone().oneshot(take_over("r-own", "x")).await.unwrap();
    assert_eq!(json(res).await["code"], "rewards.invalid");
    assert!(fake.rewards.lock().unwrap().is_empty());

    *fake.reward_reads.lock().unwrap() = 0;
    let res = app
        .clone()
        .oneshot(take_over("r-dash", "Hydrate! 2"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        json(res).await,
        serde_json::json!({
            "id": "r-new", "moved": ["checkin", "random_song", "avatar", "sound"], "not_moved": [], "pause_failed": false
        })
    );
    // The list and the manageable list, read once each.
    assert_eq!(*fake.reward_reads.lock().unwrap(), 2);
    // Create Custom Reward takes no is_paused: the new reward is paused right after, like the original.
    let (method, query, pause) = fake.rewards.lock().unwrap()[1].clone();
    assert_eq!(
        (method.as_str(), query.as_str(), pause),
        (
            "PATCH",
            "broadcaster_id=42&id=r-new",
            serde_json::json!({ "is_paused": true })
        )
    );
    // Same settings as the original, under the new title.
    let (method, _, sent) = fake.rewards.lock().unwrap()[0].clone();
    assert_eq!(method, "POST");
    assert_eq!(sent.get("is_paused"), None);
    assert_eq!(sent["title"], "Hydrate! 2");
    assert_eq!(sent["cost"], 100);
    assert_eq!(sent["global_cooldown_seconds"], 300);
    assert_eq!(sent["max_per_user_per_stream"], 3);
    let res = app
        .clone()
        .oneshot(req(Method::GET, "/api/admin/checkin/settings", None))
        .await
        .unwrap();
    assert_eq!(json(res).await["reward_id"], "r-new");
    let res = app
        .clone()
        .oneshot(req(Method::GET, "/api/admin/song-rules", None))
        .await
        .unwrap();
    let rules = json(res).await["rules"].clone();
    assert_eq!(
        (
            rules["reward_id"].clone(),
            rules["random_reward_id"].clone()
        ),
        (serde_json::Value::Null, "r-new".into())
    );
    let res = app
        .clone()
        .oneshot(req(Method::GET, "/api/admin/avatar/interactions", None))
        .await
        .unwrap();
    assert_eq!(
        json(res).await[0]["triggers"],
        serde_json::json!([{ "kind": "reward", "reward_id": "r-new", "title": "Hydrate! 2" }])
    );
    let res = app
        .oneshot(req(Method::GET, "/api/admin/sounds", None))
        .await
        .unwrap();
    assert_eq!(
        json(res).await["slots"],
        serde_json::json!({ "reward.r-new": "s1" })
    );
}

#[tokio::test]
async fn a_redemption_of_an_own_reward_is_fulfilled_or_refunded_and_the_record_follows() {
    let fake = Fake::default();
    let app = signed_in_app("redemption-status", &fake).await;
    let set = |status: &str| {
        req(
            Method::PUT,
            "/api/admin/redemptions/rd-1/status",
            Some(serde_json::json!({ "reward_id": "r-own", "status": status })),
        )
    };

    let res = app.clone().oneshot(set("canceled")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        fake.redemptions.lock().unwrap().as_slice(),
        [(
            "id=rd-1&broadcaster_id=42&reward_id=r-own".to_owned(),
            serde_json::json!({ "status": "CANCELED" })
        )]
    );
    // The record follows Twitch's answer without waiting for EventSub.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let res = app
            .clone()
            .oneshot(req(Method::GET, "/api/admin/redemptions", None))
            .await
            .unwrap();
        let page = json(res).await;
        if page["total"] == 1 {
            assert_eq!(page["items"][0]["twitch_id"], "rd-1");
            assert_eq!(page["items"][0]["reward_id"], "r-own");
            assert_eq!(page["items"][0]["status"], "canceled");
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the record did not follow: {page}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    // Already handled on Twitch (or gone): said as such.
    *fake.redemption_status.lock().unwrap() = 404;
    let res = app.clone().oneshot(set("fulfilled")).await.unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(json(res).await["code"], "redemptions.not_pending");
    // What Twitch says became of it reaches the record.
    *fake.redemption_found.lock().unwrap() = Some("FULFILLED");
    let res = app
        .clone()
        .oneshot(req(
            Method::PUT,
            "/api/admin/redemptions/rd-2/status",
            Some(serde_json::json!({ "reward_id": "r-own", "status": "canceled" })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let res = app
            .clone()
            .oneshot(req(Method::GET, "/api/admin/redemptions", None))
            .await
            .unwrap();
        let page = json(res).await;
        if page["total"] == 2 {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the record did not follow: {page}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    // Not a status Twitch takes from here.
    let res = app.oneshot(set("unfulfilled")).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn managed_redemptions_keep_to_the_toolkits_rewards_read_once_until_a_reward_changes() {
    let fake = Fake::default();
    let app = signed_in_app("managed-redemptions", &fake).await;
    // One redemption of the toolkit's reward and one of the dashboard's, recorded from Twitch's answers.
    for (redemption, reward) in [("rd-1", "r-own"), ("rd-2", "r-dash")] {
        let res = app
            .clone()
            .oneshot(req(
                Method::PUT,
                &format!("/api/admin/redemptions/{redemption}/status"),
                Some(serde_json::json!({ "reward_id": reward, "status": "canceled" })),
            ))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NO_CONTENT);
    }
    let total = |query: &'static str| {
        let app = app.clone();
        async move {
            let res = app.oneshot(req(Method::GET, query, None)).await.unwrap();
            json(res).await["total"].clone()
        }
    };
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while total("/api/admin/redemptions").await != 2 {
        assert!(tokio::time::Instant::now() < deadline, "not recorded");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    *fake.reward_reads.lock().unwrap() = 0;
    assert_eq!(total("/api/admin/redemptions?managed=true").await, 1);
    assert_eq!(total("/api/admin/redemptions?managed=true").await, 1);
    assert_eq!(
        *fake.reward_reads.lock().unwrap(),
        1,
        "kept after the first read"
    );

    // A reward added here may be the next one redeemed: Twitch is read again.
    let res = app
        .clone()
        .oneshot(req(
            Method::POST,
            "/api/admin/rewards",
            Some(serde_json::json!({ "title": "喝水", "cost": 100 })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    *fake.reward_reads.lock().unwrap() = 0;
    assert_eq!(total("/api/admin/redemptions?managed=true").await, 1);
    assert_eq!(*fake.reward_reads.lock().unwrap(), 1);

    // Twitch failing: unknown, so every reward counts, and Twitch is not asked again for 30 s.
    let res = app
        .clone()
        .oneshot(req(Method::DELETE, "/api/admin/rewards/r-new", None))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    *fake.list_status.lock().unwrap() = 503;
    assert_eq!(total("/api/admin/redemptions?managed=true").await, 2);
    *fake.list_status.lock().unwrap() = 0;
    *fake.reward_reads.lock().unwrap() = 0;
    assert_eq!(total("/api/admin/redemptions?managed=true").await, 2);
    assert_eq!(
        *fake.reward_reads.lock().unwrap(),
        0,
        "not asked while backing off"
    );
    tokio::time::pause();
    tokio::time::advance(std::time::Duration::from_secs(30)).await;
    tokio::time::resume();
    assert_eq!(total("/api/admin/redemptions?managed=true").await, 1);
}

/// A stored sign-in of user 42 for whichever client ID the test sets, as after signing in again under a new one.
struct SignedInFor(Arc<Mutex<&'static str>>);
impl SecretStore for SignedInFor {
    fn read(&self) -> Result<Option<String>, SecretStoreError> {
        Ok(Some(
            serde_json::json!({
                "client_id": *self.0.lock().unwrap(), "access_token": "a", "refresh_token": "r",
                "user_id": "42", "login": "me", "scopes": ["channel:manage:redemptions"]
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

#[tokio::test]
async fn managed_redemptions_are_read_again_after_the_client_id_changes() {
    let fake = Fake::default();
    let tmp = db_tempdir();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| s.twitch_client_id = "cid".into()).unwrap();
    let mut config = test_config();
    config.db = db::open(&dir).await.unwrap();
    config.data_dir = dir;
    keep_alive(&mut config, tmp);
    let client_id = Arc::new(Mutex::new("cid"));
    config.twitch_secrets = Arc::new(SignedInFor(client_id.clone()));
    config.twitch.helix = fake_helix(fake.clone()).await;
    // Twitch knows the new client ID.
    let oauth =
        axum::Router::new().route("/device", axum::routing::post(|| async { StatusCode::OK }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    config.twitch.oauth = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, oauth).await.unwrap() });
    let app = host_app(config);
    let managed = || req(Method::GET, "/api/admin/redemptions?managed=true", None);

    assert_eq!(
        app.clone().oneshot(managed()).await.unwrap().status(),
        StatusCode::OK
    );
    assert_eq!(*fake.reward_reads.lock().unwrap(), 1);
    // The same account, signed in under another app registration: its rewards are another list.
    *client_id.lock().unwrap() = "cid2";
    let res = app
        .clone()
        .oneshot(req(
            Method::PUT,
            "/api/admin/twitch/client-id",
            Some(serde_json::json!({ "client_id": "cid2" })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        app.oneshot(managed()).await.unwrap().status(),
        StatusCode::OK
    );
    assert_eq!(
        *fake.reward_reads.lock().unwrap(),
        2,
        "not the old app's list"
    );
}

#[tokio::test]
async fn managed_redemptions_count_every_reward_without_the_manage_scope() {
    let fake = Fake::default();
    let app = signed_in_with("managed-no-scope", &fake, &["channel:read:redemptions"]).await;
    let res = app
        .oneshot(req(
            Method::GET,
            "/api/admin/redemptions?managed=true",
            None,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(*fake.reward_reads.lock().unwrap(), 0, "Twitch is not asked");
}

#[tokio::test]
async fn redemptions_are_settled_on_twitch_and_a_refusal_is_told_from_a_failure() {
    use redemption::{SettleOutcome, SettleRequest};
    let fake = Fake::default();
    let helix = fake_helix(fake.clone()).await;
    let http = integrations::tls::https_client(integrations::tls::client_config().unwrap());
    let settle = |scopes: &'static [&'static str]| {
        let auth = integrations::twitch::auth::TwitchAuth::new(
            "cid".into(),
            "http://127.0.0.1:1",
            http.clone(),
            Arc::new(SignedIn(scopes)),
        );
        crate::admin::rewards::settler(
            helix.clone(),
            http.clone(),
            Arc::new(tokio::sync::RwLock::new(auth)),
        )
    };
    let request = |fulfil| SettleRequest {
        twitch_redemption_id: "rd-1".into(),
        reward_id: "r-own".into(),
        fulfil,
    };
    let manage = settle(&["channel:manage:redemptions"]);
    assert_eq!(manage(request(true)).await, SettleOutcome::Done);
    assert_eq!(manage(request(false)).await, SettleOutcome::Done);
    assert_eq!(
        fake.redemptions.lock().unwrap().as_slice(),
        [
            (
                "id=rd-1&broadcaster_id=42&reward_id=r-own".to_owned(),
                serde_json::json!({ "status": "FULFILLED" })
            ),
            (
                "id=rd-1&broadcaster_id=42&reward_id=r-own".to_owned(),
                serde_json::json!({ "status": "CANCELED" })
            ),
        ]
    );
    for (status, outcome) in [
        // Not found at all, e.g. another channel's: never taken as given back.
        (404, SettleOutcome::Refused("rewards.not_found".into())),
        (403, SettleOutcome::Refused("rewards.not_ours".into())),
        (503, SettleOutcome::Failed("twitch.request_refused".into())),
    ] {
        *fake.redemption_status.lock().unwrap() = status;
        assert_eq!(
            manage(request(true)).await,
            outcome,
            "Twitch answered {status}"
        );
    }
    *fake.redemption_status.lock().unwrap() = 404;
    *fake.redemption_found.lock().unwrap() = Some("CANCELED");
    assert_eq!(
        manage(request(true)).await,
        SettleOutcome::Elsewhere(toolkit_core::events::RedemptionStatus::Canceled)
    );
    // Not found to settle, yet still waiting: tried again, never taken as settled.
    for status in ["UNFULFILLED", "NEW"] {
        *fake.redemption_found.lock().unwrap() = Some(status);
        assert_eq!(
            manage(request(true)).await,
            SettleOutcome::Failed("twitch.request_refused".into())
        );
    }
    // Without the scope nothing is sent.
    let sent = fake.redemptions.lock().unwrap().len();
    assert_eq!(
        settle(&[])(request(true)).await,
        SettleOutcome::Refused("twitch.scope_required".into())
    );
    assert_eq!(fake.redemptions.lock().unwrap().len(), sent);
}

#[tokio::test]
async fn settling_redemptions_is_on_until_turned_off() {
    let fake = Fake::default();
    let app = signed_in_app("auto-settle", &fake).await;
    let get = || req(Method::GET, "/api/admin/redemptions/auto-settle", None);
    let put = |body: serde_json::Value| {
        req(
            Method::PUT,
            "/api/admin/redemptions/auto-settle",
            Some(body),
        )
    };
    assert_eq!(json(app.clone().oneshot(get()).await.unwrap()).await, true);
    let res = app.clone().oneshot(put(false.into())).await.unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(json(app.clone().oneshot(get()).await.unwrap()).await, false);
    let res = app.oneshot(put("off".into())).await.unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(res).await["code"], "redemptions.invalid");
}

#[tokio::test]
async fn a_poll_is_started_within_twitch_limits_and_ended_early() {
    let fake = Fake::default();
    let app = signed_in_with(
        "polls",
        &fake,
        &["channel:manage:polls", "channel:manage:predictions"],
    )
    .await;

    let res = app
        .clone()
        .oneshot(req(
            Method::POST,
            "/api/admin/polls",
            Some(serde_json::json!({ "title": " 下一首？ ", "choices": ["晴天", "小幸運"], "seconds": 120 })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let on = json(res).await;
    assert_eq!(on["poll"]["status"], "active");
    assert_eq!(on["poll"]["endsAt"], "2026-11-27T10:02:00.000Z");
    assert_eq!(on["poll"]["choices"][0]["votes"], 3);
    assert_eq!(
        fake.polls.lock().unwrap()[0],
        (
            "POST".to_owned(),
            serde_json::json!({
                "broadcaster_id": "42", "title": "下一首？", "duration": 120,
                "choices": [{ "title": "晴天" }, { "title": "小幸運" }]
            })
        )
    );

    // One choice is not a poll: refused here.
    let res = app
        .clone()
        .oneshot(req(
            Method::POST,
            "/api/admin/polls",
            Some(serde_json::json!({ "title": "x", "choices": ["a"], "seconds": 120 })),
        ))
        .await
        .unwrap();
    assert_eq!(json(res).await["code"], "polls.invalid");

    let res = app
        .clone()
        .oneshot(req(Method::POST, "/api/admin/polls/p1/end", None))
        .await
        .unwrap();
    assert_eq!(json(res).await["poll"]["status"], "terminated");
    assert_eq!(
        fake.polls.lock().unwrap()[1],
        (
            "PATCH".to_owned(),
            serde_json::json!({ "broadcaster_id": "42", "id": "p1", "status": "TERMINATED" })
        )
    );
    assert_eq!(fake.polls.lock().unwrap().len(), 2);

    // Reading asks Twitch for the latest poll and prediction.
    let res = app
        .oneshot(req(Method::GET, "/api/admin/polls", None))
        .await
        .unwrap();
    let on = json(res).await;
    assert_eq!(on["poll"]["status"], "active");
    assert_eq!(on["prediction"]["status"], "active");
    assert_eq!(fake.polls.lock().unwrap()[2].0, "GET");
    assert_eq!(fake.predictions.lock().unwrap()[0].0, "GET");
}

#[tokio::test]
async fn polls_need_the_scope_and_saved_ones_keep_to_the_limits() {
    let fake = Fake::default();
    let app = signed_in_with("polls-no-scope", &fake, &["channel:manage:broadcast"]).await;
    let res = app
        .clone()
        .oneshot(req(Method::GET, "/api/admin/polls", None))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(res).await["code"], "twitch.scope_required");
    assert!(fake.polls.lock().unwrap().is_empty());

    let saved = serde_json::json!([{ "title": " 下一首？ ", "choices": ["晴天", "小幸運"], "seconds": 60 }]);
    let res = app
        .clone()
        .oneshot(req(Method::PUT, "/api/admin/polls/templates", Some(saved)))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res = app
        .clone()
        .oneshot(req(Method::GET, "/api/admin/polls/templates", None))
        .await
        .unwrap();
    assert_eq!(
        json(res).await,
        serde_json::json!([{ "title": "下一首？", "choices": ["晴天", "小幸運"], "seconds": 60 }])
    );
    let too_short = serde_json::json!([{ "title": "t", "choices": ["a", "b"], "seconds": 5 }]);
    let res = app
        .oneshot(req(
            Method::PUT,
            "/api/admin/polls/templates",
            Some(too_short),
        ))
        .await
        .unwrap();
    assert_eq!(json(res).await["code"], "polls.invalid");
}

#[tokio::test]
async fn a_prediction_is_started_locked_and_resolved_or_canceled() {
    let fake = Fake::default();
    let app = signed_in_with("predictions", &fake, &["channel:manage:predictions"]).await;
    let end =
        |body: serde_json::Value| req(Method::POST, "/api/admin/predictions/d1/end", Some(body));

    let res = app
        .clone()
        .oneshot(req(
            Method::POST,
            "/api/admin/predictions",
            Some(serde_json::json!({ "title": "吃雞？", "outcomes": ["能", " 不能 "], "seconds": 120 })),
        ))
        .await
        .unwrap();
    let on = json(res).await;
    assert_eq!(on["prediction"]["status"], "active");
    assert_eq!(on["prediction"]["locksAt"], "2026-11-27T10:02:00.000Z");
    assert_eq!(on["prediction"]["outcomes"][0]["points"], 300);
    assert_eq!(
        fake.predictions.lock().unwrap()[0].1,
        serde_json::json!({
            "broadcaster_id": "42", "title": "吃雞？", "prediction_window": 120,
            "outcomes": [{ "title": "能" }, { "title": "不能" }]
        })
    );

    let res = app
        .clone()
        .oneshot(end(serde_json::json!({ "action": "lock" })))
        .await
        .unwrap();
    assert_eq!(json(res).await["prediction"]["status"], "locked");
    let res = app
        .clone()
        .oneshot(end(
            serde_json::json!({ "action": "resolve", "winning_outcome_id": "o1" }),
        ))
        .await
        .unwrap();
    let on = json(res).await;
    assert_eq!(
        (
            &on["prediction"]["status"],
            &on["prediction"]["winningOutcomeId"]
        ),
        (&"resolved".into(), &"o1".into())
    );
    let res = app
        .clone()
        .oneshot(end(serde_json::json!({ "action": "cancel" })))
        .await
        .unwrap();
    assert_eq!(json(res).await["prediction"]["status"], "canceled");
    let sent: Vec<serde_json::Value> = fake.predictions.lock().unwrap()[1..]
        .iter()
        .map(|(_, b)| b.clone())
        .collect();
    assert_eq!(
        sent,
        [
            serde_json::json!({ "broadcaster_id": "42", "id": "d1", "status": "LOCKED" }),
            serde_json::json!({ "broadcaster_id": "42", "id": "d1", "status": "RESOLVED", "winning_outcome_id": "o1" }),
            serde_json::json!({ "broadcaster_id": "42", "id": "d1", "status": "CANCELED" }),
        ]
    );

    // One outcome, or a winner that could break the request: refused here.
    for (path, body) in [
        (
            "/api/admin/predictions",
            serde_json::json!({ "title": "t", "outcomes": ["a"], "seconds": 120 }),
        ),
        (
            "/api/admin/predictions/d1/end",
            serde_json::json!({ "action": "resolve", "winning_outcome_id": "o1&x" }),
        ),
    ] {
        let res = app
            .clone()
            .oneshot(req(Method::POST, path, Some(body)))
            .await
            .unwrap();
        assert_eq!(json(res).await["code"], "predictions.invalid");
    }
    assert_eq!(fake.predictions.lock().unwrap().len(), 4);

    // Without the scope nothing is sent; reading needs both scopes of 投票與預測.
    let fake = Fake::default();
    let app = signed_in_with("predictions-no-scope", &fake, &["channel:manage:polls"]).await;
    for (method, path) in [
        (Method::POST, "/api/admin/predictions/d1/end"),
        (Method::GET, "/api/admin/polls"),
    ] {
        let body = (method == Method::POST).then(|| serde_json::json!({ "action": "cancel" }));
        let res = app.clone().oneshot(req(method, path, body)).await.unwrap();
        assert_eq!(json(res).await["code"], "twitch.scope_required");
    }
    assert!(fake.predictions.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_bot_reads_a_viewers_follow_date() {
    let helix = fake_helix(Fake::default()).await;
    let http = integrations::tls::https_client(integrations::tls::client_config().unwrap());
    let auth = integrations::twitch::auth::TwitchAuth::new(
        "cid".into(),
        "http://127.0.0.1:1",
        http.clone(),
        Arc::new(SignedIn(&["moderator:read:followers"])),
    );
    let follow = |user: &'static str| {
        crate::bot_ports::followed_at(auth.clone(), &helix, http.clone(), user)
    };
    assert_eq!(
        follow("7").await,
        Ok(Some("2025-01-02T03:04:05Z".parse().unwrap()))
    );
    assert_eq!(follow("42").await, Ok(None));
    // Only digits reach the query.
    assert!(follow("7&broadcaster_id=1").await.is_err());
}

fn start_raid(channel: &str, announce: bool) -> Request {
    req(
        Method::POST,
        "/api/admin/raids",
        Some(serde_json::json!({ "channel": channel, "announce": announce })),
    )
}

#[tokio::test]
async fn a_raid_is_started_then_said_in_chat_and_canceled() {
    let fake = Fake {
        is_sent: Arc::new(Mutex::new(true)),
        ..Fake::default()
    };
    let app = signed_in_with("raids", &fake, &["channel:manage:raids", "user:write:chat"]).await;

    let res = app
        .clone()
        .oneshot(req(
            Method::PUT,
            "/api/admin/raids/settings",
            Some(serde_json::json!({ "message": " 揪團去 {頻道}！ ", "exclude_days": 7 })),
        ))
        .await
        .unwrap();
    assert_eq!(
        json(res).await,
        serde_json::json!({ "message": "揪團去 {頻道}！", "exclude_days": 7 })
    );
    let res = app
        .clone()
        .oneshot(start_raid("@PianoCat", true))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        json(res).await,
        serde_json::json!({ "display_name": "鋼琴貓", "announce_error": null })
    );
    assert_eq!(
        fake.sent.lock().unwrap().as_slice(),
        [
            serde_json::json!({ "broadcaster_id": "42", "sender_id": "42", "message": "揪團去 鋼琴貓！" })
        ]
    );
    assert_eq!(
        fake.raids.lock().unwrap().as_slice(),
        [(
            "POST".to_owned(),
            "from_broadcaster_id=42&to_broadcaster_id=77".to_owned()
        )]
    );

    // A message that does not go out still raids, and says why.
    *fake.is_sent.lock().unwrap() = false;
    let res = app
        .clone()
        .oneshot(start_raid("pianocat", true))
        .await
        .unwrap();
    assert_eq!(json(res).await["announce_error"], "chat.send_dropped");
    assert_eq!(fake.raids.lock().unwrap().len(), 2);
    // Without the message, nothing is said.
    app.clone()
        .oneshot(start_raid("pianocat", false))
        .await
        .unwrap();
    assert_eq!(fake.sent.lock().unwrap().len(), 2);

    for (channel, status, code) in [
        ("a b", StatusCode::BAD_REQUEST, "raids.invalid"),
        ("nobody", StatusCode::NOT_FOUND, "raids.not_found"),
        ("me", StatusCode::BAD_REQUEST, "raids.self"),
    ] {
        let res = app
            .clone()
            .oneshot(start_raid(channel, true))
            .await
            .unwrap();
        assert_eq!(res.status(), status);
        assert_eq!(json(res).await["code"], code);
    }
    assert_eq!(fake.raids.lock().unwrap().len(), 3);

    // Twitch's refusals keep their reason, and chat never hears of a raid that did not happen.
    let said = fake.sent.lock().unwrap().len();
    for (twitch, status, code) in [
        (400, StatusCode::BAD_REQUEST, "raids.refused"),
        (409, StatusCode::CONFLICT, "raids.already"),
    ] {
        *fake.raid_status.lock().unwrap() = twitch;
        let res = app
            .clone()
            .oneshot(start_raid("pianocat", true))
            .await
            .unwrap();
        assert_eq!(res.status(), status);
        assert_eq!(json(res).await["code"], code);
    }
    assert_eq!(
        fake.sent.lock().unwrap().len(),
        said,
        "nothing said for a refused raid"
    );

    // A body that is not the form says so in the error body.
    let res = app
        .clone()
        .oneshot(req(
            Method::PUT,
            "/api/admin/raids/settings",
            Some(serde_json::json!({ "message": "揪團去 {頻道}", "exclude_days": null })),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(json(res).await["code"], "raids.invalid");

    *fake.raid_status.lock().unwrap() = 0;
    let res = app
        .clone()
        .oneshot(req(Method::DELETE, "/api/admin/raids", None))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        fake.raids.lock().unwrap().last().unwrap(),
        &("DELETE".to_owned(), "broadcaster_id=42".to_owned())
    );
    *fake.raid_status.lock().unwrap() = 404;
    let res = app
        .oneshot(req(Method::DELETE, "/api/admin/raids", None))
        .await
        .unwrap();
    assert_eq!(json(res).await["code"], "raids.none");
}

#[tokio::test]
async fn a_raid_needs_its_scope_and_the_message_needs_the_chat_one() {
    let fake = Fake {
        is_sent: Arc::new(Mutex::new(true)),
        ..Fake::default()
    };
    let app = signed_in_with("raids-no-chat", &fake, &["channel:manage:raids"]).await;
    let res = app.oneshot(start_raid("pianocat", true)).await.unwrap();
    assert_eq!(json(res).await["announce_error"], "twitch.scope_required");
    assert!(fake.sent.lock().unwrap().is_empty());
    assert_eq!(fake.raids.lock().unwrap().len(), 1);

    let app = signed_in_with("raids-no-scope", &fake, &["user:write:chat"]).await;
    for request in [
        start_raid("pianocat", true),
        req(Method::DELETE, "/api/admin/raids", None),
    ] {
        let res = app.clone().oneshot(request).await.unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
        assert_eq!(json(res).await["code"], "twitch.scope_required");
    }
    assert!(fake.sent.lock().unwrap().is_empty());
    assert_eq!(fake.raids.lock().unwrap().len(), 1);

    for message in ["  ".to_owned(), "字".repeat(501)] {
        let res = app
            .clone()
            .oneshot(req(
                Method::PUT,
                "/api/admin/raids/settings",
                Some(serde_json::json!({ "message": message })),
            ))
            .await
            .unwrap();
        assert_eq!(json(res).await["code"], "raids.invalid");
    }
}

#[tokio::test]
async fn live_followed_channels_leave_out_the_ones_raided_lately() {
    let fake = Fake::default();
    let app = signed_in_with(
        "raids-live",
        &fake,
        &["channel:manage:raids", "user:read:follows"],
    )
    .await;
    let live = || req(Method::GET, "/api/admin/raids/live", None);
    let nightowl = serde_json::json!({ "id": "88", "login": "nightowl_tw", "display_name": "夜貓", "category": "Just Chatting", "viewers": 32 });
    let res = app.clone().oneshot(live()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        json(res).await,
        serde_json::json!({ "channels": [
            nightowl,
            { "id": "77", "login": "pianocat", "display_name": "鋼琴貓", "category": "", "viewers": 9 },
        ], "excluded": 0 })
    );

    app.clone()
        .oneshot(start_raid("pianocat", false))
        .await
        .unwrap();
    let res = app.clone().oneshot(live()).await.unwrap();
    assert_eq!(
        json(res).await,
        serde_json::json!({ "channels": [nightowl], "excluded": 1 })
    );
    // A canceled raid puts the channel back.
    app.clone()
        .oneshot(req(Method::DELETE, "/api/admin/raids", None))
        .await
        .unwrap();
    let res = app.clone().oneshot(live()).await.unwrap();
    assert_eq!(json(res).await["excluded"], 0);
    app.clone()
        .oneshot(start_raid("pianocat", false))
        .await
        .unwrap();

    // 0 days leaves nobody out; over 90 is refused.
    let set = |days: u16| {
        req(
            Method::PUT,
            "/api/admin/raids/settings",
            Some(serde_json::json!({ "message": "揪團去 {頻道}", "exclude_days": days })),
        )
    };
    let res = app.clone().oneshot(set(91)).await.unwrap();
    assert_eq!(json(res).await["code"], "raids.invalid");
    app.clone().oneshot(set(0)).await.unwrap();
    let res = app.clone().oneshot(live()).await.unwrap();
    assert_eq!(json(res).await["excluded"], 0);

    let app = signed_in_with("raids-live-no-scope", &fake, &["channel:manage:raids"]).await;
    let res = app.oneshot(live()).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    assert_eq!(json(res).await["code"], "twitch.scope_required");
}

/// The player task applies commands on its own, so the state is read until it gets there.
async fn wait_for_clip_state(app: &Router, expected: &str) -> serde_json::Value {
    for _ in 0..200 {
        let res = app
            .clone()
            .oneshot(req(Method::GET, "/api/admin/clips", None))
            .await
            .unwrap();
        let body = json(res).await;
        if body["state"] == expected {
            return body;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("the clip player never reached {expected}");
}

async fn send_ok(app: &Router, method: Method, uri: &str, body: Option<serde_json::Value>) {
    let res = app.clone().oneshot(req(method, uri, body)).await.unwrap();
    assert!(res.status().is_success(), "{uri}: {}", res.status());
}

#[tokio::test]
async fn the_emergency_stop_and_switching_the_module_off_stop_the_clip_player() {
    let app = signed_in_app("clips", &Fake::default()).await;
    let input = serde_json::json!({ "input": "AwkwardHelplessSalamanderSwiftRage" });
    send_ok(&app, Method::POST, "/api/admin/clips", Some(input)).await;
    let mut session = wait_for_clip_state(&app, "loading").await["sessionId"].clone();

    send_ok(&app, Method::POST, "/api/admin/queue/stop", None).await;
    wait_for_clip_state(&app, "stopped").await;

    let module = "/api/admin/modules/clips";
    for close in [false, true] {
        let replay = serde_json::json!({ "sessionId": session });
        send_ok(&app, Method::POST, "/api/admin/clips/replay", Some(replay)).await;
        session = wait_for_clip_state(&app, "loading").await["sessionId"].clone();

        let off = serde_json::json!({ "enabled": false, "close": close });
        send_ok(&app, Method::PUT, module, Some(off)).await;
        wait_for_clip_state(&app, "stopped").await;
        send_ok(
            &app,
            Method::PUT,
            module,
            Some(serde_json::json!({ "enabled": true })),
        )
        .await;
    }
}

#[tokio::test]
async fn a_partner_channels_shared_chat_is_logged_and_reaches_nothing_else() {
    let fake = Fake {
        is_sent: Arc::new(Mutex::new(true)),
        ..Fake::default()
    };
    let tmp = db_tempdir();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| {
        s.twitch_client_id = "cid".into();
        s.bot.greetings.first_chat.enabled = true;
        s.bot.greetings.first_chat.message = "歡迎 {觀眾}".into();
    })
    .unwrap();
    toolkit_core::modules::Modules::load(dir.clone())
        .set_enabled(toolkit_core::modules::BOT, true)
        .unwrap();
    let mut config = test_config();
    config.db = db::open(&dir).await.unwrap();
    config.data_dir = dir;
    keep_alive(&mut config, tmp);
    config.twitch_secrets = Arc::new(SignedIn(&["user:write:chat"]));
    config.twitch.helix = fake_helix(fake.clone()).await;
    let pool = config.db.clone();
    let composed = compose::compose(config).unwrap();
    let (admin, chat) = (composed.admin.clone(), composed.chat.clone());
    let app = router::router(composed);
    for (uri, body) in [
        (
            "/api/admin/bot/commands",
            serde_json::json!({ "name": "hi", "allowed": "everyone", "reply": "嗨 {觀眾}",
                "cooldown_seconds": 0, "viewer_cooldown_seconds": 0, "enabled": true }),
        ),
        (
            "/api/admin/counters",
            serde_json::json!({ "name": "死亡", "command": "死", "allowed": "everyone", "per_stream": false }),
        ),
    ] {
        let res = app
            .clone()
            .oneshot(req(Method::POST, uri, Some(body)))
            .await
            .unwrap();
        assert!(res.status().is_success(), "{uri}: {}", res.status());
    }

    let deliver = admin.chat_delivery();
    // The partner's messages go first: once the broadcaster's own viewer is served, theirs would have been too.
    for (user, name, shared) in [("8", "友台", true), ("7", "小魚", false)] {
        // Twitch's first-chat mark, here ahead of its message.
        chat.first_chat(format!("{user}-0"));
        for (i, text) in ["!hi", "!打卡", "!點歌 晴天", "!死"].iter().enumerate() {
            deliver(toolkit_core::events::ChatMessage {
                id: format!("{user}-{i}"),
                broadcaster_id: "42".into(),
                user_id: user.into(),
                user_login: format!("u{user}"),
                user_name: name.into(),
                color: None,
                text: (*text).into(),
                fragments: Vec::new(),
                badges: Vec::new(),
                highlighted: false,
                bits: 0,
                reply: None,
                twitch_badges: Vec::new(),
                shared_from: shared.then(|| toolkit_core::events::SharedChannel {
                    user_id: "99".into(),
                    login: "partner".into(),
                    name: "Partner".into(),
                }),
                sent_at: toolkit_core::time::Timestamp::now().to_string(),
            });
        }
    }

    let sql = |q: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(q)
                .fetch_all(&pool)
                .await
                .unwrap()
        }
    };
    let said = || -> Vec<String> {
        let sent = fake.sent.lock().unwrap();
        sent.iter()
            .map(|b| b["message"].as_str().unwrap().to_owned())
            .collect()
    };
    let checked_in = "SELECT v.twitch_user_id FROM checkin_records r \
                      JOIN checkin_viewers v ON v.id = r.viewer_id";
    let requested = "SELECT viewer_id FROM songs_reviews";
    let counted = "SELECT CAST(value AS TEXT) FROM counter_counters";
    let seen = "SELECT twitch_user_id FROM viewers";
    let logged = "SELECT DISTINCT user_id FROM chat_messages ORDER BY user_id";
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        while sql(checked_in).await.is_empty()
            || sql(requested).await.is_empty()
            || sql(counted).await != ["1"]
            || sql(logged).await.len() < 2
            || !said().iter().any(|m| m == "嗨 小魚")
            || !said().iter().any(|m| m == "歡迎 小魚")
        {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("the channel's own viewer was not served: {:?}", said()));

    assert_eq!(sql(checked_in).await, ["7"], "check-in");
    assert_eq!(sql(requested).await, ["7"], "song requests");
    assert_eq!(sql(counted).await, ["1"], "counters");
    assert_eq!(sql(seen).await, ["7"], "viewers list");
    assert!(
        !said().iter().any(|m| m.contains("友台")),
        "bot commands and greetings: {:?}",
        said()
    );
    assert_eq!(sql(logged).await, ["7", "8"], "chat log");
}

/// 模式 posts its chat message as the bot account, else with the broadcaster's sign-in, and says which feature to
/// authorize without either.
#[tokio::test]
async fn a_mode_posts_its_message_or_names_the_missing_permission() {
    let obs = fakes::obs::FakeObs::new(None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let scene = obs.snapshot().program;
    tokio::spawn(obs.clone().serve(listener));
    for (scopes, bot, code, sender) in [
        (
            &["user:write:chat"] as &'static [_],
            false,
            None,
            Some("42"),
        ),
        (&[], false, Some("modes.chat_scope"), None),
        (&[], true, None, Some("2000")),
    ] {
        let fake = Fake::default();
        *fake.is_sent.lock().unwrap() = true;
        let scene = scene.clone();
        let slot: Arc<dyn SecretStore> = if bot {
            Arc::new(BotSignedIn)
        } else {
            Arc::new(NoSecrets)
        };
        let app = signed_in_slots(&fake, scopes, slot, move |s| {
            s.obs.port = port;
            s.bot_account = bot.then(|| settings::BotAccount {
                login: "My_Bot".into(),
                user_id: "2000".into(),
            });
            s.modes = vec![
                serde_json::from_value(serde_json::json!({
                    "id": "a", "name": "A", "icon": "star", "scene": scene, "chat": "hi"
                }))
                .unwrap(),
            ];
        })
        .await;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        let applied = loop {
            let apply = req(Method::POST, "/api/admin/modes/a/apply", None);
            let res = app.clone().oneshot(apply).await.unwrap();
            // Until the Host has connected to OBS.
            if res.status() != StatusCode::CONFLICT {
                break json(res).await;
            }
            assert!(tokio::time::Instant::now() < deadline);
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        let failed = code.map(|c| serde_json::json!({"step": "chat", "name": "", "code": c}));
        assert_eq!(
            applied["failed"],
            serde_json::Value::from_iter(failed),
            "{applied}"
        );
        let sent = fake.sent.lock().unwrap().clone();
        assert_eq!(
            sent.first().and_then(|b| b["sender_id"].as_str()),
            sender,
            "{sent:?}"
        );
        assert_eq!(sent.len(), usize::from(code.is_none()), "{sent:?}");
    }
}

/// 模式 pauses both song rewards, and says which feature to authorize or that a reward is not the toolkit's.
#[tokio::test]
async fn a_mode_pauses_the_song_rewards_or_says_why_not() {
    let obs = fakes::obs::FakeObs::new(None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let scene = obs.snapshot().program;
    tokio::spawn(obs.clone().serve(listener));
    for (scopes, status, code) in [
        (&["channel:manage:redemptions"] as &'static [_], 0, None),
        (
            &["channel:manage:redemptions"],
            403,
            Some("rewards.not_ours"),
        ),
        (&[], 0, Some("modes.rewards_scope")),
    ] {
        let fake = Fake::default();
        *fake.reward_status.lock().unwrap() = status;
        let scene = scene.clone();
        let app = signed_in_prepared("mode-rewards", &fake, scopes, move |s| {
            s.obs.port = port;
            s.songs.rules.reward_id = Some("r-own".into());
            s.songs.rules.random_reward_id = Some("r-random".into());
            s.modes = vec![
                serde_json::from_value(serde_json::json!({
                    "id": "a", "name": "A", "icon": "star", "scene": scene, "rewards": "pause"
                }))
                .unwrap(),
            ];
        })
        .await;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        let applied = loop {
            let apply = req(Method::POST, "/api/admin/modes/a/apply", None);
            let res = app.clone().oneshot(apply).await.unwrap();
            // Until the Host has connected to OBS.
            if res.status() != StatusCode::CONFLICT {
                break json(res).await;
            }
            assert!(tokio::time::Instant::now() < deadline);
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        let failed = code.map(|c| serde_json::json!({"step": "rewards", "name": "", "code": c}));
        assert_eq!(
            applied["failed"],
            serde_json::Value::from_iter(failed),
            "{applied}"
        );
        let sent = fake.rewards.lock().unwrap().clone();
        // Both rewards are tried, and nothing is sent without the scope.
        assert_eq!(
            sent.len(),
            if scopes.is_empty() { 0 } else { 2 },
            "{sent:?}"
        );
        assert!(
            sent.iter()
                .all(|(method, _, body)| method == "PATCH" && body["is_paused"] == true),
            "{sent:?}"
        );
    }
}

/// A stored sign-in of a bot account (user 2000) for client ID `cid`.
struct BotSignedIn;
impl SecretStore for BotSignedIn {
    fn read(&self) -> Result<Option<String>, SecretStoreError> {
        Ok(Some(
            serde_json::json!({
                "client_id": "cid", "access_token": "b", "refresh_token": "rb",
                "user_id": "2000", "login": "My_Bot", "scopes": ["user:write:chat"]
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

/// A Host signed in as user 42 with a bot account set up (its slot `slot`) and a `!hi` command.
async fn with_bot_account(
    fake: &Fake,
    slot: Arc<dyn SecretStore>,
) -> (Router, Arc<crate::admin::AdminState>, sqlx::SqlitePool) {
    let tmp = db_tempdir();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| {
        s.twitch_client_id = "cid".into();
        s.bot_account = Some(settings::BotAccount {
            login: "My_Bot".into(),
            user_id: "2000".into(),
        });
    })
    .unwrap();
    toolkit_core::modules::Modules::load(dir.clone())
        .set_enabled(toolkit_core::modules::BOT, true)
        .unwrap();
    let mut config = test_config();
    config.db = db::open(&dir).await.unwrap();
    config.data_dir = dir;
    keep_alive(&mut config, tmp);
    config.twitch_secrets = Arc::new(SignedIn(&["user:write:chat"]));
    config.bot_secrets = slot;
    config.twitch.helix = fake_helix(fake.clone()).await;
    let pool = config.db.clone();
    let composed = compose::compose(config).unwrap();
    let admin = composed.admin.clone();
    let app = router::router(composed);
    let body = serde_json::json!({ "name": "hi", "allowed": "everyone", "reply": "嗨 {觀眾}",
        "cooldown_seconds": 0, "viewer_cooldown_seconds": 0, "enabled": true });
    let res = app
        .clone()
        .oneshot(req(Method::POST, "/api/admin/bot/commands", Some(body)))
        .await
        .unwrap();
    assert!(res.status().is_success(), "{}", res.status());
    (app, admin, pool)
}

fn chat_from(id: &str, user: &str, name: &str, text: &str) -> toolkit_core::events::ChatMessage {
    toolkit_core::events::ChatMessage {
        id: id.into(),
        broadcaster_id: "42".into(),
        user_id: user.into(),
        user_login: format!("u{user}"),
        user_name: name.into(),
        color: None,
        text: text.into(),
        fragments: Vec::new(),
        badges: Vec::new(),
        highlighted: false,
        bits: 0,
        reply: None,
        twitch_badges: Vec::new(),
        shared_from: None,
        sent_at: toolkit_core::time::Timestamp::now().to_string(),
    }
}

async fn read_json(app: &Router, uri: &str) -> serde_json::Value {
    let res = app
        .clone()
        .oneshot(req(Method::GET, uri, None))
        .await
        .unwrap();
    let body = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
    serde_json::from_slice(&body).unwrap()
}

async fn eventually(what: &str, mut done: impl AsyncFnMut() -> bool) {
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        while !done().await {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never: {what}"));
}

/// The sender of each message posted to Twitch.
fn senders(fake: &Fake) -> Vec<String> {
    let sent = fake.sent.lock().unwrap();
    sent.iter()
        .map(|b| b["sender_id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn the_bot_account_speaks_its_refusals_are_shown_and_its_messages_reach_nothing_else() {
    let fake = Fake {
        is_sent: Arc::new(Mutex::new(true)),
        ..Fake::default()
    };
    let (app, admin, pool) = with_bot_account(&fake, Arc::new(BotSignedIn)).await;
    let deliver = admin.chat_delivery();

    deliver(chat_from("v1", "7", "小魚", "!hi"));
    eventually("the reply", async || senders(&fake) == ["2000"]).await;
    assert_eq!(fake.sent.lock().unwrap()[0]["broadcaster_id"], "42");

    // Its own messages are logged, and nothing else acts on them.
    for (id, text) in [("b1", "!hi"), ("b2", "!打卡")] {
        deliver(chat_from(id, "2000", "My_Bot", text));
    }
    eventually("the log", async || {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM chat_messages")
            .fetch_one(&pool)
            .await
            .unwrap()
            == 3
    })
    .await;
    let seen: Vec<String> = sqlx::query_scalar("SELECT twitch_user_id FROM viewers")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(seen, ["7"]);
    assert_eq!(senders(&fake), ["2000"]);
    let boards = read_json(&app, "/api/admin/leaderboard").await.to_string();
    assert!(
        boards.contains("小魚") && !boards.contains("My_Bot"),
        "{boards}"
    );
    let bots = read_json(&app, "/api/admin/chat/bots").await;
    assert!(
        bots.as_array().unwrap().contains(&"my_bot".into()),
        "{bots}"
    );

    // Refused: shown, not sent again as the broadcaster, and gone once a message goes out.
    *fake.is_sent.lock().unwrap() = false;
    *fake.drop_reason.lock().unwrap() =
        serde_json::json!({ "code": "followers_only_mode", "message": "Followers only." });
    deliver(chat_from("v2", "7", "小魚", "!hi"));
    eventually("the refusal", async || {
        read_json(&app, "/api/admin/twitch").await["bot_account"]["refusal"]["reason"]
            == "followers_only"
    })
    .await;
    assert_eq!(senders(&fake), ["2000", "2000"]);
    *fake.is_sent.lock().unwrap() = true;
    deliver(chat_from("v3", "7", "小魚", "!hi"));
    eventually("the refusal cleared", async || {
        read_json(&app, "/api/admin/twitch").await["bot_account"]["refusal"].is_null()
    })
    .await;
}

#[tokio::test]
async fn the_broadcaster_speaks_while_the_bot_account_needs_signing_in_again() {
    let fake = Fake {
        is_sent: Arc::new(Mutex::new(true)),
        ..Fake::default()
    };
    let (app, admin, _pool) = with_bot_account(&fake, Arc::new(NoSecrets)).await;

    admin.chat_delivery()(chat_from("v1", "7", "小魚", "!hi"));
    eventually("the reply", async || senders(&fake) == ["42"]).await;
    let overview = read_json(&app, "/api/admin/twitch").await;
    assert_eq!(overview["bot_account"]["state"], "expired", "{overview}");
}

/// Without a bot account the bot speaks as the broadcaster; a reply that starts with a check-in or counter command
/// still checks no one in and counts nothing when it comes back through chat; the broadcaster's own commands still do.
#[tokio::test]
async fn the_bots_replies_as_the_broadcaster_check_no_one_in_and_count_nothing() {
    let fake = Fake {
        is_sent: Arc::new(Mutex::new(true)),
        ..Fake::default()
    };
    let (app, admin, pool) = with_bot_account(&fake, Arc::new(NoSecrets)).await;
    for (uri, body) in [
        (
            "/api/admin/bot/commands",
            serde_json::json!({ "name": "cin", "allowed": "everyone", "reply": "!打卡",
                "cooldown_seconds": 0, "viewer_cooldown_seconds": 0, "enabled": true }),
        ),
        (
            "/api/admin/bot/commands",
            serde_json::json!({ "name": "cnt", "allowed": "everyone", "reply": "!死",
                "cooldown_seconds": 0, "viewer_cooldown_seconds": 0, "enabled": true }),
        ),
        (
            "/api/admin/counters",
            serde_json::json!({ "name": "死亡", "command": "死", "allowed": "everyone", "per_stream": false }),
        ),
        (
            "/api/admin/counters",
            serde_json::json!({ "name": "存活", "command": "活", "allowed": "everyone", "per_stream": false }),
        ),
    ] {
        let res = app
            .clone()
            .oneshot(req(Method::POST, uri, Some(body)))
            .await
            .unwrap();
        assert!(res.status().is_success(), "{uri}: {}", res.status());
    }
    let deliver = admin.chat_delivery();
    let said = |n: usize| fake.sent.lock().unwrap().len() == n;

    // Each reply comes back as the broadcaster's chat, under the ID Twitch gave it.
    deliver(chat_from("v1", "7", "小魚", "!cin"));
    eventually("the check-in reply", async || said(1)).await;
    deliver(chat_from("m1", "42", "Me", "!打卡"));
    deliver(chat_from("v2", "7", "小魚", "!cnt"));
    eventually("the counter reply", async || said(2)).await;
    deliver(chat_from("m1", "42", "Me", "!死"));
    // A viewer's commands, after the echoes: once they are served, the echoes have been handled too.
    deliver(chat_from("v3", "8", "阿貓", "!打卡"));
    deliver(chat_from("v4", "8", "阿貓", "!死"));
    // Counts are written one by one in order: once this last one is in, the echo's has been decided too.
    deliver(chat_from("v5", "8", "阿貓", "!活"));

    let sql = |q: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(q)
                .fetch_all(&pool)
                .await
                .unwrap()
        }
    };
    let checked_in = "SELECT v.twitch_user_id FROM checkin_records r \
                      JOIN checkin_viewers v ON v.id = r.viewer_id ORDER BY v.twitch_user_id";
    let counted = "SELECT CAST(value AS TEXT) FROM counter_counters WHERE name = '死亡'";
    let last = "SELECT CAST(value AS TEXT) FROM counter_counters WHERE name = '存活'";
    eventually("the viewer served", async || {
        sql(checked_in).await.contains(&"8".to_owned()) && sql(last).await == ["1"]
    })
    .await;
    // Checked before the broadcaster's own check-in, which the day's de-duplication would otherwise hide an echo behind.
    assert_eq!(sql(checked_in).await, ["8"], "the echoes checked no one in");
    assert_eq!(sql(counted).await, ["1"], "the echoes counted nothing");

    // The broadcaster's own commands still work.
    deliver(chat_from("b1", "42", "Me", "!打卡"));
    deliver(chat_from("b2", "42", "Me", "!死"));
    eventually("the broadcaster served", async || {
        sql(checked_in).await.len() == 2 && sql(counted).await == ["2"]
    })
    .await;
    assert_eq!(sql(checked_in).await, ["42", "8"], "check-in");
    assert_eq!(sql(counted).await, ["2"], "counters");
}

/// With no bot account the bot's user ID is empty; a message with no sender ID is still chat, not the bot's.
#[tokio::test]
async fn a_sender_with_no_id_is_not_the_bot_while_there_is_no_bot_account() {
    let fake = Fake::default();
    let (app, admin, pool) = with_bot_account(&fake, Arc::new(NoSecrets)).await;
    let res = app
        .oneshot(req(
            Method::POST,
            "/api/admin/counters",
            Some(
                serde_json::json!({ "name": "死亡", "command": "死", "allowed": "everyone",
                "per_stream": false }),
            ),
        ))
        .await
        .unwrap();
    assert!(res.status().is_success(), "{}", res.status());
    admin.chat_delivery()(chat_from("n1", "", "", "!死"));
    eventually("the counter counted", async || {
        sqlx::query_scalar::<_, String>("SELECT CAST(value AS TEXT) FROM counter_counters")
            .fetch_all(&pool)
            .await
            .unwrap()
            == ["1"]
    })
    .await;
}

/// 快速鍵 resumes only the rewards it paused: one a mode has paused since stays paused, one Twitch refuses stays on
/// the list, and one that is gone leaves it.
#[tokio::test]
async fn the_shortcut_resumes_only_what_it_paused_and_no_mode_has_touched_since() {
    let obs = fakes::obs::FakeObs::new(None);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let scene = obs.snapshot().program;
    tokio::spawn(obs.clone().serve(listener));
    let fake = Fake::default();
    *fake.second_own.lock().unwrap() = Some(false);
    let config = signed_in_config(
        &fake,
        &["channel:manage:redemptions"],
        Arc::new(NoSecrets),
        move |s| {
            s.obs.port = port;
            s.songs.rules.reward_id = Some("r-own".into());
            s.modes = ["resume", "pause"]
                .map(|rewards| {
                    serde_json::from_value(serde_json::json!({
                        "id": rewards, "name": rewards, "icon": "star", "scene": scene,
                        "rewards": rewards
                    }))
                    .unwrap()
                })
                .to_vec();
            s.hotkeys = [("F13", "rewardsPause"), ("F14", "rewardsResume")]
                .map(|(combo, kind)| {
                    serde_json::from_value(serde_json::json!({
                        "id": combo, "combo": combo, "action": { "kind": kind }
                    }))
                    .unwrap()
                })
                .to_vec();
        },
    )
    .await;
    toolkit_core::modules::Modules::load(config.data_dir.clone())
        .set_enabled(toolkit_core::modules::REWARDS, true)
        .unwrap();
    let dir = config.data_dir.clone();
    // Keeps the data folder while the Host is used.
    let _folder = config.restart.clone();
    let (app, _, hotkeys) = crate::router_with_handles(config).unwrap();
    let kept = || settings::load(&dir).hotkey_paused_rewards;
    let changes = || {
        let mut sent = fake.rewards.lock().unwrap();
        sent.drain(..)
            .map(|(_, query, body)| {
                let id = query.rsplit("&id=").next().unwrap().to_owned();
                (id, body["is_paused"].as_bool().unwrap())
            })
            .collect::<Vec<_>>()
    };
    let paused = |id: &str, on: bool| (id.to_owned(), on);

    hotkeys.press("F13").await;
    assert_eq!(changes(), [paused("r-own", true), paused("r-two", true)]);
    assert_eq!(kept(), ["r-own", "r-two"]);
    // Pausing again, with both now paused on Twitch, adds nothing and forgets nothing.
    *fake.second_own.lock().unwrap() = Some(true);
    for mode in ["resume", "pause"] {
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let uri = format!("/api/admin/modes/{mode}/apply");
            let res = app
                .clone()
                .oneshot(req(Method::POST, &uri, None))
                .await
                .unwrap();
            // Until the Host has connected to OBS.
            if res.status() != StatusCode::CONFLICT {
                assert_eq!(res.status(), StatusCode::OK);
                break;
            }
            assert!(tokio::time::Instant::now() < deadline);
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }
    assert_eq!(changes(), [paused("r-own", false), paused("r-own", true)]);
    assert_eq!(kept(), ["r-two"]);

    // A refused resume keeps the reward on the list; a change of it that fails on the rewards page does too.
    *fake.reward_status.lock().unwrap() = 403;
    hotkeys.press("F14").await;
    let edit = req(
        Method::PATCH,
        "/api/admin/rewards/r-two",
        Some(serde_json::json!({ "is_paused": true })),
    );
    app.clone().oneshot(edit).await.unwrap();
    assert_eq!(kept(), ["r-two"]);
    changes();

    *fake.reward_status.lock().unwrap() = 0;
    hotkeys.press("F14").await;
    assert_eq!(changes(), [paused("r-two", false)]);
    assert!(kept().is_empty());

    // Setting the pause state on the rewards page takes it off the list, and a deleted reward drops off on resume.
    *fake.second_own.lock().unwrap() = Some(false);
    hotkeys.press("F13").await;
    let edit = req(
        Method::PATCH,
        "/api/admin/rewards/r-two",
        Some(serde_json::json!({ "is_paused": false })),
    );
    app.clone().oneshot(edit).await.unwrap();
    assert_eq!(kept(), ["r-own"]);
    *fake.reward_status.lock().unwrap() = 404;
    hotkeys.press("F14").await;
    assert!(kept().is_empty());
}
