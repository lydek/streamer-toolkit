//! Paired console devices (docs/design/pairing.md §4, §5). The pairing code lives in memory only, one at a time. A
//! device is kept as the SHA-256 of its session value, with its ID, name and times, in `paired-devices.json` in the
//! data folder: never in the database, so no backup holds one and restoring an old backup never brings a revoked
//! device back. A file that cannot be read means no devices (fail closed), and stays as it is until a device pairs (which
//! reads it once more, to keep the others) or all are revoked.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    time::{self, Timestamp},
};
use utoipa::ToSchema;

pub(crate) const MAX_DEVICES: usize = 10;
/// The longest device name, in characters.
pub(crate) const DEVICE_NAME_MAX: usize = 40;
/// Digits in a pairing code.
pub(crate) const CODE_DIGITS: usize = 8;
const CODE_SPACE: u32 = 10u32.pow(CODE_DIGITS as u32);
const FILE: &str = "paired-devices.json";
pub(crate) const DEVICES_EVENT: &str = "console.devices";
/// How long a pairing code works.
const CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);
/// Wrong codes before the code is void. Counted for everyone together: a stranger can void the broadcaster's code by
/// guessing, which costs them one click to show a new one.
const MAX_ATTEMPTS: u32 = 5;
/// A device unused this long has to pair again.
const IDLE_LIMIT_MS: i64 = 90 * 24 * 60 * 60 * 1000;
/// How often a device's last use is written; in between it is kept in memory.
const LAST_USED_WRITE: Duration = Duration::from_secs(5 * 60);
/// A file another program holds (a virus scanner) is read again this often, this many times in all.
const READ_RETRY: Duration = Duration::from_millis(100);
const READ_TRIES: u32 = 10;

/// A paired device as the admin window lists it. `name` is the device's own input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Device {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) created_at: String,
    pub(crate) last_used_at: String,
}

#[derive(Serialize, Deserialize)]
struct Stored {
    #[serde(flatten)]
    device: Device,
    /// SHA-256 of the session value, hex. The value itself is only in the device's cookie.
    hash: String,
}

#[derive(Serialize, Deserialize, Default)]
struct DeviceFile {
    /// The console port the devices paired on; their cookies belong to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    port: Option<u16>,
    devices: Vec<Stored>,
}

/// A pairing code the admin window shows.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PairingCode {
    /// 8 digits.
    pub(crate) code: String,
    pub(crate) expires_at: String,
}

struct Pending {
    code: String,
    until: Instant,
    wrong: u32,
}

struct Inner {
    port: Option<u16>,
    devices: Vec<Stored>,
    /// The file was there at the start but could not be read: it may hold devices missing above.
    unread: bool,
    pending: Option<Pending>,
    /// When the last uses were last written; `None` before the first time since the start.
    written: Option<Instant>,
    /// The devices (IDs) used since the start. The first use of each is written at once: a page that only listens
    /// makes no further request.
    used: HashSet<String>,
    /// A revocation is not in the file yet, so the device would come back after a restart: written again until it is.
    revocation_unsaved: bool,
}

#[derive(Debug, PartialEq)]
pub(crate) enum PairError {
    /// The name is empty, too long or has a line break.
    NameInvalid,
    /// No code, an expired, used, replaced, cancelled or wrong one: never told apart.
    Failed,
    Full,
    SaveFailed,
}

/// The `console.devices` payload: every paired device, never a hash.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct DevicesPayload {
    devices: Vec<Device>,
}

/// A `console.devices` event exactly as `/ws/admin` sends it when a device pairs, is revoked or expires. Admin only:
/// overlay sockets never get it.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConsoleDevicesEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ConsoleDevicesType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: DevicesPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum ConsoleDevicesType {
    #[serde(rename = "console.devices")]
    ConsoleDevices,
}

pub(crate) struct Devices {
    path: PathBuf,
    bus: Arc<EventBus>,
    inner: Mutex<Inner>,
    /// Bumped on every revocation, so open sockets check whether their device is still paired.
    revoked: watch::Sender<u64>,
}

