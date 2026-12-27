use super::*;
use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use toolkit_core::{
    bus::EventBus,
    modules::{self, Modules},
};
use tower::ServiceExt;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n rest";
const GIF: &[u8] = b"GIF89a rest";

struct Harness {
    dir: PathBuf,
    bus: Arc<EventBus>,
    modules: Arc<Modules>,
    feed: Arc<config::Feed>,
    _tmp: tempfile::TempDir,
}

impl Harness {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let bus = Arc::new(EventBus::default());
        let modules = Arc::new(Modules::load(dir.clone()));
        Self {
            feed: config::start(dir.clone(), bus.clone(), modules.clone()),
            dir,
            bus,
            modules,
            _tmp: tmp,
        }
    }

    /// The `mic-avatar.config` a socket would get in its snapshot.
    fn config(&self) -> Value {
        let snapshot: Value = serde_json::from_str(&self.bus.subscribe().0).unwrap();
        let events = snapshot["payload"][config::CONFIG_EVENT]
            .as_array()
            .unwrap();
        assert_eq!(events.len(), 1, "one retained config");
        events[0]["payload"].clone()
    }

    /// A fresh router on the same folder, as after a restart.
    async fn send(&self, req: Request<Body>) -> (StatusCode, Response) {
        let app = routes(&self.dir, self.feed.clone())
            .merge(config::routes(self.feed.clone()))
            .merge(file_routes(&self.dir));
        let res = app.oneshot(req).await.unwrap();
        (res.status(), res)
    }

    async fn json(&self, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let req = Request::builder().method(method).uri(uri);
        let req = match body {
            Some(b) => req
                .header("content-type", "application/json")
                .body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        }
        .unwrap();
        let (status, res) = self.send(req).await;
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn upload(&self, file: &str, bytes: &[u8]) -> (StatusCode, Value) {
        let req = Request::post(format!("/api/admin/mic-avatar/pictures?name={file}"))
            .body(Body::from(bytes.to_vec()))
            .unwrap();
        let (status, res) = self.send(req).await;
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    /// Uploads a picture and returns its stored name.
    async fn picture(&self, file: &str, bytes: &[u8]) -> String {
        let (status, body) = self.upload(file, bytes).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["name"].as_str().unwrap().to_owned()
    }

    async fn add(&self, name: &str, idle: &str, talk: Option<&str>) -> (StatusCode, Value) {
        self.json(
            "POST",
            "/api/admin/mic-avatar/sets",
            Some(json!({ "name": name, "idle": idle, "talk": talk })),
        )
        .await
    }

    async fn sets(&self) -> Value {
        let (status, body) = self.json("GET", "/api/admin/mic-avatar/sets", None).await;
        assert_eq!(status, StatusCode::OK);
        body
    }

    fn on_disk(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.dir.join("mic-avatar"))
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n != FILE)
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

fn code(body: &Value) -> &str {
    body["code"].as_str().unwrap_or_default()
}

#[test]
fn a_left_out_picture_falls_back_to_the_idle_one() {
    let set = StoredSet {
        id: "s".into(),
        name: "平常".into(),
        idle: "idle.png".into(),
        talk: Some("talk.png".into()),
        afk: None,
    };
    assert_eq!(set.picture(Look::Idle), "idle.png");
    assert_eq!(set.picture(Look::Talk), "talk.png");
    assert_eq!(set.picture(Look::Afk), "idle.png");
}

#[tokio::test]
async fn the_first_set_is_in_use_and_the_choice_survives_a_restart() {
    let h = Harness::new();
    assert_eq!(h.sets().await, json!({ "sets": [], "active": null }));
    let a = h.picture("a.png", PNG).await;
    let b = h.picture("b.gif", GIF).await;
    let (status, first) = h.add("平常", &a, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["talk"], Value::Null);
    let (_, second) = h.add("聖誕節", &b, Some(&a)).await;

    let sets = h.sets().await;
    assert_eq!(sets["active"], first["id"]);
    assert_eq!(sets["sets"].as_array().unwrap().len(), 2);
    assert_eq!(
        sets["sets"][1]["talk"]["url"],
        format!("/media/mic-avatar/{a}")
    );

    let uri = format!(
        "/api/admin/mic-avatar/sets/{}/use",
        second["id"].as_str().unwrap()
    );
    assert_eq!(h.json("POST", &uri, None).await.0, StatusCode::NO_CONTENT);
    // `send` builds new routers on every call, so this read comes from the file alone.
    assert_eq!(h.sets().await["active"], second["id"]);
    let (status, body) = h
        .json("POST", "/api/admin/mic-avatar/sets/nope/use", None)
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::NOT_FOUND, "mic_avatar.set_not_found")
    );
}

