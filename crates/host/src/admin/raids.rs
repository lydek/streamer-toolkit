//! 揪團: starting and canceling a raid through Helix (`channel:manage:raids`), with an optional chat message sent
//! as the streamer once Twitch takes the raid (`user:write:chat`), and the followed channels that are live (`user:read:follows`) to pick
//! from, without the ones raided lately (the raids module keeps the started raids). The message and how many days
//! count as lately live in `settings.json`.

use super::chat_send::{Posted, post_chat};
use super::rewards::broadcaster_with;
use super::*;
use axum::extract::rejection::JsonRejection;
use toolkit_core::template_vars;
use toolkit_core::{settings::RaidSettings, time::Timestamp};

use toolkit_core::twitch::{MAX_CHAT_MESSAGE_LEN, scopes};
const SCOPE: &str = scopes::CHANNEL_MANAGE_RAIDS;
const CHAT_SCOPE: &str = scopes::USER_WRITE_CHAT;
const FOLLOWS_SCOPE: &str = scopes::USER_READ_FOLLOWS;

/// A Twitch login as typed (an `@` in front is fine), lowercased; `None` when it cannot be one.
fn login(typed: &str) -> Option<String> {
    let login = typed.trim().trim_start_matches('@').to_ascii_lowercase();
    let ok = !login.is_empty()
        && login.len() <= toolkit_core::twitch::MAX_LOGIN_LEN
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    ok.then_some(login)
}