impl Devices {
    /// Reads the saved devices, drops the expired ones and publishes the list; every minute after, expiry is checked
    /// again and a revocation that could not be saved is written again.
    pub(crate) fn load(data_dir: &Path, bus: Arc<EventBus>) -> Arc<Self> {
        let path = data_dir.join(FILE);
        let mut unread = false;
        let saved = match read_patiently(&path) {
            Ok(bytes) => match serde_json::from_slice::<DeviceFile>(&bytes) {
                Ok(file) => file,
                Err(e) => {
                    tracing::warn!(error = %e, "paired console devices unreadable; every device has to pair again");
                    DeviceFile::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::info!("no paired console devices");
                DeviceFile::default()
            }
            Err(e) => {
                tracing::warn!(error = %e, "paired console devices unreadable; none works until the next start reads them");
                unread = true;
                DeviceFile::default()
            }
        };
        let this = Arc::new(Self {
            path,
            bus,
            inner: Mutex::new(Inner {
                port: saved.port,
                devices: saved.devices,
                unread,
                pending: None,
                written: None,
                used: HashSet::new(),
                revocation_unsaved: false,
            }),
            revoked: watch::Sender::new(0),
        });
        this.bus.retain(DEVICES_EVENT, 1);
        {
            let mut inner = this.lock();
            this.expire(&mut inner);
            this.publish(&inner);
        }
        let weak = Arc::downgrade(&this);
        tokio::spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(60));
            every.tick().await;
            loop {
                every.tick().await;
                let Some(devices) = weak.upgrade() else {
                    return;
                };
                let mut inner = devices.lock();
                devices.expire(&mut inner);
                devices.save_revocation(&mut inner);
            }
        });
        this
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn list(&self) -> Vec<Device> {
        let mut inner = self.lock();
        self.expire(&mut inner);
        inner.devices.iter().map(|s| s.device.clone()).collect()
    }

    /// The console listens on `port`: devices paired on another one (a restored or edited settings.json) are revoked,
    /// since their cookies belong to it.
    pub(crate) fn listen_on(&self, port: u16) {
        let mut inner = self.lock();
        if inner.port == Some(port) {
            return;
        }
        let had_devices = !inner.devices.is_empty();
        // No port yet: nothing paired through a listener to compare with.
        if inner.port.is_some() && had_devices {
            tracing::info!(
                count = inner.devices.len(),
                port,
                "console moved; every device revoked"
            );
            inner.devices.clear();
            self.revoked.send_modify(|n| *n += 1);
            self.publish(&inner);
        }
        inner.port = Some(port);
        // Without devices the port waits for the first pairing: the file may hold some that could not be read.
        if had_devices {
            let _ = self.write_revocation(&mut inner);
        }
    }

    /// A new pairing code while `listening` (checked under the lock, so a listener stopping at the same time voids it
    /// after); the one before stops working. `console.off`, `console.devices_full` or `console.unavailable` otherwise.
    pub(crate) fn start_code(
        &self,
        listening: impl FnOnce() -> bool,
    ) -> Result<PairingCode, &'static str> {
        self.start_code_lasting(listening, CODE_LIFETIME)
    }

    /// [`Self::start_code`] for a code that works for `lifetime`, so a test can let one expire quickly.
    pub(crate) fn start_code_lasting(
        &self,
        listening: impl FnOnce() -> bool,
        lifetime: Duration,
    ) -> Result<PairingCode, &'static str> {
        let mut inner = self.lock();
        self.expire(&mut inner);
        inner.pending = None;
        if !listening() {
            return Err("console.off");
        }
        if inner.devices.len() >= MAX_DEVICES {
            return Err("console.devices_full");
        }
        let code = new_code().ok_or("console.unavailable")?;
        inner.pending = Some(Pending {
            code: code.clone(),
            until: Instant::now() + lifetime,
            wrong: 0,
        });
        let expires_at = Timestamp::now()
            .checked_add(lifetime)
            .unwrap_or_else(|_| Timestamp::now());
        Ok(PairingCode {
            code,
            expires_at: time::millis(expires_at),
        })
    }

    pub(crate) fn cancel_code(&self) {
        self.lock().pending = None;
    }

    /// Pairs a device with the code shown in the admin window; the device and its session value.
    pub(crate) fn pair(&self, code: &str, name: &str) -> Result<(Device, String), PairError> {
        let name = clean_name(name).ok_or(PairError::NameInvalid)?;
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let mut inner = self.lock();
        let right = match inner.pending.as_mut() {
            Some(p) if p.until > Instant::now() => {
                let right = same(p.code.as_bytes(), code.as_bytes());
                if !right {
                    p.wrong += 1;
                }
                right
            }
            _ => false,
        };
        if !right {
            if let Some(p) = &inner.pending {
                if p.wrong >= MAX_ATTEMPTS {
                    tracing::warn!("console pairing code void after too many wrong attempts");
                    inner.pending = None;
                } else if p.until <= Instant::now() {
                    inner.pending = None;
                }
            }
            return Err(PairError::Failed);
        }
        inner.pending = None;
        self.read_again(&mut inner)
            .map_err(|_| PairError::SaveFailed)?;
        self.expire(&mut inner);
        if inner.devices.len() >= MAX_DEVICES {
            return Err(PairError::Full);
        }
        let value = hex(&random::<32>().ok_or(PairError::SaveFailed)?);
        let now = time::millis(Timestamp::now());
        let device = Device {
            id: uuid::Uuid::now_v7().to_string(),
            name,
            created_at: now.clone(),
            last_used_at: now,
        };
        inner.devices.push(Stored {
            device: device.clone(),
            hash: hash(&value),
        });
        if self.write(&mut inner).is_err() {
            inner.devices.pop();
            return Err(PairError::SaveFailed);
        }
        tracing::info!(device = %device.id, name = ?device.name, "console device paired");
        self.publish(&inner);
        Ok((device, value))
    }

    /// Before a pairing writes over a file that could not be read at the start: the devices in it stay paired, unless
    /// they paired on another port. Still unreadable, it is an error and the file stays as it is.
    fn read_again(&self, inner: &mut Inner) -> std::io::Result<()> {
        if !inner.unread {
            return Ok(());
        }
        match std::fs::read(&self.path) {
            Ok(bytes) => {
                if let Ok(file) = serde_json::from_slice::<DeviceFile>(&bytes)
                    && file.port == inner.port
                {
                    inner.devices = file.devices;
                    // They work from here on, whatever becomes of the pairing: the admin window has to list them.
                    self.publish(inner);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!(error = %e, "paired console devices still unreadable; nothing paired");
                return Err(e);
            }
        }
        inner.unread = false;
        Ok(())
    }

    /// The device a session value belongs to; counts as a use.
    pub(crate) fn session(&self, value: &str) -> Option<String> {
        let hash = hash(value);
        let mut inner = self.lock();
        self.expire(&mut inner);
        let stored = inner
            .devices
            .iter_mut()
            .find(|s| same(s.hash.as_bytes(), hash.as_bytes()))?;
        stored.device.last_used_at = time::millis(Timestamp::now());
        let id = stored.device.id.clone();
        let first = inner.used.insert(id.clone());
        if first
            || inner
                .written
                .is_none_or(|at| at.elapsed() >= LAST_USED_WRITE)
        {
            let _ = self.write(&mut inner);
        }
        Some(id)
    }

    pub(crate) fn name_of(&self, id: &str) -> Option<String> {
        let inner = self.lock();
        let found = inner.devices.iter().find(|s| s.device.id == id);
        found.map(|s| s.device.name.clone())
    }

    /// Revokes one device at once: its requests get 401 and its sockets close. `Ok(false)`: no such device. An error:
    /// revoked now, but not saved yet, so it would come back after a restart.
    pub(crate) fn revoke(&self, id: &str) -> std::io::Result<bool> {
        let mut inner = self.lock();
        let Some(i) = inner.devices.iter().position(|s| s.device.id == id) else {
            return Ok(false);
        };
        let gone = inner.devices.remove(i);
        self.revoked.send_modify(|n| *n += 1);
        tracing::info!(device = %gone.device.id, name = ?gone.device.name, "console device revoked");
        self.publish(&inner);
        self.write_revocation(&mut inner).map(|()| true)
    }

    /// Revokes every device and voids the pairing code.
    pub(crate) fn revoke_all(&self) -> std::io::Result<()> {
        let mut inner = self.lock();
        inner.pending = None;
        // What the file holds is revoked as well: never read back, even if it cannot be written now.
        inner.unread = false;
        let count = inner.devices.len();
        inner.devices.clear();
        self.revoked.send_modify(|n| *n += 1);
        tracing::info!(count, "every console device revoked");
        self.publish(&inner);
        self.write_revocation(&mut inner)
    }

    /// Whether a revocation is still not in the file, after trying again.
    pub(crate) fn revocation_unsaved(&self) -> bool {
        let mut inner = self.lock();
        self.save_revocation(&mut inner);
        inner.revocation_unsaved
    }

    /// Tries again to save a revocation.
    fn save_revocation(&self, inner: &mut Inner) {
        if inner.revocation_unsaved {
            let _ = self.write(inner);
        }
    }

    fn write_revocation(&self, inner: &mut Inner) -> std::io::Result<()> {
        let result = self.write(inner);
        if result.is_err() {
            inner.revocation_unsaved = true;
        }
        result
    }

    /// The file could not be read since the start: none of its devices works, and all of them do again once it is.
    pub(crate) fn unread(&self) -> bool {
        self.lock().unread
    }

    pub(crate) fn revocations(&self) -> watch::Receiver<u64> {
        self.revoked.subscribe()
    }

    /// Drops devices unused for 90 days, saves and tells the admin window.
    fn expire(&self, inner: &mut Inner) {
        let now = Timestamp::now().as_millisecond();
        let before = inner.devices.len();
        inner.devices.retain(|s| {
            // A time that does not parse (an edited file) counts as expired.
            let used = s.device.last_used_at.parse::<Timestamp>();
            let keep = used.is_ok_and(|t| now - t.as_millisecond() < IDLE_LIMIT_MS);
            if !keep {
                tracing::info!(device = %s.device.id, name = ?s.device.name, "console device expired");
            }
            keep
        });
        if inner.devices.len() != before {
            self.revoked.send_modify(|n| *n += 1);
            self.publish(inner);
            let _ = self.write(inner);
        }
    }

    fn publish(&self, inner: &Inner) {
        let devices = inner.devices.iter().map(|s| s.device.clone()).collect();
        self.bus.publish(Event {
            id: uuid::Uuid::now_v7().to_string(),
            event_type: DEVICES_EVENT,
            version: 1,
            occurred_at: time::millis(Timestamp::now()),
            source: Source::System,
            payload: serde_json::to_value(DevicesPayload { devices }).expect("devices serialize"),
        });
    }

    /// Writes a temporary file, then renames it, so a crash never leaves half a file. When that saves a revocation at
    /// last, whichever change it was for, the admin window hears of it.
    fn write(&self, inner: &mut Inner) -> std::io::Result<()> {
        let file = DeviceFile {
            port: inner.port,
            devices: inner
                .devices
                .iter()
                .map(|s| Stored {
                    device: s.device.clone(),
                    hash: s.hash.clone(),
                })
                .collect(),
        };
        let result = (|| {
            use std::io::Write;
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = self.path.with_extension("json.tmp");
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec_pretty(&file)?)?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(tmp, &self.path)
        })();
        // Also after a failure, so a broken disk is not tried again on every request.
        inner.written = Some(Instant::now());
        match &result {
            Ok(()) => {
                if std::mem::take(&mut inner.revocation_unsaved) {
                    self.publish(inner);
                }
            }
            Err(e) => tracing::warn!(error = %e, "paired console devices not saved"),
        }
        result
    }
}

