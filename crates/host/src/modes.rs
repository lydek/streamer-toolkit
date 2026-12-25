//! 模式 (docs/architecture.md): one button for OBS, background music and extras. A mode runs several modules, so it
//! lives in the Host; the saved list is in `settings.json`. The decisions are pure functions. Admin routes; the
//! caller adds the token check.

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use bgm::{BgmPlayer, Command};
use bot::{BoxFuture, ChatSender};
use clips::ClipsService;
use overlays::{Countdown, Overlays};
use serde::{Deserialize, Serialize};
use toolkit_core::{
    bus::{Event, EventBus},
    events::Source,
    modes::{Mode, ModeBreakCard, ModeMusic, ModePause, ModeSource},
    modules::{self, Modules},
    settings,
    streaming::{SceneItem, StreamingError, StreamingSoftware},
    time::{self, Timestamp},
};
use utoipa::ToSchema;

use crate::{
    admin::{ErrorBody, error},
    obs::{ObsLink, routes::VOLUME_DB},
};

pub(crate) const MAX_MODES: usize = 5;
pub(crate) const NAME_MAX: usize = 20;
/// The break card's countdown, as long as the break card allows.
const MINUTES: std::ops::RangeInclusive<u32> = 1..=::overlays::BREAK_MINUTES_MAX;
/// How long an apply waits for OBS to report the scene it switched to.
const SCENE_WAIT: Duration = Duration::from_secs(2);
const CHANGED: &str = "modes.changed";

/// Pauses (`true`) or resumes 點歌's rewards on Twitch; `Err` is the error code.
pub(crate) type SongRewards = Arc<dyn Fn(bool) -> BoxFuture<Result<(), String>> + Send + Sync>;

/// What the modes routes share.
#[derive(Clone)]
pub(crate) struct ModesState {
    data_dir: PathBuf,
    obs: Arc<ObsLink>,
    player: Arc<BgmPlayer>,
    modules: Arc<Modules>,
    screen_tools: Arc<Overlays>,
    chat: Arc<dyn ChatSender>,
    clips: Arc<ClipsService>,
    song_rewards: SongRewards,
    bus: Arc<EventBus>,
    in_use: Arc<Mutex<InUse>>,
    /// One apply at a time, so two never interleave.
    applying: Arc<tokio::sync::Mutex<()>>,
}

impl ModesState {
    /// Also follows OBS's scene on air, which takes the 使用中 mark away when it changes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        data_dir: PathBuf,
        obs: Arc<ObsLink>,
        player: Arc<BgmPlayer>,
        modules: Arc<Modules>,
        screen_tools: Arc<Overlays>,
        chat: Arc<dyn ChatSender>,
        clips: Arc<ClipsService>,
        song_rewards: SongRewards,
        bus: Arc<EventBus>,
    ) -> Self {
        let in_use: Arc<Mutex<InUse>> = Arc::default();
        let (mut states, mark, events) = (obs.states(), in_use.clone(), bus.clone());
        tokio::spawn(async move {
            loop {
                {
                    // Read under the lock, so an apply's mark is compared with what it saw.
                    let mut mark = mark.lock().unwrap();
                    let scene = states.borrow_and_update().scene.clone();
                    if mark.report(scene.as_deref()) {
                        changed(&events);
                    }
                }
                if states.changed().await.is_err() {
                    return;
                }
            }
        });
        Self {
            data_dir,
            obs,
            player,
            modules,
            screen_tools,
            chat,
            clips,
            song_rewards,
            bus,
            in_use,
            applying: Arc::default(),
        }
    }

    /// Applies the saved mode `id`, one apply at a time; `Err` when nothing was done.
    pub(crate) async fn apply_saved(
        &self,
        id: &str,
    ) -> Result<Applied, (StatusCode, &'static str)> {
        let _one = self.applying.lock().await;
        let saved = settings::load(&self.data_dir).modes;
        let Some(mode) = saved.into_iter().find(|m| m.id == id) else {
            return Err((StatusCode::NOT_FOUND, "modes.not_found"));
        };
        if self.obs.state().scene.is_none() {
            return Err((StatusCode::CONFLICT, "obs.not_connected"));
        }
        let failed = self.apply(&mode).await;
        Ok(Applied { failed })
    }

    fn list(&self, modes: Vec<Mode>) -> Modes {
        let active = self
            .in_use
            .lock()
            .unwrap()
            .mode
            .as_ref()
            .map(|m| m.id.clone());
        Modes { modes, active }
    }
}

pub(crate) fn routes(state: ModesState) -> Router {
    Router::new()
        .route("/api/admin/modes", get(modes).put(set_modes))
        .route("/api/admin/modes/{id}/apply", post(apply_mode))
        .with_state(state)
}

/// The mode in use, kept in memory only so a restart clears it.
#[derive(Clone)]
struct Mark {
    id: String,
    scene: String,
    /// Applying it showed the break card, so applying it again does not restart a card that is still up.
    showed_card: bool,
}

#[derive(Default)]
struct InUse {
    mode: Option<Mark>,
    /// The scene on air as last seen; `None` while OBS is not connected.
    on_air: Option<String>,
}

impl InUse {
    /// OBS's report of the scene on air. True when it takes the mark away: a change to a scene other than the
    /// mode's, the first report after a reconnect included. Losing the connection alone takes nothing away.
    fn report(&mut self, scene: Option<&str>) -> bool {
        let changed = scene.is_some() && scene != self.on_air.as_deref();
        self.on_air = scene.map(str::to_owned);
        let left = changed
            && self
                .mode
                .as_ref()
                .is_some_and(|m| Some(m.scene.as_str()) != scene);
        if left {
            self.mode = None;
        }
        left
    }

