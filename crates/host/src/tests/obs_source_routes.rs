use super::*;
use fakes::{metrics::Recorder, obs::FakeObs};
use serde_json::{Value, json};
use std::time::Duration;

/// The sample collection has the check-in overlay inside the group "Overlays" of the scene "Alerts Layer", which
/// other scenes nest.
#[tokio::test]
async fn overlays_in_groups_and_nested_scenes_are_listed_and_never_edited() {
    let fake = FakeObs::for_host(None, Recorder::default(), 47810);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let obs_port = listener.local_addr().unwrap().port();
    tokio::spawn(fake.clone().serve(listener));
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    settings::update(&dir, |s| s.obs.port = obs_port).unwrap();
    let mut config = test_config();
    config.data_dir = dir;
    let app = host_app(config);

    let send = async |method: Method, uri: &str, body: Option<Value>| {
        let req = get_req(uri, "127.0.0.1:47810")
            .method(method)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
        (
            status,
            serde_json::from_slice::<Value>(&bytes).unwrap_or_default(),
        )
    };
    // The check-in source's entry, once the Host's copy of OBS's state satisfies `done`.
    let checkin = async |done: &dyn Fn(&Value) -> bool| {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let (_, body) = send(Method::GET, "/api/admin/obs/sources", None).await;
            let found = body["sources"].as_array().and_then(|sources| {
                sources
                    .iter()
                    .find(|s| s["overlay"] == "/overlay/checkin/" && done(s))
            });
            if let Some(source) = found {
                return source.clone();
            }
            assert!(tokio::time::Instant::now() < deadline, "{body}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let has = |scene: &'static str| {
        move |s: &Value| s["scenes"].as_array().unwrap().contains(&json!(scene))
    };

    let source = checkin(&has("Alerts Layer")).await;
    // OBS lists scenes bottom first, so the Host's list starts at the last one shown.
    assert_eq!(
        source["scenes"],
        json!([
            "Alerts Layer",
            "Console",
            "Desktop",
            "Just Chatting",
            "Game"
        ])
    );
    assert_eq!(
        source["indirect"],
        json!([
            {"scene": "Alerts Layer", "via": "group"},
            {"scene": "Console", "via": "nested"},
            {"scene": "Desktop", "via": "nested"},
            {"scene": "Just Chatting", "via": "nested"},
            {"scene": "Game", "via": "nested"},
        ])
    );

    let add = |scene: &str| json!({"scene": scene, "overlay": "/overlay/checkin/", "name": "x", "width": 1, "height": 1});
    let remove = |scene: &str| {
        format!("/api/admin/obs/sources?scene={scene}&overlay=%2Foverlay%2Fcheckin%2F")
    };
    let before = fake.snapshot().scenes;
    for (scene, query) in [("Game", "Game"), ("Alerts Layer", "Alerts%20Layer")] {
        let (status, _) = send(Method::POST, "/api/admin/obs/sources", Some(add(scene))).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{scene}");
        let (status, body) = send(Method::DELETE, &remove(query), None).await;
        assert_eq!(status, StatusCode::CONFLICT, "{scene}");
        assert_eq!(body["code"], "obs.indirect_source");
    }
    assert_eq!(fake.snapshot().scenes, before, "OBS is unchanged");

    // A scene without it still gets an item of its own, and gives it up again.
    let (status, _) = send(Method::POST, "/api/admin/obs/sources", Some(add("Break"))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    checkin(&has("Break")).await;
    let (status, _) = send(Method::DELETE, &remove("Break"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(fake.snapshot().scenes, before);
}

/// Two sources for one overlay become one: the scene with both loses the extra item, and the scene with only the extra
/// source gets the other in its place.
#[tokio::test]
async fn extra_sources_of_an_overlay_leave_one_in_every_scene() {
    let fake = FakeObs::for_host(None, Recorder::default(), 47810);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let obs_port = listener.local_addr().unwrap().port();
    // The scene on air says which one stays.
    fake.set_program("Live").unwrap();
    tokio::spawn(fake.clone().serve(listener));
    let mut config = test_config();
    let tmp = tempfile::tempdir().unwrap();
    config.data_dir = tmp.path().to_path_buf();
    settings::update(&config.data_dir, |s| s.obs.port = obs_port).unwrap();
    let app = host_app(config);
    let send = async |method: Method, uri: &str, body: Value| {
        let req = get_req(uri, "127.0.0.1:47810")
            .method(method)
            .header(header::ORIGIN, "http://127.0.0.1:47810")
            .header(header::AUTHORIZATION, format!("Bearer {TOKEN}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let bytes = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
        (
            status,
            serde_json::from_slice::<Value>(&bytes).unwrap_or_default(),
        )
    };
    // The names and scenes of the wheel's sources, once there are as many places as asked for.
    let placed = async |places: usize| {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let (_, body) = send(Method::GET, "/api/admin/obs/sources", Value::Null).await;
            let found: Vec<(String, Value)> = body["sources"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|s| {
                    s["overlay"]
                        .as_str()
                        .unwrap()
                        .starts_with("/overlay/wheel/")
                })
                .map(|s| (s["name"].as_str().unwrap().to_owned(), s["scenes"].clone()))
                .collect();
            let count: usize = found.iter().map(|(_, s)| s.as_array().unwrap().len()).sum();
            if body["connected"] == true && count == places {
                return found;
            }
            assert!(tokio::time::Instant::now() < deadline, "{body}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    placed(0).await;
    let extra = "/api/admin/obs/sources/extra?overlay=/overlay/wheel/";
    let confirmed =
        |remove: &[&str]| json!({"overlay": "/overlay/wheel/", "keep": "First", "remove": remove});
    for (method, body) in [
        (Method::GET, Value::Null),
        (Method::DELETE, confirmed(&["Second"])),
    ] {
        let (status, body) = send(method, extra, body).await;
        assert_eq!(
            (status, &body["code"]),
            (StatusCode::NOT_FOUND, &json!("obs.not_found"))
        );
    }
    let before = fake.snapshot().scenes;

    // "First" in Break and Live, "Second" (another address of the same overlay) in Break and Starting.
    let adds = [
        ("Break", "/overlay/wheel/", "First"),
        ("Live", "/overlay/wheel/", "First"),
        ("Break", "/overlay/wheel/?a=1", "Second"),
        ("Starting", "/overlay/wheel/?a=1", "Second"),
        ("Starting", "/overlay/goals/", "On top"),
    ];
    for (n, (scene, overlay, name)) in adds.into_iter().enumerate() {
        let add =
            json!({"scene": scene, "overlay": overlay, "name": name, "width": 10, "height": 10});
        let (status, body) = send(Method::POST, "/api/admin/obs/sources", add).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        placed((n + 1).min(4)).await;
    }
    // On another computer the same address opens that computer's own overlays: nothing is touched there.
    let doubled = fake.snapshot().scenes;
    let set_host = async |host: &str| {
        let body = json!({"host": host, "port": obs_port});
        let (status, body) = send(Method::PUT, "/api/admin/obs", body).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    };
    set_host("obs-pc.invalid").await;
    let from_break = "/api/admin/obs/sources?scene=Break&overlay=/overlay/wheel/";
    for removal in [extra, from_break] {
        let (status, body) = send(Method::DELETE, removal, confirmed(&["Second"])).await;
        assert_eq!(
            (status, &body["code"]),
            (StatusCode::CONFLICT, &json!("obs.not_local"))
        );
    }
    assert_eq!(fake.snapshot().scenes, doubled);
    set_host("127.0.0.1").await;
    placed(4).await;
    // Asked first, which changes nothing.
    let (status, body) = send(Method::GET, extra, Value::Null).await;
    assert_eq!(
        (status, body),
        (
            StatusCode::OK,
            json!({"kept": "First", "removed": ["Second"]})
        )
    );
    assert_eq!(fake.snapshot().scenes, doubled);
    // One that was not named, as when it was added in OBS after the question, stays.
    let (status, _) = send(Method::DELETE, extra, confirmed(&["Gone since"])).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(fake.snapshot().scenes, doubled);
    // Two at once (a second window): the later one finds nothing left to do.
    let (one, two) = tokio::join!(
        send(Method::DELETE, extra, confirmed(&["Second"])),
        send(Method::DELETE, extra, confirmed(&["Second"]))
    );
    let done = (StatusCode::NO_CONTENT, Value::Null);
    assert_eq!((one, two), (done.clone(), done));
    assert_eq!(placed(3).await.len(), 1);
    let names = |name: &str| {
        let scenes = fake.snapshot().scenes;
        let scene = scenes.into_iter().find(|s| s.name == name).unwrap();
        scene
            .items
            .into_iter()
            .map(|i| i.source)
            .collect::<Vec<_>>()
    };
    let had = |name: &str| {
        let scene = before.iter().find(|s| s.name == name).unwrap();
        scene
            .items
            .iter()
            .map(|i| i.source.clone())
            .collect::<Vec<_>>()
    };
    let on_top = |new: &[&str], name: &str| {
        new.iter()
            .map(|s| (*s).to_owned())
            .chain(had(name))
            .collect::<Vec<_>>()
    };
    assert_eq!(names("Break"), on_top(&["First"], "Break"));
    assert_eq!(names("Live"), on_top(&["First"], "Live"));
    // In the extra one's place, under what is in front of it.
    assert_eq!(names("Starting"), on_top(&["On top", "First"], "Starting"));

    // Nothing left to do: the same answer, and OBS stays as it is.
    let after = fake.snapshot().scenes;
    let (status, body) = send(Method::DELETE, extra, confirmed(&["Second"])).await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
    assert_eq!(fake.snapshot().scenes, after);
}