#[tokio::test]
async fn names_and_pictures_are_checked() {
    let h = Harness::new();
    let a = h.picture("a.png", PNG).await;
    let long = "字".repeat(41);
    for (name, idle, talk, expected) in [
        ("  ", a.as_str(), None, "mic_avatar.invalid_name"),
        (long.as_str(), a.as_str(), None, "mic_avatar.invalid_name"),
        ("x", "", None, "mic_avatar.idle_required"),
        (
            "x",
            "0190a1b2-0000-7000-8000-000000000001.png",
            None,
            "mic_avatar.picture_not_found",
        ),
        (
            "x",
            a.as_str(),
            Some("../sets.json"),
            "mic_avatar.picture_not_found",
        ),
        ("x", "sets.json", None, "mic_avatar.picture_not_found"),
    ] {
        let (status, body) = h.add(name, idle, talk).await;
        assert_eq!(
            (status, code(&body)),
            (StatusCode::BAD_REQUEST, expected),
            "{name:?} {idle:?} {talk:?}"
        );
    }
    let (status, body) = h
        .json(
            "POST",
            "/api/admin/mic-avatar/sets",
            Some(json!({ "name": "x" })),
        )
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::BAD_REQUEST, "mic_avatar.invalid")
    );
    assert_eq!(h.sets().await["sets"], json!([]));
    // A name is trimmed.
    assert_eq!(h.add("  平常 ", &a, None).await.1["name"], "平常");
}

