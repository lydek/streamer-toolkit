//! The OBS connection: runs the `integrations` adapter with the saved settings and forwards its status and the
//! streaming-software state to the bus; commands go through it.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use integrations::{
    obs::{Obs, ObsControl, ObsStatus},
    secrets::SecretStore,
};
use tokio::{sync::watch, task::AbortHandle};
use toolkit_core::{
    bus::EventBus,
    settings::{self, ExternalService},
    streaming::{
        BrowserSource, Canvas, InputMeter, ItemSize, ItemTransform, Monitor, Placement,
        StreamingError, StreamingSoftware, StreamingState, StreamingStats, TransformChange,
    },
};

use super::events::{publish, publish_state, retain};

/// The shortest time between two `obs.state` events.
const STATE_GAP: std::time::Duration = std::time::Duration::from_millis(150);

pub(crate) struct ObsLink {
    pub(super) data_dir: PathBuf,
    /// The port this Host serves on: a browser source shows one of its overlays when its address uses it.
    /// (Read by the source settings routes too.)
    pub(super) port: u16,
    pub(super) secrets: Arc<dyn SecretStore>,
    pub(super) status: Arc<watch::Sender<ObsStatus>>,
    pub(super) state: Arc<watch::Sender<StreamingState>>,
    /// The current connection's number; a replaced one stops writing (see [`Obs::generation`]).
    generation: Arc<AtomicU64>,
    /// The current connection's client, for commands.
    pub(super) control: Arc<ObsControl>,
    /// Whether the current connection's address is this computer (see [`Self::obs_is_local`]).
    local: AtomicBool,
    pub(super) task: Mutex<Option<AbortHandle>>,
    /// Held while the address and the password are saved, so two saves never leave one's address with the other's
    /// password.
    pub(super) saving: Mutex<()>,
    /// Held while an overlay's extra sources are removed: a second clean-up plans from what the first one left.
    pub(super) cleaning: tokio::sync::Mutex<()>,
}

impl ObsLink {
    /// Connects with the saved settings and forwards every status and state change to the bus.
    pub(crate) fn start(
        data_dir: PathBuf,
        port: u16,
        secrets: Arc<dyn SecretStore>,
        bus: Arc<EventBus>,
    ) -> Arc<Self> {
        let status = Arc::new(watch::channel(ObsStatus::CONNECTING).0);
        retain(&bus);
        let mut changes = status.subscribe();
        let status_bus = bus.clone();
        tokio::spawn(async move {
            loop {
                let current = *changes.borrow_and_update();
                publish(&status_bus, current);
                if changes.changed().await.is_err() {
                    return;
                }
            }
        });
        let state = Arc::new(watch::channel(StreamingState::default()).0);
        let mut state_changes = state.subscribe();
        tokio::spawn(async move {
            loop {
                let current = state_changes.borrow_and_update().clone();
                publish_state(&bus, &current);
                // A fader dragged in OBS changes the state many times a second: the latest goes out at most every
                // STATE_GAP, the first after a quiet spell at once.
                tokio::time::sleep(STATE_GAP).await;
                if state_changes.changed().await.is_err() {
                    return;
                }
            }
        });
        let link = Arc::new(Self {
            data_dir,
            port,
            secrets,
            status,
            state,
            generation: Arc::new(AtomicU64::new(0)),
            control: Arc::default(),
            local: AtomicBool::new(false),
            task: Mutex::new(None),
            saving: Mutex::new(()),
            cleaning: tokio::sync::Mutex::new(()),
        });
        link.restart();
        link
    }

    /// The port this Host serves on (its overlays' addresses use it).
    pub(crate) fn port(&self) -> u16 {
        self.port
    }

    /// Follows the streaming state, the scene on air included.
    pub(crate) fn states(&self) -> watch::Receiver<StreamingState> {
        self.state.subscribe()
    }

    /// Starts a connection with the saved settings and stops the previous one; none while OBS is not used.
    pub(crate) fn restart(&self) {
        // Held while reading settings too, so concurrent restarts end with the task for the latest settings.
        let mut current = self.task.lock().unwrap();
        let all = settings::load(&self.data_dir);
        let saved = all.obs.clone();
        // The old connection stops writing first, then its scenes and outputs go: they belong to the old settings.
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(old) = current.take() {
            old.abort();
        }
        self.control.clear();
        // Changed only while no connection is shared, like the state: with the same connection before and after, what
        // was read in between is that connection's.
        self.local.store(
            matches!(saved.host.as_str(), "127.0.0.1" | "localhost"),
            Ordering::SeqCst,
        );
        self.state.send_replace(StreamingState::default());
        if all.unused(ExternalService::Obs) {
            // Not "connected" from before: no connection, and none tried.
            self.status.send_replace(ObsStatus::UNUSED);
            return;
        }
        let task = tokio::spawn(
            Obs {
                host: saved.host,
                port: saved.port,
                secrets: self.secrets.clone(),
                status: self.status.clone(),
                state: self.state.clone(),
                generation,
                current: self.generation.clone(),
                control: self.control.clone(),
            }
            .run(),
        );
        *current = Some(task.abort_handle());
    }
}