    /// Drops the mark unless a saved mode still has that ID and scene.
    fn keep(&mut self, saved: &[Mode]) {
        self.mode = self
            .mode
            .take()
            .filter(|u| saved.iter().any(|m| m.id == u.id && m.scene == u.scene));
    }
}

/// A `modes.changed` event exactly as `/ws/admin` sends it when the modes or the one in use change. Admin only:
/// overlay sockets never get it, and snapshots do not keep it.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModesChangedEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: ModesChangedType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: ModesChangedPayload,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum ModesChangedType {
    #[serde(rename = "modes.changed")]
    ModesChanged,
}

/// Nothing: read `GET /api/admin/modes` again.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub(crate) struct ModesChangedPayload {}

fn changed(bus: &EventBus) {
    bus.publish(Event {
        id: uuid::Uuid::now_v7().to_string(),
        event_type: CHANGED,
        version: 1,
        occurred_at: time::millis(Timestamp::now()),
        source: Source::System,
        payload: serde_json::json!({}),
    });
}

#[derive(Serialize, Deserialize, ToSchema)]
pub(crate) struct Modes {
    /// In the broadcaster's order.
    modes: Vec<Mode>,
    /// The ID of the mode in use; `null` when none is.
    #[schema(required)]
    active: Option<String>,
}

/// What a step of applying a mode works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Step {
    Scene,
    Source,
    Audio,
    Music,
    Clips,
    Rewards,
    BreakCard,
    Chat,
}

/// A step an apply could not do; the others were done.
#[derive(Debug, PartialEq, Eq, Serialize, ToSchema)]
pub(crate) struct FailedStep {
    step: Step,
    /// The scene, source, input or playlist; empty when the step has none.
    name: String,
    /// An error code (`errors.<code>`).
    pub(crate) code: String,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Applied {
    pub(crate) failed: Vec<FailedStep>,
}

fn code(e: StreamingError) -> &'static str {
    match e {
        StreamingError::NotConnected => "obs.not_connected",
        StreamingError::NotFound => "obs.not_found",
        StreamingError::Failed => "obs.request_failed",
    }
}

/// Every item a saved source names, with what commands on it take as the scene: the scene's own items of that
/// name, or those of that name in its groups of the saved name.
fn targets<'a>(
    scene: &'a str,
    items: &'a [SceneItem],
    source: &'a ModeSource,
) -> Vec<(&'a str, i64)> {
    let named = |items: &'a [SceneItem], container: &'a str| {
        items
            .iter()
            .filter(|i| i.source == source.name)
            .map(move |i| (container, i.id))
    };
    match &source.group {
        None => named(items, scene).collect(),
        Some(group) => items
            .iter()
            .filter(|i| i.kind == "group" && i.source == *group)
            .flat_map(|g| named(&g.children, &g.source))
            .collect(),
    }
}

