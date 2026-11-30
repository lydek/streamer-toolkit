//! 揪團: starting and canceling a raid through Helix (`channel:manage:raids`), with an optional chat message sent
//! first as the streamer (`user:write:chat`). The message lives in `settings.json`.

use super::chat_send::{Posted, post_chat};
use super::rewards::broadcaster_with;
use super::*;
use toolkit_core::settings::RaidSettings;

const SCOPE: &str = "channel:manage:raids";
const CHAT_SCOPE: &str = "user:write:chat";
/// Twitch's limit for one chat message.
const MESSAGE_MAX_CHARS: usize = 500;
const LOGIN_MAX_CHARS: usize = 25;

/// A Twitch login as typed (an `@` in front is fine), lowercased; `None` when it cannot be one.
fn login(typed: &str) -> Option<String> {
    let login = typed.trim().trim_start_matches('@').to_ascii_lowercase();
    let ok = !login.is_empty()
        && login.len() <= LOGIN_MAX_CHARS
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    ok.then_some(login)
}

/// The chat message with `{頻道}` filled, within Twitch's limit.
fn announcement(template: &str, channel: &str) -> String {
    template
        .replace("{頻道}", channel)
        .chars()
        .take(MESSAGE_MAX_CHARS)
        .collect()
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct StartRaid {
    /// The target's Twitch login; an `@` in front is fine.
    channel: String,
    /// Say the saved message in chat first.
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
        (status = 400, description = "`raids.invalid`: the message is empty or over 500 characters", body = ErrorBody),
        (status = 500, body = ErrorBody),
    )
)]
pub(super) async fn set_raid_settings(
    State(s): State<Arc<AdminState>>,
    Json(body): Json<RaidSettings>,
) -> Response {
    let message = body.message.trim().to_owned();
    if message.is_empty() || message.chars().count() > MESSAGE_MAX_CHARS {
        return error(StatusCode::BAD_REQUEST, "raids.invalid");
    }
    match settings::update(&s.data_dir, |set| set.raids.message = message) {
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
    let result = post_chat(helix, id, &text).await;
    // Counts toward the chat bot's 30 seconds, whatever Twitch did with it.
    s.bot.note_manual_send();
    match result {
        Ok(Posted::Sent(_)) => None,
        Ok(Posted::Dropped) => Some("chat.send_dropped".into()),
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
        (status = 400, description = "`raids.invalid` (not a Twitch login), `raids.self`, `raids.refused` (e.g. the channel does not take raids), or not signed in", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`: the sign-in lacks `channel:manage:raids`", body = ErrorBody),
        (status = 404, description = "`raids.not_found`: no such channel", body = ErrorBody),
        (status = 409, description = "`raids.already`: a raid is already counting down", body = ErrorBody),
        (status = 429, description = "`raids.too_many`: over Twitch's raid limit", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn start_raid(
    State(s): State<Arc<AdminState>>,
    Json(body): Json<StartRaid>,
) -> Response {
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
    if !target_id.bytes().all(|b| b.is_ascii_digit()) {
        return auth_error(AuthError::InvalidResponse);
    }
    if target_id == id {
        return error(StatusCode::BAD_REQUEST, "raids.self");
    }
    // Said first, so chat hears it before everyone leaves; the raid starts whatever became of it.
    let announce_error = if body.announce {
        announce(&s, &helix, &id, display_name).await
    } else {
        None
    };
    match helix
        .post(&format!(
            "/raids?from_broadcaster_id={id}&to_broadcaster_id={target_id}"
        ))
        .await
    {
        Ok(()) => Json(RaidStarted {
            display_name: display_name.to_owned(),
            announce_error,
        })
        .into_response(),
        Err(e) => raid_error(e),
    }
}

#[utoipa::path(
    delete,
    path = "/api/admin/raids",
    tag = "admin",
    responses(
        (status = 204, description = "The raid was canceled"),
        (status = 400, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`", body = ErrorBody),
        (status = 404, description = "`raids.none`: no raid is counting down", body = ErrorBody),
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
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(HelixError::Refused(404)) => error(StatusCode::NOT_FOUND, "raids.none"),
        Err(e) => raid_error(e),
    }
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
            MESSAGE_MAX_CHARS
        );
    }
}
