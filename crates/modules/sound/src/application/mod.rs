//! The sound library: imported files are copied into the data folder's `sounds/` under a UUID v7 name, and their
//! label and volume live in `settings.json`.

use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use toolkit_core::{
    events::{ChannelPointsRedemption, RedemptionChange, Source},
    modules::{self, Modules},
    presentation::{
        Item, PlayResult, PlayedKind, PlayedReporter, Presenter, Recent, RecentItem, Shown, Stage,
        Subject, reporting,
    },
    settings::{self, ComboStep, SlotValue, SoundEntry, SoundKind},
};
use uuid::Uuid;

use crate::domain::{
    self, Cue, CuePoint, Format, SILENT,
    combo::{self, ComboProblem},
};

#[derive(Debug, thiserror::Error)]
pub enum SoundError {
    #[error("sound.unsupported_type")]
    UnsupportedType,
    #[error("sound.too_large")]
    TooLarge,
    #[error("sound.not_found")]
    NotFound,
    #[error("sound.invalid")]
    Invalid,
    #[error("sound.unknown_slot")]
    UnknownSlot,
    /// A combo's steps break a limit or name a bad sound; the code says which.
    #[error("{}", .0.code())]
    Combo(ComboProblem),
    /// A combo plays this sound, so it stays until the combo is changed.
    #[error("sound.in_use_by_combo")]
    InUseByCombo,
    #[error("sound.save_failed")]
    SaveFailed(#[from] io::Error),
}

/// Plays a cue (a library sound, or a combo's timeline) on `/overlay/sound/`; `infrastructure` publishes it on the bus.
type Play = Arc<dyn Fn(Cue, Source) + Send + Sync>;
/// Silences the test sounds on `/overlay/sound/`; `infrastructure` publishes it on the bus.
type StopTests = Arc<dyn Fn() + Send + Sync>;

/// How long a reward sound holds the presentation queue before the admin window has measured it.
const UNMEASURED: Duration = combo::UNMEASURED;

/// The longest length the admin window may report: 6 hours, more than any file within the 10 MB import limit can
/// hold even at a low bitrate, so every importable sound can have its length.
const DURATION_MAX_MS: u32 = 6 * 60 * 60 * 1000;

pub struct SoundService {
    data_dir: PathBuf,
    modules: Arc<Modules>,
    presenter: Arc<Presenter>,
    play: Play,
    stop_tests: StopTests,
    /// What became of the latest reward sounds.
    recent: Recent,
    /// Tells the redemption module what each redemption's sound did.
    played: PlayedReporter,
    /// The sound each multi-sound slot picked last, so the next pick differs (memory only).
    last_pick: Mutex<HashMap<String, String>>,
    /// A small xorshift state for picking; no randomness crate needed for this.
    roll: AtomicU64,
}

/// What a slot is set to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotChoice {
    /// Its default (built-in for alerts, nothing otherwise).
    Default,
    /// One library sound's ID, or `silent`.
    One(String),
    /// Several library sounds, one picked each time (reward slots only).
    Several(Vec<String>),
}

/// What a slot holds, as a choice to set again (moving a slot to another reward).
impl From<SlotValue> for SlotChoice {
    fn from(value: SlotValue) -> Self {
        match value {
            SlotValue::One(id) => Self::One(id),
            SlotValue::Many(ids) => Self::Several(ids),
        }
    }
}

