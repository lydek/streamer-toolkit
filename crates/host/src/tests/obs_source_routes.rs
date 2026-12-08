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