impl ModesState {
    /// Does what the mode says, in order: sources (first, so switching never shows the wrong ones), scene, sound,
    /// music, clips, break card, song rewards, chat message. A step that fails is reported and the rest still run. Applying the mode in
    /// use again never sends its message again.
    async fn apply(&self, mode: &Mode) -> Vec<FailedStep> {
        let mut failed = Vec::new();
        let mut fail = |step, name: &str, code: &str| {
            failed.push(FailedStep {
                step,
                name: name.to_owned(),
                code: code.to_owned(),
            });
        };
        let before = self.obs.state();
        // Whether this is the mode in use again, and if so whether it had shown the break card.
        let again = self
            .in_use
            .lock()
            .unwrap()
            .mode
            .as_ref()
            .filter(|u| u.id == mode.id)
            .map(|u| u.showed_card);
        // A scene that is gone is reported once, by the switch.
        if let Some(scene) = before.scenes.iter().find(|s| s.name == mode.scene) {
            for source in &mode.sources {
                let items = targets(&scene.name, &scene.items, source);
                let mut done = match items.is_empty() {
                    true => Err(StreamingError::NotFound),
                    false => Ok(()),
                };
                for (container, item) in items {
                    let set = self
                        .obs
                        .set_item_enabled(container, item, source.shown)
                        .await;
                    done = done.and(set);
                }
                if let Err(e) = done {
                    fail(Step::Source, &source.name, code(e));
                }
            }
        }
        let switched = self.obs.switch_scene(&mode.scene).await;
        {
            let mut mark = self.in_use.lock().unwrap();
            mark.mode = switched.is_ok().then(|| Mark {
                id: mode.id.clone(),
                scene: mode.scene.clone(),
                showed_card: false,
            });
            mark.on_air = self.obs.state().scene;
        }
        changed(&self.bus);
        match switched {
            Err(e) => fail(Step::Scene, &mode.scene, code(e)),
            // OBS answers before it reports the switch: the next apply must see it.
            Ok(()) => {
                let mut states = self.obs.states();
                let there = states.wait_for(|s| s.scene.as_deref() == Some(mode.scene.as_str()));
                // Switched away again before the report: the watcher saw that change before the mark was set.
                if tokio::time::timeout(SCENE_WAIT, there).await.is_err()
                    && self.obs.state().scene.is_some_and(|s| s != mode.scene)
                {
                    self.in_use.lock().unwrap().mode = None;
                    changed(&self.bus);
                }
            }
        }
        for audio in &mode.audio {
            let done = match audio.volume_db {
                None => self.obs.set_input_mute(&audio.input, true).await,
                // The volume first, so unmuting is never loud for a moment.
                Some(db) => match self.obs.set_input_volume(&audio.input, db).await {
                    Ok(()) => self.obs.set_input_mute(&audio.input, false).await,
                    failed => failed,
                },
            };
            if let Err(e) = done {
                fail(Step::Audio, &audio.input, code(e));
            }
        }
        // Skipped while background music is off: that is not a failure.
        if let Some(music) = &mode.music
            && self.modules.is_enabled(modules::BGM)
        {
            // The scene rule of the new scene runs first (or already has), so the mode's choice wins and later
            // reports of this scene change nothing.
            let on_air = switched.is_ok().then(|| mode.scene.clone());
            let (command, name) = match music {
                ModeMusic::Stop => (Command::Stop, ""),
                ModeMusic::Play { playlist, name } => {
                    let playlist = Some(playlist.clone());
                    (Command::Play { playlist }, name.as_str())
                }
            };
            if let Err(e) = self.player.mode_music(on_air, command) {
                fail(Step::Music, name, &e.to_string());
            }
        }
        // Skipped while 推薦頻道 is off: that is not a failure.
        if let Some(clips) = mode.clips
            && self.modules.is_enabled(modules::CLIPS)
        {
            let done = match clips {
                ModePause::Pause => self.clips.hold(),
                ModePause::Resume => self.clips.resume(),
            };
            if let Err(e) = done {
                fail(Step::Clips, "", &e.to_string());
            }
        }
        // Skipped while 畫面工具 is off: that is not a failure.
        if let Some(card) = mode.break_card
            && self.modules.is_enabled(modules::SCREEN_TOOLS)
        {
            let done = match card {
                ModeBreakCard::Hide => self.screen_tools.hide_break().await.map(|_| false),
                ModeBreakCard::Show { minutes } => {
                    let up = again == Some(true)
                        && self.screen_tools.break_card().await.is_ok_and(|c| c.shown);
                    match up {
                        true => Ok(true),
                        false => self
                            .screen_tools
                            .show_break(Countdown::Minutes(minutes), Timestamp::now())
                            .await
                            .map(|_| true),
                    }
                }
            };
            match done {
                Ok(showed) => {
                    if let Some(used) = self.in_use.lock().unwrap().mode.as_mut() {
                        used.showed_card = showed;
                    }
                }
                Err(_) => fail(Step::BreakCard, "", "overlays.storage_failed"),
            }
        }
        // Skipped while 點歌 is off: that is not a failure.
        if let Some(rewards) = mode.rewards
            && self.modules.is_enabled(modules::SONGS)
        {
            if let Err(code) = (self.song_rewards)(rewards == ModePause::Pause).await {
                fail(Step::Rewards, "", &code);
            }
            // The mark was told before Twitch changed them: whoever shows the rewards reads again now. One of the two
            // can have changed when the other failed.
            changed(&self.bus);
        }
        if again.is_none()
            && let Some(text) = &mode.chat
            && let Err(code) = self.chat.send(text.clone()).await
        {
            fail(Step::Chat, "", &code);
        }
        failed
    }
}

/// Applies a mode; what could not be done is listed.
#[utoipa::path(
    post,
    path = "/api/admin/modes/{id}/apply",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 200, body = Applied),
        (status = 404, description = "`modes.not_found`", body = ErrorBody),
        (status = 409, description = "`obs.not_connected`: nothing was done", body = ErrorBody),
    )
)]
pub(crate) async fn apply_mode(
    State(state): State<ModesState>,
    Path(id): Path<String>,
) -> Response {
    // In a task of its own: a page reload drops this request, which must not leave the mode half applied.
    let applied = tokio::spawn(async move { state.apply_saved(&id).await });
    match applied.await.expect("applying a mode does not panic") {
        Ok(applied) => Json(applied).into_response(),
        Err((status, code)) => error(status, code),
    }
}

/// The saved modes and the one in use.
#[utoipa::path(
    get,
    path = "/api/admin/modes",
    tag = "admin",
    responses((status = 200, body = Modes))
)]
pub(crate) async fn modes(State(state): State<ModesState>) -> Json<Modes> {
    Json(state.list(settings::load(&state.data_dir).modes))
}

/// Replaces every mode; a mode without a saved one's ID gets a new one. Nothing is checked against OBS or the
/// playlists, which may be closed or gone; the admin UI flags what is missing.
#[utoipa::path(
    put,
    path = "/api/admin/modes",
    tag = "admin",
    request_body = Vec<Mode>,
    responses(
        (status = 200, body = Modes),
        (status = 400, description = "`modes.too_many` (over 5), `modes.invalid_name` (empty or over 20 characters), `modes.duplicate_name`, `modes.no_scene`, `modes.invalid_volume` (outside -100 to 26 dB), `modes.invalid_minutes` (outside 1 to 1440), `modes.invalid_message` (empty or over 500 characters) or `modes.invalid` (not a list of modes, or a source or input listed twice)", body = ErrorBody),
        (status = 500, description = "`settings.save_failed`", body = ErrorBody),
    )
)]
pub(crate) async fn set_modes(
    State(state): State<ModesState>,
    body: Result<Json<Vec<Mode>>, JsonRejection>,
) -> Response {
    let Ok(Json(list)) = body else {
        return error(StatusCode::BAD_REQUEST, "modes.invalid");
    };
    // Not during an apply, which would mark a mode this save deletes or moves to another scene.
    let _one = state.applying.lock().await;
    let mut checked = Err("modes.invalid");
    let saved = settings::update(&state.data_dir, |s| {
        checked = prepare(list, &s.modes, || uuid::Uuid::now_v7().to_string());
        if let Ok(modes) = &checked {
            s.modes = modes.clone();
        }
    });
    match (checked, saved) {
        (_, Err(_)) => error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed"),
        (Err(code), _) => error(StatusCode::BAD_REQUEST, code),
        (Ok(modes), Ok(_)) => {
            state.in_use.lock().unwrap().keep(&modes);
            changed(&state.bus);
            Json(state.list(modes)).into_response()
        }
    }
}