#[tokio::test]
async fn the_set_in_use_stays_while_another_exists_and_the_last_one_can_go() {
    let h = Harness::new();
    let (a, b, c) = (
        h.picture("a.png", PNG).await,
        h.picture("b.png", PNG).await,
        h.picture("c.png", PNG).await,
    );
    let first = h.add("一", &a, Some(&b)).await.1;
    let second = h.add("二", &c, None).await.1;
    let uri = |s: &Value| format!("/api/admin/mic-avatar/sets/{}", s["id"].as_str().unwrap());

    let (status, body) = h.json("DELETE", &uri(&first), None).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::CONFLICT, "mic_avatar.set_in_use")
    );
    assert_eq!(h.on_disk().len(), 3, "nothing was removed");

    assert_eq!(
        h.json("DELETE", &uri(&second), None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(h.on_disk(), {
        let mut kept = vec![a.clone(), b.clone()];
        kept.sort();
        kept
    });
    assert_eq!(
        h.json("DELETE", &uri(&second), None).await.0,
        StatusCode::NOT_FOUND
    );

    assert_eq!(
        h.json("DELETE", &uri(&first), None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(h.sets().await, json!({ "sets": [], "active": null }));
    assert!(h.on_disk().is_empty());
    // The next set created is in use again.
    let again = h.add("三", &h.picture("d.png", PNG).await, None).await.1;
    assert_eq!(h.sets().await["active"], again["id"]);
}

#[tokio::test]
async fn a_picture_shared_by_two_sets_outlives_one_of_them() {
    let h = Harness::new();
    let a = h.picture("a.png", PNG).await;
    h.add("一", &a, None).await;
    let second = h.add("二", &a, None).await.1;
    let uri = format!(
        "/api/admin/mic-avatar/sets/{}",
        second["id"].as_str().unwrap()
    );
    assert_eq!(h.json("DELETE", &uri, None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(h.on_disk(), [a]);
}

#[tokio::test]
async fn starting_removes_the_pictures_no_set_names() {
    let h = Harness::new();
    let left = h.picture("left.png", PNG).await;
    // Without a set there is nothing to tell what is unused.
    remove_unused(&h.dir);
    assert_eq!(h.on_disk(), std::slice::from_ref(&left));

    let used = h.picture("a.png", PNG).await;
    h.add("一", &used, None).await;
    let sets = h.sets().await;
    fs::write(h.dir.join("mic-avatar/notes.txt"), "mine").unwrap();
    remove_unused(&h.dir);
    assert_eq!(h.on_disk(), [used, "notes.txt".into()]);
    assert_eq!(h.sets().await, sets);

    // A folder linked from elsewhere: nothing goes.
    let other = h.picture("b.png", PNG).await;
    let linked = tempfile::tempdir().unwrap();
    crate::file_checks::tests::link_dir(
        &linked.path().join("mic-avatar"),
        &h.dir.join("mic-avatar"),
    );
    remove_unused(linked.path());
    assert!(h.on_disk().contains(&other));

    // Unreadable sets: nothing goes.
    fs::write(h.dir.join("mic-avatar").join(FILE), "{").unwrap();
    remove_unused(&h.dir);
    assert!(h.on_disk().contains(&other));
}

#[tokio::test]
async fn changing_a_set_removes_the_pictures_it_dropped_after_saving() {
    let h = Harness::new();
    let (a, b, c) = (
        h.picture("a.png", PNG).await,
        h.picture("b.gif", GIF).await,
        h.picture("c.png", PNG).await,
    );
    let set = h.add("一", &a, Some(&b)).await.1;
    let uri = format!("/api/admin/mic-avatar/sets/{}", set["id"].as_str().unwrap());
    let (status, changed) = h
        .json(
            "PUT",
            &uri,
            Some(json!({ "name": "新", "idle": c, "talk": null, "afk": null })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (changed["name"].as_str(), changed["talk"].clone()),
        (Some("新"), Value::Null)
    );
    assert_eq!(h.on_disk(), std::slice::from_ref(&c));
    assert_eq!(h.sets().await["sets"][0]["idle"]["name"], c);

    let body = json!({ "name": "x", "idle": c });
    let (status, body) = h
        .json("PUT", "/api/admin/mic-avatar/sets/nope", Some(body))
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::NOT_FOUND, "mic_avatar.set_not_found")
    );
    // A refused change keeps the pictures.
    let (status, _) = h
        .json("PUT", &uri, Some(json!({ "name": "", "idle": c })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(h.on_disk(), [c]);
}

#[tokio::test]
async fn a_sets_file_that_cannot_be_parsed_is_an_error_and_is_never_overwritten() {
    let h = Harness::new();
    let a = h.picture("a.png", PNG).await;
    let file = h.dir.join("mic-avatar").join(FILE);
    fs::write(&file, "{ not json").unwrap();
    let (status, body) = h.json("GET", "/api/admin/mic-avatar/sets", None).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::INTERNAL_SERVER_ERROR, "mic_avatar.unreadable")
    );
    let (status, body) = h.add("x", &a, None).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::INTERNAL_SERVER_ERROR, "mic_avatar.unreadable")
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "{ not json");
    assert_eq!(h.on_disk(), [a], "the picture stays too");
}

#[tokio::test]
async fn a_sets_file_naming_a_path_outside_the_folder_is_unreadable_and_nothing_is_removed() {
    let h = Harness::new();
    let outside = h.dir.join("sentinel.txt");
    fs::write(&outside, "keep").unwrap();
    let file = h.dir.join("mic-avatar").join(FILE);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let planted = r#"{"sets":[{"id":"s1","name":"x","idle":"../sentinel.txt","talk":null,"afk":null}],"active":"s1"}"#;
    fs::write(&file, planted).unwrap();
    for (method, path) in [
        ("GET", "/api/admin/mic-avatar/sets"),
        ("DELETE", "/api/admin/mic-avatar/sets/s1"),
    ] {
        let (status, body) = h.json(method, path, None).await;
        assert_eq!(
            (status, code(&body)),
            (StatusCode::INTERNAL_SERVER_ERROR, "mic_avatar.unreadable"),
            "{method} {path}"
        );
    }
    assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
    assert_eq!(fs::read_to_string(&file).unwrap(), planted);
}

#[tokio::test]
async fn only_png_jpg_gif_and_webp_pictures_up_to_5_mb_are_taken() {
    let h = Harness::new();
    for (file, bytes) in [
        ("a.svg", b"<svg/>".as_slice()),
        ("a.png", GIF),
        ("a", PNG),
        ("a.txt", b"hello"),
    ] {
        let (status, body) = h.upload(file, bytes).await;
        assert_eq!(
            (status, code(&body)),
            (StatusCode::BAD_REQUEST, "mic_avatar.unsupported_image"),
            "{file}"
        );
    }
    let mut big = PNG.to_vec();
    big.resize(MAX_BYTES + 1, 0);
    let (status, body) = h.upload("big.png", &big).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::PAYLOAD_TOO_LARGE, "mic_avatar.image_too_large")
    );
    let mut exact = PNG.to_vec();
    exact.resize(MAX_BYTES, 0);
    assert_eq!(h.upload("exact.png", &exact).await.0, StatusCode::OK);
    // A new name every time.
    assert_ne!(h.picture("a.png", PNG).await, h.picture("a.png", PNG).await);
}

