//! A sighting of a viewer: who, and their roles when the event shows them.

use toolkit_core::{
    events::{Alert, ChannelPointsRedemption, ChatBadge, ChatMessage},
    zh_tw::viewer_roles as roles,
};

/// Most custom groups there can be.
const MAX_GROUPS: usize = 20;
/// Names that would read as a Twitch role or a filter of the viewer list.
const RESERVED: [&str; 6] = [
    roles::ALL,
    roles::BROADCASTER,
    roles::MODERATOR,
    roles::VIP,
    roles::SUBSCRIBER,
    roles::TEST,
];

/// Why a custom group cannot be saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidGroup {
    /// Not 1 to [`GROUP_NAME_MAX`] characters of plain text.
    Name,
    /// Another group or a reserved word has this name, ignoring case.
    NameTaken,
    /// Not `#rrggbb`.
    Color,
    /// There are [`MAX_GROUPS`] already.
    Full,
}

/// The longest group name, in characters.
pub const GROUP_NAME_MAX: usize = 20;

/// The name and colour a group is stored with. `others`: the names of the other groups. The colour goes into overlay
/// CSS, so nothing but `#rrggbb` passes.
pub(crate) fn group(
    name: &str,
    color: &str,
    others: &[String],
) -> Result<(String, String), InvalidGroup> {
    let name = name.trim();
    if !(1..=GROUP_NAME_MAX).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(InvalidGroup::Name);
    }
    let lower = name.to_lowercase();
    let taken = |other: &str| other.to_lowercase() == lower;
    if RESERVED.iter().any(|r| taken(r)) || others.iter().any(|o| taken(o)) {
        return Err(InvalidGroup::NameTaken);
    }
    let hex = color.strip_prefix('#').ok_or(InvalidGroup::Color)?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(InvalidGroup::Color);
    }
    Ok((name.to_owned(), color.to_ascii_lowercase()))
}

/// Whether one more group fits beside `count`.
pub(crate) fn room_for_group(count: usize) -> Result<(), InvalidGroup> {
    (count < MAX_GROUPS).then_some(()).ok_or(InvalidGroup::Full)
}

/// The roles a chat message's badges show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Roles {
    pub(crate) broadcaster: bool,
    pub(crate) moderator: bool,
    pub(crate) vip: bool,
    pub(crate) subscriber: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sighting {
    pub(crate) user_id: String,
    pub(crate) login: String,
    pub(crate) name: String,
    /// Only chat shows roles; other sightings keep the stored ones.
    pub(crate) roles: Option<Roles>,
}

impl Sighting {
    pub(crate) fn from_chat(m: &ChatMessage) -> Self {
        let has = |b| m.badges.contains(&b);
        Self {
            user_id: m.user_id.clone(),
            login: m.user_login.clone(),
            name: m.user_name.clone(),
            roles: Some(Roles {
                broadcaster: has(ChatBadge::Broadcaster),
                moderator: has(ChatBadge::Moderator),
                vip: has(ChatBadge::Vip),
                subscriber: has(ChatBadge::Subscriber),
            }),
        }
    }

    /// `None` for an anonymous gift or cheer.
    pub(crate) fn from_alert(a: &Alert) -> Option<Self> {
        Some(Self {
            user_id: a.user_id.clone()?,
            login: a.user_login.clone()?,
            name: a.user_name.clone()?,
            roles: None,
        })
    }

    pub(crate) fn from_redemption(r: &ChannelPointsRedemption) -> Self {
        Self {
            user_id: r.user_id.clone(),
            login: r.user_login.clone(),
            name: r.user_name.clone(),
            roles: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_custom_group_takes_the_name_of_a_role_or_filter() {
        for name in [
            "全部",
            "實況主",
            "管理員",
            "vip",
            "Vip",
            "訂閱者",
            "測試帳號",
        ] {
            assert_eq!(
                group(name, "#000000", &[]),
                Err(InvalidGroup::NameTaken),
                "{name}"
            );
        }
    }
    use toolkit_core::events::AlertKind;

    #[test]
    fn only_chat_carries_roles_and_anonymous_alerts_are_nobody() {
        let chat = ChatMessage {
            id: "c".into(),
            broadcaster_id: String::new(),
            user_id: "7".into(),
            user_login: "fan".into(),
            user_name: "Fan".into(),
            color: None,
            text: "hi".into(),
            fragments: vec![],
            badges: vec![ChatBadge::Vip, ChatBadge::Subscriber],
            highlighted: false,
            bits: 0,
            reply: None,
            twitch_badges: Vec::new(),
            shared_from: None,
            sent_at: "2026-11-19T10:00:00Z".into(),
        };
        assert_eq!(
            Sighting::from_chat(&chat).roles,
            Some(Roles {
                vip: true,
                subscriber: true,
                ..Roles::default()
            })
        );
        let anonymous = Alert {
            id: "a".into(),
            user_id: None,
            user_login: None,
            user_name: None,
            kind: AlertKind::Gift { tier: 1, count: 5 },
            occurred_at: "2026-11-19T10:00:00Z".into(),
        };
        assert_eq!(Sighting::from_alert(&anonymous), None);
    }

    #[test]
    fn a_group_needs_a_free_plain_name_and_a_hex_colour() {
        let others = vec!["繪師".to_owned(), "Artist".to_owned()];
        let ok = group("  老觀眾 ", "#FAcc15", &others).unwrap();
        assert_eq!(ok, ("老觀眾".into(), "#facc15".into()));
        assert!(group(&"字".repeat(20), "#000000", &others).is_ok());
        for (name, why) in [
            ("", InvalidGroup::Name),
            ("   ", InvalidGroup::Name),
            ("a\nb", InvalidGroup::Name),
            (&"字".repeat(21), InvalidGroup::Name),
            ("artist", InvalidGroup::NameTaken),
            ("繪師", InvalidGroup::NameTaken),
            ("Vip", InvalidGroup::NameTaken),
            ("全部", InvalidGroup::NameTaken),
            ("實況主", InvalidGroup::NameTaken),
            ("管理員", InvalidGroup::NameTaken),
            ("訂閱者", InvalidGroup::NameTaken),
            ("測試帳號", InvalidGroup::NameTaken),
        ] {
            assert_eq!(group(name, "#000000", &others), Err(why), "{name:?}");
        }
        for color in [
            "", "000000", "#00000", "#0000000", "#00000g", "red", "#fff;}",
        ] {
            assert_eq!(
                group("新", color, &others),
                Err(InvalidGroup::Color),
                "{color}"
            );
        }
        assert!(room_for_group(19).is_ok());
        assert_eq!(room_for_group(20), Err(InvalidGroup::Full));
    }
}
