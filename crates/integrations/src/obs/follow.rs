//! The connection: connecting with backoff, the status, and following OBS's events to keep the state current.

use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use futures_util::StreamExt;
use obws::{
    Client,
    client::{ConnectConfig, HandshakeError},
    error::Error as ObwsError,
    events::Event,
    requests::EventSubscription,
};
use secrecy::{ExposeSecret, SecretString};
use tokio::sync::{Notify, watch};
use toolkit_core::streaming::StreamingState;

use super::{
    AUTHENTICATION_FAILED, CONNECT_TIMEOUT, ObsControl, ObsState, ObsStatus, REREAD_DELAY,
    commands::{Connection, meter_of},
    state::{Change, apply, read_state},
};
use crate::secrets::SecretStore;

pub struct Obs {
    pub host: String,
    pub port: u16,
    /// The obs-websocket password; empty slot means OBS has authentication turned off.
    pub secrets: Arc<dyn SecretStore>,
    pub status: Arc<watch::Sender<ObsStatus>>,
    /// Empty (unknown scene) while not connected.
    pub state: Arc<watch::Sender<StreamingState>>,
    /// This connection's number; it writes status and state only while `current` still holds it, so a connection
    /// replaced by new settings never writes over the new one.
    pub generation: u64,
    pub current: Arc<AtomicU64>,
    /// Holds this connection's client while it is connected and still the current one.
    pub control: Arc<ObsControl>,
}

impl Obs {
    /// Runs until the task is dropped; host, port or password changes start a new task.
    pub async fn run(self) {
        self.set(ObsStatus::CONNECTING);
        let mut backoff = crate::Backoff::default();
        loop {
            let ended = match self.connect().await {
                Ok(client) => {
                    let client = Arc::new(client);
                    let stalled = Arc::new(Notify::new());
                    // A command that gets no answer ends the connection, so the next one starts fresh.
                    tokio::select! {
                        () = self.follow(&client, &stalled, &mut backoff) => {}
                        () = stalled.notified() => {}
                    }
                    self.unshare(&client);
                    self.set_state(&StreamingState::default());
                    ObsStatus::reconnecting(Some("obs.disconnected"))
                }
                Err(status) => status,
            };
            self.set(ended);
            tokio::time::sleep(backoff.ended()).await;
        }
    }

    async fn connect(&self) -> Result<Client, ObsStatus> {
        let password = self
            .secrets
            .read()
            .map_err(|_| ObsStatus::error("obs.secret_store_failed"))?
            .map(SecretString::from);
        let config = ConnectConfig {
            host: self.host.as_str(),
            port: self.port,
            dangerous: None,
            password: password.as_ref().map(|p| p.expose_secret()),
            // obws reports the connection closing without a subscription; these keep the state current.
            event_subscriptions: Some(
                EventSubscription::SCENES
                    | EventSubscription::SCENE_ITEMS
                    | EventSubscription::INPUTS
                    | EventSubscription::OUTPUTS
                    | EventSubscription::TRANSITIONS
                    | EventSubscription::UI
                    // High volume (about 20 a second): kept as the latest levels only, never published.
                    | EventSubscription::INPUT_VOLUME_METERS,
            ),
            broadcast_capacity: 256,
            // Half the budget, so a silent host ends as `Timeout` (unreachable) before the outer limit fires.
            connect_timeout: CONNECT_TIMEOUT / 2,
        };
        match tokio::time::timeout(CONNECT_TIMEOUT, Client::connect_with_config(config)).await {
            Ok(connected) => connected.map_err(|e| classify(&e, password.is_some())),
            // Something answered the upgrade but never finished the obs-websocket handshake.
            Err(_) => Err(ObsStatus::reconnecting(Some("obs.handshake_failed"))),
        }
    }

    /// Lets commands use `client`, unless new settings replaced this connection.
    fn share(&self, client: &Arc<Client>, stalled: &Arc<Notify>) {
        let mut slot = self.control.0.lock().unwrap();
        if self.live() {
            *slot = Some(Connection {
                client: client.clone(),
                stalled: stalled.clone(),
            });
        }
    }

    /// Takes `client` back from commands; a newer connection's client stays.
    fn unshare(&self, client: &Arc<Client>) {
        let mut slot = self.control.0.lock().unwrap();
        if slot
            .as_ref()
            .is_some_and(|c| Arc::ptr_eq(&c.client, client))
        {
            *slot = None;
            self.control.1.lock().unwrap().clear();
        }
    }

    /// Keeps OBS's latest volume meters, unless new settings replaced this connection.
    fn set_meters(&self, inputs: &[obws::events::InputVolumeMeter]) {
        if self.live() {
            *self.control.1.lock().unwrap() = inputs.iter().map(meter_of).collect();
        }
    }

    /// Whether this connection is still the one the settings asked for.
    fn live(&self) -> bool {
        self.current.load(Ordering::SeqCst) == self.generation
    }

