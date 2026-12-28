use super::*;
use crate::application::{BotLookups, BotService, BoxFuture, ChatSender};
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use axum::response::Response;
use std::sync::Arc;
use toolkit_core::{
    commands::{Allowed, CommandEntry, CommandTable, Declared},
    modules::Modules,
    settings,
};
use tower::ServiceExt;

struct NoSender;
impl ChatSender for NoSender {
    fn can_send(&self) -> bool {
        false
    }
    fn send(&self, _: String) -> BoxFuture<Result<String, String>> {
        Box::pin(async { Err("not used".into()) })
    }
}
struct NoLookups;
impl BotLookups for NoLookups {
    fn counter_value(&self, _: String) -> BoxFuture<Option<i64>> {
        Box::pin(async { None })
    }
    fn followed_at(
        &self,
        _: String,
    ) -> BoxFuture<Result<Option<toolkit_core::time::Timestamp>, String>> {
        Box::pin(async { Ok(None) })
    }
}

fn req(method: Method, uri: &str, body: Option<serde_json::Value>) -> Request<Body> {
    let b = Request::builder().method(method).uri(uri);
    match body {
        Some(json) => b
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json.to_string())),
        None => b.body(Body::empty()),
    }
    .unwrap()
}

async fn json(res: Response) -> serde_json::Value {
    let body = axum::body::to_bytes(res.into_body(), 65536).await.unwrap();
    serde_json::from_slice(&body).unwrap_or_default()
}

