use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use toolkit_core::time::{self, Timestamp};

/// The viewers a simulated event uses when no name is given, in turn (login, display name, name colour), so tests
/// of the chat display and overlays see several viewers, Chinese names and colours. Never recorded anywhere.
const VIEWERS: [(&str, &str, &str); 10] = [
    ("fish_tw", "小魚", "#FF7F50"),
    ("akai_tw", "阿凱", "#1E90FF"),
    ("berry_tw", "莓莓", "#FF69B4"),
    ("orange_tw", "橘子", "#DAA520"),
    ("rain_tw", "小雨", "#5F9EA0"),
    ("pianocat", "pianocat", "#9ACD32"),
    ("passerby_tw", "路人甲", "#8A2BE2"),
    ("newfriend_tw", "新朋友", "#00FF7F"),
    ("star_tw", "星星", "#FFFF00"),
    ("bear_tw", "小熊", "#D2691E"),
];
static NEXT_VIEWER: AtomicUsize = AtomicUsize::new(0);

/// Who a simulated event comes from.
struct Viewer {
    id: String,
    login: String,
    name: String,
    color: Option<String>,
}

/// The `n`th viewer of the list (it wraps around).
fn listed(n: usize) -> Viewer {
    let (login, name, color) = VIEWERS[n % VIEWERS.len()];
    Viewer {
        id: format!("sim-{login}"),
        login: login.into(),
        name: name.into(),
        color: Some(color.into()),
    }
}

/// The given name (as the one simulator account, as before), or the next viewer of the list when it is blank.
fn viewer(name: &str) -> Viewer {
    match name.trim() {
        "" => listed(NEXT_VIEWER.fetch_add(1, Ordering::Relaxed)),
        name => Viewer {
            id: "simulator".into(),
            login: "simulator".into(),
            name: name.chars().take(SIMULATED_NAME_MAX).collect(),
            color: None,
        },
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SimulatedChat {
    #[serde(default)]
    user_name: String,
    text: String,
    /// 1 to 20 messages (default 1). More than one: the first is `text` from `user_name`, the rest come one by one
    /// from the next viewers of the list, each with another line, so a busy chat can be seen.
    #[serde(default)]
    count: Option<u32>,
}

const BURST_MAX: u32 = 20;

/// The pause between the messages of a burst, so the chat overlay animates each (short in tests).
const BURST_GAP: std::time::Duration =
    std::time::Duration::from_millis(if cfg!(test) { 20 } else { 300 });

/// What the rest of a burst says, in turn.
const BURST_LINES: [&str; 8] = [
    "哈囉！",
    "這首好好聽",
    "+1",
    "主播晚安",
    "第一次來，好熱鬧",
    "今天唱什麼？",
    "LUL",
    "88888",
];

/// Sends a chat message tagged `source=simulation` through the same path as Twitch chat.
#[utoipa::path(
    post,
    path = "/api/admin/simulate/chat",
    tag = "admin",
    request_body = SimulatedChat,
    responses((status = 204), (status = 400, body = ErrorBody))
)]
pub(super) async fn simulate_chat(
    State(s): State<Arc<AdminState>>,
    Json(body): Json<SimulatedChat>,
) -> Response {
    let count = body.count.unwrap_or(1);
    if !(1..=BURST_MAX).contains(&count) {
        return error(StatusCode::BAD_REQUEST, "simulate.invalid_count");
    }
    if let Err(code) = send_chat(&s, &body.user_name, &body.text) {
        return error(StatusCode::BAD_REQUEST, code);
    }
    // The rest go out in the background, so the request answers at once.
    if count > 1 {
        tokio::spawn(async move {
            for n in 1..count as usize {
                tokio::time::sleep(BURST_GAP).await;
                let _ = send_chat(&s, "", BURST_LINES[(n - 1) % BURST_LINES.len()]);
            }
        });
    }
    StatusCode::NO_CONTENT.into_response()
}

/// A chat message tagged `source=simulation`, through the same path as Twitch chat; it reaches the chat display only.
pub(crate) fn send_chat(s: &AdminState, user_name: &str, text: &str) -> Result<(), &'static str> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > toolkit_core::twitch::MAX_CHAT_MESSAGE_LEN {
        return Err("simulate.invalid_text");
    }
    let who = viewer(user_name);
    s.chat.receive(
        ChatMessage {
            id: uuid::Uuid::now_v7().to_string(),
            broadcaster_id: String::new(),
            user_id: who.id,
            user_login: who.login,
            user_name: who.name,
            color: who.color,
            text: text.into(),
            fragments: vec![Fragment::Text(text.into())],
            badges: Vec::new(),
            highlighted: false,
            bits: 0,
            reply: None,
            twitch_badges: Vec::new(),
            shared_from: None,
            sent_at: time::millis(Timestamp::now()),
        },
        Source::Simulation,
    );
    Ok(())
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SimulatedAlert {
    kind: AlertKindName,
    /// Up to 25 characters; empty takes the next viewer of the built-in list.
    #[serde(default)]
    user_name: String,
    /// Months (`resubscribe`), subs (`gift`, 1 to 100), Bits (`cheer`) or raiders (`raid`), 1 to 100000;
    /// ignored for the other kinds.
    #[serde(default)]
    amount: Option<u32>,
    /// Up to 500 characters (`resubscribe`, `cheer`); ignored for the other kinds.
    #[serde(default)]
    message: String,
}