    /// Publishes and logs only real changes, so a closed OBS never fills the log.
    fn set(&self, status: ObsStatus) {
        // Checked inside the channel's lock, so a replaced connection cannot write after the switch.
        let changed = self.status.send_if_modified(|current| {
            let changed = self.live() && *current != status;
            if changed {
                *current = status;
            }
            changed
        });
        if changed {
            match status.state {
                ObsState::Error => tracing::warn!(reason = status.reason, "OBS connection error"),
                state => tracing::info!(?state, reason = status.reason, "OBS connection"),
            }
        }
    }
}

impl Obs {
    /// Keeps the state current until obs-websocket closes the connection (OBS exits, the server stops or the
    /// socket drops), or a read fails, which ends the connection so the next one starts fresh. Reports connected,
    /// lets commands use `client` and marks `backoff` up only once the first read succeeds, so a read that keeps
    /// failing backs off like a failed connection.
    async fn follow(
        &self,
        client: &Arc<Client>,
        stalled: &Arc<Notify>,
        backoff: &mut crate::Backoff,
    ) {
        // Subscribed before reading, so no change between the read and the first event is lost.
        let Ok(mut events) = client.events() else {
            return;
        };
        // Events that arrive during a read, applied after it.
        let mut pending = VecDeque::new();
        let Some(mut state) = self.read(client, &mut events, &mut pending).await else {
            return;
        };
        backoff.up();
        self.share(client, stalled);
        self.set(ObsStatus::CONNECTED);
        self.set_state(&state);
        // When a waiting re-read starts; every change until then is read with it, so a burst is read once.
        let mut reread_at = None;
        loop {
            let event = match pending.pop_front() {
                Some(event) => event,
                None => {
                    let next = match reread_at {
                        Some(at) => tokio::time::timeout_at(at, events.next()).await.ok(),
                        None => Some(events.next().await),
                    };
                    match next {
                        Some(Some(event)) => event,
                        Some(None) => return,
                        None => {
                            reread_at = None;
                            match self.read(client, &mut events, &mut pending).await {
                                Some(fresh) => state = fresh,
                                None => return,
                            }
                            self.set_state(&state);
                            continue;
                        }
                    }
                }
            };
            if let Event::InputVolumeMeters { inputs } = &event {
                self.set_meters(inputs);
                continue;
            }
            // A source added, removed, renamed or re-pointed in OBS itself: the next list read goes to OBS.
            if matches!(
                event,
                Event::InputCreated { .. }
                    | Event::InputRemoved { .. }
                    | Event::InputNameChanged { .. }
                    | Event::InputSettingsChanged { .. }
            ) {
                self.control.sources_changed();
            }
            match apply(&mut state, &event) {
                Change::Closed => return,
                Change::None => continue,
                Change::Reread => {
                    reread_at.get_or_insert_with(|| tokio::time::Instant::now() + REREAD_DELAY);
                    continue;
                }
                // Published with the re-read: the old state with this change applied may not match OBS.
                Change::Updated if reread_at.is_some() => continue,
                Change::Updated => {}
            }
            self.set_state(&state);
        }
    }

    /// Reads the whole state while still taking events, so the meters (about 20 a second) never fill obws's buffer
    /// during a long read, which would end the connection: meters are kept at once, the rest wait in `pending`.
    /// `None` when the read fails or the connection ends.
    async fn read(
        &self,
        client: &Client,
        events: &mut obws::events::EventStream,
        pending: &mut VecDeque<Event>,
    ) -> Option<StreamingState> {
        let read = tokio::time::timeout(CONNECT_TIMEOUT, read_state(client));
        tokio::pin!(read);
        loop {
            tokio::select! {
                state = &mut read => return state.ok().and_then(Result::ok),
                event = events.next() => match event {
                    Some(Event::InputVolumeMeters { inputs }) => self.set_meters(&inputs),
                    Some(event) => pending.push_back(event),
                    None => return None,
                },
            }
        }
    }

    /// Publishes `state` when it changed and this connection is still the current one.
    fn set_state(&self, state: &StreamingState) {
        self.state.send_if_modified(|current| {
            let changed = self.live() && current != state;
            if changed {
                current.clone_from(state);
            }
            changed
        });
    }
}

pub(super) fn classify(error: &ObwsError, has_password: bool) -> ObsStatus {
    match error {
        ObwsError::Handshake(HandshakeError::ConnectionClosed(Some(details)))
            if u16::from(details.code) == AUTHENTICATION_FAILED =>
        {
            ObsStatus::error(if has_password {
                "obs.auth_failed"
            } else {
                "obs.password_required"
            })
        }
        ObwsError::ObsStudioVersion(..)
        | ObwsError::ObsWebsocketVersion(..)
        | ObwsError::RpcVersion { .. } => ObsStatus::error("obs.unsupported_version"),
        ObwsError::InvalidUri(_) => ObsStatus::error("obs.invalid_address"),
        ObwsError::Connect(_) | ObwsError::Timeout => {
            ObsStatus::reconnecting(Some("obs.unreachable"))
        }
        _ => ObsStatus::reconnecting(Some("obs.handshake_failed")),
    }
}
