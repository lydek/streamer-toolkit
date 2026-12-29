//! The commands features send through the shared connection, and the conversions between OBS and the port.

use std::{
    future::Future,
    sync::{
        Arc, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use futures_util::future::try_join_all;
use obws::common::{Alignment, BoundsType, MonitorType};
use obws::{
    Client,
    error::Error as ObwsError,
    requests::{
        inputs::Create,
        inputs::InputId,
        inputs::{SetSettings, Volume},
        scene_items::{
            Bounds as ObsBounds, CreateSceneItem, Crop as ObsCrop, Position, Scale,
            SceneItemTransform, SetEnabled, SetIndex, SetLocked, SetTransform,
        },
        scenes::SceneId,
        sources::SourceId,
    },
    responses::StatusCode,
};
use toolkit_core::streaming::{
    Align, Bounds, BrowserSource, Canvas, InputMeter, ItemCrop, ItemGeometry, ItemSize,
    ItemTransform, Monitor, Placement, StreamingError, StreamingStats,
};

use super::ObsControl;

/// How long a command waits for OBS's answer before the connection is given up.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });

/// How long a browser source list serves [`ObsControl::recent_browser_sources`].
const SOURCES_FRESH: Duration = Duration::from_secs(2);

/// A live connection: its client, and what ends it when a command gets no answer.
#[derive(Clone)]
pub struct Connection {
    pub(super) client: Arc<Client>,
    pub(super) stalled: Arc<tokio::sync::Notify>,
}

/// The browser source list last read, with the connection and the write count it was read under. Holding the lock
/// across a read makes callers arriving together share it.
#[derive(Default)]
pub(super) struct SourceCache {
    last: tokio::sync::Mutex<Option<Sources>>,
    /// Bumped after every command that can change the list; a list read before a bump is not reused.
    writes: AtomicU64,
}

struct Sources {
    client: Weak<Client>,
    writes: u64,
    at: tokio::time::Instant,
    list: Vec<BrowserSource>,
}

impl ObsControl {
    /// Forgets the client, e.g. when new settings replace the connection.
    pub fn clear(&self) {
        *self.0.lock().unwrap() = None;
        self.1.lock().unwrap().clear();
        self.sources_changed();
    }

    /// The inputs' latest audio levels; empty while not connected.
    pub fn meters(&self) -> Vec<InputMeter> {
        self.1.lock().unwrap().clone()
    }

    /// The connection commands go through now, for a caller whose commands must all reach the same OBS.
    pub fn connection(&self) -> Result<Connection, StreamingError> {
        self.0
            .lock()
            .unwrap()
            .clone()
            .ok_or(StreamingError::NotConnected)
    }

    /// Whether commands still go through `connection`: not once it ended or new settings replaced it.
    pub fn is_current(&self, connection: &Connection) -> bool {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|c| Arc::ptr_eq(&c.client, &connection.client))
    }

    /// Runs a command on the current connection. A command that gets no answer within [`COMMAND_TIMEOUT`] fails and
    /// ends the connection, so a silent OBS is reconnected to instead of hanging every later request.
    async fn run<T, Fut>(
        &self,
        command: impl FnOnce(Arc<Client>) -> Fut,
    ) -> Result<T, StreamingError>
    where
        Fut: Future<Output = Result<T, StreamingError>>,
    {
        self.run_on(&self.connection()?, command).await
    }

    /// [`Self::run`] on `connection`, also when another one has replaced it: for commands that belong together.
    async fn run_on<T, Fut>(
        &self,
        connection: &Connection,
        command: impl FnOnce(Arc<Client>) -> Fut,
    ) -> Result<T, StreamingError>
    where
        Fut: Future<Output = Result<T, StreamingError>>,
    {
        match tokio::time::timeout(COMMAND_TIMEOUT, command(connection.client.clone())).await {
            Ok(result) => result,
            Err(_) => {
                tracing::warn!(
                    code = "obs.no_answer",
                    "OBS did not answer a command, reconnecting"
                );
                // Taken back at once, so commands sent before the connection task notices fail as not connected.
                let mut slot = self.0.lock().unwrap();
                if slot
                    .as_ref()
                    .is_some_and(|c| Arc::ptr_eq(&c.client, &connection.client))
                {
                    *slot = None;
                    self.1.lock().unwrap().clear();
                }
                drop(slot);
                connection.stalled.notify_one();
                Err(StreamingError::Failed)
            }
        }
    }

    pub async fn switch_scene(&self, scene: &str) -> Result<(), StreamingError> {
        self.run(|client| async move {
            client
                .scenes()
                .set_current_program_scene(SceneId::Name(scene))
                .await
                .map_err(command_error)
        })
        .await
    }

    pub async fn set_item_enabled(
        &self,
        scene: &str,
        item: i64,
        enabled: bool,
    ) -> Result<(), StreamingError> {
        self.run(|client| async move {
            client
                .scene_items()
                .set_enabled(SetEnabled {
                    scene: SceneId::Name(scene),
                    item_id: item,
                    enabled,
                })
                .await
                .map_err(command_error)
        })
        .await
    }

    /// CPU and render counters (`GetStats`), and the stream output's (`GetStreamStatus`).
    pub async fn stats(&self) -> Result<StreamingStats, StreamingError> {
        self.run(|client| async move {
            let general = client.general().stats().await.map_err(command_error)?;
            let stream = client.streaming().status().await.map_err(command_error)?;
            Ok(StreamingStats {
                cpu_percent: general.cpu_usage,
                render_skipped: general.render_skipped_frames,
                render_total: general.render_total_frames,
                streaming: stream.active,
                stream_skipped: stream.skipped_frames,
                stream_total: stream.total_frames,
                stream_bytes: stream.bytes,
            })
        })
        .await
    }

    pub async fn set_item_locked(
        &self,
        scene: &str,
        item: i64,
        locked: bool,
    ) -> Result<(), StreamingError> {
        self.run(|client| async move {
            client
                .scene_items()
                .set_locked(SetLocked {
                    scene: SceneId::Name(scene),
                    item_id: item,
                    locked,
                })
                .await
                .map_err(command_error)
        })
        .await
    }

    /// Every browser source (`GetInputList` by kind) and its `url` setting (`GetInputSettings`), read from OBS now.
    /// For a command about to change the list.
    pub async fn browser_sources(&self) -> Result<Vec<BrowserSource>, StreamingError> {
        self.run(|client| async move {
            let mut last = self.2.last.lock().await;
            self.read_sources(&client, &mut last).await
        })
        .await
    }

    /// Like [`Self::browser_sources`], but the list read through this connection in the last 2 seconds is reused,
    /// unless a command or an OBS input event since may have changed it.
    pub async fn recent_browser_sources(&self) -> Result<Vec<BrowserSource>, StreamingError> {
        self.run(|client| async move {
            let mut last = self.2.last.lock().await;
            if let Some(s) = last.as_ref().filter(|s| {
                Weak::ptr_eq(&s.client, &Arc::downgrade(&client))
                    && s.writes == self.2.writes.load(Ordering::SeqCst)
                    && s.at.elapsed() < SOURCES_FRESH
            }) {
                return Ok(s.list.clone());
            }
            self.read_sources(&client, &mut last).await
        })
        .await
    }

    async fn read_sources(
        &self,
        client: &Arc<Client>,
        last: &mut Option<Sources>,
    ) -> Result<Vec<BrowserSource>, StreamingError> {
        let writes = self.2.writes.load(Ordering::SeqCst);
        let at = tokio::time::Instant::now();
        let inputs = client
            .inputs()
            .list(Some(BROWSER_SOURCE))
            .await
            .map_err(command_error)?;
        let list = try_join_all(inputs.into_iter().map(|input| async move {
            let settings = client
                .inputs()
                .settings::<serde_json::Value>(InputId::Name(&input.id.name))
                .await
                .map_err(command_error)?;
            // A source set to a local file keeps the address it had, but does not open it.
            let url = match settings.settings["is_local_file"].as_bool() {
                Some(true) => String::new(),
                _ => (settings.settings["url"].as_str())
                    .unwrap_or_default()
                    .to_owned(),
            };
            Ok::<_, StreamingError>(BrowserSource {
                name: input.id.name,
                url,
            })
        }))
        .await?;
        *last = Some(Sources {
            client: Arc::downgrade(client),
            writes,
            at,
            list: list.clone(),
        });
        Ok(list)
    }

    /// After a command or an OBS event that can add, remove, rename or re-point a browser source.
    pub(super) fn sources_changed(&self) {
        self.2.writes.fetch_add(1, Ordering::SeqCst);
    }
}

impl ObsControl {
    /// `CreateInput` of kind `browser_source` with its `url`, `width` and `height`, as an item of `scene`, in the OBS
    /// of `connection` only.
    pub async fn create_browser_source(
        &self,
        connection: &Connection,
        scene: &str,
        name: &str,
        url: &str,
        (width, height): (u32, u32),
    ) -> Result<(), StreamingError> {
        self.run_on(connection, |client| async move {
            let created = client
                .inputs()
                .create(Create {
                    scene: SceneId::Name(scene),
                    input: name,
                    kind: BROWSER_SOURCE,
                    settings: Some(
                        serde_json::json!({"url": url, "width": width, "height": height}),
                    ),
                    enabled: Some(true),
                })
                .await;
            self.sources_changed();
            created.map(drop).map_err(command_error)
        })
        .await
    }

    /// `CreateSceneItem`: the existing source `source` as a new item of `scene`, in the OBS of `connection` only.
    pub async fn add_source(
        &self,
        connection: &Connection,
        scene: &str,
        source: &str,
    ) -> Result<(), StreamingError> {
        self.run_on(connection, |client| async move {
            client
                .scene_items()
                .create(CreateSceneItem {
                    scene: SceneId::Name(scene),
                    source: SourceId::Name(source),
                    enabled: Some(true),
                })
                .await
                .map(drop)
                .map_err(command_error)
        })
        .await
    }

    /// `SetSceneItemIndex`. OBS counts from the bottom item, so the front-to-back position is turned around
    /// against the scene's item count.
    pub async fn set_item_position(
        &self,
        scene: &str,
        item: i64,
        position: u32,
    ) -> Result<(), StreamingError> {
        self.run(|client| async move {
            let count = items_of(&client, scene).await?.len();
            let index = u32::try_from(count)
                .ok()
                .and_then(|count| count.checked_sub(position + 1))
                .ok_or(StreamingError::NotFound)?;
            client
                .scene_items()
                .set_index(SetIndex {
                    scene: SceneId::Name(scene),
                    item_id: item,
                    index,
                })
                .await
                .map_err(command_error)
        })
        .await
    }

    /// `GetVideoSettings` for the canvas, then `GetSceneItemList` and each item's `GetSceneItemTransform`.
    pub async fn placements(
        &self,
        scene: &str,
    ) -> Result<(Canvas, Vec<(i64, Placement, ItemSize)>), StreamingError> {
        self.run(|client| async move {
            let video = client
                .config()
                .video_settings()
                .await
                .map_err(command_error)?;
            let items = items_of(&client, scene).await?;
            let mut placements = Vec::with_capacity(items.len());
            for item in items {
                let t = client
                    .scene_items()
                    .transform(SceneId::Name(scene), item.id)
                    .await
                    .map_err(command_error)?;
                placements.push((
                    item.id,
                    Placement {
                        x: t.position_x,
                        y: t.position_y,
                        align: align_of(t.alignment),
                    },
                    shown_size(&t),
                ));
            }
            let canvas = Canvas {
                width: video.base_width,
                height: video.base_height,
            };
            Ok((canvas, placements))
        })
        .await
    }

    /// `GetSceneItemTransform`: rotation, flips (negative scales), crop and bounding box type.
    pub async fn item_transform(
        &self,
        scene: &str,
        item: i64,
    ) -> Result<ItemTransform, StreamingError> {
        self.run(|client| async move {
            let t = client
                .scene_items()
                .transform(SceneId::Name(scene), item)
                .await
                .map_err(command_error)?;
            Ok(ItemTransform {
                rotation: t.rotation,
                flip_h: t.scale_x < 0.0,
                flip_v: t.scale_y < 0.0,
                crop: ItemCrop {
                    top: t.crop_top,
                    right: t.crop_right,
                    bottom: t.crop_bottom,
                    left: t.crop_left,
                },
                bounds: bounds_of(t.bounds_type),
            })
        })
        .await
    }

    /// One `SetSceneItemTransform` with only the parts `change` gives, after `GetSceneItemTransform` when a size or a
    /// turn needs it. A size sets the bounding box when one is on, else the scale of the source's size less the crop
    /// (flips kept). A flip turns a scale's sign; a bounding box turned on starts at the item's size, so nothing jumps.
    pub async fn set_item_geometry(
        &self,
        scene: &str,
        item: i64,
        change: ItemGeometry,
    ) -> Result<(), StreamingError> {
        self.run(|client| async move {
            let mut transform = SceneItemTransform::default();
            if let Some(placement) = change.placement {
                transform.position = Some(Position {
                    x: Some(placement.x),
                    y: Some(placement.y),
                });
                transform.alignment = Some(alignment_of(placement.align));
            }
            if change.size.is_some() || change.transform.is_some() {
                let mut t = client
                    .scene_items()
                    .transform(SceneId::Name(scene), item)
                    .await
                    .map_err(command_error)?;
                let turn = change.transform.unwrap_or_default();
                // The size is of the item as this change leaves it, so its crop and bounding box come first.
                if let Some(c) = turn.crop {
                    t.crop_top = c.top;
                    t.crop_right = c.right;
                    t.crop_bottom = c.bottom;
                    t.crop_left = c.left;
                }
                let shown = shown_size(&t);
                if let Some(b) = turn.bounds {
                    t.bounds_type = bounds_type_of(b);
                }
                let boxed = t.bounds_type != BoundsType::None;
                if let Some(size) = change.size.filter(|_| !boxed) {
                    let shown_w = t.source_width - (t.crop_left + t.crop_right) as f32;
                    let shown_h = t.source_height - (t.crop_top + t.crop_bottom) as f32;
                    if shown_w <= 0.0 || shown_h <= 0.0 {
                        return Err(StreamingError::NotFound);
                    }
                    // A flip is a negative scale: the new scale keeps each side's sign.
                    t.scale_x = size.width / shown_w * t.scale_x.signum();
                    t.scale_y = size.height / shown_h * t.scale_y.signum();
                    transform.scale = Some(Scale {
                        x: Some(t.scale_x),
                        y: Some(t.scale_y),
                    });
                }
                let flip = |want: Option<bool>, scale: f32| {
                    want.map(|f| if f { -scale.abs() } else { scale.abs() })
                };
                let (x, y) = (flip(turn.flip_h, t.scale_x), flip(turn.flip_v, t.scale_y));
                if x.is_some() || y.is_some() {
                    let sized = transform.scale.take();
                    transform.scale = Some(Scale {
                        x: x.or(sized.as_ref().and_then(|s| s.x)),
                        y: y.or(sized.as_ref().and_then(|s| s.y)),
                    });
                }
                if turn.bounds.is_some() || (boxed && change.size.is_some()) {
                    let size = change.size.unwrap_or(shown);
                    // Nothing of it to see now: a box of that size would keep it a dot once there is.
                    if boxed && (size.width <= 0.0 || size.height <= 0.0) {
                        return Err(StreamingError::NotFound);
                    }
                    transform.bounds = Some(ObsBounds {
                        r#type: turn.bounds.map(bounds_type_of),
                        width: boxed.then_some(size.width.max(1.0)),
                        height: boxed.then_some(size.height.max(1.0)),
                        ..Default::default()
                    });
                }
                transform.rotation = turn.rotation;
                transform.crop = turn.crop.map(|c| ObsCrop {
                    top: Some(c.top),
                    right: Some(c.right),
                    bottom: Some(c.bottom),
                    left: Some(c.left),
                });
            }
            client
                .scene_items()
                .set_transform(SetTransform {
                    scene: SceneId::Name(scene),
                    item_id: item,
                    transform,
                })
                .await
                .map_err(command_error)
        })
        .await
    }

    /// `GetInputSettings` over its kind's `GetInputDefaultSettings`: the input's kind and settings object, fields
    /// never changed included (OBS leaves them out of the settings).
    pub async fn input_settings(
        &self,
        input: &str,
    ) -> Result<(String, serde_json::Map<String, serde_json::Value>), StreamingError> {
        self.run(|client| async move {
            let got = client
                .inputs()
                .settings::<serde_json::Map<String, serde_json::Value>>(InputId::Name(input))
                .await
                .map_err(command_error)?;
            let mut settings = client
                .inputs()
                .default_settings::<serde_json::Map<String, serde_json::Value>>(&got.kind)
                .await
                .map_err(command_error)?;
            settings.extend(got.settings);
            Ok((got.kind, settings))
        })
        .await
    }

    /// `SetInputSettings` with `overlay`, so fields not given keep their values.
    pub async fn set_input_settings(
        &self,
        input: &str,
        settings: serde_json::Map<String, serde_json::Value>,
    ) -> Result<(), StreamingError> {
        self.run(|client| async move {
            let set = client
                .inputs()
                .set_settings(SetSettings {
                    input: InputId::Name(input),
                    settings: &settings,
                    overlay: Some(true),
                })
                .await;
            self.sources_changed();
            set.map_err(command_error)
        })
        .await
    }

    /// `PressInputPropertiesButton`.
    pub async fn press_input_button(
        &self,
        input: &str,
        property: &str,
    ) -> Result<(), StreamingError> {
        self.press_input_button_on(&self.connection()?, input, property)
            .await
    }

    /// [`Self::press_input_button`] in the OBS of `connection` only.
    pub async fn press_input_button_on(
        &self,
        connection: &Connection,
        input: &str,
        property: &str,
    ) -> Result<(), StreamingError> {
        self.run_on(connection, |client| async move {
            client
                .inputs()
                .press_properties_button(InputId::Name(input), property)
                .await
                .map_err(command_error)
        })
        .await
    }

    /// `GetInputPropertiesListPropertyItems`, the enabled items only.
    pub async fn input_list_items(
        &self,
        input: &str,
        property: &str,
    ) -> Result<Vec<(String, serde_json::Value)>, StreamingError> {
        self.run(|client| async move {
            let items = client
                .inputs()
                .properties_list_property_items(InputId::Name(input), property)
                .await
                .map_err(command_error)?;
            Ok(items
                .into_iter()
                .filter(|i| i.enabled)
                .map(|i| (i.name, i.value))
                .collect())
        })
        .await
    }

    /// `SetInputVolume` in dB.
    pub async fn set_input_volume(&self, input: &str, db: f32) -> Result<(), StreamingError> {
        self.run(|client| async move {
            client
                .inputs()
                .set_volume(InputId::Name(input), Volume::Db(db))
                .await
                .map_err(command_error)
        })
        .await
    }

    /// `SetInputMute`.
    pub async fn set_input_mute(&self, input: &str, muted: bool) -> Result<(), StreamingError> {
        self.run(|client| async move {
            client
                .inputs()
                .set_muted(InputId::Name(input), muted)
                .await
                .map_err(command_error)
        })
        .await
    }

    /// `SetInputAudioMonitorType`.
    pub async fn set_input_monitor(
        &self,
        input: &str,
        monitor: Monitor,
    ) -> Result<(), StreamingError> {
        self.run(|client| async move {
            let kind = match monitor {
                Monitor::Off => MonitorType::None,
                Monitor::MonitorOnly => MonitorType::MonitorOnly,
                Monitor::MonitorAndOutput => MonitorType::MonitorAndOutput,
            };
            client
                .inputs()
                .set_audio_monitor_type(InputId::Name(input), kind)
                .await
                .map_err(command_error)
        })
        .await
    }

    /// `SetStudioModeEnabled`.
    pub async fn set_studio_mode(&self, enabled: bool) -> Result<(), StreamingError> {
        self.run(|client| async move {
            client
                .ui()
                .set_studio_mode_enabled(enabled)
                .await
                .map_err(command_error)
        })
        .await
    }

    /// `SetCurrentPreviewScene`.
    pub async fn set_preview(&self, scene: &str) -> Result<(), StreamingError> {
        self.run(|client| async move {
            client
                .scenes()
                .set_current_preview_scene(SceneId::Name(scene))
                .await
                .map_err(command_error)
        })
        .await
    }

    /// `SetCurrentSceneTransition` when one is given, then `TriggerStudioModeTransition`.
    pub async fn transition(&self, transition: Option<&str>) -> Result<(), StreamingError> {
        self.run(|client| async move {
            if let Some(name) = transition {
                client
                    .transitions()
                    .set_current(name)
                    .await
                    .map_err(command_error)?;
            }
            client.transitions().trigger().await.map_err(command_error)
        })
        .await
    }

    /// Puts the existing source `source` where item `item` of `scene` is, and removes that item: same place among the
    /// scene's items, same transform, shown and locked as it was. All of it on `connection`, since the item numbers
    /// mean nothing in another OBS.
    ///
    /// `CreateSceneItem` hidden, then `SetSceneItemTransform`, `SetSceneItemIndex` and `SetSceneItemLocked` as item
    /// `item` has them, shown when it is, and `RemoveSceneItem` for `item` last. When the new item cannot be put in
    /// place it is taken back, and `item` stays.
    /// shortcut: the blending mode and the show and hide transitions of `item` are not carried over; copy them too if
    /// overlays are ever given their own.
    pub async fn replace_item(
        &self,
        connection: &Connection,
        scene: &str,
        item: i64,
        source: &str,
    ) -> Result<(), StreamingError> {
        let new = self
            .run_on(connection, |client| async move {
                client
                    .scene_items()
                    .create(CreateSceneItem {
                        scene: SceneId::Name(scene),
                        source: SourceId::Name(source),
                        enabled: Some(false),
                    })
                    .await
                    .map_err(command_error)
            })
            .await?;
        let placed = self
            .run_on(connection, |client| async move {
                place_like(&client, scene, item, new).await
            })
            .await;
        if let Err(e) = placed {
            let _ = self.remove_item(connection, scene, new).await;
            return Err(e);
        }
        self.remove_item(connection, scene, item).await
    }

    /// `RemoveSceneItem` (OBS drops the source with its last item), on `connection` as in [`Self::replace_item`].
    pub async fn remove_item(
        &self,
        connection: &Connection,
        scene: &str,
        item: i64,
    ) -> Result<(), StreamingError> {
        self.run_on(connection, |client| async move {
            let removed = client
                .scene_items()
                .remove(SceneId::Name(scene), item)
                .await;
            self.sources_changed();
            removed.map_err(command_error)
        })
        .await
    }
}

/// The loudest channel's peak, in dB (OBS sends multipliers); -100 for silence.
pub(super) fn meter_of(m: &obws::events::InputVolumeMeter) -> InputMeter {
    let peak = m.levels.iter().map(|c| c[1]).fold(0.0_f32, f32::max);
    InputMeter {
        name: m.name.clone(),
        peak_db: if peak > 0.0 {
            (20.0 * peak.log10()).max(-100.0)
        } else {
            -100.0
        },
    }
}

pub(super) fn monitor_of(m: MonitorType) -> Monitor {
    match m {
        MonitorType::MonitorOnly => Monitor::MonitorOnly,
        MonitorType::MonitorAndOutput => Monitor::MonitorAndOutput,
        _ => Monitor::Off,
    }
}

/// The item's size on the canvas: its bounding box when one is on, else the source's size less the crop, scaled
/// (OBS's own `width`/`height` leave the crop in and carry a flip's sign).
pub(super) fn shown_size(t: &obws::responses::scene_items::SceneItemTransform) -> ItemSize {
    if t.bounds_type != BoundsType::None {
        return ItemSize {
            width: t.bounds_width,
            height: t.bounds_height,
        };
    }
    ItemSize {
        width: ((t.source_width - (t.crop_left + t.crop_right) as f32) * t.scale_x.abs()).max(0.0),
        height: ((t.source_height - (t.crop_top + t.crop_bottom) as f32) * t.scale_y.abs())
            .max(0.0),
    }
}

fn bounds_of(b: BoundsType) -> Bounds {
    match b {
        BoundsType::None => Bounds::None,
        BoundsType::Stretch => Bounds::Stretch,
        BoundsType::ScaleInner => Bounds::ScaleInner,
        BoundsType::ScaleOuter => Bounds::ScaleOuter,
        BoundsType::ScaleToWidth => Bounds::ScaleToWidth,
        BoundsType::ScaleToHeight => Bounds::ScaleToHeight,
        BoundsType::MaxOnly => Bounds::MaxOnly,
        _ => Bounds::None,
    }
}

fn bounds_type_of(b: Bounds) -> BoundsType {
    match b {
        Bounds::None => BoundsType::None,
        Bounds::Stretch => BoundsType::Stretch,
        Bounds::ScaleInner => BoundsType::ScaleInner,
        Bounds::ScaleOuter => BoundsType::ScaleOuter,
        Bounds::ScaleToWidth => BoundsType::ScaleToWidth,
        Bounds::ScaleToHeight => BoundsType::ScaleToHeight,
        Bounds::MaxOnly => BoundsType::MaxOnly,
    }
}

/// OBS's alignment flags as the port's nine points; a combination OBS does not use reads as the nearest one.
pub(super) fn align_of(a: Alignment) -> Align {
    let (left, right) = (a.contains(Alignment::LEFT), a.contains(Alignment::RIGHT));
    let (top, bottom) = (a.contains(Alignment::TOP), a.contains(Alignment::BOTTOM));
    match (top, bottom, left, right) {
        (true, false, true, false) => Align::TopLeft,
        (true, false, false, true) => Align::TopRight,
        (true, false, ..) => Align::Top,
        (false, true, true, false) => Align::BottomLeft,
        (false, true, false, true) => Align::BottomRight,
        (false, true, ..) => Align::Bottom,
        (_, _, true, false) => Align::Left,
        (_, _, false, true) => Align::Right,
        _ => Align::Center,
    }
}

pub(super) fn alignment_of(a: Align) -> Alignment {
    match a {
        Align::TopLeft => Alignment::TOP | Alignment::LEFT,
        Align::Top => Alignment::TOP,
        Align::TopRight => Alignment::TOP | Alignment::RIGHT,
        Align::Left => Alignment::LEFT,
        Align::Center => Alignment::CENTER,
        Align::Right => Alignment::RIGHT,
        Align::BottomLeft => Alignment::BOTTOM | Alignment::LEFT,
        Align::Bottom => Alignment::BOTTOM,
        Align::BottomRight => Alignment::BOTTOM | Alignment::RIGHT,
    }
}

/// OBS's input kind for a browser source.
const BROWSER_SOURCE: &str = "browser_source";

fn command_error(error: ObwsError) -> StreamingError {
    match error {
        ObwsError::Api {
            code: StatusCode::ResourceNotFound,
            ..
        } => StreamingError::NotFound,
        error => {
            tracing::warn!(%error, "OBS command failed");
            StreamingError::Failed
        }
    }
}

/// Gives item `to` of `scene` everything item `from` has: transform, place, lock, and whether it is shown (last, so it
/// never shows in the wrong place).
async fn place_like(
    client: &Client,
    scene: &str,
    from: i64,
    to: i64,
) -> Result<(), StreamingError> {
    let id = || SceneId::Name(scene);
    let items = client.scene_items();
    let t = items.transform(id(), from).await.map_err(command_error)?;
    let boxed = t.bounds_type != BoundsType::None;
    let transform = SceneItemTransform {
        position: Some(Position {
            x: Some(t.position_x),
            y: Some(t.position_y),
        }),
        rotation: Some(t.rotation),
        scale: Some(Scale {
            x: Some(t.scale_x),
            y: Some(t.scale_y),
        }),
        alignment: Some(t.alignment),
        // OBS refuses a box side under 1, which is what an item without a box reports.
        bounds: Some(ObsBounds {
            r#type: Some(t.bounds_type),
            alignment: boxed.then_some(t.bounds_alignment),
            width: boxed.then_some(t.bounds_width),
            height: boxed.then_some(t.bounds_height),
        }),
        crop: Some(ObsCrop {
            left: Some(t.crop_left),
            right: Some(t.crop_right),
            top: Some(t.crop_top),
            bottom: Some(t.crop_bottom),
        }),
    };
    items
        .set_transform(SetTransform {
            scene: id(),
            item_id: to,
            transform,
        })
        .await
        .map_err(command_error)?;
    let index = items_of(client, scene)
        .await?
        .iter()
        .find(|i| i.id == from)
        .map(|i| i.index)
        .ok_or(StreamingError::NotFound)?;
    items
        .set_index(SetIndex {
            scene: id(),
            item_id: to,
            index,
        })
        .await
        .map_err(command_error)?;
    let locked = items.locked(id(), from).await.map_err(command_error)?;
    items
        .set_locked(SetLocked {
            scene: id(),
            item_id: to,
            locked,
        })
        .await
        .map_err(command_error)?;
    let enabled = items.enabled(id(), from).await.map_err(command_error)?;
    items
        .set_enabled(SetEnabled {
            scene: id(),
            item_id: to,
            enabled,
        })
        .await
        .map_err(command_error)
}

/// The items of `scene`, or of the group named `scene`: `SceneItemList` takes scenes only, its group request groups.
async fn items_of(
    client: &Client,
    scene: &str,
) -> Result<Vec<obws::responses::scene_items::SceneItem>, StreamingError> {
    match client.scene_items().list(SceneId::Name(scene)).await {
        Ok(items) => Ok(items),
        Err(e) => match client.scene_items().list_group(SceneId::Name(scene)).await {
            Ok(items) => Ok(items),
            Err(_) => Err(command_error(e)),
        },
    }
}