pub(crate) const SIMULATED_NAME_MAX: usize = 25;

pub(crate) const SIMULATED_GIFT_MAX: u32 = 100;

pub(crate) const SIMULATED_AMOUNT_MAX: u32 = 100_000;

/// The alerts Twitch would send. A gift also brings one gifted sub per recipient, so the simulator exercises
/// the same grouping as real gifts.
fn simulated_alerts(body: SimulatedAlert) -> Result<Vec<Alert>, &'static str> {
    let name = body.user_name.trim();
    if name.chars().count() > SIMULATED_NAME_MAX {
        return Err("simulate.invalid_name");
    }
    let message = body.message.trim().to_owned();
    if message.chars().count() > toolkit_core::twitch::MAX_CHAT_MESSAGE_LEN {
        return Err("simulate.invalid_text");
    }
    let max = match body.kind {
        AlertKindName::Gift => SIMULATED_GIFT_MAX,
        _ => SIMULATED_AMOUNT_MAX,
    };
    let amount = || {
        body.amount
            .filter(|n| (1..=max).contains(n))
            .ok_or("simulate.invalid_amount")
    };
    let kind = match body.kind {
        AlertKindName::Follow => AlertKind::Follow,
        AlertKindName::Subscribe => AlertKind::Subscribe {
            tier: 1,
            gifted: false,
        },
        AlertKindName::Resubscribe => AlertKind::Resubscribe {
            tier: 1,
            months: amount()?,
            message,
        },
        AlertKindName::Gift => AlertKind::Gift {
            tier: 1,
            count: amount()?,
        },
        AlertKindName::Cheer => AlertKind::Cheer {
            bits: amount()?,
            message,
        },
        AlertKindName::Raid => AlertKind::Raid { viewers: amount()? },
    };
    let now = time::millis(Timestamp::now());
    let alert = |who: Viewer, kind| Alert {
        id: uuid::Uuid::now_v7().to_string(),
        user_id: Some(who.id),
        user_login: Some(who.login),
        user_name: Some(who.name),
        kind,
        occurred_at: now.clone(),
    };
    let recipients = match kind {
        AlertKind::Gift { count, .. } => count,
        _ => 0,
    };
    let mut alerts = vec![alert(viewer(name), kind)];
    alerts.extend((1..=recipients).map(|_| {
        alert(
            viewer(""),
            AlertKind::Subscribe {
                tier: 1,
                gifted: true,
            },
        )
    }));
    Ok(alerts)
}

/// Sends a follow, sub, resub, gift, cheer or raid tagged `source=simulation` through the same path as Twitch.
#[utoipa::path(
    post,
    path = "/api/admin/simulate/alert",
    tag = "admin",
    request_body = SimulatedAlert,
    responses((status = 204), (status = 400, body = ErrorBody))
)]
pub(super) async fn simulate_alert(
    State(s): State<Arc<AdminState>>,
    body: Result<Json<SimulatedAlert>, JsonRejection>,
) -> Response {
    // An unknown kind or a malformed body gets an error code instead of axum's plain-text rejection.
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "simulate.invalid_alert");
    };
    match send_alert(&s, body) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(code) => error(StatusCode::BAD_REQUEST, code),
    }
}

/// An alert tagged `source=simulation`, through the same path as Twitch; it reaches the alerts overlay and starts
/// 虛擬形象 interactions, which record nothing.
pub(crate) fn send_alert(s: &AdminState, body: SimulatedAlert) -> Result<(), &'static str> {
    for alert in simulated_alerts(body)? {
        if let Some(trigger) = avatar::Trigger::of_alert(&alert.kind) {
            s.avatar.fire(trigger);
        }
        s.alerts.receive(alert, Source::Simulation);
    }
    Ok(())
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SimulatedCheckin {
    #[serde(default)]
    user_name: String,
    /// Stamps on the card, 1 to its slots; all of them shows the full-card effect.
    stamps: u32,
}

