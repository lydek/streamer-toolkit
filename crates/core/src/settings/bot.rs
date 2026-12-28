//! The chat bot: greetings, timers and commands.

use super::*;

/// What the chat bot says (docs/modules/chat-bot.md).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BotSettings {
    /// Each command's reply and cooldown; its name and who may use it are under `bot.<id>` in `chat_commands`.
    pub commands: Vec<BotCommand>,
    pub timers: Vec<BotTimer>,
    pub greetings: BotGreetings,
}

/// 自動感謝與歡迎: one message per kind, each switched on its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct BotGreetings {
    pub follow: Greeting,
    pub first_chat: Greeting,
    pub returning: ReturnGreeting,
    /// Subs and resubs; gifted subs are not thanked.
    pub sub: Greeting,
    pub bits: BitsGreeting,
    pub raid: Greeting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Greeting {
    pub enabled: bool,
    pub message: String,
}

/// A returning viewer's first message this stream, after `days` or more without being seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ReturnGreeting {
    pub enabled: bool,
    pub message: String,
    /// `false`: only tag the chat line (回訪 · N 天沒來); `true`: post the message.
    pub post: bool,
    pub days: u32,
}

/// Bits in three tiers: 1–99, 100–999, 1000 and more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct BitsGreeting {
    pub enabled: bool,
    pub small: String,
    pub medium: String,
    pub large: String,
}

impl Default for BotGreetings {
    /// The prototype's messages, each kind on as there (the module itself starts off).
    fn default() -> Self {
        use crate::zh_tw::greetings;
        let greeting = |enabled: bool, message: &str| Greeting {
            enabled,
            message: message.into(),
        };
        Self {
            follow: greeting(true, greetings::FOLLOW),
            first_chat: greeting(false, greetings::FIRST_CHAT),
            returning: ReturnGreeting {
                enabled: true,
                message: greetings::RETURNING.into(),
                post: false,
                days: 7,
            },
            sub: greeting(true, greetings::SUB),
            bits: BitsGreeting {
                enabled: true,
                small: greetings::BITS_SMALL.into(),
                medium: greetings::BITS_MEDIUM.into(),
                large: greetings::BITS_LARGE.into(),
            },
            raid: greeting(true, greetings::RAID),
        }
    }
}

/// A message posted on a timer while live, unless chat was too quiet since its last one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotTimer {
    /// UUID v7.
    pub id: String,
    pub name: String,
    pub message: String,
    pub every_minutes: u32,
    /// Chat lines needed since its last send (or the stream's start); fewer skip this time.
    pub min_chat_lines: u32,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotCommand {
    /// UUID v7; its key in the command table is `bot.<id>`.
    pub id: String,
    pub reply: String,
    /// The other sentences it may answer with: each use posts `reply` or one of these, at random.
    #[serde(default)]
    pub more: Vec<String>,
    /// Shared by everyone; 0: no cooldown.
    pub cooldown_seconds: u32,
    /// Each viewer's own; 0: no cooldown.
    #[serde(default)]
    pub viewer_cooldown_seconds: u32,
    pub enabled: bool,
}

#[cfg(test)]
mod tests {
    use super::BotCommand;

    #[test]
    fn a_command_saved_with_one_reply_still_loads() {
        let saved = r#"{ "id": "c1", "reply": "嗨", "cooldown_seconds": 30, "enabled": true }"#;
        let command: BotCommand = serde_json::from_str(saved).unwrap();
        assert_eq!((command.reply.as_str(), command.more.len()), ("嗨", 0));
    }
}
