//! Reading the whole state, and applying OBS's events to it.

use obws::{
    Client,
    error::Error as ObwsError,
    events::Event,
    requests::{inputs::InputId, scenes::SceneId},
    responses::{StatusCode, scene_items::SourceType},
};
use toolkit_core::streaming::{Input, Scene, SceneItem, StreamingState};

use super::commands::monitor_of;

/// Every scene with its items, every input with its mute state, and whether OBS streams and records.
pub(super) async fn read_state(client: &Client) -> Result<StreamingState, ObwsError> {
    let list = client.scenes().list().await?;
    let mut scenes = Vec::with_capacity(list.scenes.len());
    // Each scene's sources, with the ones inside its groups, for the inputs' scenes.
    let mut contents: Vec<(String, Vec<String>)> = Vec::with_capacity(list.scenes.len());
    for scene in list.scenes {
        let id = SceneId::Uuid(scene.id.uuid);
        let mut items = Vec::new();
        let mut sources = Vec::new();
        // OBS lists index 0 (the bottom item) first; the port lists front to back.
        for item in client.scene_items().list(id).await?.into_iter().rev() {
            sources.push(item.source_name.clone());
            let mut children = Vec::new();
            if item.is_group == Some(true) {
                // A group is a scene of its own for its items' commands; OBS lists them bottom first too.
                let group = SceneId::Name(&item.source_name);
                for child in client
                    .scene_items()
                    .list_group(group)
                    .await?
                    .into_iter()
                    .rev()
                {
                    sources.push(child.source_name.clone());
                    children.push(SceneItem {
                        id: child.id,
                        enabled: client.scene_items().enabled(group, child.id).await?,
                        locked: client.scene_items().locked(group, child.id).await?,
                        kind: kind_of(&child),
                        source: child.source_name,
                        children: Vec::new(),
                    });
                }
            }
            items.push(SceneItem {
                id: item.id,
                enabled: client.scene_items().enabled(id, item.id).await?,
                locked: client.scene_items().locked(id, item.id).await?,
                kind: kind_of(&item),
                source: item.source_name,
                children,
            });
        }
        contents.push((scene.id.name.clone(), sources));
        scenes.push(Scene {
            name: scene.id.name,
            items,
        });
    }
    let specials = client.inputs().specials().await?;
    let globals = [
        specials.desktop1,
        specials.desktop2,
        specials.mic1,
        specials.mic2,
        specials.mic3,
        specials.mic4,
    ];
    let mut inputs = Vec::new();
    for input in client.inputs().list(None).await? {
        let muted = match client.inputs().muted(InputId::Uuid(input.id.uuid)).await {
            Ok(muted) => muted,
            // An input without audio (an image, a display capture) has no mute state: OBS answers with an error,
            // which must not end the connection. Only inputs that can be muted are listed.
            Err(ObwsError::Api {
                code: StatusCode::InvalidResourceState,
                ..
            }) => continue,
            Err(e) => return Err(e),
        };
        let volume_db = client
            .inputs()
            .volume(InputId::Uuid(input.id.uuid))
            .await?
            .db;
        let monitor = monitor_of(
            client
                .inputs()
                .audio_monitor_type(InputId::Uuid(input.id.uuid))
                .await?,
        );
        inputs.push(Input {
            muted,
            global: globals.iter().flatten().any(|g| *g == input.id.name),
            scenes: scenes_with(&contents, &input.id.name),
            name: input.id.name,
            volume_db,
            monitor,
        });
    }
    let studio_mode = client.ui().studio_mode_enabled().await?;
    let transitions = client.transitions().list().await?;
    Ok(StreamingState {
        scene: list.current_program_scene.map(|s| s.name),
        scenes,
        inputs,
        streaming: client.streaming().status().await?.active,
        recording: client.recording().status().await?.active,
        studio_mode,
        preview: list
            .current_preview_scene
            .filter(|_| studio_mode)
            .map(|s| s.name),
        transitions: transitions
            .transitions
            .into_iter()
            .map(|t| t.id.name)
            .collect(),
        transition: transitions.current_scene_transition.map(|t| t.name),
    })
}

/// `group`, `scene` (nested) or the input kind; empty when OBS does not say.
fn kind_of(item: &obws::responses::scene_items::SceneItem) -> String {
    if item.is_group == Some(true) {
        "group".to_owned()
    } else if item.source_type == SourceType::Scene {
        "scene".to_owned()
    } else {
        item.input_kind.clone().unwrap_or_default()
    }
}