/// Checks a whole new list against the rules, trims the names, and keeps each saved mode's ID.
fn prepare(
    mut modes: Vec<Mode>,
    saved: &[Mode],
    mut new_id: impl FnMut() -> String,
) -> Result<Vec<Mode>, &'static str> {
    if modes.len() > MAX_MODES {
        return Err("modes.too_many");
    }
    let (mut names, mut ids) = (HashSet::new(), HashSet::new());
    for mode in &mut modes {
        mode.name = mode.name.trim().to_owned();
        if mode.name.is_empty() || mode.name.chars().count() > NAME_MAX {
            return Err("modes.invalid_name");
        }
        if !names.insert(mode.name.clone()) {
            return Err("modes.duplicate_name");
        }
        if mode.scene.is_empty() {
            return Err("modes.no_scene");
        }
        let mut sources = HashSet::new();
        let mut inputs = HashSet::new();
        if !mode
            .sources
            .iter()
            .all(|s| sources.insert((&s.group, &s.name)))
            || !mode.audio.iter().all(|a| inputs.insert(&a.input))
        {
            return Err("modes.invalid");
        }
        if mode
            .audio
            .iter()
            .filter_map(|a| a.volume_db)
            .any(|db| !VOLUME_DB.contains(&db))
        {
            return Err("modes.invalid_volume");
        }
        if let Some(ModeBreakCard::Show { minutes }) = mode.break_card
            && !MINUTES.contains(&minutes)
        {
            return Err("modes.invalid_minutes");
        }
        if let Some(text) = &mut mode.chat {
            *text = text.trim().to_owned();
            if text.is_empty() || text.chars().count() > toolkit_core::twitch::MAX_CHAT_MESSAGE_LEN
            {
                return Err("modes.invalid_message");
            }
        }
        if !saved.iter().any(|s| s.id == mode.id) || !ids.insert(mode.id.clone()) {
            mode.id = new_id();
        }
    }
    Ok(modes)
}

#[cfg(test)]
mod tests {
    use std::pin::Pin;

    use fakes::obs::FakeObs;
    use integrations::secrets::{SecretStore, SecretStoreError};
    use toolkit_core::{
        modes::{ModeAudio, ModeIcon},
        settings::{MusicEntry, Playlist, SceneRule},
    };

    use super::*;

    fn mode(id: &str, name: &str) -> Mode {
        Mode {
            id: id.into(),
            name: name.into(),
            icon: ModeIcon::Star,
            scene: "Main".into(),
            sources: Vec::new(),
            audio: Vec::new(),
            music: None,
            break_card: None,
            chat: None,
            clips: None,
            rewards: None,
        }
    }

    fn mark(id: &str, scene: &str) -> Mark {
        Mark {
            id: id.into(),
            scene: scene.into(),
            showed_card: false,
        }
    }