impl ObsLink {
    /// `NotFound` for a scene (or an item of it) the latest state does not list; OBS answers the same, but this
    /// gives the same answer without a round trip and before a client exists. An item may be in a group, whose name
    /// is then the scene.
    pub(super) fn check(&self, scene: &str, item: Option<i64>) -> Result<(), StreamingError> {
        let state = self.state.borrow();
        if state.scene.is_none() {
            return Err(StreamingError::NotConnected);
        }
        let found = state.scenes.iter().find(|s| s.name == scene);
        match (found, item) {
            (Some(s), Some(id)) if s.items.iter().any(|i| i.id == id) => Ok(()),
            (Some(_), None) => Ok(()),
            (None, Some(id))
                if group(&state, scene).is_some_and(|g| g.children.iter().any(|i| i.id == id)) =>
            {
                Ok(())
            }
            _ => Err(StreamingError::NotFound),
        }
    }

    /// The browser sources, reusing a list read in the last 2 seconds (see `ObsControl::recent_browser_sources`).
    pub(super) async fn recent_browser_sources(
        &self,
    ) -> Result<Vec<BrowserSource>, StreamingError> {
        if self.state.borrow().scene.is_none() {
            return Err(StreamingError::NotConnected);
        }
        self.control.recent_browser_sources().await
    }

    /// Like `check` for a scene, or a group (its items' positions are read like a scene's).
    pub(super) fn check_items(&self, scene: &str) -> Result<(), StreamingError> {
        let state = self.state.borrow();
        if state.scene.is_none() {
            return Err(StreamingError::NotConnected);
        }
        if state.scenes.iter().any(|s| s.name == scene) || group(&state, scene).is_some() {
            Ok(())
        } else {
            Err(StreamingError::NotFound)
        }
    }
}

/// The group named `name` in any scene.
pub(super) fn group<'a>(
    state: &'a StreamingState,
    name: &str,
) -> Option<&'a toolkit_core::streaming::SceneItem> {
    state
        .scenes
        .iter()
        .flat_map(|s| &s.items)
        .find(|i| i.kind == "group" && i.source == name)
}

impl StreamingSoftware for ObsLink {
    fn state(&self) -> StreamingState {
        self.state.borrow().clone()
    }

    async fn switch_scene(&self, scene: &str) -> Result<(), StreamingError> {
        self.check(scene, None)?;
        self.control.switch_scene(scene).await
    }

    async fn set_item_enabled(
        &self,
        scene: &str,
        item: i64,
        enabled: bool,
    ) -> Result<(), StreamingError> {
        self.check(scene, Some(item))?;
        self.control.set_item_enabled(scene, item, enabled).await
    }

    async fn stats(&self) -> Result<StreamingStats, StreamingError> {
        self.control.stats().await
    }

    async fn set_item_locked(
        &self,
        scene: &str,
        item: i64,
        locked: bool,
    ) -> Result<(), StreamingError> {
        self.check(scene, Some(item))?;
        self.control.set_item_locked(scene, item, locked).await
    }

    async fn browser_sources(&self) -> Result<Vec<BrowserSource>, StreamingError> {
        if self.state.borrow().scene.is_none() {
            return Err(StreamingError::NotConnected);
        }
        self.control.browser_sources().await
    }

    async fn create_browser_source(
        &self,
        scene: &str,
        name: &str,
        url: &str,
        size: (u32, u32),
    ) -> Result<(), StreamingError> {
        self.check(scene, None)?;
        self.control
            .create_browser_source(scene, name, url, size)
            .await
    }

    async fn add_source(&self, scene: &str, source: &str) -> Result<(), StreamingError> {
        self.check(scene, None)?;
        self.control.add_source(scene, source).await
    }

