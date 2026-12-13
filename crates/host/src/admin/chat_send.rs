//! Sending a chat message (Helix Send Chat Message, `user:write:chat`): as the streamer from the send box, as
//! the bot account when the chat bot has one.

use super::*;

/// Twitch's limit for one chat message.
const MESSAGE_MAX_CHARS: usize = 500;

#[derive(Deserialize, ToSchema)]
pub(crate) struct ChatSendBody {
    text: String,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ChatSent {
    /// Twitch's ID of the message, as chat events carry it.
    message_id: String,
}

#[derive(Deserialize)]
struct SendList {
    data: Vec<SendResult>,
}

#[derive(Deserialize)]
struct SendResult {
    message_id: String,
    is_sent: bool,
    #[serde(default)]
    drop_reason: Option<DropReason>,
}

/// Twitch's reason for not sending a message it took.
#[derive(Deserialize)]
pub(crate) struct DropReason {
    pub(crate) code: String,
    pub(crate) message: String,
}

/// What Twitch did with a message.
pub(crate) enum Posted {
    /// Sent, with its message ID (as chat events carry it).
    Sent(String),
    /// Taken but not sent (e.g. a duplicate or AutoMod), with Twitch's reason when it gave one.
    Dropped(Option<DropReason>),
}

/// Posts `text` to `broadcaster`'s chat as `sender`, whose token `helix` holds (Helix Send Chat Message); the admin
/// send box and the chat bot both go through here.
pub(crate) async fn post_chat(
    helix: &Helix,
    broadcaster: &str,
    sender: &str,
    text: &str,
) -> Result<Posted, HelixError> {
    let request = serde_json::json!({
        "broadcaster_id": broadcaster,
        "sender_id": sender,
        "message": text,
    });
    let body = helix.post_json_read("/chat/messages", &request).await?;
    match serde_json::from_value::<SendList>(body)
        .ok()
        .and_then(|l| l.data.into_iter().next())
    {
        Some(r) if r.is_sent => Ok(Posted::Sent(r.message_id)),
        Some(r) => Ok(Posted::Dropped(r.drop_reason)),
        None => Err(HelixError::Auth(AuthError::InvalidResponse)),
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/chat/send",
    tag = "admin",
    request_body = ChatSendBody,
    responses(
        (status = 200, body = ChatSent),
        (status = 400, description = "`chat.send_invalid` (empty or over 500 characters), `chat.send_refused` (Twitch refused the message), or not signed in", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`: the sign-in lacks `user:write:chat`", body = ErrorBody),
        (status = 422, description = "`chat.send_dropped`: Twitch took the message but did not send it (e.g. a duplicate or AutoMod)", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn chat_send(
    State(s): State<Arc<AdminState>>,
    Json(body): Json<ChatSendBody>,
) -> Response {
    let text = body.text.trim();
    if text.is_empty() || text.chars().count() > MESSAGE_MAX_CHARS {
        return error(StatusCode::BAD_REQUEST, "chat.send_invalid");
    }
    let twitch = s.twitch.read().await.clone();
    let Some(id) = twitch
        .token()
        .map(|t| t.user_id)
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    else {
        return auth_error(AuthError::SignInRequired);
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    let result = post_chat(&helix, &id, &id, text).await;
    // Counts toward the chat bot's 30 seconds, whatever Twitch did with it.
    s.bot.note_manual_send();
    match result {
        Ok(Posted::Sent(message_id)) => Json(ChatSent { message_id }).into_response(),
        Ok(Posted::Dropped(_)) => error(StatusCode::UNPROCESSABLE_ENTITY, "chat.send_dropped"),
        Err(HelixError::Auth(e)) => auth_error(e),
        Err(HelixError::Refused(401 | 403)) => {
            error(StatusCode::FORBIDDEN, "twitch.scope_required")
        }
        Err(HelixError::Refused(400)) => error(StatusCode::BAD_REQUEST, "chat.send_refused"),
        Err(e @ (HelixError::RateLimited(_) | HelixError::Refused(_))) => {
            error(StatusCode::BAD_GATEWAY, &e.to_string())
        }
    }
}