    fn check(modes: Vec<Mode>, saved: &[Mode]) -> Result<Vec<Mode>, &'static str> {
        let mut next = 0;
        prepare(modes, saved, || {
            next += 1;
            format!("new-{next}")
        })
    }

    #[test]
    fn saved_ids_stay_and_new_or_repeated_ones_are_assigned() {
        let saved = [mode("a", "A")];
        let got = check(
            vec![
                mode("a", " A "),
                mode("", "B"),
                mode("made-up", "C"),
                mode("a", "D"),
            ],
            &saved,
        )
        .unwrap();
        let ids: Vec<_> = got.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["a", "new-1", "new-2", "new-3"]);
        assert_eq!(got[0].name, "A");
    }

    #[test]
    fn bad_lists_are_refused_with_the_reason() {
        let six = (0..6).map(|i| mode("", &i.to_string())).collect();
        assert_eq!(check(six, &[]), Err("modes.too_many"));
        for name in ["  ", &"字".repeat(21)] {
            assert_eq!(check(vec![mode("", name)], &[]), Err("modes.invalid_name"));
        }
        assert!(check(vec![mode("", &"字".repeat(20))], &[]).is_ok());
        assert_eq!(
            check(vec![mode("", "A"), mode("", "A ")], &[]),
            Err("modes.duplicate_name")
        );
        let mut no_scene = mode("", "A");
        no_scene.scene.clear();
        assert_eq!(check(vec![no_scene], &[]), Err("modes.no_scene"));
        for db in [-100.1, 26.1, f32::NAN, f32::INFINITY] {
            let mut loud = mode("", "A");
            loud.audio = vec![ModeAudio {
                input: "Mic".into(),
                volume_db: Some(db),
            }];
            assert_eq!(check(vec![loud], &[]), Err("modes.invalid_volume"));
        }
        let mut twice = mode("", "A");
        twice.sources = vec![
            ModeSource {
                group: None,
                name: "Cam".into(),
                shown: true,
            };
            2
        ];
        assert_eq!(check(vec![twice], &[]), Err("modes.invalid"));
    }

    fn item(id: i64, source: &str, kind: &str, children: Vec<SceneItem>) -> SceneItem {
        SceneItem {
            id,
            source: source.into(),
            enabled: true,
            locked: false,
            kind: kind.into(),
            children,
        }
    }

    #[test]
    fn a_saved_source_names_every_item_of_that_name_in_its_place() {
        let items = [
            item(1, "Cam", "", Vec::new()),
            item(2, "Cam", "", Vec::new()),
            item(3, "Box", "group", vec![item(1, "Cam", "", Vec::new())]),
        ];
        let source = |group: Option<&str>| ModeSource {
            group: group.map(str::to_owned),
            name: "Cam".into(),
            shown: false,
        };
        assert_eq!(
            targets("Main", &items, &source(None)),
            [("Main", 1), ("Main", 2)]
        );
        assert_eq!(targets("Main", &items, &source(Some("Box"))), [("Box", 1)]);
        assert!(targets("Main", &items, &source(Some("Gone"))).is_empty());
    }

    #[test]
    fn the_mark_goes_when_the_scene_changes_away_and_not_when_the_connection_drops() {
        let mut in_use = InUse {
            mode: Some(mark("m", "Sing")),
            on_air: Some("Talk".into()),
        };
        // An old report while the switch is on its way, then the mode's scene.
        assert!(!in_use.report(Some("Talk")));
        assert!(!in_use.report(Some("Sing")));
        assert!(!in_use.report(None));
        assert!(
            !in_use.report(Some("Sing")),
            "reconnected on the same scene"
        );
        assert!(!in_use.report(None));
        assert!(in_use.report(Some("Talk")), "reconnected on another one");
        assert!(in_use.mode.is_none());
        // Coming back does not light it again.
        assert!(!in_use.report(Some("Sing")));

        let mut in_use = InUse {
            mode: Some(mark("m", "Sing")),
            on_air: None,
        };
        let mut saved = mode("m", "A");
        saved.scene = "Sing".into();
        in_use.keep(std::slice::from_ref(&saved));
        assert!(in_use.mode.is_some());
        saved.scene = "Talk".into();
        in_use.keep(&[saved]);
        assert!(in_use.mode.is_none(), "its scene was edited");
    }

    struct NoPassword;
    impl SecretStore for NoPassword {
        fn read(&self) -> Result<Option<String>, SecretStoreError> {
            Ok(None)
        }
        fn write(&self, _: &str) -> Result<(), SecretStoreError> {
            Ok(())
        }
        fn delete(&self) -> Result<(), SecretStoreError> {
            Ok(())
        }
    }

    const ON_SCENE_A: &str = "0199f000-0000-7000-8000-00000000000a";
    const ON_SCENE_B: &str = "0199f000-0000-7000-8000-00000000000b";
    const OF_THE_MODE: &str = "0199f000-0000-7000-8000-00000000000c";
    const TARGET: &str = "Just Chatting";

    /// Stands in for Twitch chat: keeps what was sent, and fails with `refuse` when set.
    #[derive(Default)]
    struct Chat {
        sent: Mutex<Vec<String>>,
        refuse: Mutex<Option<&'static str>>,
    }

    impl ChatSender for Chat {
        fn can_send(&self) -> bool {
            true
        }

        fn send(&self, text: String) -> bot::BoxFuture<Result<String, String>> {
            self.sent.lock().unwrap().push(text);
            let refused = *self.refuse.lock().unwrap();
            Box::pin(async move { refused.map_or(Ok("m1".into()), |code| Err(code.into())) })
        }
    }

    /// No clip is ever looked up here.
    struct NoClips;

    impl clips::ClipLookup for NoClips {
        fn clip<'a>(
            &'a self,
            _: &'a clips::ClipId,
        ) -> Pin<Box<dyn Future<Output = Result<clips::Clip, clips::LookupError>> + Send + 'a>>
        {
            Box::pin(async { Err(clips::LookupError::NotFound) })
        }

        fn labels<'a>(
            &'a self,
            _: &'a str,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, clips::LookupError>> + Send + 'a>>
        {
            Box::pin(async { Ok(Vec::new()) })
        }
    }

    struct Rig {
        /// What the mode asked of the song rewards.
        rewards: Arc<Mutex<Vec<bool>>>,
        chat: Arc<Chat>,
        state: ModesState,
        fake: FakeObs,
        dir: tempfile::TempDir,
    }

    impl Rig {
        /// The Host's parts around a fake OBS, with background music following the scene as `compose` does, and a
        /// scene rule on the scene on air and on `TARGET`.
        async fn new() -> Self {
            let fake = FakeObs::new(None);
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(fake.clone().serve(listener));
            let dir = tempfile::tempdir().unwrap();
            let data = dir.path().to_owned();
            std::fs::create_dir_all(data.join("music")).unwrap();
            let start = fake.snapshot().program;
            settings::update(&data, |s| {
                s.obs.port = port;
                for (id, scene) in [
                    (ON_SCENE_A, start.as_str()),
                    (ON_SCENE_B, TARGET),
                    (OF_THE_MODE, "Nowhere"),
                ] {
                    std::fs::write(data.join(format!("music/{id}.mp3")), b"x").unwrap();
                    s.bgm.library.push(MusicEntry {
                        id: id.into(),
                        title: id.into(),
                        format: "mp3".into(),
                        duration_ms: Some(600_000),
                    });
                    s.bgm.playlists.push(Playlist {
                        id: id.into(),
                        name: id.into(),
                        tracks: vec![id.into()],
                    });
                    if id != OF_THE_MODE {
                        s.bgm.scene_rules.push(SceneRule {
                            id: id.into(),
                            name: scene.into(),
                            scenes: vec![scene.into()],
                            playlist: Some(id.into()),
                            shuffle: false,
                            volume: 50,
                            autoplay: true,
                            stop_on_leave: false,
                            enabled: true,
                        });
                    }
                }
            })
            .unwrap();
            let bus = Arc::new(EventBus::default());
            let obs = ObsLink::start(data.clone(), 0, Arc::new(NoPassword), bus.clone());
            let modules = Arc::new(Modules::load(data.clone()));
            let player = bgm::start(
                Arc::new(bgm::BgmService::new(data.clone())),
                modules.clone(),
                bus.clone(),
                || false,
                tokio::sync::watch::channel(()).1,
            );
            let (mut states, follower) = (obs.states(), player.clone());
            tokio::spawn(async move {
                loop {
                    let scene = states.borrow_and_update().scene.clone();
                    follower.scene_changed(scene);
                    if states.changed().await.is_err() {
                        return;
                    }
                }
            });
            obs.states().wait_for(|s| s.scene.is_some()).await.unwrap();
            let screen_tools = overlays::start(
                crate::db::open(&data).await.unwrap(),
                bus.clone(),
                overlays::Deps {
                    data_dir: data.clone(),
                    presenter: toolkit_core::presentation::Presenter::start(Duration::ZERO, |_| {
                        false
                    }),
                    modules: modules.clone(),
                    master_volume: Box::new(|| 100),
                },
            );
            let chat: Arc<Chat> = Arc::default();
            let clips = Arc::new(ClipsService::new(
                bus.clone(),
                modules.clone(),
                data.clone(),
                Arc::new(NoClips),
            ));
            let rewards: Arc<Mutex<Vec<bool>>> = Arc::default();
            let asked = rewards.clone();
            let song_rewards: SongRewards = Arc::new(move |paused| {
                asked.lock().unwrap().push(paused);
                Box::pin(async { Err("rewards.not_ours".into()) })
            });
            let state = ModesState::new(
                data,
                obs,
                player,
                modules,
                screen_tools,
                chat.clone(),
                clips,
                song_rewards,
                bus,
            );
            Self {
                rewards,
                chat,
                state,
                fake,
                dir,
            }
        }

        async fn save(&self, modes: Vec<Mode>) -> Vec<Mode> {
            let response = set_modes(State(self.state.clone()), Ok(Json(modes))).await;
            assert_eq!(response.status(), StatusCode::OK);
            settings::load(self.dir.path()).modes
        }

        async fn apply(&self, id: &str) -> serde_json::Value {
            let response = apply_mode(State(self.state.clone()), Path(id.into())).await;
            let status = response.status();
            let body = axum::body::to_bytes(response.into_body(), 65536)
                .await
                .unwrap();
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(status, StatusCode::OK, "{body}");
            body["failed"].clone()
        }

        async fn active(&self) -> Option<String> {
            modes(State(self.state.clone())).await.0.active
        }

        /// Waits until `done`, for what arrives over OBS's events.
        async fn until(&self, done: impl AsyncFn() -> bool) {
            let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
            while !done().await {
                assert!(tokio::time::Instant::now() < deadline);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }

        fn playing(&self) -> Option<String> {
            self.state.player.status().playlist
        }

        fn audio(&self, input: &str) -> (f64, bool) {
            let audio = self.fake.snapshot().audio;
            let input = audio.iter().find(|a| a.name == input).unwrap();
            (input.volume_db.round(), input.muted)
        }

        fn shown(&self, scene: &str, source: &str) -> bool {
            let scenes = self.fake.snapshot().scenes;
            let scene = scenes.iter().find(|s| s.name == scene).unwrap();
            scene
                .items
                .iter()
                .find(|i| i.source == source)
                .unwrap()
                .enabled
        }
    }

    #[tokio::test]
    async fn the_list_is_saved_and_read_back() {
        let rig = Rig::new().await;
        assert!(modes(State(rig.state.clone())).await.0.modes.is_empty());
        let saved = rig.save(vec![mode("", "唱歌")]).await;
        assert_eq!(saved.len(), 1);
        assert!(!saved[0].id.is_empty());
        assert_eq!(modes(State(rig.state.clone())).await.0.modes, saved);
        // A refused list changes nothing.
        let response = set_modes(State(rig.state.clone()), Ok(Json(vec![mode("", " ")]))).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(settings::load(rig.dir.path()).modes, saved);
    }

    #[tokio::test]
    async fn applying_sets_sources_scene_sound_and_music_and_marks_the_mode() {
        let rig = Rig::new().await;
        let start = rig.fake.snapshot().program;
        rig.until(async || rig.playing().as_deref() == Some(ON_SCENE_A))
            .await;
        let mut talk = mode("", "Talk");
        talk.scene = TARGET.into();
        talk.sources = ["Camera", "Gone"]
            .map(|name| ModeSource {
                group: None,
                name: name.into(),
                shown: false,
            })
            .into();
        talk.audio = vec![
            ModeAudio {
                input: "Mic".into(),
                volume_db: None,
            },
            ModeAudio {
                input: "Desktop Audio".into(),
                volume_db: Some(-12.0),
            },
        ];
        talk.music = Some(ModeMusic::Play {
            playlist: OF_THE_MODE.into(),
            name: "c".into(),
        });
        let mut keeps = mode("", "Keeps music");
        keeps.scene = TARGET.into();
        let saved = rig.save(vec![talk, keeps]).await;

        let failed = rig.apply(&saved[0].id).await;
        assert_eq!(
            failed,
            serde_json::json!([{"step": "source", "name": "Gone", "code": "obs.not_found"}])
        );
        assert_eq!(rig.fake.snapshot().program, TARGET);
        assert!(!rig.shown(TARGET, "Camera"), "the others are still done");
        assert!(rig.audio("Mic").1);
        assert_eq!(rig.audio("Desktop Audio"), (-12.0, false));
        assert_eq!(rig.active().await.as_ref(), Some(&saved[0].id));
        // The mode's music wins over the scene rule, however late OBS's reports arrive.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(rig.playing().as_deref(), Some(OF_THE_MODE));

        // Changed in OBS: the mark goes, and coming back does not light it.
        rig.fake.set_program(&start).unwrap();
        rig.until(async || rig.active().await.is_none()).await;
        rig.until(async || rig.playing().as_deref() == Some(ON_SCENE_A))
            .await;
        rig.fake.set_program(TARGET).unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(rig.active().await, None);

        // A mode that leaves the music alone leaves the scene rules to it.
        rig.fake.set_program(&start).unwrap();
        rig.until(async || rig.playing().as_deref() == Some(ON_SCENE_A))
            .await;
        assert_eq!(rig.apply(&saved[1].id).await, serde_json::json!([]));
        rig.until(async || rig.playing().as_deref() == Some(ON_SCENE_B))
            .await;
        assert_eq!(rig.active().await.as_ref(), Some(&saved[1].id));

        // Deleting the mode in use takes the mark with it.
        rig.save(vec![saved[0].clone()]).await;
        assert_eq!(rig.active().await, None);
    }

    #[tokio::test]
    async fn obs_reconnecting_leaves_the_modes_music_and_mark() {
        let rig = Rig::new().await;
        let start = rig.fake.snapshot().program;
        let mut talk = mode("", "Talk");
        talk.scene = TARGET.into();
        talk.music = Some(ModeMusic::Play {
            playlist: OF_THE_MODE.into(),
            name: "c".into(),
        });
        let saved = rig.save(vec![talk]).await;
        assert_eq!(rig.apply(&saved[0].id).await, serde_json::json!([]));
        let scene = || rig.state.obs.state().scene;

        rig.fake.drop_connections();
        rig.until(async || scene().is_none()).await;
        rig.until(async || scene().is_some()).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(rig.playing().as_deref(), Some(OF_THE_MODE));
        assert_eq!(rig.active().await.as_ref(), Some(&saved[0].id));

        // Another scene on air when OBS comes back: the rules again.
        rig.fake.drop_connections();
        rig.until(async || scene().is_none()).await;
        rig.fake.set_program(&start).unwrap();
        rig.until(async || rig.playing().as_deref() == Some(ON_SCENE_A))
            .await;
        assert_eq!(rig.active().await, None);
    }

    #[tokio::test]
    async fn a_failed_switch_takes_the_mark_and_a_skipped_bgm_is_no_failure() {
        let rig = Rig::new().await;
        let mut talk = mode("", "Talk");
        talk.scene = TARGET.into();
        talk.music = Some(ModeMusic::Stop);
        let mut gone = mode("", "Gone");
        gone.scene = "No such scene".into();
        let saved = rig.save(vec![talk, gone]).await;
        rig.state.modules.set_enabled(modules::BGM, false).unwrap();

        assert_eq!(rig.apply(&saved[0].id).await, serde_json::json!([]));
        assert_eq!(rig.active().await.as_ref(), Some(&saved[0].id));
        assert_eq!(
            rig.apply(&saved[1].id).await,
            serde_json::json!([{"step": "scene", "name": "No such scene", "code": "obs.not_found"}])
        );
        assert_eq!(rig.active().await, None);
    }

    #[tokio::test]
    async fn a_save_waits_for_the_apply_in_progress() {
        let rig = Rig::new().await;
        let applying = rig.state.applying.lock().await;
        let save = set_modes(State(rig.state.clone()), Ok(Json(Vec::new())));
        tokio::pin!(save);
        assert!(
            tokio::time::timeout(Duration::from_millis(100), &mut save)
                .await
                .is_err()
        );
        drop(applying);
        assert_eq!(save.await.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn nothing_is_applied_without_obs() {
        let rig = Rig::new().await;
        let saved = rig.save(vec![mode("", "A")]).await;
        rig.fake.drop_connections();
        rig.until(async || rig.state.obs.state().scene.is_none())
            .await;
        let response = apply_mode(State(rig.state.clone()), Path(saved[0].id.clone())).await;
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let response = apply_mode(State(rig.state.clone()), Path("unknown".into())).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn the_mode_in_use_again_restarts_no_card_and_sends_nothing() {
        let rig = Rig::new().await;
        let card = async || rig.state.screen_tools.break_card().await.unwrap();
        let mut rest = mode("", "Break");
        rest.scene = TARGET.into();
        let mut talk = mode("", "Talk");
        talk.scene = TARGET.into();
        talk.break_card = Some(ModeBreakCard::Hide);
        let saved = rig.save(vec![rest.clone(), talk]).await;
        assert_eq!(rig.apply(&saved[0].id).await, serde_json::json!([]));
        assert!(!card().await.shown);

        // A card and a message added to the mode in use: the card is shown, the message waits for the next use.
        rest = saved[0].clone();
        rest.break_card = Some(ModeBreakCard::Show { minutes: 10 });
        rest.chat = Some(" brb ".into());
        let saved = rig.save(vec![rest, saved[1].clone()]).await;
        assert_eq!(rig.apply(&saved[0].id).await, serde_json::json!([]));
        let ends = card().await.ends_at.unwrap();
        assert!(card().await.shown);
        assert!(rig.chat.sent.lock().unwrap().is_empty());
        assert_eq!(rig.apply(&saved[0].id).await, serde_json::json!([]));
        assert_eq!(card().await.ends_at, Some(ends));

        // Another mode hides it; coming back is a new use.
        assert_eq!(rig.apply(&saved[1].id).await, serde_json::json!([]));
        assert!(!card().await.shown);
        // The broadcaster's own card gets the mode's countdown.
        let own = Countdown::Minutes(1);
        let screen = &rig.state.screen_tools;
        let own = screen
            .show_break(own, Timestamp::now())
            .await
            .unwrap()
            .ends_at;
        *rig.chat.refuse.lock().unwrap() = Some("chat.send_dropped");
        assert_eq!(
            rig.apply(&saved[0].id).await,
            serde_json::json!([{"step": "chat", "name": "", "code": "chat.send_dropped"}])
        );
        assert!(card().await.ends_at > own);
        assert_eq!(rig.apply(&saved[0].id).await, serde_json::json!([]));
        assert_eq!(*rig.chat.sent.lock().unwrap(), ["brb"]);

        // Skipped while 畫面工具 is off.
        rig.apply(&saved[1].id).await;
        rig.state
            .modules
            .set_enabled(modules::SCREEN_TOOLS, false)
            .unwrap();
        assert_eq!(
            rig.apply(&saved[0].id).await,
            serde_json::json!([{"step": "chat", "name": "", "code": "chat.send_dropped"}])
        );
        assert!(!card().await.shown);
    }

    #[test]
    fn a_countdown_or_message_out_of_range_is_refused() {
        for minutes in [0, 1441] {
            let mut bad = mode("", "A");
            bad.break_card = Some(ModeBreakCard::Show { minutes });
            assert_eq!(check(vec![bad], &[]), Err("modes.invalid_minutes"));
        }
        for text in ["  ".to_owned(), "a".repeat(501)] {
            let mut bad = mode("", "A");
            bad.chat = Some(text);
            assert_eq!(check(vec![bad], &[]), Err("modes.invalid_message"));
        }
        let mut fine = mode("", "A");
        fine.chat = Some(format!(" {} ", "字".repeat(500)));
        fine.break_card = Some(ModeBreakCard::Show { minutes: 1440 });
        let got = check(vec![fine], &[]).unwrap();
        assert_eq!(got[0].chat, Some("字".repeat(500)));
    }

    #[tokio::test]
    async fn clips_are_held_and_released_unless_the_feature_is_off() {
        let rig = Rig::new().await;
        let mut pause = mode("", "Sing");
        pause.scene = TARGET.into();
        pause.clips = Some(ModePause::Pause);
        let mut resume = mode("", "Talk");
        resume.scene = TARGET.into();
        resume.clips = Some(ModePause::Resume);
        let saved = rig.save(vec![pause, resume]).await;
        assert_eq!(rig.apply(&saved[0].id).await, serde_json::json!([]));
        assert!(rig.state.clips.held());
        assert_eq!(rig.apply(&saved[1].id).await, serde_json::json!([]));
        assert!(!rig.state.clips.held());
        rig.state
            .modules
            .set_enabled(modules::CLIPS, false)
            .unwrap();
        assert_eq!(rig.apply(&saved[0].id).await, serde_json::json!([]));
        assert!(!rig.state.clips.held());
    }

    #[tokio::test]
    async fn song_rewards_are_asked_for_and_a_refusal_is_listed_unless_the_feature_is_off() {
        let rig = Rig::new().await;
        let mut sing = mode("", "Sing");
        sing.scene = TARGET.into();
        sing.rewards = Some(ModePause::Resume);
        let saved = rig.save(vec![sing]).await;
        let (_, mut events) = rig.state.bus.subscribe();
        let mut told = || {
            std::iter::from_fn(|| events.try_recv().ok())
                .filter(|e| e.event_type == CHANGED)
                .count()
        };
        assert_eq!(
            rig.apply(&saved[0].id).await,
            serde_json::json!([{"step": "rewards", "name": "", "code": "rewards.not_ours"}])
        );
        // Once for the mark, and once more when Twitch was asked: the home page reads the rewards again on it.
        assert_eq!(told(), 2);
        rig.state
            .modules
            .set_enabled(modules::SONGS, false)
            .unwrap();
        assert_eq!(rig.apply(&saved[0].id).await, serde_json::json!([]));
        assert_eq!(told(), 1);
        assert_eq!(*rig.rewards.lock().unwrap(), [false]);
    }
}
