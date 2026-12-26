//! Moderating from the chat log, as the broadcaster through Helix: deleting a message
//! (`moderator:manage:chat_messages`), timing out or banning a viewer (`moderator:manage:banned_users`). Nothing is
//! stored: what left the chat comes back through EventSub (`chat.removed`). The chat filter makes the same calls.

use super::*;
use crate::admin::rewards::{broadcaster_with, valid_twitch_id};
use serde_json::{Value, json};
use toolkit_core::twitch::scopes;

/// Twitch's longest timeout: two weeks.
const MAX_TIMEOUT_SECONDS: u32 = 1_209_600;

/// Removes `message_id` from the chat of `broadcaster`, whose token `helix` holds.
pub(crate) async fn delete_message(
    helix: &Helix,
    broadcaster: &str,
    message_id: &str,
) -> Result<(), HelixError> {
    helix
        .delete(&format!(
            "/moderation/chat?broadcaster_id={broadcaster}&moderator_id={broadcaster}&message_id={message_id}"
        ))
        .await
}

/// Times `user_id` out for `seconds`, or bans them when `None`; the answer is Twitch's.
pub(crate) async fn ban_user(
    helix: &Helix,
    broadcaster: &str,
    user_id: &str,
    seconds: Option<u32>,
) -> Result<Value, HelixError> {
    let mut data = json!({ "user_id": user_id });
    if let Some(seconds) = seconds {
        data["duration"] = seconds.into();
    }
    helix
        .post_json_read(
            &format!("/moderation/bans?broadcaster_id={broadcaster}&moderator_id={broadcaster}"),
            &json!({ "data": data }),
        )
        .await
}

/// Unknown fields are refused: a misspelt `seconds` would ban for good.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ChatBanBody {
    /// The viewer's Twitch user ID, as chat events carry it.
    user_id: String,
    /// How long the timeout lasts, 1 to 1209600 (two weeks); left out for a ban.
    #[serde(default)]
    seconds: Option<u32>,
}

/// A client for the signed-in broadcaster, and their ID, when the sign-in has `scope`.
async fn moderator(s: &AdminState, scope: &str) -> Result<(Helix, String), Response> {
    let twitch = s.twitch.read().await.clone();
    let id = broadcaster_with(&twitch, scope).map_err(|denied| denied.response())?;
    Ok((Helix::new(&s.endpoints.helix, twitch, s.http.clone()), id))
}

/// What a refusal that is not the route's own means.
fn refused(e: HelixError) -> Response {
    match e {
        HelixError::Auth(e) => auth_error(e),
        HelixError::Refused(401) => error(StatusCode::FORBIDDEN, "twitch.scope_required"),
        HelixError::RateLimited(_) | HelixError::Refused(429) => {
            error(StatusCode::TOO_MANY_REQUESTS, "twitch.rate_limited")
        }
        HelixError::Refused(status) => {
            tracing::warn!(status, "Twitch refused a chat moderation request");
            error(StatusCode::BAD_GATEWAY, "chat.moderation_refused")
        }
    }
}

#[utoipa::path(
    delete,
    path = "/api/admin/chat/messages/{message_id}",
    tag = "admin",
    params(("message_id" = String, Path, description = "Twitch's ID of the message")),
    responses(
        (status = 204, description = "Deleted on Twitch; `chat.removed` follows"),
        (status = 400, description = "`chat.moderation_invalid`, or `chat.delete_refused`: the broadcaster's or a moderator's message", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`: the sign-in lacks `moderator:manage:chat_messages`", body = ErrorBody),
        (status = 404, description = "`chat.delete_not_found`: gone already, or sent over 6 hours ago", body = ErrorBody),
        (status = 409, description = "Not signed in", body = ErrorBody),
        (status = 429, description = "`twitch.rate_limited`", body = ErrorBody),
        (status = 502, description = "`chat.moderation_refused`, or Twitch unreachable", body = ErrorBody),
    )
)]
pub(super) async fn delete_chat_message(
    State(s): State<Arc<AdminState>>,
    Path(message_id): Path<String>,
) -> Response {
    if !valid_twitch_id(&message_id) {
        return error(StatusCode::BAD_REQUEST, "chat.moderation_invalid");
    }
    let (helix, id) = match moderator(&s, scopes::MODERATOR_MANAGE_CHAT_MESSAGES).await {
        Ok(ready) => ready,
        Err(denied) => return denied,
    };
    match delete_message(&helix, &id, &message_id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(HelixError::Refused(400)) => error(StatusCode::BAD_REQUEST, "chat.delete_refused"),
        Err(HelixError::Refused(404)) => error(StatusCode::NOT_FOUND, "chat.delete_not_found"),
        Err(e) => refused(e),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/chat/bans",
    tag = "admin",
    request_body = ChatBanBody,
    responses(
        (status = 204, description = "Timed out or banned on Twitch, replacing a timeout already there; `chat.removed` follows"),
        (status = 400, description = "`chat.moderation_invalid`, or `chat.ban_refused`: banned already, or cannot be", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`: the sign-in lacks `moderator:manage:banned_users`", body = ErrorBody),
        (status = 409, description = "`chat.ban_busy`: someone else is changing this viewer's ban, or not signed in", body = ErrorBody),
        (status = 429, description = "`twitch.rate_limited`", body = ErrorBody),
        (status = 502, description = "`chat.moderation_refused`, or Twitch unreachable", body = ErrorBody),
    )
)]
pub(super) async fn ban_chatter(
    State(s): State<Arc<AdminState>>,
    Json(body): Json<ChatBanBody>,
) -> Response {
    let id_ok = !body.user_id.is_empty() && body.user_id.bytes().all(|b| b.is_ascii_digit());
    if !id_ok
        || body
            .seconds
            .is_some_and(|s| !(1..=MAX_TIMEOUT_SECONDS).contains(&s))
    {
        return error(StatusCode::BAD_REQUEST, "chat.moderation_invalid");
    }
    let (helix, id) = match moderator(&s, scopes::MODERATOR_MANAGE_BANNED_USERS).await {
        Ok(ready) => ready,
        Err(denied) => return denied,
    };
    match ban_user(&helix, &id, &body.user_id, body.seconds).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(HelixError::Refused(400)) => error(StatusCode::BAD_REQUEST, "chat.ban_refused"),
        Err(HelixError::Refused(409)) => error(StatusCode::CONFLICT, "chat.ban_busy"),
        Err(e) => refused(e),
    }
}