#[tokio::test]
async fn commands_are_added_edited_and_deleted_and_never_clash_with_another_feature() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let table = Arc::new(CommandTable::load(dir.clone(), vec![]));
    // Another feature's command.
    table
        .set(
            "counter.k",
            CommandEntry {
                name: "死亡".into(),
                allowed: Allowed::Everyone,
                module: "counter".into(),
                label: Some("死亡次數".into()),
            },
            |_| {},
        )
        .unwrap();
    let service = BotService::start(
        dir.clone(),
        table,
        Arc::new(Modules::load(dir.clone())),
        Arc::new(NoSender),
        Arc::new(NoLookups),
        Arc::new(|_, _| {}),
    );
    let app = routes(service);
    let command = |name: &str, reply: &str| serde_json::json!({ "name": name, "allowed": "subscriber", "reply": reply, "cooldown_seconds": 30, "viewer_cooldown_seconds": 0, "enabled": true });

    let res = app
        .clone()
        .oneshot(req(
            Method::POST,
            "/api/admin/bot/commands",
            Some(command(" !discord ", " 歡迎加入 ")),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let made = json(res).await;
    assert_eq!(
        (&made["name"], &made["reply"], &made["allowed"]),
        (&"discord".into(), &"歡迎加入".into(), &"subscriber".into())
    );
    let id = made["id"].as_str().unwrap().to_owned();
    let saved = settings::load(&dir);
    assert_eq!(saved.bot.commands[0].reply, "歡迎加入");
    assert_eq!(saved.chat_commands[&format!("bot.{id}")].name, "discord");

    // Taken by the counter, or not a command at all.
    let res = app
        .clone()
        .oneshot(req(
            Method::POST,
            "/api/admin/bot/commands",
            Some(command("死亡", "x")),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CONFLICT);
    assert_eq!(json(res).await["label"], "死亡次數");
    let several = |more: Vec<String>| {
        let mut body = command("many", "一");
        body["more"] = more.into();
        body
    };
    for bad in [
        several(vec![" ".into()]),
        several(vec!["字".repeat(501)]),
        several(vec!["x".into(); 100]),
        command("two words", "x"),
        command("ok", " "),
        command("ok", &"字".repeat(501)),
    ] {
        let res = app
            .clone()
            .oneshot(req(Method::POST, "/api/admin/bot/commands", Some(bad)))
            .await
            .unwrap();
        assert_eq!(json(res).await["code"], "bot.invalid");
    }

    let res = app
        .clone()
        .oneshot(req(
            Method::PUT,
            &format!("/api/admin/bot/commands/{id}"),
            Some({
                let mut body = command("dc", "改了");
                body["more"] = serde_json::json!([" 第二句 ", "第三句"]);
                body
            }),
        ))
        .await
        .unwrap();
    let changed = json(res).await;
    assert_eq!(changed["name"], "dc");
    assert_eq!(changed["more"], serde_json::json!(["第二句", "第三句"]));
    assert_eq!(
        settings::load(&dir).bot.commands[0].more,
        ["第二句", "第三句"]
    );
    let res = app
        .clone()
        .oneshot(req(Method::GET, "/api/admin/bot/commands", None))
        .await
        .unwrap();
    assert_eq!(json(res).await.as_array().unwrap().len(), 1);

    let res = app
        .clone()
        .oneshot(req(
            Method::DELETE,
            &format!("/api/admin/bot/commands/{id}"),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let saved = settings::load(&dir);
    assert!(saved.bot.commands.is_empty());
    assert!(!saved.chat_commands.contains_key(&format!("bot.{id}")));
    let res = app
        .oneshot(req(
            Method::DELETE,
            &format!("/api/admin/bot/commands/{id}"),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn trying_a_message_fills_it_in_and_lists_what_stays_as_typed() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let service = BotService::start(
        dir.clone(),
        Arc::new(CommandTable::load(dir.clone(), vec![])),
        Arc::new(Modules::load(dir.clone())),
        Arc::new(NoSender),
        Arc::new(NoLookups),
        Arc::new(|_, _| {}),
    );
    let app = routes(service);
    let before = std::fs::read_dir(&dir).unwrap().count();
    let try_out = |body: serde_json::Value| {
        let app = app.clone();
        async move {
            app.oneshot(req(Method::POST, "/api/admin/bot/preview", Some(body)))
                .await
                .unwrap()
        }
    };

    // A command reply: the sample viewer, what they typed, and a sample follow date.
    let res = try_out(serde_json::json!({
        "template": "{user} → {target}，{followage}，{觀衆} {amount} {count:x}",
        "viewer": "小魚",
        "args": " @小明 嗨 ",
    }))
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        json(res).await,
        serde_json::json!({
            "text": "小魚 → 小明，1 年 3 個月，{觀衆} {amount} {count:x}",
            "left": ["{觀衆}", "{amount}", "{count:x}"],
        })
    );
    // A timer has no viewer; nothing left to send is no text.
    let res = try_out(serde_json::json!({ "template": "{user} {uptime}" })).await;
    assert_eq!(
        json(res).await,
        serde_json::json!({ "text": "{user} 未開播", "left": ["{user}"] })
    );
    let res = try_out(serde_json::json!({ "template": "{args}", "args": "" })).await;
    assert_eq!(json(res).await["text"], serde_json::Value::Null);
    // Cheers and raids bring a number.
    let body = serde_json::json!({ "template": "{amount}", "viewer": "小魚", "amount": 8 });
    assert_eq!(json(try_out(body).await).await["text"], "8");

    let res = try_out(serde_json::json!({ "template": "x".repeat(501) })).await;
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    // Nothing is written.
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), before);
}

#[tokio::test]
async fn other_features_commands_are_listed_and_the_bots_own_are_not() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let declared = |key, module, default_name, fixed| Declared {
        key,
        module,
        default_name,
        fixed,
    };
    let table = Arc::new(CommandTable::load(
        dir.clone(),
        vec![
            declared("checkin", "checkin", "打卡", None),
            declared("clips.so", "clips", "so", Some(Allowed::Moderator)),
        ],
    ));
    let entry = |name: &str, module: &str, label: Option<&str>| CommandEntry {
        name: name.into(),
        allowed: Allowed::Vip,
        module: module.into(),
        label: label.map(Into::into),
    };
    table
        .set(
            "counter.k",
            entry("死亡", "counter", Some("死亡次數")),
            |_| {},
        )
        .unwrap();
    table
        .set("bot.x", entry("discord", "bot", None), |_| {})
        .unwrap();
    let service = BotService::start(
        dir.clone(),
        table,
        Arc::new(Modules::load(dir.clone())),
        Arc::new(NoSender),
        Arc::new(NoLookups),
        Arc::new(|_, _| {}),
    );
    let res = routes(service)
        .oneshot(req(Method::GET, "/api/admin/bot/other-commands", None))
        .await
        .unwrap();
    assert_eq!(
        json(res).await,
        serde_json::json!([
            { "module": "checkin", "label": null, "name": "打卡", "allowed": "everyone", "fixed": false },
            { "module": "clips", "label": null, "name": "so", "allowed": "moderator", "fixed": true },
            { "module": "counter", "label": "死亡次數", "name": "死亡", "allowed": "vip", "fixed": false },
        ])
    );
}