#[tokio::test]
async fn pictures_are_served_by_name_with_a_fixed_type_and_nothing_outside_the_folder() {
    let h = Harness::new();
    let a = h.picture("a.gif", GIF).await;
    fs::write(h.dir.join("settings.json"), "secret").unwrap();
    let get = |uri: String| Request::get(uri).body(Body::empty()).unwrap();

    let (status, res) = h.send(get(format!("/media/mic-avatar/{a}"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(res.headers()[header::CONTENT_TYPE], "image/gif");
    assert_eq!(res.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(
        axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap()
            .as_ref(),
        GIF
    );

    for name in [
        FILE,
        "..%2Fsettings.json",
        "..%5Csettings.json",
        "%2E%2E%2Fsettings.json",
        "0190a1b2-0000-7000-8000-000000000001.png",
        "0190a1b2-0000-7000-8000-000000000001.svg",
    ] {
        let (status, _) = h.send(get(format!("/media/mic-avatar/{name}"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{name}");
    }
    let (status, _) = h
        .send(get("/media/mic-avatar/../settings.json".into()))
        .await;
    assert_ne!(status, StatusCode::OK);
    // The listing is not a file route either.
    let (status, _) = h.send(get("/media/mic-avatar/".into())).await;
    assert_ne!(status, StatusCode::OK);
}

#[tokio::test]
async fn the_overlay_config_follows_the_set_in_use_the_animation_and_the_module() {
    let h = Harness::new();
    // No set: no pictures, but on, with the default animation.
    assert_eq!(
        h.config(),
        json!({ "enabled": true, "animation": "bounce", "images": null })
    );
    let (a, b) = (h.picture("a.png", PNG).await, h.picture("b.gif", GIF).await);
    let (_, first) = h.add("平常", &a, Some(&b)).await;
    let url = |n: &str| format!("/media/mic-avatar/{n}");
    // The AFK picture was left out: it falls back to the idle one.
    assert_eq!(
        h.config()["images"],
        json!({ "talking": url(&b), "idle": url(&a), "afk": url(&a) })
    );
    let (_, second) = h.add("聖誕節", &b, None).await;
    let uri = format!(
        "/api/admin/mic-avatar/sets/{}/use",
        second["id"].as_str().unwrap()
    );
    h.json("POST", &uri, None).await;
    assert_eq!(
        h.config()["images"],
        json!({ "talking": url(&b), "idle": url(&b), "afk": url(&b) })
    );
    // Replacing the pictures of the set in use shows at once.
    let c = h.picture("c.png", PNG).await;
    let uri = format!(
        "/api/admin/mic-avatar/sets/{}",
        second["id"].as_str().unwrap()
    );
    h.json("PUT", &uri, Some(json!({ "name": "聖誕節", "idle": c })))
        .await;
    assert_eq!(h.config()["images"]["idle"], url(&c));

    let (status, _) = h
        .json(
            "PUT",
            "/api/admin/mic-avatar/animation",
            Some(json!({ "animation": "slide" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(h.config()["animation"], "slide");
    assert_eq!(
        h.json("GET", "/api/admin/mic-avatar/animation", None)
            .await
            .1,
        json!({ "animation": "slide" })
    );
    let (status, body) = h
        .json(
            "PUT",
            "/api/admin/mic-avatar/animation",
            Some(json!({ "animation": "spin" })),
        )
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::BAD_REQUEST, "mic_avatar.invalid_animation")
    );
    assert_eq!(h.config()["animation"], "slide");

    // The module switch publishes, from the watcher task.
    h.modules.set_enabled(modules::MIC_AVATAR, false).unwrap();
    for _ in 0..100 {
        if h.config()["enabled"] == false {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(h.config()["enabled"], false);
    // Deleting the last set in use leaves no pictures.
    let uri = format!(
        "/api/admin/mic-avatar/sets/{}",
        first["id"].as_str().unwrap()
    );
    assert_eq!(h.json("DELETE", &uri, None).await.0, StatusCode::NO_CONTENT);
    let uri = format!(
        "/api/admin/mic-avatar/sets/{}",
        second["id"].as_str().unwrap()
    );
    assert_eq!(h.json("DELETE", &uri, None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(h.config()["images"], Value::Null);
}
