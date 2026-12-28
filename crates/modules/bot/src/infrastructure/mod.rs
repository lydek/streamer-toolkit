//! Admin API for the chat bot's commands; the Host puts these routes behind the admin token.

pub(crate) mod http;

use utoipa::OpenApi;

pub use http::{COMMANDS_MAX, REPLIES_MAX, RETURN_DAYS, TIMER_NAME_MAX_CHARS, TIMERS_MAX, routes};

#[derive(OpenApi)]
#[openapi(paths(
    http::list_commands,
    http::create_command,
    http::update_command,
    http::delete_command,
    http::status,
    http::preview,
    http::other_commands,
    http::list_timers,
    http::create_timer,
    http::update_timer,
    http::delete_timer,
    http::greetings,
    http::set_greetings
))]
struct BotApi;

pub fn openapi() -> utoipa::openapi::OpenApi {
    BotApi::openapi()
}

#[cfg(test)]
mod tests;
