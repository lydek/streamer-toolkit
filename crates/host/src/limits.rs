//! The input limits the Host enforces, written to `apps/web/src/api/limits.json` by `pnpm api:gen` so the admin
//! and console pages take them from here instead of keeping their own copies. CI regenerates the file and
//! fails on a difference.

use serde_json::{Value, json};
use toolkit_core::twitch::MAX_CHAT_MESSAGE_LEN;

use crate::admin::simulate;

/// Grouped by feature, in camelCase like the API.
pub fn limits() -> Value {
    json!({
        "chat": { "messageMax": MAX_CHAT_MESSAGE_LEN },
        "simulate": {
            "nameMax": simulate::SIMULATED_NAME_MAX,
            "giftMax": simulate::SIMULATED_GIFT_MAX,
            "amountMax": simulate::SIMULATED_AMOUNT_MAX,
        },
    })
}
