//! Viewers the fake can send events from: Chinese and English display names, name colours, Twitch's default avatars
//! (some left without one, to show the app's initial circle) and chat badges (subscriber, moderator, VIP). Images come
//! from Twitch's CDN, so they load only with a network; the app falls back without one.

use std::sync::atomic::{AtomicUsize, Ordering};

/// One fake viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FakeViewer {
    pub login: &'static str,
    pub name: &'static str,
    pub color: &'static str,
    /// A Twitch default avatar, or none.
    pub avatar: Option<&'static str>,
    /// A chat badge (`set_id`, `id`), or none.
    pub badge: Option<(&'static str, &'static str)>,
}

const fn avatar(id: &'static str) -> Option<&'static str> {
    Some(id)
}

pub const VIEWERS: [FakeViewer; 8] = [
    FakeViewer {
        login: "fish_tw",
        name: "小魚",
        color: "#FF7F50",
        avatar: avatar("998f01ae-def8-11e9-b95c-784f43822e80"),
        badge: Some(("subscriber", "0")),
    },
    FakeViewer {
        login: "akai_tw",
        name: "阿凱",
        color: "#1E90FF",
        avatar: avatar("ead5c8b2-a4c9-4724-b1dd-9f00b46cbd3d"),
        badge: Some(("moderator", "1")),
    },
    FakeViewer {
        login: "berry_tw",
        name: "莓莓",
        color: "#FF69B4",
        avatar: avatar("cdd517fe-def4-11e9-948e-784f43822e80"),
        badge: Some(("vip", "1")),
    },
    FakeViewer {
        login: "orange_tw",
        name: "橘子",
        color: "#DAA520",
        avatar: None,
        badge: None,
    },
    FakeViewer {
        login: "rain_tw",
        name: "小雨",
        color: "#5F9EA0",
        avatar: avatar("294c98b5-e34d-42cd-a8f0-140b72fba9b0"),
        badge: Some(("subscriber", "0")),
    },
    FakeViewer {
        login: "pianocat",
        name: "pianocat",
        color: "#9ACD32",
        avatar: None,
        badge: None,
    },
    FakeViewer {
        login: "passerby_tw",
        name: "路人甲",
        color: "#8A2BE2",
        avatar: avatar("13e5fa74-defa-11e9-809c-784f43822e80"),
        badge: None,
    },
    FakeViewer {
        login: "newfriend_tw",
        name: "新朋友",
        color: "#00FF7F",
        avatar: None,
        badge: None,
    },
];

/// The list viewer with this login, if any.
pub fn find(login: &str) -> Option<&'static FakeViewer> {
    VIEWERS.iter().find(|v| v.login == login)
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// The next viewer of the list, in turn, so each pick differs from the last.
pub fn next() -> &'static FakeViewer {
    &VIEWERS[NEXT.fetch_add(1, Ordering::Relaxed) % VIEWERS.len()]
}

/// A viewer's avatar URL on Twitch's CDN, or an empty string.
pub fn avatar_url(v: Option<&FakeViewer>) -> String {
    v.and_then(|v| v.avatar)
        .map(|id| format!("https://static-cdn.jtvnw.net/user-default-pictures-uv/{id}-profile_image-300x300.png"))
        .unwrap_or_default()
}

/// Twitch emotes the fake turns into emote fragments when a chat message has their name as a word (global emotes).
pub const EMOTES: [(&str, &str); 4] = [
    ("Kappa", "25"),
    ("LUL", "425618"),
    ("HeyGuys", "30259"),
    ("PogChamp", "305954156"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_goes_round_the_list_and_find_knows_each_login() {
        let first = next().login;
        let second = next().login;
        assert_ne!(first, second);
        assert!(VIEWERS.iter().all(|v| find(v.login) == Some(v)));
        assert!(find("nobody").is_none());
        assert!(avatar_url(find("fish_tw")).starts_with("https://static-cdn.jtvnw.net/"));
        assert_eq!(avatar_url(find("orange_tw")), "");
        assert_eq!(avatar_url(None), "");
    }
}