    async fn set_item_position(
        &self,
        scene: &str,
        item: i64,
        position: u32,
    ) -> Result<(), StreamingError> {
        self.check(scene, Some(item))?;
        let count = {
            let state = self.state.borrow();
            match state.scenes.iter().find(|s| s.name == scene) {
                Some(s) => s.items.len(),
                None => group(&state, scene).map_or(0, |g| g.children.len()),
            }
        };
        if position as usize >= count {
            return Err(StreamingError::NotFound);
        }
        self.control.set_item_position(scene, item, position).await
    }

    async fn placements(
        &self,
        scene: &str,
    ) -> Result<(Canvas, Vec<(i64, Placement, ItemSize)>), StreamingError> {
        self.check_items(scene)?;
        self.control.placements(scene).await
    }

    async fn item_transform(
        &self,
        scene: &str,
        item: i64,
    ) -> Result<ItemTransform, StreamingError> {
        self.check(scene, Some(item))?;
        self.control.item_transform(scene, item).await
    }

    async fn set_item_transform(
        &self,
        scene: &str,
        item: i64,
        change: TransformChange,
    ) -> Result<(), StreamingError> {
        self.check(scene, Some(item))?;
        self.control.set_item_transform(scene, item, change).await
    }

    async fn input_settings(
        &self,
        input: &str,
    ) -> Result<(String, serde_json::Map<String, serde_json::Value>), StreamingError> {
        self.control.input_settings(input).await
    }

    async fn set_input_settings(
        &self,
        input: &str,
        settings: serde_json::Map<String, serde_json::Value>,
    ) -> Result<(), StreamingError> {
        self.control.set_input_settings(input, settings).await
    }

    async fn press_input_button(&self, input: &str, property: &str) -> Result<(), StreamingError> {
        self.control.press_input_button(input, property).await
    }

    async fn input_list_items(
        &self,
        input: &str,
        property: &str,
    ) -> Result<Vec<(String, serde_json::Value)>, StreamingError> {
        self.control.input_list_items(input, property).await
    }

    fn input_meters(&self) -> Vec<InputMeter> {
        self.control.meters()
    }

    async fn set_input_volume(&self, input: &str, db: f32) -> Result<(), StreamingError> {
        self.control.set_input_volume(input, db).await
    }

    async fn set_input_mute(&self, input: &str, muted: bool) -> Result<(), StreamingError> {
        self.control.set_input_mute(input, muted).await
    }

    async fn set_input_monitor(&self, input: &str, monitor: Monitor) -> Result<(), StreamingError> {
        self.control.set_input_monitor(input, monitor).await
    }

    async fn set_item_size(
        &self,
        scene: &str,
        item: i64,
        size: ItemSize,
    ) -> Result<(), StreamingError> {
        self.check(scene, Some(item))?;
        self.control.set_item_size(scene, item, size).await
    }

    async fn set_placement(
        &self,
        scene: &str,
        item: i64,
        placement: Placement,
    ) -> Result<(), StreamingError> {
        self.check(scene, Some(item))?;
        self.control.set_placement(scene, item, placement).await
    }

    async fn set_studio_mode(&self, enabled: bool) -> Result<(), StreamingError> {
        if self.state.borrow().scene.is_none() {
            return Err(StreamingError::NotConnected);
        }
        self.control.set_studio_mode(enabled).await
    }

    async fn set_preview(&self, scene: &str) -> Result<(), StreamingError> {
        self.check(scene, None)?;
        self.control.set_preview(scene).await
    }

    async fn transition(&self, transition: Option<&str>) -> Result<(), StreamingError> {
        {
            let state = self.state.borrow();
            if state.scene.is_none() {
                return Err(StreamingError::NotConnected);
            }
        }
        // Not checked against the listed transitions: one added in OBS since is not listed yet (OBS sends no event),
        // and OBS itself refuses a name it does not have.
        self.control.transition(transition).await
    }

    async fn remove_item(&self, scene: &str, item: i64) -> Result<(), StreamingError> {
        self.check(scene, Some(item))?;
        let connection = self.control.connection()?;
        self.control.remove_item(&connection, scene, item).await
    }
}

impl ObsLink {
    /// Whether OBS runs on this computer, where the Host's `127.0.0.1` addresses open. Says where the current
    /// connection goes, not what the settings file says now: one that cannot be read gives the default address, this
    /// computer, while the connection is still to another one.
    pub(super) fn obs_is_local(&self) -> bool {
        self.local.load(Ordering::SeqCst)
    }
}

impl Drop for ObsLink {
    /// A dropped router (e.g. a failed port retry) must not leave a connection retrying in the background.
    fn drop(&mut self) {
        if let Some(task) = self.task.lock().unwrap().take() {
            task.abort();
        }
    }
}