/// The scenes that reach `source` through `contents` (each scene's sources, its groups' included): directly or
/// through scenes nested in it, at any depth. A scene nested in itself is followed once.
pub(super) fn scenes_with(contents: &[(String, Vec<String>)], source: &str) -> Vec<String> {
    fn reaches<'a>(
        contents: &'a [(String, Vec<String>)],
        scene: &'a str,
        source: &str,
        seen: &mut Vec<&'a str>,
    ) -> bool {
        if seen.contains(&scene) {
            return false;
        }
        seen.push(scene);
        let Some((_, sources)) = contents.iter().find(|(name, _)| name == scene) else {
            return false;
        };
        sources
            .iter()
            .any(|s| s == source || reaches(contents, s, source, seen))
    }
    contents
        .iter()
        .filter(|(scene, _)| reaches(contents, scene, source, &mut Vec::new()))
        .map(|(scene, _)| scene.clone())
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Change {
    None,
    Updated,
    /// Scenes, items or inputs were added, removed, renamed or reordered: read everything again.
    Reread,
    Closed,
}

pub(super) fn apply(state: &mut StreamingState, event: &Event) -> Change {
    match event {
        Event::ServerStopping | Event::ServerStopped => Change::Closed,
        Event::CurrentProgramSceneChanged { id } => {
            state.scene = Some(id.name.clone());
            Change::Updated
        }
        // An item inside a group reports the group as its scene.
        Event::SceneItemEnableStateChanged {
            scene,
            item_id,
            enabled,
        } => update_item(state, &scene.name, *item_id, |item| item.enabled = *enabled),
        Event::SceneItemLockStateChanged {
            scene,
            item_id,
            locked,
        } => update_item(state, &scene.name, *item_id, |item| item.locked = *locked),
        Event::InputMuteStateChanged { id, muted } => {
            match state.inputs.iter_mut().find(|i| i.name == id.name) {
                Some(input) => {
                    input.muted = *muted;
                    Change::Updated
                }
                None => Change::Reread,
            }
        }
        Event::InputVolumeChanged { id, db, .. } => {
            match state.inputs.iter_mut().find(|i| i.name == id.name) {
                Some(input) => {
                    input.volume_db = *db as f32;
                    Change::Updated
                }
                None => Change::Reread,
            }
        }
        Event::InputAudioMonitorTypeChanged { id, monitor_type } => {
            match state.inputs.iter_mut().find(|i| i.name == id.name) {
                Some(input) => {
                    input.monitor = monitor_of(*monitor_type);
                    Change::Updated
                }
                None => Change::Reread,
            }
        }
        Event::StreamStateChanged { active, .. } => {
            state.streaming = *active;
            Change::Updated
        }
        Event::RecordStateChanged { active, .. } => {
            state.recording = *active;
            Change::Updated
        }
        // Turning studio mode on picks a preview scene: read it with the rest.
        Event::StudioModeStateChanged { enabled: true } => Change::Reread,
        Event::StudioModeStateChanged { enabled: false } => {
            state.studio_mode = false;
            state.preview = None;
            Change::Updated
        }
        Event::CurrentPreviewSceneChanged { id } => {
            state.preview = Some(id.name.clone());
            Change::Updated
        }
        // OBS sends no event when transitions are added or renamed: one not listed yet means reading them again.
        Event::CurrentSceneTransitionChanged { id } if !state.transitions.contains(&id.name) => {
            Change::Reread
        }
        Event::CurrentSceneTransitionChanged { id } => {
            state.transition = Some(id.name.clone());
            Change::Updated
        }
        Event::SceneListChanged { .. }
        | Event::SceneCreated { .. }
        | Event::SceneRemoved { .. }
        | Event::SceneNameChanged { .. }
        | Event::SceneItemCreated { .. }
        | Event::SceneItemRemoved { .. }
        | Event::SceneItemListReindexed { .. }
        | Event::InputCreated { .. }
        | Event::InputRemoved { .. }
        | Event::InputNameChanged { .. } => Change::Reread,
        _ => Change::None,
    }
}

/// Changes item `id` of scene `scene`, or of the group named `scene` in every scene that holds it (each keeps its
/// own copy of the group's items).
pub(super) fn update_item(
    state: &mut StreamingState,
    scene: &str,
    id: u64,
    change: impl Fn(&mut SceneItem),
) -> Change {
    let Ok(id) = i64::try_from(id) else {
        return Change::None;
    };
    let mut found = Change::None;
    for s in &mut state.scenes {
        let own = s.name == scene;
        for item in &mut s.items {
            if own && item.id == id {
                change(item);
                found = Change::Updated;
            } else if item.kind == "group" && item.source == scene {
                for child in item.children.iter_mut().filter(|c| c.id == id) {
                    change(child);
                    found = Change::Updated;
                }
            }
        }
    }
    found
}
