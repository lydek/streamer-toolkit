use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

use axum::{body::Body, http::Request};
use serde_json::{Value, json};
use tower::ServiceExt;

use super::*;
use crate::{application::LinkError, domain::Face};

#[derive(Clone, Default)]
struct FakeLink {
    down: Arc<AtomicBool>,
    sent: Arc<Mutex<Vec<String>>>,
}

impl Link for FakeLink {
    fn connected(&self) -> bool {
        !self.down.load(Ordering::SeqCst)
    }
    fn send(&self, command: String) -> Result<(), LinkError> {
        self.sent.lock().unwrap().push(command);
        Ok(())
    }
    fn express(&self, face: Face) -> Result<(), LinkError> {
        self.send(face.command())
    }
}

async fn call(app: &axum::Router, method: &str, uri: &str, body: Option<Value>) -> (u16, Value) {
    let req = Request::builder().method(method).uri(uri);
    let req = match body {
        Some(b) => req
            .header("content-type", "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn interactions_are_saved_listed_changed_deleted_and_tested() {
    let pool = db::tests::pool().await;
    let link = FakeLink::default();
    let app = routes(start(pool.clone(), link.clone(), |_| {}));
    let anvil =
        json!([{"kind": "drop", "item": 3, "amount": {"mode": "once", "count": 1}, "damage": 30}]);

    let (status, saved) = call(
        &app,
        "POST",
        "/api/admin/avatar/interactions",
        Some(json!({"name": " 砸鐵砧 ", "steps": anvil})),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(saved["name"], "砸鐵砧");
    assert_eq!(saved["steps"], anvil);
    let id = saved["id"].as_str().unwrap().to_owned();
    // Names may repeat.
    let (status, _) = call(
        &app,
        "POST",
        "/api/admin/avatar/interactions",
        Some(json!({"name": "砸鐵砧", "steps": [{"kind": "action", "action": "spin"}]})),
    )
    .await;
    assert_eq!(status, 200);
    for bad in [
        json!({"name": "", "steps": anvil}),
        json!({"name": "a", "steps": []}),
        json!({"name": "a", "steps": [{"kind": "camera", "camera": 10}]}),
        json!({"name": "a", "steps": [{"kind": "nope"}]}),
    ] {
        let (status, body) = call(&app, "POST", "/api/admin/avatar/interactions", Some(bad)).await;
        assert_eq!(
            (status, body["code"].as_str()),
            (400, Some("avatar.invalid"))
        );
    }

    let (_, all) = call(&app, "GET", "/api/admin/avatar/interactions", None).await;
    assert_eq!(all.as_array().unwrap().len(), 2);
    assert_eq!(all[0]["id"], id.as_str(), "oldest first");

    let (status, changed) = call(
        &app,
        "PUT",
        &format!("/api/admin/avatar/interactions/{id}"),
        Some(json!({"name": "倒地", "steps": [{"kind": "expression", "face": "sorrow"}]})),
    )
    .await;
    assert_eq!((status, changed["name"].as_str()), (200, Some("倒地")));
    let (status, _) = call(
        &app,
        "PUT",
        "/api/admin/avatar/interactions/missing",
        Some(json!({"name": "a", "steps": anvil})),
    )
    .await;
    assert_eq!(status, 404);
    // Triggers are saved with a change and read back; none when left out.
    assert_eq!(changed["triggers"], json!([]));
    let triggers = json!([
        {"kind": "follow"},
        {"kind": "reward", "reward_id": "r1", "title": "砸鐵砧"},
        {"kind": "health_zero"}
    ]);
    let (status, changed) = call(
        &app,
        "PUT",
        &format!("/api/admin/avatar/interactions/{id}"),
        Some(json!({"name": "倒地", "steps": [{"kind": "expression", "face": "sorrow"}], "triggers": triggers})),
    )
    .await;
    assert_eq!((status, &changed["triggers"]), (200, &triggers));
    let (_, all) = call(&app, "GET", "/api/admin/avatar/interactions", None).await;
    assert_eq!(all[0]["triggers"], triggers);
    // Health falling to 0 would set off an interaction that does damage again and again.
    let (status, body) = call(
        &app,
        "PUT",
        &format!("/api/admin/avatar/interactions/{id}"),
        Some(json!({"name": "倒地", "steps": anvil, "triggers": [{"kind": "health_zero"}]})),
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (400, Some("avatar.invalid"))
    );

    let (status, _) = call(
        &app,
        "POST",
        "/api/admin/avatar/interactions/test",
        Some(json!({"steps": [{"kind": "fx", "fx": "wave"}]})),
    )
    .await;
    assert_eq!(status, 204);
    let (status, _) = call(
        &app,
        "POST",
        "/api/admin/avatar/interactions/stop",
        Some(json!({"key": "draft"})),
    )
    .await;
    assert_eq!(status, 204);
    // A key is an interaction's ID at most 64 characters long: it is published to the admin window.
    let long = "k".repeat(65);
    for (uri, body) in [
        (
            "/api/admin/avatar/interactions/test",
            json!({"id": long, "steps": anvil}),
        ),
        ("/api/admin/avatar/interactions/stop", json!({"key": long})),
    ] {
        let (status, body) = call(&app, "POST", uri, Some(body)).await;
        assert_eq!(
            (status, body["code"].as_str()),
            (400, Some("avatar.invalid"))
        );
    }
    link.down.store(true, Ordering::SeqCst);
    let (status, body) = call(
        &app,
        "POST",
        "/api/admin/avatar/interactions/test",
        Some(json!({"id": id, "steps": anvil})),
    )
    .await;
    assert_eq!(
        (status, body["code"].as_str()),
        (409, Some("avatar.not_connected"))
    );

    let (status, _) = call(
        &app,
        "DELETE",
        &format!("/api/admin/avatar/interactions/{id}"),
        None,
    )
    .await;
    assert_eq!(status, 204);
    let (status, _) = call(
        &app,
        "DELETE",
        &format!("/api/admin/avatar/interactions/{id}"),
        None,
    )
    .await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn a_per_second_rate_is_kept_and_one_beyond_what_the_kind_takes_is_refused() {
    let pool = db::tests::pool().await;
    let app = routes(start(pool, FakeLink::default(), |_| {}));
    let steps = |kind: &str, per_second: u32| {
        json!([{"kind": kind, "item": 0, "damage": 0,
            "amount": {"mode": "for_seconds", "seconds": 10, "per_second": per_second}}])
    };
    for (kind, per_second) in [("throw", 20), ("drop", 5), ("food", 3)] {
        let (status, saved) = call(
            &app,
            "POST",
            "/api/admin/avatar/interactions",
            Some(json!({"name": "雨", "steps": steps(kind, per_second)})),
        )
        .await;
        assert_eq!(status, 200, "{kind}");
        assert_eq!(saved["steps"], steps(kind, per_second));
    }
    // Saved without a rate (before it existed): reads as 1.
    let (status, saved) = call(
        &app,
        "POST",
        "/api/admin/avatar/interactions",
        Some(
            json!({"name": "舊", "steps": [{"kind": "food", "item": 0, "damage": 0,
            "amount": {"mode": "for_seconds", "seconds": 10}}]}),
        ),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(saved["steps"][0]["amount"]["per_second"], 1);
    let id = saved["id"].as_str().unwrap().to_string();
    for (kind, per_second) in [("throw", 21), ("drop", 6), ("food", 6), ("throw", 0)] {
        for (method, uri, body) in [
            (
                "POST",
                "/api/admin/avatar/interactions".to_string(),
                json!({"name": "雨", "steps": steps(kind, per_second)}),
            ),
            (
                "POST",
                "/api/admin/avatar/interactions/test".to_string(),
                json!({"steps": steps(kind, per_second)}),
            ),
            (
                "PUT",
                format!("/api/admin/avatar/interactions/{id}"),
                json!({"name": "雨", "steps": steps(kind, per_second)}),
            ),
        ] {
            let (status, body) = call(&app, method, &uri, Some(body)).await;
            assert_eq!(
                (status, body["code"].as_str()),
                (400, Some("avatar.invalid")),
                "{kind} {per_second}"
            );
        }
    }
}