/// Shows a stamp card on `/overlay/checkin/` tagged `source=simulation`; nothing is recorded.
#[utoipa::path(
    post,
    path = "/api/admin/simulate/checkin",
    tag = "admin",
    request_body = SimulatedCheckin,
    responses((status = 204), (status = 400, description = "`simulate.invalid_checkin` or `simulate.invalid_stamps`", body = ErrorBody))
)]
pub(super) async fn simulate_checkin(
    State(s): State<Arc<AdminState>>,
    body: Result<Json<SimulatedCheckin>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "simulate.invalid_checkin");
    };
    match send_checkin(&s, &body.user_name, body.stamps) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(code) => error(StatusCode::BAD_REQUEST, code),
    }
}

/// A stamp card tagged `source=simulation`, which also starts 虛擬形象 interactions; nothing is recorded. Here, not
/// in the checkin module: the card style's test on OBS shows a card too and must start nothing.
pub(crate) fn send_checkin(
    s: &AdminState,
    user_name: &str,
    stamps: u32,
) -> Result<(), &'static str> {
    if s.checkin.simulate_card(&viewer(user_name).name, stamps) {
        s.avatar.fire(avatar::Trigger::Checkin);
        Ok(())
    } else {
        Err("simulate.invalid_stamps")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_viewer_list_goes_round_and_a_given_name_stays_the_simulator() {
        assert_ne!(listed(0).name, listed(1).name);
        assert_eq!(listed(10).login, listed(0).login);
        assert!(listed(3).color.is_some());
        let named = viewer(" Tester ");
        assert_eq!(
            (named.id.as_str(), named.name.as_str(), named.color),
            ("simulator", "Tester", None)
        );
    }

    fn simulate(json: serde_json::Value) -> Result<Vec<Alert>, &'static str> {
        simulated_alerts(serde_json::from_value(json).unwrap())
    }

    #[test]
    fn simulated_alerts_cover_every_kind_and_validate_input() {
        let kinds =
            |json| simulate(json).map(|a| a.into_iter().map(|a| a.kind).collect::<Vec<_>>());
        assert_eq!(
            kinds(serde_json::json!({"kind":"follow"})),
            Ok(vec![AlertKind::Follow])
        );
        assert_eq!(
            kinds(serde_json::json!({"kind":"subscribe"})),
            Ok(vec![AlertKind::Subscribe {
                tier: 1,
                gifted: false
            }])
        );
        assert_eq!(
            kinds(serde_json::json!({"kind":"resubscribe","amount":12,"message":" hi "})),
            Ok(vec![AlertKind::Resubscribe {
                tier: 1,
                months: 12,
                message: "hi".into()
            }])
        );
        assert_eq!(
            kinds(serde_json::json!({"kind":"cheer","amount":100})),
            Ok(vec![AlertKind::Cheer {
                bits: 100,
                message: String::new()
            }])
        );
        assert_eq!(
            kinds(serde_json::json!({"kind":"raid","amount":42})),
            Ok(vec![AlertKind::Raid { viewers: 42 }])
        );

        let gift =
            simulate(serde_json::json!({"kind":"gift","amount":3,"userName":"Viewer"})).unwrap();
        assert_eq!(gift[0].kind, AlertKind::Gift { tier: 1, count: 3 });
        assert_eq!(gift[0].user_name.as_deref(), Some("Viewer"));
        assert_eq!(gift.len(), 4, "the gift and one gifted sub per recipient");
        assert!(gift[1..].iter().all(|a| a.kind
            == AlertKind::Subscribe {
                tier: 1,
                gifted: true
            }));
        // A blank name takes a viewer from the list, with its own account; so does each gift recipient.
        let follow = simulate(serde_json::json!({"kind":"follow","userName":"  "})).unwrap();
        let name = follow[0].user_name.clone().unwrap();
        assert!(VIEWERS.iter().any(|v| v.1 == name), "{name}");
        assert!(follow[0].user_id.as_deref().unwrap().starts_with("sim-"));
        assert!(
            gift[1..]
                .iter()
                .all(|a| a.user_id.as_deref().unwrap().starts_with("sim-"))
        );

        for (json, code) in [
            (
                serde_json::json!({"kind":"follow","userName":"x".repeat(26)}),
                "simulate.invalid_name",
            ),
            (
                serde_json::json!({"kind":"cheer","amount":1,"message":"x".repeat(501)}),
                "simulate.invalid_text",
            ),
            (
                serde_json::json!({"kind":"gift","amount":101}),
                "simulate.invalid_amount",
            ),
            (
                serde_json::json!({"kind":"raid","amount":0}),
                "simulate.invalid_amount",
            ),
            (
                serde_json::json!({"kind":"cheer","amount":100_001}),
                "simulate.invalid_amount",
            ),
            (
                serde_json::json!({"kind":"resubscribe"}),
                "simulate.invalid_amount",
            ),
        ] {
            assert_eq!(simulate(json).unwrap_err(), code);
        }
    }
}