/// Reads the file at the start, waiting up to a second for a program that holds it.
fn read_patiently(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 1;
    loop {
        match std::fs::read(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < READ_TRIES => {
                tries += 1;
                std::thread::sleep(READ_RETRY);
            }
            done => return done,
        }
    }
}

/// A device name as kept: trimmed, without control, bidi format or zero-width characters, 1-40 characters. A line
/// break is refused rather than dropped.
pub(crate) fn clean_name(raw: &str) -> Option<String> {
    if raw.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    let kept: String = raw
        .chars()
        .filter(|&c| !c.is_control() && !bidi_format(c) && !zero_width(c))
        .collect();
    let name = kept.trim();
    (1..=DEVICE_NAME_MAX)
        .contains(&name.chars().count())
        .then(|| name.to_owned())
}

fn zero_width(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{200B}'..='\u{200D}' | '\u{2060}'..='\u{2064}' | '\u{FEFF}')
}

fn bidi_format(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Compares in time that depends on the length only.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn random<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes)
}

/// `CODE_DIGITS` digits, uniform: values past the last whole hundred million are drawn again.
fn new_code() -> Option<String> {
    loop {
        let n = u32::from_le_bytes(random::<4>()?);
        if n < 4_000_000_000 {
            return Some(format!("{:0width$}", n % CODE_SPACE, width = CODE_DIGITS));
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn hash(value: &str) -> String {
    hex(&Sha256::digest(value.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_cleaned_and_bounded() {
        assert_eq!(
            clean_name("  OBS 停駐視窗 ").as_deref(),
            Some("OBS 停駐視窗")
        );
        assert_eq!(
            clean_name("a\u{7}b\u{202E}c\u{2066}d\u{200B}\u{FEFF}").as_deref(),
            Some("abcd")
        );
        assert_eq!(
            clean_name(&"字".repeat(40)).map(|n| n.chars().count()),
            Some(40)
        );
        for bad in [
            "",
            "   ",
            "\u{202E}",
            "\u{200B}",
            "a\nb",
            "a\rb",
            "a\u{2028}b",
            &"x".repeat(41),
        ] {
            assert_eq!(clean_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn codes_are_eight_digits() {
        for _ in 0..100 {
            let code = new_code().unwrap();
            assert!(
                code.len() == 8 && code.bytes().all(|b| b.is_ascii_digit()),
                "{code}"
            );
        }
    }

    #[tokio::test]
    async fn the_first_use_of_each_device_after_a_start_is_saved_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let load = || Devices::load(tmp.path(), Arc::new(EventBus::default()));
        let first = load();
        let code = first.start_code(|| true).unwrap().code;
        let (paired, value) = first.pair(&code, "OBS").unwrap();
        let code = first.start_code(|| true).unwrap().code;
        let (other, other_value) = first.pair(&code, "手機").unwrap();
        drop(first);
        tokio::time::sleep(Duration::from_millis(5)).await;
        // Pages that connect right after the start and then only listen.
        let started = load();
        started.session(&value).unwrap();
        started.session(&other_value).unwrap();
        let saved = |id: &str| {
            let list = load().list();
            list.into_iter().find(|d| d.id == id).unwrap().last_used_at
        };
        assert!(saved(&paired.id) > paired.last_used_at);
        assert!(saved(&other.id) > other.last_used_at);
    }

    #[tokio::test]
    async fn a_pairing_that_cannot_be_saved_pairs_nothing_and_is_not_retried_at_once() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let devices = Devices::load(&dir, Arc::new(EventBus::default()));
        // A folder where the file should be: every write fails.
        std::fs::create_dir_all(dir.join(FILE)).unwrap();
        let before = Instant::now();
        let code = devices.start_code(|| true).unwrap().code;
        assert_eq!(
            devices.pair(&code, "OBS").unwrap_err(),
            PairError::SaveFailed
        );
        assert!(devices.list().is_empty());
        assert!(
            devices.lock().written >= Some(before),
            "the failed write counts as the last one"
        );
    }

    /// A folder with one device paired on port 47820, and its session value.
    fn paired_folder() -> (tempfile::TempDir, String) {
        let tmp = tempfile::tempdir().unwrap();
        let devices = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        devices.listen_on(47820);
        let code = devices.start_code(|| true).unwrap().code;
        let (_, value) = devices.pair(&code, "OBS").unwrap();
        (tmp, value)
    }

    /// Opens the device file as a virus scanner may: nobody else can read it meanwhile.
    #[cfg(windows)]
    fn hold(dir: &Path) -> std::fs::File {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(dir.join(FILE))
            .unwrap()
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_file_held_for_a_moment_at_the_start_keeps_its_devices() {
        let (tmp, value) = paired_folder();
        let held = hold(tmp.path());
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            drop(held);
        });
        let devices = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        release.join().unwrap();
        devices.listen_on(47820);
        assert!(devices.session(&value).is_some());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_file_that_stays_held_lets_no_device_in_and_is_not_written_over() {
        let (tmp, value) = paired_folder();
        let held = hold(tmp.path());
        let devices = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        drop(held);
        devices.listen_on(47820);
        assert_eq!(devices.session(&value), None, "fail closed");
        let next = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        next.listen_on(47820);
        assert!(next.session(&value).is_some(), "back at the next start");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn pairing_after_a_failed_read_keeps_the_devices_of_the_same_port() {
        for (port, kept) in [(47820, true), (47821, false)] {
            let (tmp, value) = paired_folder();
            let held = hold(tmp.path());
            let devices = Devices::load(tmp.path(), Arc::new(EventBus::default()));
            drop(held);
            devices.listen_on(port);
            let code = devices.start_code(|| true).unwrap().code;
            let (_, new) = devices.pair(&code, "phone").unwrap();
            let next = Devices::load(tmp.path(), Arc::new(EventBus::default()));
            next.listen_on(port);
            assert!(next.session(&new).is_some());
            assert_eq!(next.session(&value).is_some(), kept, "port {port}");
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_file_still_held_while_pairing_keeps_its_devices_for_the_next_try() {
        let (tmp, value) = paired_folder();
        let held = hold(tmp.path());
        let devices = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        devices.listen_on(47820);
        let pair = || {
            let code = devices.start_code(|| true).unwrap().code;
            devices.pair(&code, "phone")
        };
        assert_eq!(pair().unwrap_err(), PairError::SaveFailed);
        drop(held);
        pair().unwrap();
        assert!(devices.session(&value).is_some());
        assert_eq!(devices.list().len(), 2);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn devices_read_back_are_listed_even_when_the_pairing_fails() {
        let (tmp, _) = paired_folder();
        let full = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        full.listen_on(47820);
        while full.list().len() < MAX_DEVICES {
            let code = full.start_code(|| true).unwrap().code;
            full.pair(&code, "OBS").unwrap();
        }
        let held = hold(tmp.path());
        let bus = Arc::new(EventBus::default());
        let devices = Devices::load(tmp.path(), bus.clone());
        drop(held);
        devices.listen_on(47820);
        let (_, mut events) = bus.subscribe();
        let code = devices.start_code(|| true).unwrap().code;
        assert_eq!(devices.pair(&code, "phone").unwrap_err(), PairError::Full);
        let told: serde_json::Value = serde_json::from_str(&events.try_recv().unwrap()).unwrap();
        assert_eq!(
            told["payload"]["devices"].as_array().unwrap().len(),
            MAX_DEVICES
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn revoking_all_never_reads_the_unread_devices_back() {
        let (tmp, value) = paired_folder();
        let held = hold(tmp.path());
        let devices = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        devices.listen_on(47820);
        assert!(devices.unread());
        assert!(devices.revoke_all().is_err(), "the file is still held");
        assert!(!devices.unread());
        assert!(devices.revocation_unsaved(), "still held");
        drop(held);
        let code = devices.start_code(|| true).unwrap().code;
        devices.pair(&code, "phone").unwrap();
        assert_eq!(devices.session(&value), None);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_revocation_that_could_not_be_saved_is_written_again() {
        let (tmp, value) = paired_folder();
        let bus = Arc::new(EventBus::default());
        let devices = Devices::load(tmp.path(), bus.clone());
        devices.listen_on(47820);
        let id = devices.session(&value).unwrap();
        let held = hold(tmp.path());
        devices.revoke(&id).unwrap_err();
        assert!(devices.revocation_unsaved());
        drop(held);
        let (_, mut events) = bus.subscribe();
        assert!(!devices.revocation_unsaved(), "asking tries again");
        assert!(events.try_recv().is_ok(), "the admin window hears of it");
        let next = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        next.listen_on(47820);
        assert_eq!(next.session(&value), None, "gone after a restart too");
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn another_write_that_saves_the_revocation_tells_the_admin_window() {
        let (tmp, value) = paired_folder();
        let bus = Arc::new(EventBus::default());
        let devices = Devices::load(tmp.path(), bus.clone());
        devices.listen_on(47820);
        let code = devices.start_code(|| true).unwrap().code;
        let (other, _) = devices.pair(&code, "phone").unwrap();
        let held = hold(tmp.path());
        devices.revoke(&other.id).unwrap_err();
        drop(held);
        let (_, mut events) = bus.subscribe();
        devices.session(&value).unwrap();
        assert!(events.try_recv().is_ok());
        assert!(!devices.lock().revocation_unsaved);
    }

    #[cfg(windows)]
    #[tokio::test(start_paused = true)]
    async fn an_unsaved_revocation_is_written_again_within_a_minute() {
        let (tmp, value) = paired_folder();
        let devices = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        devices.listen_on(47820);
        let id = devices.session(&value).unwrap();
        let held = hold(tmp.path());
        devices.revoke(&id).unwrap_err();
        drop(held);
        tokio::time::sleep(Duration::from_secs(61)).await;
        assert!(!devices.lock().revocation_unsaved);
        let next = Devices::load(tmp.path(), Arc::new(EventBus::default()));
        assert!(next.list().is_empty());
    }

    #[tokio::test]
    async fn a_moved_port_still_revokes_for_good() {
        let (tmp, value) = paired_folder();
        let load = || Devices::load(tmp.path(), Arc::new(EventBus::default()));
        load().listen_on(47821);
        let back = load();
        back.listen_on(47820);
        assert_eq!(back.session(&value), None);
    }
}