impl SoundService {
    pub(crate) fn with_player(
        data_dir: PathBuf,
        modules: Arc<Modules>,
        presenter: Arc<Presenter>,
        play: impl Fn(Cue, Source) + Send + Sync + 'static,
        stop_tests: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            data_dir,
            modules,
            presenter,
            play: Arc::new(play),
            stop_tests: Arc::new(stop_tests),
            recent: Recent::default(),
            played: PlayedReporter::default(),
            last_pick: Mutex::default(),
            roll: AtomicU64::new(
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
                    | 1,
            ),
        }
    }

    /// The next roll of a xorshift64 generator.
    fn next_roll(&self) -> u64 {
        let mut x = self.roll.load(Ordering::Relaxed);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.roll.store(x, Ordering::Relaxed);
        x
    }

    /// Where it reports what each redemption's sound did; the host connects it to the outbox.
    pub fn played(&self) -> &PlayedReporter {
        &self.played
    }

    /// Queues the sound chosen for a new redemption's reward on the presentation queue, for as long as it plays;
    /// `/overlay/sound/` plays it when its turn comes. Kept in memory only, so redemptions from before a restart
    /// never play late.
    /// `true` when a sound was queued, so its result will be reported.
    pub fn receive_redemption(&self, r: &ChannelPointsRedemption, source: Source) -> bool {
        // Only Twitch redemptions are recorded and reported as played.
        if source != Source::Twitch {
            return false;
        }
        if r.change != RedemptionChange::Added || !self.modules.is_enabled(modules::SOUND) {
            return false;
        }
        let cue = self.cue(&format!("reward.{}", r.reward_id));
        let (Cue::File { id, .. } | Cue::Timeline { id, .. }) = &cue else {
            return false;
        };
        let entry = self.list().into_iter().find(|e| e.id == *id);
        // A combo holds the queue for its whole timeline.
        let show = match &cue {
            Cue::Timeline { length, .. } if !length.is_zero() => *length,
            _ => entry
                .as_ref()
                .and_then(|e| e.duration_ms)
                .map_or(UNMEASURED, |ms| Duration::from_millis(ms.into())),
        };
        let (play, modules, missing) = (
            self.play.clone(),
            self.modules.clone(),
            self.cue_missing(&cue),
        );
        let subject = Subject::Sound {
            sound: entry.map(|e| e.label).unwrap_or_default(),
            viewer: r.user_name.clone(),
        };
        let done = reporting(
            self.recent
                .record(Some(r.id.clone()), subject.clone(), Source::Twitch),
            self.played.clone(),
            r.id.clone(),
            PlayedKind::Sound,
            PlayResult::from,
        );
        self.presenter.push(Item {
            stage: Stage::Sound,
            subject,
            show,
            simulated: false,
            ready: None,
            present: Box::new(move || {
                // Turned off while it waited: it does not play.
                if !modules.is_enabled(modules::SOUND) {
                    return Shown::No;
                }
                // Its file is gone: nothing to hear, but it keeps its turn so the queue area shows why.
                if missing {
                    return Shown::WithoutSound;
                }
                play(cue.clone(), Source::Twitch);
                Shown::Yes
            }),
            done: Some(done),
        });
        true
    }

    /// The latest reward sounds queued (this launch only), newest first, with what became of each.
    pub fn recent(&self) -> Vec<RecentItem> {
        self.recent.list()
    }

    /// The test button: plays a library sound on `/overlay/sound/` right away, as `source=simulation`, without
    /// waiting for the presentation queue; nothing is recorded.
    pub fn play_test(&self, id: &str) -> Result<(), SoundError> {
        let library = self.list();
        let entry = library
            .iter()
            .find(|e| e.id == id)
            .ok_or(SoundError::NotFound)?;
        (self.play)(
            self.entry_cue(&library, entry).at(self.volume()),
            Source::Simulation,
        );
        Ok(())
    }

    /// Stops what the test button sent: the test sound playing and the waiting ones. Reward sounds play on.
    pub fn stop_tests(&self) {
        (self.stop_tests)();
    }

    fn folder(&self) -> PathBuf {
        self.data_dir.join(toolkit_core::paths::SOUNDS)
    }

    pub fn list(&self) -> Vec<SoundEntry> {
        settings::load(&self.data_dir).sound.library
    }

    /// Chosen slots: slot → a library sound's ID or `silent`, or several IDs (reward slots).
    pub fn slots(&self) -> BTreeMap<String, SlotValue> {
        settings::load(&self.data_dir).sound.slots
    }

    /// Chooses what `slot` plays. Several sounds only for reward slots, at most `SEVERAL_MAX`, each in the library
    /// (no `silent` among them); one of them is the same as choosing it alone.
    pub fn set_slot(&self, slot: &str, choice: SlotChoice) -> Result<(), SoundError> {
        self.set_slot_and_volume(slot, choice, None)
    }

    /// [`Self::set_slot`], also setting the built-in sound's volume (0–100) of an alert slot; saved together, and
    /// kept while the slot plays something else.
    pub fn set_slot_and_volume(
        &self,
        slot: &str,
        choice: SlotChoice,
        built_in_volume: Option<u8>,
    ) -> Result<(), SoundError> {
        if !domain::valid_slot(slot) {
            return Err(SoundError::UnknownSlot);
        }
        if let Some(volume) = built_in_volume
            && (!domain::has_built_in(slot) || !domain::valid_volume(volume))
        {
            return Err(SoundError::Invalid);
        }
        let choice = match choice {
            SlotChoice::Several(ids)
                if !domain::takes_several(slot)
                    || ids.is_empty()
                    || ids.len() > domain::SEVERAL_MAX =>
            {
                return Err(SoundError::Invalid);
            }
            SlotChoice::Several(ids) => {
                // Each sound once, in the order chosen: a repeat would be picked more often.
                let mut unique: Vec<String> = Vec::with_capacity(ids.len());
                for id in ids {
                    if !unique.contains(&id) {
                        unique.push(id);
                    }
                }
                let ids = unique;
                match ids.as_slice() {
                    [one] => SlotChoice::One(one.clone()),
                    _ => SlotChoice::Several(ids),
                }
            }
            other => other,
        };
        let mut known = true;
        settings::update(&self.data_dir, |s| {
            let in_library = |id: &str| s.sound.library.iter().any(|e| e.id == id);
            match choice {
                SlotChoice::Default => {
                    s.sound.slots.remove(slot);
                }
                SlotChoice::One(id) if id == SILENT || in_library(&id) => {
                    s.sound.slots.insert(slot.into(), SlotValue::One(id));
                }
                SlotChoice::Several(ids) if ids.iter().all(|id| in_library(id)) => {
                    s.sound.slots.insert(slot.into(), SlotValue::Many(ids));
                }
                _ => known = false,
            }
            if let Some(volume) = built_in_volume.filter(|_| known) {
                s.sound.built_in_volumes.insert(slot.into(), volume);
            }
        })?;
        known.then_some(()).ok_or(SoundError::NotFound)
    }

    /// What `slot` plays now, at the master volume. While the module is off every slot plays its default.
    pub fn cue(&self, slot: &str) -> Cue {
        let sound = settings::load(&self.data_dir).sound;
        let chosen = match sound.slots.get(slot) {
            Some(SlotValue::Many(ids)) => {
                // One of those still in the library, never the last pick while there is another.
                let listed: Vec<&str> = ids
                    .iter()
                    .map(String::as_str)
                    .filter(|id| sound.library.iter().any(|e| e.id == *id))
                    .collect();
                // Files gone from disk are left out; only when all are gone is one still picked, so it plays as
                // missing.
                let present: Vec<&str> = listed
                    .iter()
                    .copied()
                    .filter(|id| !self.file_missing(id))
                    .collect();
                let ids = if present.is_empty() { listed } else { present };
                let mut last = self.last_pick.lock().unwrap();
                let picked =
                    domain::pick(&ids, last.get(slot).map(String::as_str), self.next_roll())
                        .map(str::to_owned);
                if let Some(id) = &picked {
                    last.insert(slot.into(), id.clone());
                }
                picked
            }
            Some(SlotValue::One(id)) => Some(id.clone()),
            None => None,
        };
        let cue = match chosen.as_deref() {
            _ if !self.modules.is_enabled(modules::SOUND) => domain::default_cue(slot),
            None => domain::default_cue(slot),
            Some(SILENT) => Cue::Silent,
            // A sound deleted outside the app also falls back to the default.
            Some(id) => sound.library.iter().find(|e| e.id == id).map_or_else(
                || domain::default_cue(slot),
                |e| self.entry_cue(&sound.library, e),
            ),
        };
        let cue = match cue {
            Cue::BuiltIn { .. } if self.modules.is_enabled(modules::SOUND) => Cue::BuiltIn {
                volume: built_in_volume(&sound.built_in_volumes, slot),
            },
            other => other,
        };
        cue.at(sound.volume)
    }

    /// Each alert slot's built-in sound volume, 0–100, before the master volume.
    pub fn built_in_volumes(&self) -> BTreeMap<String, u8> {
        let set = settings::load(&self.data_dir).sound.built_in_volumes;
        domain::ALERT_KINDS
            .iter()
            .map(|kind| format!("alert.{kind}"))
            .map(|slot| {
                let volume = built_in_volume(&set, &slot);
                (slot, volume)
            })
            .collect()
    }

    /// How long what `cue` plays lasts; `None` when nothing plays, or its length is unknown (not yet measured, or
    /// its file is gone).
    pub fn length(&self, cue: &Cue) -> Option<Duration> {
        match cue {
            Cue::BuiltIn { .. } => Some(domain::BUILT_IN_LENGTH),
            Cue::Silent => None,
            Cue::File { id, .. } if self.file_missing(id) => None,
            Cue::Timeline { points, length, .. } => (!points.is_empty()).then_some(*length),
            Cue::File { id, .. } => self
                .list()
                .into_iter()
                .find(|e| e.id == *id)
                .and_then(|e| e.duration_ms)
                .map(|ms| Duration::from_millis(ms.into())),
        }
    }

    /// The master volume, 0–100.
    pub fn volume(&self) -> u8 {
        settings::load(&self.data_dir).sound.volume.min(100)
    }

    pub fn set_volume(&self, volume: u8) -> Result<(), SoundError> {
        if !domain::valid_volume(volume) {
            return Err(SoundError::Invalid);
        }
        settings::update(&self.data_dir, |s| s.sound.volume = volume)?;
        Ok(())
    }

    /// `kind` as in the `alert` payload, e.g. `follow`.
    pub fn alert(&self, kind: &str) -> Cue {
        self.cue(&format!("alert.{kind}"))
    }

    /// A normal check-in, or one that filled the card.
    pub fn checkin(&self, full: bool) -> Cue {
        self.cue(if full { "checkin.full" } else { "checkin" })
    }

    /// Copies `bytes` in as a new sound; `file_name` only gives the format and the starting label.
    pub fn import(&self, file_name: &str, bytes: &[u8]) -> Result<SoundEntry, SoundError> {
        if bytes.len() > domain::MAX_BYTES {
            return Err(SoundError::TooLarge);
        }
        let format = Format::detect(file_name, bytes).ok_or(SoundError::UnsupportedType)?;
        let entry = SoundEntry {
            id: Uuid::now_v7().to_string(),
            label: toolkit_core::audio::label_from_file_name(file_name, "sound"),
            volume: 100,
            format: format.extension().into(),
            duration_ms: None,
            ..Default::default()
        };
        fs::create_dir_all(self.folder())?;
        let path = file_path(&self.folder(), &entry.id, format);
        toolkit_core::files::write_new(&path, bytes)?;
        if let Err(e) = settings::update(&self.data_dir, |s| s.sound.library.push(entry.clone())) {
            let _ = fs::remove_file(&path);
            return Err(e.into());
        }
        Ok(entry)
    }

    pub fn update(&self, id: &str, label: &str, volume: u8) -> Result<SoundEntry, SoundError> {
        let label = domain::clean_label(label).ok_or(SoundError::Invalid)?;
        if !domain::valid_volume(volume) {
            return Err(SoundError::Invalid);
        }
        let mut found = None;
        settings::update(&self.data_dir, |s| {
            if let Some(e) = s.sound.library.iter_mut().find(|e| e.id == id) {
                e.label = label;
                e.volume = volume;
                found = Some(e.clone());
            }
        })?;
        found.ok_or(SoundError::NotFound)
    }

    /// Records how long a sound plays, as the admin window measured it (1 ms to 6 hours).
    pub fn set_duration(&self, id: &str, duration_ms: u32) -> Result<(), SoundError> {
        if !(1..=DURATION_MAX_MS).contains(&duration_ms) {
            return Err(SoundError::Invalid);
        }
        let mut found = false;
        let mut refused = false;
        settings::update(&self.data_dir, |s| {
            // A combo has no file to measure: its length comes from its steps.
            if let Some(e) = s.sound.library.iter_mut().find(|e| e.id == id) {
                if e.kind == SoundKind::Combo {
                    refused = true;
                } else {
                    e.duration_ms = Some(duration_ms);
                    found = true;
                }
            }
        })?;
        if refused {
            return Err(SoundError::Invalid);
        }
        found.then_some(()).ok_or(SoundError::NotFound)
    }

    /// Removes the sound from the library and the slots that play it, then its file. A file a combo plays is kept
    /// (`InUseByCombo`) until the combo no longer uses it.
    pub fn delete(&self, id: &str) -> Result<(), SoundError> {
        let mut removed = None;
        let mut in_use = false;
        settings::update(&self.data_dir, |s| {
            if !used_by_combos(&s.sound.library, id).is_empty() {
                in_use = true;
            } else if let Some(i) = s.sound.library.iter().position(|e| e.id == id) {
                removed = Some(s.sound.library.remove(i));
                // Slots that played it go back to their defaults; a multi-sound slot just loses it.
                s.sound.slots.retain(|_, chosen| match chosen {
                    SlotValue::One(one) => one != id,
                    SlotValue::Many(ids) => {
                        ids.retain(|one| one != id);
                        !ids.is_empty()
                    }
                });
            }
        })?;
        if in_use {
            return Err(SoundError::InUseByCombo);
        }
        let entry = removed.ok_or(SoundError::NotFound)?;
        if let Some((path, _)) = self.file_of(&entry)
            && let Err(e) = fs::remove_file(&path)
            && e.kind() != io::ErrorKind::NotFound
        {
            // The library no longer lists it, so nothing plays it; the file only takes space.
            tracing::warn!(code = "sound.file_not_removed", error = %e, "left a sound file behind");
        }
        Ok(())
    }

    /// Adds a combo to the library. See [`Self::check_combo`] for what is refused.
    pub fn create_combo(
        &self,
        label: &str,
        volume: u8,
        steps: Vec<ComboStep>,
    ) -> Result<SoundEntry, SoundError> {
        let label = Self::checked_label(label, volume)?;
        let entry = SoundEntry {
            id: Uuid::now_v7().to_string(),
            label,
            volume,
            kind: SoundKind::Combo,
            steps,
            ..Default::default()
        };
        // Checked against the library as it is when saved, under the lock a delete takes too, so a member cannot go
        // between the check and the save.
        let mut refused = None;
        settings::update(&self.data_dir, |s| {
            match Self::check_combo(&s.sound.library, &entry.steps) {
                Ok(()) => s.sound.library.push(entry.clone()),
                Err(e) => refused = Some(e),
            }
        })?;
        refused.map_or(Ok(entry), Err)
    }

    /// Replaces a combo's name, volume and steps; `NotFound` when `id` is not a combo.
    pub fn update_combo(
        &self,
        id: &str,
        label: &str,
        volume: u8,
        steps: Vec<ComboStep>,
    ) -> Result<SoundEntry, SoundError> {
        let label = Self::checked_label(label, volume)?;
        let mut found = None;
        let mut refused = None;
        settings::update(&self.data_dir, |s| {
            // Checked against the library as it is when saved, under the lock a delete takes too.
            if !s
                .sound
                .library
                .iter()
                .any(|e| e.id == id && e.kind == SoundKind::Combo)
            {
                return;
            }
            if let Err(e) = Self::check_combo(&s.sound.library, &steps) {
                refused = Some(e);
                return;
            }
            if let Some(e) = s.sound.library.iter_mut().find(|e| e.id == id) {
                e.label = label;
                e.volume = volume;
                e.steps = steps;
                found = Some(e.clone());
            }
        })?;
        if let Some(e) = refused {
            return Err(e);
        }
        found.ok_or(SoundError::NotFound)
    }

    /// The cleaned label, once the name and volume pass.
    fn checked_label(label: &str, volume: u8) -> Result<String, SoundError> {
        let label = domain::clean_label(label).ok_or(SoundError::Invalid)?;
        if !domain::valid_volume(volume) {
            return Err(SoundError::Invalid);
        }
        Ok(label)
    }

    /// The limits (domain), then that every sound the steps play is a file in the library, then the total length
    /// (members not measured yet count as 5 s). Checked when a combo is saved, never again: a later measurement
    /// that makes a saved combo longer does not invalidate it.
    fn check_combo(library: &[SoundEntry], steps: &[ComboStep]) -> Result<(), SoundError> {
        combo::check_shape(steps).map_err(SoundError::Combo)?;
        for step in steps {
            if let ComboStep::Sound { sound_id, .. } = step {
                match library.iter().find(|e| e.id == *sound_id) {
                    None => return Err(SoundError::Combo(ComboProblem::UnknownSound)),
                    Some(e) if e.kind == SoundKind::Combo => {
                        return Err(SoundError::Combo(ComboProblem::Nested));
                    }
                    Some(_) => {}
                }
            }
        }
        if combo::expand(steps, |id| length_in(library, id)).length > combo::MAX_LENGTH {
            return Err(SoundError::Combo(ComboProblem::TooLong));
        }
        Ok(())
    }

    /// What playing library entry `e` plays, before the master volume: its file, or a combo as its timeline. A combo
    /// plays the members that are still there and skips the rest, so one lost file does not silence the whole.
    fn entry_cue(&self, library: &[SoundEntry], e: &SoundEntry) -> Cue {
        if e.kind == SoundKind::File {
            return Cue::File {
                id: e.id.clone(),
                volume: e.volume,
            };
        }
        let timeline = combo::expand(&e.steps, |id| length_in(library, id));
        let mut present: HashMap<&str, bool> = HashMap::new();
        let points: Vec<CuePoint> = timeline
            .points
            .iter()
            .filter(|p| {
                *present
                    .entry(p.sound_id)
                    .or_insert_with(|| self.file_present(library, p.sound_id))
            })
            .map(|p| CuePoint {
                id: p.sound_id.into(),
                at_ms: p.at_ms,
                volume: domain::scaled(p.volume, e.volume),
            })
            .collect();
        let length = points
            .iter()
            .map(|p| {
                p.at_ms
                    + length_in(library, &p.id)
                        .unwrap_or(combo::UNMEASURED)
                        .as_millis() as u64
            })
            .max()
            .map_or(Duration::ZERO, Duration::from_millis);
        Cue::Timeline {
            id: e.id.clone(),
            points,
            length,
        }
    }

    /// `library` lists a file sound `id` whose file is on disk.
    fn file_present(&self, library: &[SoundEntry], id: &str) -> bool {
        library
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| self.file_of(e))
            .is_some_and(|(path, _)| path.is_file())
    }

    /// The library lists it but its file is gone from the sounds folder (deleted outside the app). A combo is
    /// missing only when every sound it plays is.
    pub fn file_missing(&self, id: &str) -> bool {
        let library = self.list();
        match library.iter().find(|e| e.id == id) {
            Some(e) if e.kind == SoundKind::Combo => !e.steps.iter().any(|s| {
                matches!(s, ComboStep::Sound { sound_id, .. } if self.file_present(&library, sound_id))
            }),
            _ => !self.file_present(&library, id),
        }
    }

    /// Whether `cue` has nothing to play because its file is gone, or all of a combo's are.
    pub fn cue_missing(&self, cue: &Cue) -> bool {
        match cue {
            Cue::File { id, .. } => self.file_missing(id),
            Cue::Timeline { points, .. } => points.is_empty(),
            Cue::BuiltIn { .. } | Cue::Silent => false,
        }
    }

    /// Where a library sound's file is, and its format.
    pub(crate) fn file(&self, id: &str) -> Option<(PathBuf, Format)> {
        self.list()
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| self.file_of(e))
    }

    /// The path is built from our own UUID and format only, so even an edited `settings.json` cannot point
    /// outside `sounds/`.
    fn file_of(&self, entry: &SoundEntry) -> Option<(PathBuf, Format)> {
        if entry.kind == SoundKind::Combo {
            return None;
        }
        let id = Uuid::try_parse(&entry.id).ok()?;
        let format = Format::from_extension(&entry.format)?;
        Some((file_path(&self.folder(), &id.to_string(), format), format))
    }
}

