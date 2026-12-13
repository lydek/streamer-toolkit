//! 設定檔: named sets of the module switches, home tiles, shortcuts and background music scene rules. The settings in use are the live fields of
//! `settings.json`; the others are stored whole, and switching swaps them in one write.

use std::collections::HashSet;

use crate::settings::{ParkedModule, Playlist, Profile, SceneRule, Settings};

/// The name of a profile that was never given one.
pub const DEFAULT_NAME: &str = "預設";
/// Characters in a name.
pub const MAX_NAME: usize = 12;
/// Profiles altogether.
pub const MAX_PROFILES: usize = 20;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProfileError {
    #[error("profiles.invalid_name")]
    InvalidName,
    #[error("profiles.name_taken")]
    NameTaken,
    #[error("profiles.not_found")]
    NotFound,
    #[error("profiles.in_use")]
    InUse,
    #[error("profiles.too_many")]
    TooMany,
}

pub fn active_name(s: &Settings) -> &str {
    s.profile_name.as_deref().unwrap_or(DEFAULT_NAME)
}

/// Where the profile in use stands in [`all`].
pub fn active_position(s: &Settings) -> usize {
    s.profile_position.min(s.profiles.len())
}

/// The profile in use as it would be stored. Modules off only because their service is unused count as on, and the
/// ones a switch holds paused are written closed again.
pub fn snapshot(s: &Settings) -> Profile {
    let parked: HashSet<&str> = s
        .services
        .iter()
        .flat_map(|u| u.parked.iter().map(|p| p.id.as_str()))
        .collect();
    let on = |list: &[String]| -> Vec<String> {
        list.iter()
            .filter(|m| !parked.contains(m.as_str()))
            .cloned()
            .collect()
    };
    let disabled = on(&s.disabled_modules);
    let mut closed = on(&s.closed_modules);
    for held in &s.held_closed {
        if disabled.contains(held) && !closed.contains(held) {
            closed.push(held.clone());
        }
    }
    closed.sort();
    Profile {
        name: active_name(s).to_owned(),
        disabled_modules: disabled,
        closed_modules: closed,
        home_tiles: s.home_tiles.clone(),
        home_tiles_before: s.home_tiles_before.clone(),
        home_tiles_after: s.home_tiles_after.clone(),
        home_tiles_version: s.home_tiles_version,
        hotkeys: s.hotkeys.clone(),
        bgm_scene_rules: s.bgm.scene_rules.clone(),
    }
}

/// Every profile in order, the one in use at [`active_position`].
pub fn all(s: &Settings) -> Vec<Profile> {
    let mut list = s.profiles.clone();
    list.insert(active_position(s), snapshot(s));
    list
}

/// `name` trimmed, when it can be a new name; `current` is the profile being renamed.
fn checked_name(s: &Settings, name: &str, current: Option<&str>) -> Result<String, ProfileError> {
    let name = name.trim();
    // `.` and `..` cannot be a URL path segment, which rename and delete take the name as.
    if matches!(name, "" | "." | "..")
        || name.chars().count() > MAX_NAME
        || name.chars().any(char::is_control)
    {
        return Err(ProfileError::InvalidName);
    }
    let taken = all(s)
        .iter()
        .any(|p| p.name == name && Some(p.name.as_str()) != current);
    if taken {
        return Err(ProfileError::NameTaken);
    }
    Ok(name.to_owned())
}

/// A new profile, last in the list, copying the one in use. Does not switch to it.
pub fn create(s: &mut Settings, name: &str) -> Result<(), ProfileError> {
    let name = checked_name(s, name, None)?;
    if s.profiles.len() + 1 >= MAX_PROFILES {
        return Err(ProfileError::TooMany);
    }
    let mut copy = snapshot(s);
    copy.name = name;
    s.profile_position = active_position(s);
    s.profiles.push(copy);
    Ok(())
}

pub fn rename(s: &mut Settings, from: &str, to: &str) -> Result<(), ProfileError> {
    if !all(s).iter().any(|p| p.name == from) {
        return Err(ProfileError::NotFound);
    }
    let to = checked_name(s, to, Some(from))?;
    if active_name(s) == from {
        s.profile_name = Some(to);
    } else if let Some(p) = s.profiles.iter_mut().find(|p| p.name == from) {
        p.name = to;
    }
    Ok(())
}