/// The chat message with `{頻道}` filled, within Twitch's limit.
fn announcement(template: &str, channel: &str) -> String {
    template
        .replace(&template_vars::braced(template_vars::CHANNEL), channel)
        .chars()
        .take(MAX_CHAT_MESSAGE_LEN)
        .collect()
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct StartRaid {
    /// The target's Twitch login; an `@` in front is fine.
    channel: String,
    /// Say the saved message in chat once Twitch takes the raid.
    announce: bool,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct RaidStarted {
    /// The target's display name.
    display_name: String,
    /// Why the chat message did not go out (an error code), when it was asked for; the raid started anyway.
    #[schema(nullable)]
    announce_error: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/admin/raids/settings",
    tag = "admin",
    responses((status = 200, body = RaidSettings))
)]
pub(super) async fn raid_settings(State(s): State<Arc<AdminState>>) -> Json<RaidSettings> {
    Json(settings::load(&s.data_dir).raids)
}

#[utoipa::path(
    put,
    path = "/api/admin/raids/settings",
    tag = "admin",
    request_body = RaidSettings,
    responses(
        (status = 200, body = RaidSettings),
        (status = 400, description = "`raids.invalid`: the message is empty or over 500 characters, or over 90 days", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(super) async fn set_raid_settings(
    State(s): State<Arc<AdminState>>,
    body: Result<Json<RaidSettings>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "raids.invalid");
    };
    let raids = RaidSettings {
        message: body.message.trim().to_owned(),
        exclude_days: body.exclude_days,
    };
    if raids.message.is_empty()
        || raids.message.chars().count() > MAX_CHAT_MESSAGE_LEN
        || raids.exclude_days > ::raids::EXCLUDE_DAYS_MAX
    {
        return error(StatusCode::BAD_REQUEST, "raids.invalid");
    }
    match settings::update(&s.data_dir, |set| set.raids = raids) {
        Ok(saved) => Json(saved.raids).into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed"),
    }
}

/// Twitch refusing the raid itself, told apart by its status.
fn raid_error(e: HelixError) -> Response {
    match e {
        HelixError::Auth(e) => auth_error(e),
        HelixError::Refused(401 | 403) => error(StatusCode::FORBIDDEN, "twitch.scope_required"),
        // E.g. the target does not take raids, or is not allowed to be raided by this channel.
        HelixError::Refused(400) => error(StatusCode::BAD_REQUEST, "raids.refused"),
        HelixError::Refused(404) => error(StatusCode::NOT_FOUND, "raids.not_found"),
        HelixError::Refused(409) => error(StatusCode::CONFLICT, "raids.already"),
        // Twitch's own raid limit (10 in 10 minutes), not the request rate limit.
        HelixError::Refused(429) => error(StatusCode::TOO_MANY_REQUESTS, "raids.too_many"),
        e @ (HelixError::RateLimited(_) | HelixError::Refused(_)) => {
            error(StatusCode::BAD_GATEWAY, &e.to_string())
        }
    }
}

/// Says the saved message in chat as the streamer; `Some(code)` when it did not go out.
async fn announce(s: &AdminState, helix: &Helix, id: &str, display_name: &str) -> Option<String> {
    let granted = helix
        .auth()
        .token()
        .is_some_and(|t| t.scopes.iter().any(|x| x == CHAT_SCOPE));
    if !granted {
        return Some("twitch.scope_required".into());
    }
    let text = announcement(&settings::load(&s.data_dir).raids.message, display_name);
    let result = post_chat(helix, id, id, &text).await;
    // Counts toward the chat bot's 30 seconds, whatever Twitch did with it.
    s.bot.note_manual_send();
    match result {
        Ok(Posted::Sent(_)) => None,
        Ok(Posted::Dropped(_)) => Some("chat.send_dropped".into()),
        Err(HelixError::Refused(400)) => Some("chat.send_refused".into()),
        Err(e) => Some(e.to_string()),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/raids",
    tag = "admin",
    request_body = StartRaid,
    responses(
        (status = 200, description = "The raid is counting down on Twitch", body = RaidStarted),
        (status = 400, description = "`raids.invalid` (not a Twitch login), `raids.self`, `raids.refused` (e.g. the channel does not take raids)", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`: the sign-in lacks `channel:manage:raids`", body = ErrorBody),
        (status = 404, description = "`raids.not_found`: no such channel", body = ErrorBody),
        (status = 409, description = "`raids.already`: a raid is already counting down, or not signed in", body = ErrorBody),
        (status = 429, description = "`raids.too_many`: over Twitch's raid limit", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn start_raid(
    State(s): State<Arc<AdminState>>,
    body: Result<Json<StartRaid>, JsonRejection>,
) -> Response {
    let Ok(Json(body)) = body else {
        return error(StatusCode::BAD_REQUEST, "raids.invalid");
    };
    let Some(login) = login(&body.channel) else {
        return error(StatusCode::BAD_REQUEST, "raids.invalid");
    };
    let twitch = s.twitch.read().await.clone();
    let id = match broadcaster_with(&twitch, SCOPE) {
        Ok(id) => id,
        Err(denied) => return denied.response(),
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    // `login` only holds letters, digits and `_`, so it needs no escaping.
    let users = match helix.get_json(&format!("/users?login={login}")).await {
        Ok(users) => users,
        Err(e) => return raid_error(e),
    };
    let target = &users["data"][0];
    let (Some(target_id), Some(display_name)) =
        (target["id"].as_str(), target["display_name"].as_str())
    else {
        return error(StatusCode::NOT_FOUND, "raids.not_found");
    };
    if target_id.is_empty() || !target_id.bytes().all(|b| b.is_ascii_digit()) {
        return auth_error(AuthError::InvalidResponse);
    }
    if target_id == id {
        return error(StatusCode::BAD_REQUEST, "raids.self");
    }
    match helix
        .post(&format!(
            "/raids?from_broadcaster_id={id}&to_broadcaster_id={target_id}"
        ))
        .await
    {
        Ok(()) => {
            // Noted before the message goes out, so a cancel meanwhile finds it. The raid is on either way; a lost
            // note only lets the channel back into the live list early.
            if let Err(e) = ::raids::record_raid(&s.db, target_id, Timestamp::now()).await {
                tracing::warn!(error = %e, "raids: the started raid was not noted");
            }
            // Said once Twitch took the raid, so chat never hears of one that did not happen; the countdown leaves
            // time to read it. The raid stays on whatever became of the message.
            let announce_error = if body.announce {
                announce(&s, &helix, &id, display_name).await
            } else {
                None
            };
            Json(RaidStarted {
                display_name: display_name.to_owned(),
                announce_error,
            })
            .into_response()
        }
        Err(e) => raid_error(e),
    }
}

#[utoipa::path(
    delete,
    path = "/api/admin/raids",
    tag = "admin",
    responses(
        (status = 204, description = "The raid was canceled"),
        (status = 400, description = "`raids.refused`: Twitch refused the request", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`", body = ErrorBody),
        (status = 404, description = "`raids.none`: no raid is counting down", body = ErrorBody),
        (status = 409, description = "Not signed in", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn cancel_raid(State(s): State<Arc<AdminState>>) -> Response {
    let twitch = s.twitch.read().await.clone();
    let id = match broadcaster_with(&twitch, SCOPE) {
        Ok(id) => id,
        Err(denied) => return denied.response(),
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    match helix.delete(&format!("/raids?broadcaster_id={id}")).await {
        Ok(()) => {
            // A canceled raid does not count as raided lately: the channel goes back into the live list.
            let since = Timestamp::now()
                .checked_sub(::raids::COUNTDOWN)
                .unwrap_or(Timestamp::UNIX_EPOCH);
            if let Err(e) = ::raids::forget_latest_raid(&s.db, since).await {
                tracing::warn!(error = %e, "raids: the canceled raid is still noted");
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(HelixError::Refused(404)) => error(StatusCode::NOT_FOUND, "raids.none"),
        Err(e) => raid_error(e),
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct LiveChannel {
    id: String,
    login: String,
    display_name: String,
    /// The stream's category; empty when none is set.
    category: String,
    viewers: u64,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct LiveChannels {
    /// Followed channels that are live and were not raided lately, as Twitch orders them (most viewers first).
    channels: Vec<LiveChannel>,
    /// Live ones left out because they were raided lately.
    excluded: usize,
}

/// One live stream of a Get Followed Streams answer; `None` when a field is missing or the ID is not plain digits.
fn live_channel(stream: &serde_json::Value) -> Option<LiveChannel> {
    let text = |key: &str| stream[key].as_str().map(str::to_owned);
    let id =
        text("user_id").filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))?;
    Some(LiveChannel {
        id,
        login: text("user_login")?,
        display_name: text("user_name")?,
        category: text("game_name").unwrap_or_default(),
        viewers: stream["viewer_count"].as_u64().unwrap_or_default(),
    })
}

#[utoipa::path(
    get,
    path = "/api/admin/raids/live",
    tag = "admin",
    responses(
        (status = 200, body = LiveChannels),
        (status = 403, description = "`twitch.scope_required`: the sign-in lacks `user:read:follows`", body = ErrorBody),
        (status = 409, description = "Not signed in", body = ErrorBody),
        (status = 500, description = "`raids.storage_failed`: the started raids could not be read", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn live_channels(State(s): State<Arc<AdminState>>) -> Response {
    let twitch = s.twitch.read().await.clone();
    let id = match broadcaster_with(&twitch, FOLLOWS_SCOPE) {
        Ok(id) => id,
        Err(denied) => return denied.response(),
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    // shortcut: the first 100 live channels only (Helix's page size); follow the cursor if anyone follows more live.
    let answer = match helix
        .get_json(&format!("/streams/followed?user_id={id}&first=100"))
        .await
    {
        Ok(answer) => answer,
        Err(HelixError::Auth(e)) => return auth_error(e),
        Err(HelixError::Refused(401 | 403)) => {
            return error(StatusCode::FORBIDDEN, "twitch.scope_required");
        }
        Err(e) => return error(StatusCode::BAD_GATEWAY, &e.to_string()),
    };
    let Some(streams) = answer["data"].as_array() else {
        return auth_error(AuthError::InvalidResponse);
    };
    let days = settings::load(&s.data_dir).raids.exclude_days;
    let recent = match ::raids::raided_within(&s.db, days, Timestamp::now()).await {
        Ok(recent) => recent,
        Err(e) => {
            tracing::warn!(error = %e, "raids: the started raids could not be read");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "raids.storage_failed");
        }
    };
    let live: Vec<LiveChannel> = streams.iter().filter_map(live_channel).collect();
    let total = live.len();
    let channels: Vec<LiveChannel> = live
        .into_iter()
        .filter(|c| !recent.contains(&c.id))
        .collect();
    Json(LiveChannels {
        excluded: total - channels.len(),
        channels,
    })
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_is_taken_as_typed_or_refused() {
        assert_eq!(login(" @PianoCat ").as_deref(), Some("pianocat"));
        assert_eq!(login("night_owl_tw").as_deref(), Some("night_owl_tw"));
        for bad in ["", "@", "has space", "a/b", "名字", &"a".repeat(26)] {
            assert_eq!(login(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_message_names_the_channel_within_twitchs_limit() {
        assert_eq!(
            announcement("揪團去 {頻道}！{頻道} 等你", "鋼琴貓"),
            "揪團去 鋼琴貓！鋼琴貓 等你"
        );
        assert_eq!(
            announcement(&format!("{}{{頻道}}", "字".repeat(499)), "pianocat")
                .chars()
                .count(),
            MAX_CHAT_MESSAGE_LEN
        );
    }
}
