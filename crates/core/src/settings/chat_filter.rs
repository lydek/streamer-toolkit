//! The chat filter's rules and what each does.

use super::*;

/// Who the chat filter leaves alone besides the broadcaster and moderators, who always are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct ChatFilterExempt {
    pub vips: bool,
    pub subscribers: bool,
    /// IDs of custom viewer groups.
    pub groups: Vec<String>,
}

impl Default for ChatFilterExempt {
    fn default() -> Self {
        Self {
            vips: true,
            subscribers: true,
            groups: Vec::new(),
        }
    }
}

/// 聊天過濾 (docs/modules/chat-filter.md): which rules are on, their limits and lists. Every rule starts off.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(default)]
pub struct ChatFilterSettings {
    pub terms: ChatFilterSwitch,
    pub links: ChatFilterSwitch,
    pub repeats: ChatFilterRepeats,
    pub emotes: ChatFilterEmotes,
    pub caps: ChatFilterCaps,
    pub chars: ChatFilterChars,
    /// Blocked words and phrases; `*` stands for the rest of a word.
    pub blocked_terms: Vec<String>,
    /// Domains links may point to, with everything under them.
    pub allowed_urls: Vec<String>,
    pub exempt: ChatFilterExempt,
}

/// What is done about a message that breaks a rule.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChatFilterAction {
    #[default]
    Delete,
    Timeout,
    Ban,
}

/// Each rule's switch, what it does, and how long its timeout lasts (kept while another action is chosen).
macro_rules! chat_filter_rule {
    ($(#[$doc:meta])* $name:ident, $action:ident, $timeout:literal $(, $limit:ident = $value:literal)*) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
        #[serde(default)]
        pub struct $name {
            pub enabled: bool,
            pub action: ChatFilterAction,
            /// 1 to 1209600 (14 days).
            pub timeout_seconds: u32,
            $(pub $limit: u32,)*
        }

        impl Default for $name {
            fn default() -> Self {
                Self {
                    enabled: false,
                    action: ChatFilterAction::$action,
                    timeout_seconds: $timeout,
                    $($limit: $value,)*
                }
            }
        }
    };
}

chat_filter_rule!(
    /// A rule with no limit to set.
    ChatFilterSwitch,
    Delete,
    600
);
chat_filter_rule!(
    /// The same sentence `times` times within `seconds`.
    ChatFilterRepeats,
    Timeout,
    60,
    seconds = 30,
    times = 3
);
chat_filter_rule!(
    /// More than `count` Twitch emotes.
    ChatFilterEmotes,
    Delete,
    600,
    count = 15
);
chat_filter_rule!(
    /// At least `count` English letters, all upper case.
    ChatFilterCaps,
    Delete,
    600,
    count = 10
);
chat_filter_rule!(
    /// One character `count` times in a row.
    ChatFilterChars,
    Timeout,
    30,
    count = 12
);