/// Removes a stored profile; the one in use, and so also the last one, stays.
pub fn delete(s: &mut Settings, name: &str) -> Result<(), ProfileError> {
    if active_name(s) == name {
        return Err(ProfileError::InUse);
    }
    let Some(at) = s.profiles.iter().position(|p| p.name == name) else {
        return Err(ProfileError::NotFound);
    };
    let active = active_position(s);
    // `at` counts without the profile in use: before it, that one moves up.
    s.profile_position = if at < active { active - 1 } else { active };
    s.profiles.remove(at);
    Ok(())
}

/// A scene rule whose playlist was deleted.
pub fn lost_playlist(rule: &SceneRule, playlists: &[Playlist]) -> bool {
    rule.playlist
        .as_ref()
        .is_some_and(|id| !playlists.iter().any(|p| p.id == *id))
}

/// Makes the stored profile `name` the one in use, storing the one leaving. `blocked` are the modules of unused
/// services: those the profile has on stay off and are parked for their service. A module the profile has closed
/// stays paused instead when `keep_paused` says it has events waiting; returns those.
pub fn activate(
    s: &mut Settings,
    name: &str,
    blocked: &[ParkedModule],
    keep_paused: impl Fn(&str) -> bool,
) -> Result<Vec<String>, ProfileError> {
    if active_name(s) == name {
        return Ok(Vec::new());
    }
    let mut list = all(s);
    let Some(to) = list.iter().position(|p| p.name == name) else {
        return Err(ProfileError::NotFound);
    };
    let mut target = list.remove(to);

    let held: Vec<String> = target
        .closed_modules
        .iter()
        // One closed already has nothing to keep: what arrived since was to be skipped.
        .filter(|m| !s.closed_modules.contains(m) && keep_paused(m))
        .cloned()
        .collect();
    target.closed_modules.retain(|m| !held.contains(m));

    if let Some(services) = &mut s.services {
        let unused = services.unused.clone();
        services.parked.retain(|p| !unused.contains(&p.service));
        for b in blocked.iter().filter(|b| unused.contains(&b.service)) {
            if !target.disabled_modules.contains(&b.id) {
                target.disabled_modules.push(b.id.clone());
                services.parked.push(b.clone());
            }
        }
        target.disabled_modules.sort();
    }

    s.profiles = list;
    s.profile_position = to;
    s.profile_name = Some(target.name);
    s.disabled_modules = target.disabled_modules;
    s.closed_modules = target.closed_modules;
    s.home_tiles = target.home_tiles;
    s.home_tiles_before = target.home_tiles_before;
    s.home_tiles_after = target.home_tiles_after;
    s.home_tiles_version = target.home_tiles_version;
    s.hotkeys = target.hotkeys;
    s.bgm.scene_rules = target.bgm_scene_rules;
    // `delete_playlist` only reaches the rules in use: one stored here may have lost its playlist since.
    let playlists = &s.bgm.playlists;
    for r in &mut s.bgm.scene_rules {
        if lost_playlist(r, playlists) {
            r.playlist = None;
            r.enabled = false;
        }
    }
    s.held_closed = held.clone();
    Ok(held)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{ExternalService, ServiceUse};

    fn settings_with(disabled: &[&str]) -> Settings {
        Settings {
            disabled_modules: disabled.iter().map(|m| (*m).to_owned()).collect(),
            ..Settings::default()
        }
    }

    fn names(s: &Settings) -> Vec<String> {
        all(s).into_iter().map(|p| p.name).collect()
    }

    #[test]
    fn a_new_profile_copies_the_one_in_use_and_switching_round_trips_without_reordering() {
        let mut s = settings_with(&["counter"]);
        s.home_tiles = Some(vec!["chat".into()]);
        create(&mut s, " 唱歌台 ").unwrap();
        create(&mut s, "遊戲台").unwrap();
        assert_eq!(names(&s), ["預設", "唱歌台", "遊戲台"]);
        assert_eq!(active_name(&s), "預設");
        let first = snapshot(&s);

        activate(&mut s, "遊戲台", &[], |_| false).unwrap();
        s.disabled_modules = vec!["songs".into()];
        s.home_tiles = None;
        activate(&mut s, "唱歌台", &[], |_| false).unwrap();
        assert_eq!(s.disabled_modules, ["counter"]);
        activate(&mut s, "預設", &[], |_| false).unwrap();
        assert_eq!(names(&s), ["預設", "唱歌台", "遊戲台"]);
        assert_eq!(snapshot(&s), first);
    }

    #[test]
    fn names_are_one_to_twelve_characters_and_unique_and_the_one_in_use_stays() {
        let mut s = Settings::default();
        for bad in ["", "   ", ".", " .. ", "一二三四五六七八九十十一二", "a\nb"] {
            assert_eq!(create(&mut s, bad), Err(ProfileError::InvalidName), "{bad}");
        }
        create(&mut s, "一二三四五六七八九十十").unwrap();
        assert_eq!(create(&mut s, "預設"), Err(ProfileError::NameTaken));
        assert_eq!(delete(&mut s, "預設"), Err(ProfileError::InUse));
        assert_eq!(delete(&mut s, "沒有"), Err(ProfileError::NotFound));
        rename(&mut s, "預設", "平常").unwrap();
        rename(&mut s, "平常", "平常").unwrap();
        assert_eq!(rename(&mut s, "平常", ".."), Err(ProfileError::InvalidName));
        assert_eq!(
            rename(&mut s, "平常", "一二三四五六七八九十十"),
            Err(ProfileError::NameTaken)
        );
        assert_eq!(active_name(&s), "平常");
    }

    #[test]
    fn deleting_a_profile_before_the_one_in_use_keeps_the_order() {
        let mut s = Settings::default();
        create(&mut s, "a").unwrap();
        create(&mut s, "b").unwrap();
        activate(&mut s, "b", &[], |_| false).unwrap();
        delete(&mut s, "預設").unwrap();
        assert_eq!(names(&s), ["a", "b"]);
        assert_eq!(active_name(&s), "b");
    }

    #[test]
    fn a_closed_module_with_events_waiting_is_paused_but_stays_closed_in_its_profile() {
        let mut s = Settings::default();
        create(&mut s, "off").unwrap();
        s.profiles[0].disabled_modules = vec!["checkin".into()];
        s.profiles[0].closed_modules = vec!["checkin".into()];
        let held = activate(&mut s, "off", &[], |m| m == "checkin").unwrap();
        assert_eq!(held, ["checkin"]);
        assert_eq!(s.disabled_modules, ["checkin"]);
        assert!(s.closed_modules.is_empty());
        assert_eq!(snapshot(&s).closed_modules, ["checkin"]);
    }

    #[test]
    fn modules_of_an_unused_service_stay_off_and_are_parked_for_what_the_profile_has_on() {
        let parked = |id: &str| ParkedModule {
            service: ExternalService::Twitch,
            id: id.into(),
        };
        // Made while Twitch is unused: chat is parked, so the copy has it on; songs was off by choice.
        let mut s = Settings {
            services: Some(ServiceUse {
                unused: vec![ExternalService::Twitch],
                parked: vec![parked("chat")],
            }),
            ..settings_with(&["chat", "songs"])
        };
        create(&mut s, "copy").unwrap();
        assert_eq!(s.profiles[0].disabled_modules, ["songs"]);

        activate(&mut s, "copy", &[parked("chat"), parked("songs")], |_| {
            false
        })
        .unwrap();
        assert_eq!(s.disabled_modules, ["chat", "songs"]);
        assert_eq!(s.services.as_ref().unwrap().parked, [parked("chat")]);
    }

    #[test]
    fn scene_rules_switch_with_the_profile_and_lose_a_deleted_playlist() {
        let rule = |playlist: &str| SceneRule {
            id: "r".into(),
            name: "chatting".into(),
            scenes: vec!["Chat".into()],
            playlist: Some(playlist.into()),
            shuffle: false,
            volume: 40,
            autoplay: true,
            stop_on_leave: false,
            enabled: true,
        };
        let mut s = Settings::default();
        s.bgm.playlists = vec![Playlist {
            id: "kept".into(),
            name: "kept".into(),
            tracks: Vec::new(),
        }];
        s.bgm.scene_rules = vec![rule("kept")];
        create(&mut s, "other").unwrap();
        s.profiles[0].bgm_scene_rules = vec![rule("deleted")];

        activate(&mut s, "other", &[], |_| false).unwrap();
        assert_eq!(s.bgm.scene_rules[0].playlist, None);
        assert!(!s.bgm.scene_rules[0].enabled);
        activate(&mut s, "預設", &[], |_| false).unwrap();
        assert_eq!(s.bgm.scene_rules, [rule("kept")]);
    }
}