/// `slot`'s built-in sound volume; an edited settings file cannot push it past 100%.
fn built_in_volume(set: &BTreeMap<String, u8>, slot: &str) -> u8 {
    set.get(slot)
        .map_or(domain::BUILT_IN_VOLUME, |v| (*v).min(100))
}

fn file_path(folder: &Path, id: &str, format: Format) -> PathBuf {
    folder.join(format!("{id}.{}", format.extension()))
}

/// A library file sound's measured length; `None` for one not measured yet, or not a file.
pub(crate) fn length_in(library: &[SoundEntry], id: &str) -> Option<Duration> {
    library
        .iter()
        .find(|e| e.id == id && e.kind == SoundKind::File)
        .and_then(|e| e.duration_ms)
        .map(|ms| Duration::from_millis(ms.into()))
}

/// The combos (ID, name) whose steps play sound `id`.
pub(crate) fn used_by_combos<'a>(library: &'a [SoundEntry], id: &str) -> Vec<(&'a str, &'a str)> {
    library
        .iter()
        .filter(|e| {
            e.kind == SoundKind::Combo
                && e.steps
                    .iter()
                    .any(|s| matches!(s, ComboStep::Sound { sound_id, .. } if sound_id == id))
        })
        .map(|e| (e.id.as_str(), e.label.as_str()))
        .collect()
}

/// How long a combo lasts, from its members' lengths (5 s for one not measured).
pub(crate) fn combo_length(library: &[SoundEntry], entry: &SoundEntry) -> Duration {
    combo::expand(&entry.steps, |id| length_in(library, id)).length
}
