//! OBS WebSocket (obs-websocket 5) through `obws`: the connection status, reconnecting with backoff, and the
//! streaming-software state (scenes, items, inputs, outputs), read in full on connect and then kept current from
//! OBS's events, and the commands features send through the same connection. OBS not running is a normal state: the
//! status says so and only changes are logged.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use obws::Client;
use serde::{Deserialize, Serialize};
use toolkit_core::streaming::InputMeter;

mod commands;
mod follow;
mod state;
#[cfg(test)]
mod tests;

pub use follow::Obs;

/// Covers the whole connect: TCP, upgrade, handshake and version check (obws times out only the first two).
// shortcut: 1 s in tests keeps the stalled-handshake test fast; make it a field if callers ever need to tune it.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });
/// How long a re-read waits after the first structural change, so the changes OBS sends together (an item with its
/// input, a reorder, many at once) are read once.
const REREAD_DELAY: Duration = Duration::from_millis(100);
/// obs-websocket close code for a missing or wrong password.
const AUTHENTICATION_FAILED: u16 = 4009;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ObsState {
    Connected,
    /// Not connected yet, or retrying on its own (e.g. OBS is closed).
    Reconnecting,
    /// Retrying, but the broadcaster has to fix something first (e.g. the password).
    Error,
}

/// What the OBS status light shows; `reason` is a stable code, never a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ObsStatus {
    pub state: ObsState,
    pub reason: Option<&'static str>,
}

impl ObsStatus {
    pub const CONNECTING: Self = Self::reconnecting(None);
    /// The broadcaster does not use OBS: no connection, and none tried.
    pub const UNUSED: Self = Self::reconnecting(Some("obs.unused"));
    const CONNECTED: Self = Self {
        state: ObsState::Connected,
        reason: None,
    };

    const fn reconnecting(reason: Option<&'static str>) -> Self {
        Self {
            state: ObsState::Reconnecting,
            reason,
        }
    }

    const fn error(reason: &'static str) -> Self {
        Self {
            state: ObsState::Error,
            reason: Some(reason),
        }
    }
}

/// The connected client, shared so commands go through the connection the state follows (empty while not
/// connected), the inputs' latest audio levels (OBS sends them about 20 times a second; readers take the latest), and
/// the browser source list last read (see [`ObsControl::recent_browser_sources`]).
#[derive(Default)]
pub struct ObsControl(
    Mutex<Option<Arc<Client>>>,
    Mutex<Vec<InputMeter>>,
    commands::SourceCache,
);
