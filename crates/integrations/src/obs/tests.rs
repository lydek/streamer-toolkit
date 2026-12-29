use super::{commands::*, follow::*, state::*, *};
use crate::secrets::memory::MemoryStore;
use axum::{
    Router,
    extract::{State, WebSocketUpgrade, ws},
    response::Response,
    routing::any,
};
use obws::error::Error as ObwsError;
use serde_json::{Value, json};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;
use tokio::sync::watch;
use toolkit_core::streaming::{
    Align, Bounds, Input, ItemGeometry, ItemSize, Monitor, Placement, Scene, SceneItem,
    StreamingError, StreamingState, TransformChange,
};

/// A minimal obs-websocket 5 server: handshake, `GetVersion`, the requests the state is read with (one scene
/// "Live" with a camera under a nested scene, one microphone), the commands (recorded; scene "Missing" answers
/// not found), events on demand, and closing on demand like OBS exiting.
#[derive(Clone, Default)]
struct FakeObs {
    require_auth: bool,
    /// Reads `Identify` and never answers, like a stuck OBS or another WebSocket service.
    stall: bool,
    identify: Arc<Mutex<Vec<Value>>>,
    /// When each `Identify` arrived.
    identified_at: Arc<Mutex<Vec<tokio::time::Instant>>>,
    exit: Arc<Notify>,
    /// Events waiting to be sent: `(eventType, eventData)`.
    pending: Arc<Mutex<Vec<(&'static str, Value)>>>,
    push: Arc<Notify>,
    scene_lists: Arc<Mutex<u32>>,
    /// Browser source lists answered (`GetInputList` of kind `browser_source`).
    source_lists: Arc<Mutex<u32>>,
    /// Sends a flood of volume meters right after answering the first scene list, in the middle of the read.
    flood: bool,
    /// Answers the scene list with an error, so reading the state always fails.
    fail_read: bool,
    /// The request answered "not found", as when what it asks about was removed since it was listed.
    gone: Arc<Mutex<&'static str>>,
    /// Reads requests and never answers them, like an OBS that hangs after connecting.
    mute: Arc<std::sync::atomic::AtomicBool>,
    /// Answers every item as hidden.
    hidden: Arc<Mutex<bool>>,
    /// Answers the browser source as set to a local file.
    local_file: Arc<Mutex<bool>>,
    /// Fields that replace the scene item transform's defaults (a flip, crop or bounding box).
    transform: Arc<Mutex<Value>>,
    /// `Set…` requests as `(requestType, requestData)`.
    commands: Arc<Mutex<Vec<(String, Value)>>>,
}

const LIVE: &str = "00000000-0000-0000-0000-000000000001";
const MIC: &str = "00000000-0000-0000-0000-000000000002";
/// An image: OBS answers its mute state with an error, as for every input without audio.
const LOGO: &str = "00000000-0000-0000-0000-000000000003";
const CHAT: &str = "00000000-0000-0000-0000-000000000004";

impl FakeObs {
    fn event(&self, kind: &'static str, data: Value) {
        self.pending.lock().unwrap().push((kind, data));
        self.push.notify_one();
    }

    fn answer(&self, request_type: &str, data: &Value) -> Value {
        match request_type {
            "GetInputList" if data["inputKind"] == "browser_source" => {
                *self.source_lists.lock().unwrap() += 1;
                json!({"inputs": [{
                "inputName": "Chat", "inputUuid": CHAT, "inputKind": "browser_source",
                "unversionedInputKind": "browser_source"}]})
            }
            "GetInputVolume" => json!({"inputVolumeMul": 0.5, "inputVolumeDb": -6.0}),
            "GetInputAudioMonitorType" => {
                json!({"monitorType": "OBS_MONITORING_TYPE_MONITOR_ONLY"})
            }
            "GetInputPropertiesListPropertyItems" => json!({"propertyItems": [
                {"itemName": "Cam", "itemEnabled": true, "itemValue": "cam1"},
                {"itemName": "Busy", "itemEnabled": false, "itemValue": "cam2"}]}),
            "GetInputDefaultSettings" => {
                json!({"defaultInputSettings": {"width": 800, "height": 600}})
            }
            "GetInputSettings" => json!({"inputKind": "browser_source",
                "inputSettings": {"url": "http://127.0.0.1:47810/overlay/chat/", "width": 800,
                    "is_local_file": *self.local_file.lock().unwrap()}}),
            "GetSceneList" => {
                *self.scene_lists.lock().unwrap() += 1;
                if self.flood && *self.scene_lists.lock().unwrap() == 1 {
                    for _ in 0..600 {
                        self.event(
                            "InputVolumeMeters",
                            json!({"inputs": [{"inputName": "Mic", "inputLevelsMul": [[0.5, 1.0, 1.0]]}]}),
                        );
                    }
                }
                json!({"currentProgramSceneName": "Live", "currentProgramSceneUuid": LIVE,
                       "currentPreviewSceneName": null, "currentPreviewSceneUuid": null,
                       "scenes": [{"sceneName": "Live", "sceneUuid": LIVE, "sceneIndex": 0}]})
            }
            // Index 0 is the bottom item, as OBS lists it.
            // Read by UUID (the state), the scene also has a group on top; commands by name see two items.
            "GetSceneItemList" if data.get("sceneUuid").is_some() => json!({"sceneItems": [{
                "sceneItemId": 1, "sceneItemIndex": 0, "sourceName": "Camera",
                "sourceType": "OBS_SOURCE_TYPE_INPUT", "inputKind": "dshow_input", "isGroup": null}, {
                "sceneItemId": 2, "sceneItemIndex": 1, "sourceName": "Frame",
                "sourceType": "OBS_SOURCE_TYPE_SCENE", "inputKind": null, "isGroup": false}, {
                "sceneItemId": 3, "sceneItemIndex": 2, "sourceName": "Cam set",
                "sourceType": "OBS_SOURCE_TYPE_SCENE", "inputKind": null, "isGroup": true}]}),
            "GetSceneItemList" => json!({"sceneItems": [{
                "sceneItemId": 1, "sceneItemIndex": 0, "sourceName": "Camera",
                "sourceType": "OBS_SOURCE_TYPE_INPUT", "inputKind": "dshow_input", "isGroup": null}, {
                "sceneItemId": 2, "sceneItemIndex": 1, "sourceName": "Frame",
                "sourceType": "OBS_SOURCE_TYPE_SCENE", "inputKind": null, "isGroup": false}]}),
            // The group's items: the same item ID as the scene's camera, unique only within the group.
            "GetGroupSceneItemList" => json!({"sceneItems": [{
                "sceneItemId": 1, "sceneItemIndex": 0, "sourceName": "Webcam",
                "sourceType": "OBS_SOURCE_TYPE_INPUT", "inputKind": "dshow_input", "isGroup": null}]}),
            "GetSpecialInputs" => json!({"desktop1": null, "desktop2": null, "mic1": "Mic",
                "mic2": null, "mic3": null, "mic4": null}),
            "GetSceneItemEnabled" => {
                json!({"sceneItemEnabled": !*self.hidden.lock().unwrap()})
            }
            "GetSceneItemLocked" => json!({"sceneItemLocked": false}),
            t if t.starts_with("Set") || t.starts_with("Remove") || t.starts_with("Trigger") => {
                Value::Null
            }
            "CreateInput" => json!({"inputUuid": CHAT, "sceneItemId": 9}),
            "CreateSceneItem" => json!({"sceneItemId": 10}),
            "GetStudioModeEnabled" => json!({"studioModeEnabled": false}),
            "GetSceneTransitionList" => json!({"currentSceneTransitionName": "Fade",
                "currentSceneTransitionUuid": "00000000-0000-0000-0000-000000000010",
                "currentSceneTransitionKind": "fade_transition", "transitions": [
                {"transitionName": "Cut", "transitionUuid": "00000000-0000-0000-0000-000000000011",
                 "transitionKind": "cut_transition", "transitionFixed": true, "transitionConfigurable": false},
                {"transitionName": "Fade", "transitionUuid": "00000000-0000-0000-0000-000000000010",
                 "transitionKind": "fade_transition", "transitionFixed": false, "transitionConfigurable": true}]}),
            "GetVideoSettings" => {
                json!({"fpsNumerator": 60, "fpsDenominator": 1, "baseWidth": 1920,
                "baseHeight": 1080, "outputWidth": 1280, "outputHeight": 720})
            }
            // Alignment 5: top left.
            "GetSceneItemTransform" => {
                let mut t = json!({"sourceWidth": 400.0,
                "sourceHeight": 600.0, "positionX": 40.0, "positionY": 30.0, "rotation": 0.0,
                "scaleX": 1.0, "scaleY": 1.0, "width": 400.0, "height": 600.0, "alignment": 5,
                "boundsType": "OBS_BOUNDS_NONE", "boundsAlignment": 0, "boundsWidth": 0.0,
                "boundsHeight": 0.0, "cropLeft": 0, "cropRight": 0, "cropTop": 0, "cropBottom": 0});
                if let Some(extra) = self.transform.lock().unwrap().as_object() {
                    t.as_object_mut().unwrap().extend(extra.clone());
                }
                json!({ "sceneItemTransform": t })
            }
            "GetInputList" => json!({"inputs": [{"inputName": "Mic", "inputUuid": MIC,
                "inputKind": "wasapi_input_capture", "unversionedInputKind": "wasapi_input_capture"}, {
                "inputName": "Logo", "inputUuid": LOGO,
                "inputKind": "image_source", "unversionedInputKind": "image_source"}]}),
            "GetInputMute" => json!({"inputMuted": false}),
            "GetStreamStatus" => json!({"outputActive": false, "outputReconnecting": false,
                "outputTimecode": "00:00:00.000", "outputDuration": 0, "outputCongestion": 0.0,
                "outputBytes": 0, "outputSkippedFrames": 0, "outputTotalFrames": 0}),
            "GetRecordStatus" => json!({"outputActive": true, "outputPaused": false,
                "outputTimecode": "00:00:00.000", "outputDuration": 0, "outputBytes": 0}),
            _ => json!({
                "obsStudioVersion": "31.0.0", "obsWebSocketVersion": "5.5.0", "rpcVersion": 1,
                "availableRequests": [], "supportedImageFormats": [],
                "platform": "windows", "platformDescription": "test"}),
        }
    }
}

async fn send(socket: &mut ws::WebSocket, value: Value) {
    let _ = socket
        .send(ws::Message::Text(value.to_string().into()))
        .await;
}

async fn close(socket: &mut ws::WebSocket, code: u16) {
    let frame = ws::CloseFrame {
        code,
        reason: "".into(),
    };
    let _ = socket.send(ws::Message::Close(Some(frame))).await;
}

async fn obs_ws(ws: WebSocketUpgrade, State(fake): State<FakeObs>) -> Response {
    ws.on_upgrade(move |mut socket| async move {
        let auth = fake
            .require_auth
            .then(|| json!({"challenge": "c", "salt": "s"}));
        send(
            &mut socket,
            json!({"op": 0, "d": {"obsWebSocketVersion": "5.5.0", "rpcVersion": 1, "authentication": auth}}),
        )
        .await;
        let Some(Ok(ws::Message::Text(identify))) = socket.recv().await else {
            return;
        };
        fake.identify
            .lock()
            .unwrap()
            .push(serde_json::from_str(identify.as_str()).unwrap());
        fake.identified_at
            .lock()
            .unwrap()
            .push(tokio::time::Instant::now());
        if fake.require_auth {
            return close(&mut socket, AUTHENTICATION_FAILED).await;
        }
        if fake.stall {
            while let Some(Ok(_)) = socket.recv().await {}
            return;
        }
        send(&mut socket, json!({"op": 2, "d": {"negotiatedRpcVersion": 1}})).await;
        loop {
            tokio::select! {
                message = socket.recv() => match message {
                    Some(Ok(ws::Message::Text(text))) => {
                        let request: Value = serde_json::from_str(text.as_str()).unwrap();
                        let request_type = request["d"]["requestType"].as_str().unwrap_or_default();
                        let data = &request["d"]["requestData"];
                        if fake.mute.load(std::sync::atomic::Ordering::SeqCst) {
                            continue;
                        }
                        if request_type.starts_with("Set")
                            || request_type.starts_with("Create")
                            || request_type.starts_with("Remove")
                        {
                            fake.commands.lock().unwrap().push((request_type.into(), data.clone()));
                        }
                        // A group is no scene for the scene's item list: OBS answers with an error.
                        let status = if data["sceneName"] == "Missing"
                            || (request_type == "GetSceneItemList" && data["sceneName"] == "Cam set")
                            || (fake.fail_read && request_type == "GetSceneList")
                            || request_type == *fake.gone.lock().unwrap()
                        {
                            json!({"result": false, "code": 600})
                        } else if request_type == "GetInputMute" && data["inputUuid"] == LOGO {
                            // InvalidResourceState: the input does not support audio.
                            json!({"result": false, "code": 604, "comment": "The specified input does not support audio."})
                        } else {
                            json!({"result": true, "code": 100})
                        };
                        send(&mut socket, json!({"op": 7, "d": {
                            "requestType": request_type,
                            "requestId": request["d"]["requestId"],
                            "requestStatus": status,
                            "responseData": fake.answer(request_type, data)}}))
                        .await;
                    }
                    Some(Ok(_)) => {}
                    _ => return,
                },
                _ = fake.push.notified() => {
                    let pending = std::mem::take(&mut *fake.pending.lock().unwrap());
                    for (kind, data) in pending {
                        send(&mut socket, json!({"op": 5, "d": {
                            "eventType": kind, "eventIntent": 1, "eventData": data}})).await;
                    }
                }
                _ = fake.exit.notified() => return close(&mut socket, 1001).await,
            }
        }
    })
}

async fn start(fake: FakeObs) -> u16 {
    let app = Router::new().route("/", any(obs_ws)).with_state(fake);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    port
}

fn run(port: u16, password: Option<&str>) -> watch::Receiver<ObsStatus> {
    run_with_state(port, password).0
}

fn run_with_state(
    port: u16,
    password: Option<&str>,
) -> (
    watch::Receiver<ObsStatus>,
    watch::Receiver<StreamingState>,
    Arc<ObsControl>,
) {
    let secrets = Arc::new(MemoryStore::default());
    *secrets.value.lock().unwrap() = password.map(str::to_owned);
    let (tx, rx) = watch::channel(ObsStatus::CONNECTING);
    let (state_tx, state_rx) = watch::channel(StreamingState::default());
    let control = Arc::new(ObsControl::default());
    tokio::spawn(
        Obs {
            host: "127.0.0.1".into(),
            port,
            secrets,
            status: Arc::new(tx),
            state: Arc::new(state_tx),
            generation: 1,
            current: Arc::new(AtomicU64::new(1)),
            control: control.clone(),
        }
        .run(),
    );
    (rx, state_rx, control)
}

#[tokio::test]
async fn a_replaced_connection_writes_nothing() {
    let fake = FakeObs::default();
    let port = start(fake.clone()).await;
    let (tx, mut rx) = watch::channel(ObsStatus::CONNECTING);
    let (state_tx, state_rx) = watch::channel(StreamingState::default());
    let control = Arc::new(ObsControl::default());
    // Generation 1 when the settings already moved on to 2.
    tokio::spawn(
        Obs {
            host: "127.0.0.1".into(),
            port,
            secrets: Arc::new(MemoryStore::default()),
            status: Arc::new(tx),
            state: Arc::new(state_tx),
            generation: 1,
            current: Arc::new(AtomicU64::new(2)),
            control: control.clone(),
        }
        .run(),
    );
    // It connects (the fake sees it identify) but publishes neither the status nor the state.
    let identified = async {
        while fake.identify.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(5), identified)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(*rx.borrow_and_update(), ObsStatus::CONNECTING);
    assert_eq!(*state_rx.borrow(), StreamingState::default());
    assert_eq!(
        control.switch_scene("Live").await,
        Err(StreamingError::NotConnected),
        "nor does it take commands"
    );
}

async fn state_reaches(
    rx: &mut watch::Receiver<StreamingState>,
    what: &str,
    done: impl Fn(&StreamingState) -> bool,
) {
    let reached = tokio::time::timeout(Duration::from_secs(5), rx.wait_for(|s| done(s)))
        .await
        .is_ok();
    assert!(reached, "{what}: state stayed {:?}", *rx.borrow());
}

#[tokio::test]
async fn a_flood_of_meters_during_the_read_keeps_the_connection() {
    // Sent while the state is being read: more than obws's buffer holds.
    let fake = FakeObs {
        flood: true,
        ..FakeObs::default()
    };
    let (mut status, mut state, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    state_reaches(&mut state, "read on connect", |s| s.scene.is_some()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(state.borrow().scene.is_some(), "the state stays");
    assert_eq!(fake.identify.lock().unwrap().len(), 1, "no reconnect");
    assert_eq!(control.meters().len(), 1);
}

#[tokio::test]
async fn a_burst_of_structural_changes_is_read_once() {
    let fake = FakeObs::default();
    let (mut status, mut state, _) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    state_reaches(&mut state, "read on connect", |s| s.scene.is_some()).await;
    let lists = *fake.scene_lists.lock().unwrap();
    // OBS changed (every item now hidden) and sends one event per item added.
    *fake.hidden.lock().unwrap() = true;
    for id in 0..20 {
        fake.event(
            "SceneItemCreated",
            json!({"sceneName": "Live", "sceneUuid": LIVE, "sourceName": "Logo",
                   "sourceUuid": LOGO, "sceneItemId": 10 + id, "sceneItemIndex": 3}),
        );
    }
    state_reaches(&mut state, "read after the burst", |s| {
        s.scenes[0].items.iter().all(|i| !i.enabled)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let reads = *fake.scene_lists.lock().unwrap() - lists;
    // One, or two when the burst straddles the first read on a slow machine; each event read alone is 20.
    assert!((1..=2).contains(&reads), "{reads} reads for one burst");
}

#[tokio::test]
async fn what_is_removed_during_a_read_is_left_out_and_the_connection_stays() {
    let fake = FakeObs::default();
    let (mut status, mut state, _) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    state_reaches(&mut state, "read on connect", |s| s.scene.is_some()).await;
    let whole = state.borrow().clone();
    let removed = || {
        fake.event(
            "SceneItemRemoved",
            json!({"sceneName": "Live", "sceneUuid": LIVE, "sourceName": "Logo",
                   "sourceUuid": LOGO, "sceneItemId": 10}),
        );
    };
    let no_items: fn(&StreamingState) -> bool = |s| s.scenes[0].items.is_empty();
    let no_inputs: fn(&StreamingState) -> bool = |s| s.inputs.is_empty();
    for (request, left_out) in [
        (
            "GetSceneItemList",
            (|s| s.scenes.is_empty()) as fn(&StreamingState) -> bool,
        ),
        ("GetGroupSceneItemList", |s| s.scenes[0].items.len() == 2),
        ("GetSceneItemEnabled", no_items),
        ("GetSceneItemLocked", no_items),
        ("GetInputMute", no_inputs),
        ("GetInputVolume", no_inputs),
        ("GetInputAudioMonitorType", no_inputs),
    ] {
        *fake.gone.lock().unwrap() = request;
        removed();
        state_reaches(&mut state, request, left_out).await;
        *fake.gone.lock().unwrap() = "";
        removed();
        state_reaches(&mut state, request, |s| *s == whole).await;
    }
    assert_eq!(fake.identify.lock().unwrap().len(), 1, "no reconnect");
    assert_eq!(*status.borrow(), ObsStatus::CONNECTED);
}

#[tokio::test]
async fn state_is_read_on_connect_follows_events_and_resets_on_disconnect() {
    let fake = FakeObs::default();
    let (mut status, mut state, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    state_reaches(&mut state, "read on connect", |s| s.scene.is_some()).await;
    assert_eq!(
        *state.borrow(),
        StreamingState {
            scene: Some("Live".into()),
            scenes: vec![Scene {
                name: "Live".into(),
                // Front to back: the group on top, then the nested scene above the camera.
                items: vec![
                    SceneItem {
                        id: 3,
                        source: "Cam set".into(),
                        enabled: true,
                        locked: false,
                        kind: "group".into(),
                        children: vec![SceneItem {
                            id: 1,
                            source: "Webcam".into(),
                            enabled: true,
                            locked: false,
                            kind: "dshow_input".into(),
                            children: vec![],
                        }],
                    },
                    SceneItem {
                        id: 2,
                        source: "Frame".into(),
                        enabled: true,
                        locked: false,
                        kind: "scene".into(),
                        children: vec![],
                    },
                    SceneItem {
                        id: 1,
                        source: "Camera".into(),
                        enabled: true,
                        locked: false,
                        kind: "dshow_input".into(),
                        children: vec![],
                    },
                ],
            }],
            // The image has no audio, so no mute state; reading it never ends the connection.
            inputs: vec![Input {
                name: "Mic".into(),
                muted: false,
                volume_db: -6.0,
                monitor: Monitor::MonitorOnly,
                global: true,
                scenes: vec![],
            }],
            streaming: false,
            recording: true,
            studio_mode: false,
            preview: None,
            transitions: vec!["Cut".into(), "Fade".into()],
            transition: Some("Fade".into()),
        }
    );
    assert_eq!(*status.borrow(), ObsStatus::CONNECTED);
    fake.event(
        "CurrentSceneTransitionChanged",
        json!({"transitionName": "Cut", "transitionUuid": "00000000-0000-0000-0000-000000000011"}),
    );
    state_reaches(&mut state, "transition picked", |s| {
        s.transition.as_deref() == Some("Cut")
    })
    .await;
    // A transition not listed yet (added in OBS, which sends no event for that): all is read again.
    let lists = *fake.scene_lists.lock().unwrap();
    fake.event(
        "CurrentSceneTransitionChanged",
        json!({"transitionName": "Swipe", "transitionUuid": "00000000-0000-0000-0000-000000000012"}),
    );
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while *fake.scene_lists.lock().unwrap() == lists {
        assert!(tokio::time::Instant::now() < deadline, "not read again");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let scene = |name: &str| json!({"sceneName": name, "sceneUuid": LIVE});
    fake.event("CurrentProgramSceneChanged", scene("BRB"));
    state_reaches(&mut state, "scene switch", |s| {
        s.scene.as_deref() == Some("BRB")
    })
    .await;
    fake.event(
        "SceneItemEnableStateChanged",
        json!({"sceneName": "Live", "sceneUuid": LIVE, "sceneItemId": 1, "sceneItemEnabled": false}),
    );
    state_reaches(&mut state, "item hidden", |s| !s.scenes[0].items[2].enabled).await;
    // An item in a group reports the group as its scene.
    fake.event(
        "SceneItemEnableStateChanged",
        json!({"sceneName": "Cam set", "sceneUuid": LIVE, "sceneItemId": 1, "sceneItemEnabled": false}),
    );
    state_reaches(&mut state, "group item hidden", |s| {
        !s.scenes[0].items[0].children[0].enabled
    })
    .await;
    assert!(
        state.borrow().scenes[0].items[1].enabled,
        "the scene's own items stay as they were"
    );
    fake.event(
        "SceneItemLockStateChanged",
        json!({"sceneName": "Live", "sceneUuid": LIVE, "sceneItemId": 2, "sceneItemLocked": true}),
    );
    state_reaches(&mut state, "item locked", |s| s.scenes[0].items[1].locked).await;
    fake.event(
        "InputMuteStateChanged",
        json!({"inputName": "Mic", "inputUuid": MIC, "inputMuted": true}),
    );
    state_reaches(&mut state, "input muted", |s| s.inputs[0].muted).await;
    // Meters are kept apart from the state; the volume change after them shows they were handled.
    fake.event(
        "InputVolumeMeters",
        json!({"inputs": [{"inputName": "Mic", "inputLevelsMul": [[0.5, 1.0, 1.0]]}]}),
    );
    fake.event(
        "InputVolumeChanged",
        json!({"inputName": "Mic", "inputUuid": MIC, "inputVolumeMul": 0.25, "inputVolumeDb": -12.0}),
    );
    state_reaches(&mut state, "input volume", |s| {
        s.inputs[0].volume_db == -12.0
    })
    .await;
    assert_eq!(
        control.meters(),
        [InputMeter {
            name: "Mic".into(),
            peak_db: 0.0
        }]
    );
    fake.event(
        "InputAudioMonitorTypeChanged",
        json!({"inputName": "Mic", "inputUuid": MIC, "monitorType": "OBS_MONITORING_TYPE_NONE"}),
    );
    state_reaches(&mut state, "input monitor", |s| {
        s.inputs[0].monitor == Monitor::Off
    })
    .await;
    fake.event(
        "StreamStateChanged",
        json!({"outputActive": true, "outputState": "OBS_WEBSOCKET_OUTPUT_STARTED"}),
    );
    state_reaches(&mut state, "streaming", |s| s.streaming).await;

    // A structural change reads everything again (the fake's state is back to its start).
    let lists = *fake.scene_lists.lock().unwrap();
    fake.event(
        "SceneCreated",
        json!({"sceneName": "New", "sceneUuid": LIVE, "isGroup": false}),
    );
    state_reaches(&mut state, "read again", |s| {
        s.scene.as_deref() == Some("Live")
    })
    .await;
    assert_eq!(*fake.scene_lists.lock().unwrap(), lists + 1);

    fake.exit.notify_one();
    state_reaches(&mut state, "reset on disconnect", |s| {
        *s == StreamingState::default()
    })
    .await;
    assert!(
        control.meters().is_empty(),
        "meters end with the connection"
    );
    // Connecting again reads the state again.
    state_reaches(&mut state, "read on reconnect", |s| s.scene.is_some()).await;
}

#[tokio::test]
async fn a_new_size_keeps_flips_leaves_out_the_crop_or_sets_the_bounding_box() {
    let fake = FakeObs::default();
    let (mut status, _, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    let last = || fake.commands.lock().unwrap().last().unwrap().1["sceneItemTransform"].clone();
    // Flipped horizontally, 100 px cropped off each side: 200 px shown at scale 1.
    *fake.transform.lock().unwrap() = json!({"scaleX": -1.0, "cropLeft": 100, "cropRight": 100});
    control
        .set_item_geometry("Live", 1, sized(100.0, 300.0))
        .await
        .unwrap();
    assert_eq!(last()["scaleX"], json!(-0.5));
    assert_eq!(last()["scaleY"], json!(0.5));
    let (_, placements) = control.placements("Live").await.unwrap();
    assert_eq!(
        placements[0].2,
        ItemSize {
            width: 200.0,
            height: 600.0
        }
    );
    // A bounding box sets the size instead of the scale.
    *fake.transform.lock().unwrap() = json!({"boundsType": "OBS_BOUNDS_SCALE_INNER", "boundsWidth": 400.0, "boundsHeight": 600.0});
    control
        .set_item_geometry("Live", 1, sized(200.0, 300.0))
        .await
        .unwrap();
    assert_eq!(last()["boundsWidth"], json!(200.0));
    assert_eq!(last()["boundsHeight"], json!(300.0));
    assert!(last().get("scaleX").is_none());
}

fn sized(width: f32, height: f32) -> ItemGeometry {
    ItemGeometry {
        size: Some(ItemSize { width, height }),
        ..Default::default()
    }
}

#[tokio::test]
async fn a_move_a_size_and_a_turn_go_to_obs_as_one_command_or_not_at_all() {
    let fake = FakeObs::default();
    let (mut status, _, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    let sent = || std::mem::take(&mut *fake.commands.lock().unwrap());
    *fake.transform.lock().unwrap() = json!({"scaleX": 1.0});
    sent();
    // 400 × 600 at scale 1: half the size, then flipped, moved and turned.
    let change = ItemGeometry {
        placement: Some(Placement {
            x: 10.0,
            y: 20.0,
            align: Align::Center,
        }),
        size: Some(ItemSize {
            width: 200.0,
            height: 300.0,
        }),
        transform: Some(TransformChange {
            rotation: Some(45.0),
            flip_h: Some(true),
            ..Default::default()
        }),
    };
    control.set_item_geometry("Live", 1, change).await.unwrap();
    assert_eq!(
        sent(),
        [(
            "SetSceneItemTransform".to_owned(),
            json!({"sceneName": "Live", "sceneItemId": 1, "sceneItemTransform": {
                "positionX": 10.0, "positionY": 20.0, "alignment": 0, "rotation": 45.0,
                "scaleX": -0.5, "scaleY": 0.5}})
        )]
    );
    // Nothing to scale: the move asked with it is not sent either.
    *fake.transform.lock().unwrap() = json!({"sourceWidth": 0.0, "sourceHeight": 0.0});
    assert_eq!(
        control.set_item_geometry("Live", 1, change).await,
        Err(StreamingError::NotFound)
    );
    assert_eq!(sent(), []);
}

#[tokio::test]
async fn a_size_is_of_the_item_as_its_crop_and_bounding_box_change_with_it() {
    let fake = FakeObs::default();
    let (mut status, _, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    let resize = async |now: Value, turn: TransformChange| {
        *fake.transform.lock().unwrap() = now;
        let change = ItemGeometry {
            transform: Some(turn),
            ..sized(200.0, 300.0)
        };
        control.set_item_geometry("Live", 1, change).await.unwrap();
        let (_, sent) = fake.commands.lock().unwrap().pop().unwrap();
        sent["sceneItemTransform"].clone()
    };
    // 400 × 600 with 200 cropped off its sides: 200 of its own pixels are left.
    let crop = toolkit_core::streaming::ItemCrop {
        left: 100,
        right: 100,
        ..Default::default()
    };
    let turn = TransformChange {
        crop: Some(crop),
        ..Default::default()
    };
    let sent = resize(json!({}), turn).await;
    assert_eq!(
        (&sent["scaleX"], &sent["scaleY"]),
        (&json!(1.0), &json!(0.5))
    );

    let boxed = |b: Bounds| TransformChange {
        bounds: Some(b),
        ..Default::default()
    };
    // The box goes, so the size becomes a scale.
    let had = json!({"boundsType": "OBS_BOUNDS_SCALE_INNER", "boundsWidth": 400.0, "boundsHeight": 600.0});
    let sent = resize(had, boxed(Bounds::None)).await;
    assert_eq!(
        sent,
        json!({"boundsType": "OBS_BOUNDS_NONE", "scaleX": 0.5, "scaleY": 0.5})
    );
    // The box comes, so the size is the box's.
    let sent = resize(json!({}), boxed(Bounds::Stretch)).await;
    assert_eq!(
        sent,
        json!({"boundsType": "OBS_BOUNDS_STRETCH", "boundsWidth": 200.0, "boundsHeight": 300.0})
    );
    // The box comes with a crop and no size: it is the size the crop leaves.
    *fake.transform.lock().unwrap() = json!({});
    let change = ItemGeometry {
        transform: Some(TransformChange {
            crop: Some(crop),
            ..boxed(Bounds::Stretch)
        }),
        ..Default::default()
    };
    control.set_item_geometry("Live", 1, change).await.unwrap();
    let (_, sent) = fake.commands.lock().unwrap().pop().unwrap();
    let sent = &sent["sceneItemTransform"];
    assert_eq!(
        (&sent["boundsWidth"], &sent["boundsHeight"]),
        (&json!(200.0), &json!(600.0))
    );
    // Nothing of it to see: no box either.
    *fake.transform.lock().unwrap() = json!({"sourceWidth": 0.0, "sourceHeight": 0.0});
    let change = ItemGeometry {
        transform: Some(boxed(Bounds::Stretch)),
        ..Default::default()
    };
    assert_eq!(
        control.set_item_geometry("Live", 1, change).await,
        Err(StreamingError::NotFound)
    );
}

#[tokio::test]
async fn a_replaced_item_hands_on_its_place_and_goes_last() {
    let fake = FakeObs::default();
    let (mut status, _, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    let sent = || std::mem::take(&mut *fake.commands.lock().unwrap());
    sent();
    *fake.transform.lock().unwrap() = json!({"rotation": 15.0, "scaleX": -0.5, "cropTop": 20});
    let connection = control.connection().unwrap();
    control
        .replace_item(&connection, "Live", 1, "Chat")
        .await
        .unwrap();
    let transform = json!({"positionX": 40.0, "positionY": 30.0, "rotation": 15.0, "scaleX": -0.5, "scaleY": 1.0,
        "alignment": 5, "boundsType": "OBS_BOUNDS_NONE",
        "cropLeft": 0, "cropRight": 0, "cropTop": 20, "cropBottom": 0});
    let on = |item: i64, more: Value| {
        let mut data = json!({"sceneName": "Live", "sceneItemId": item});
        data.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        data
    };
    assert_eq!(
        sent(),
        [
            (
                "CreateSceneItem".to_owned(),
                json!({"sceneName": "Live", "sourceName": "Chat", "sceneItemEnabled": false})
            ),
            (
                "SetSceneItemTransform".to_owned(),
                on(10, json!({ "sceneItemTransform": transform }))
            ),
            (
                "SetSceneItemIndex".to_owned(),
                on(10, json!({"sceneItemIndex": 0}))
            ),
            (
                "SetSceneItemLocked".to_owned(),
                on(10, json!({"sceneItemLocked": false}))
            ),
            (
                "SetSceneItemEnabled".to_owned(),
                on(10, json!({"sceneItemEnabled": true}))
            ),
            ("RemoveSceneItem".to_owned(), on(1, json!({}))),
        ]
    );

    // An item that is gone cannot be copied: the new one is taken back, and nothing else is removed.
    let gone = control.replace_item(&connection, "Live", 99, "Chat").await;
    assert!(gone.is_err());
    let removed: Vec<_> = sent()
        .into_iter()
        .filter(|(kind, _)| kind == "RemoveSceneItem")
        .collect();
    assert_eq!(removed, [("RemoveSceneItem".to_owned(), on(10, json!({})))]);
}

#[tokio::test]
async fn commands_on_a_held_connection_never_reach_the_obs_that_replaced_it() {
    let (first, second) = (FakeObs::default(), FakeObs::default());
    let (mut status, _, control) = run_with_state(start(first.clone()).await, None);
    let (mut other_status, _, other) = run_with_state(start(second.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    reaches(&mut other_status, ObsStatus::CONNECTED).await;
    let held = control.connection().unwrap();
    assert!(control.is_current(&held));
    // New settings: the connection to the second OBS takes the place of the held one.
    let replacement = other.connection().unwrap();
    *control.0.lock().unwrap() = Some(replacement);
    assert!(!control.is_current(&held));
    let sent = |fake: &FakeObs| std::mem::take(&mut *fake.commands.lock().unwrap()).len();
    sent(&first);
    sent(&second);
    control.remove_item(&held, "Live", 1).await.unwrap();
    assert_eq!((sent(&first), sent(&second)), (1, 0));
    let replaced = control.replace_item(&held, "Live", 1, "Chat").await;
    // Every command of it: created, placed, ordered, locked, shown and the old one removed.
    assert_eq!((replaced, sent(&first), sent(&second)), (Ok(()), 6, 0));
    // One that fails is taken back where it was made: created, placed and removed.
    let gone = control.replace_item(&held, "Live", 99, "Chat").await;
    assert!(gone.is_err());
    assert_eq!((sent(&first), sent(&second)), (3, 0));
    // A command that holds no connection goes to the new one.
    control.switch_scene("BRB").await.unwrap();
    assert_eq!((sent(&first), sent(&second)), (0, 1));
}

#[tokio::test]
async fn a_group_lists_its_items_through_the_group_request() {
    let fake = FakeObs::default();
    let (mut status, _, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    let (_, placements) = control.placements("Cam set").await.unwrap();
    assert_eq!(placements.len(), 1);
    // One item in the group: front position 0 is OBS's index 0.
    control.set_item_position("Cam set", 1, 0).await.unwrap();
    assert_eq!(
        fake.commands.lock().unwrap().last().unwrap(),
        &(
            "SetSceneItemIndex".to_owned(),
            json!({"sceneName": "Cam set", "sceneItemId": 1, "sceneItemIndex": 0})
        )
    );
}

#[tokio::test]
async fn commands_go_through_the_current_connection() {
    let fake = FakeObs::default();
    let (mut status, _, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;

    let sources = control.browser_sources().await.unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(
        (sources[0].name.as_str(), sources[0].url.as_str()),
        ("Chat", "http://127.0.0.1:47810/overlay/chat/")
    );
    // Set to a local file it keeps the address, but does not open it.
    *fake.local_file.lock().unwrap() = true;
    assert_eq!(control.browser_sources().await.unwrap()[0].url, "");
    *fake.local_file.lock().unwrap() = false;
    control.switch_scene("BRB").await.unwrap();
    control.set_item_enabled("Live", 1, false).await.unwrap();
    control.set_item_locked("Live", 2, true).await.unwrap();
    let connection = control.connection().unwrap();
    control
        .create_browser_source(
            &connection,
            "Live",
            "Chat",
            "http://127.0.0.1:47810/overlay/chat/",
            (400, 600),
        )
        .await
        .unwrap();
    control
        .add_source(&connection, "BRB", "Chat")
        .await
        .unwrap();
    control.remove_item(&connection, "Live", 9).await.unwrap();
    // Front to back, position 0 of the two items is OBS's index 1.
    control.set_item_position("Live", 2, 0).await.unwrap();
    let (canvas, placements) = control.placements("Live").await.unwrap();
    assert_eq!((canvas.width, canvas.height), (1920, 1080));
    assert_eq!(
        placements[0],
        (
            1,
            Placement {
                x: 40.0,
                y: 30.0,
                align: Align::TopLeft
            },
            ItemSize {
                width: 400.0,
                height: 600.0
            }
        )
    );
    control
        .set_item_geometry(
            "Live",
            2,
            ItemGeometry {
                placement: Some(Placement {
                    x: 960.0,
                    y: 540.0,
                    align: Align::Center,
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    // The source is 400 × 600: half of it is a scale of 0.5.
    control
        .set_item_geometry("Live", 2, sized(200.0, 300.0))
        .await
        .unwrap();
    let t = control.item_transform("Live", 2).await.unwrap();
    assert_eq!((t.rotation, t.flip_h, t.bounds), (0.0, false, Bounds::None));
    // A flip turns the scale's sign; a bounding box starts at the item's size now.
    control
        .set_item_geometry(
            "Live",
            2,
            ItemGeometry {
                transform: Some(TransformChange {
                    rotation: Some(90.0),
                    flip_h: Some(true),
                    bounds: Some(Bounds::ScaleInner),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    // Only the choices OBS offers as enabled.
    assert_eq!(
        control
            .input_list_items("Cam", "video_device_id")
            .await
            .unwrap(),
        vec![("Cam".to_owned(), json!("cam1"))]
    );
    let (kind, settings) = control.input_settings("Chat").await.unwrap();
    assert_eq!(
        (kind.as_str(), &settings["width"]),
        ("browser_source", &json!(800))
    );
    // A field never changed comes from the kind's defaults.
    assert_eq!(settings["height"], json!(600));
    let mut change = serde_json::Map::new();
    change.insert("css".to_owned(), json!("body { color: red; }"));
    control.set_input_settings("Chat", change).await.unwrap();
    control.set_input_volume("Mic", -12.0).await.unwrap();
    control.set_input_mute("Mic", true).await.unwrap();
    control
        .set_input_monitor("Mic", Monitor::MonitorAndOutput)
        .await
        .unwrap();
    control.set_studio_mode(true).await.unwrap();
    control.set_preview("BRB").await.unwrap();
    control.transition(Some("Cut")).await.unwrap();
    assert_eq!(
        *fake.commands.lock().unwrap(),
        vec![
            (
                "SetCurrentProgramScene".to_owned(),
                json!({"sceneName": "BRB"})
            ),
            (
                "SetSceneItemEnabled".to_owned(),
                json!({"sceneName": "Live", "sceneItemId": 1, "sceneItemEnabled": false})
            ),
            (
                "SetSceneItemLocked".to_owned(),
                json!({"sceneName": "Live", "sceneItemId": 2, "sceneItemLocked": true})
            ),
            (
                "CreateInput".to_owned(),
                json!({"sceneName": "Live", "inputName": "Chat", "inputKind": "browser_source",
                       "inputSettings": {"url": "http://127.0.0.1:47810/overlay/chat/", "width": 400, "height": 600},
                       "sceneItemEnabled": true})
            ),
            (
                "CreateSceneItem".to_owned(),
                json!({"sceneName": "BRB", "sourceName": "Chat", "sceneItemEnabled": true})
            ),
            (
                "RemoveSceneItem".to_owned(),
                json!({"sceneName": "Live", "sceneItemId": 9})
            ),
            (
                "SetSceneItemIndex".to_owned(),
                json!({"sceneName": "Live", "sceneItemId": 2, "sceneItemIndex": 1})
            ),
            (
                "SetSceneItemTransform".to_owned(),
                json!({"sceneName": "Live", "sceneItemId": 2, "sceneItemTransform": {
                    "positionX": 960.0, "positionY": 540.0, "alignment": 0}})
            ),
            (
                "SetSceneItemTransform".to_owned(),
                json!({"sceneName": "Live", "sceneItemId": 2, "sceneItemTransform": {
                    "scaleX": 0.5, "scaleY": 0.5}})
            ),
            (
                "SetSceneItemTransform".to_owned(),
                json!({"sceneName": "Live", "sceneItemId": 2, "sceneItemTransform": {
                    "rotation": 90.0, "scaleX": -1.0, "boundsType": "OBS_BOUNDS_SCALE_INNER",
                    "boundsWidth": 400.0, "boundsHeight": 600.0}})
            ),
            (
                "SetInputSettings".to_owned(),
                json!({"inputName": "Chat", "inputSettings": {"css": "body { color: red; }"}, "overlay": true})
            ),
            (
                "SetInputVolume".to_owned(),
                json!({"inputName": "Mic", "inputVolumeDb": -12.0})
            ),
            (
                "SetInputMute".to_owned(),
                json!({"inputName": "Mic", "inputMuted": true})
            ),
            (
                "SetInputAudioMonitorType".to_owned(),
                json!({"inputName": "Mic", "monitorType": "OBS_MONITORING_TYPE_MONITOR_AND_OUTPUT"})
            ),
            (
                "SetStudioModeEnabled".to_owned(),
                json!({"studioModeEnabled": true})
            ),
            (
                "SetCurrentPreviewScene".to_owned(),
                json!({"sceneName": "BRB"})
            ),
            (
                "SetCurrentSceneTransition".to_owned(),
                json!({"transitionName": "Cut"})
            ),
        ]
    );
    assert_eq!(
        control.switch_scene("Missing").await,
        Err(StreamingError::NotFound)
    );

    // Once OBS closes, commands report not connected instead of waiting for it.
    fake.exit.notify_one();
    reaches(
        &mut status,
        ObsStatus::reconnecting(Some("obs.disconnected")),
    )
    .await;
    assert_eq!(
        control.switch_scene("Live").await,
        Err(StreamingError::NotConnected)
    );
}

#[tokio::test]
async fn recent_browser_sources_reuse_one_read_until_something_may_have_changed() {
    let fake = FakeObs::default();
    let (mut status, _, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut status, ObsStatus::CONNECTED).await;
    let lists = || *fake.source_lists.lock().unwrap();

    // Callers arriving together share one read, and the next ones within 2 s reuse it.
    let (a, b) = tokio::join!(
        control.recent_browser_sources(),
        control.recent_browser_sources()
    );
    assert!(a.unwrap() == b.unwrap());
    control.recent_browser_sources().await.unwrap();
    assert_eq!(lists(), 1);

    // A command about to change the list reads afresh.
    control.browser_sources().await.unwrap();
    assert_eq!(lists(), 2);

    // Adding, re-pointing or removing a source makes the next read go to OBS.
    let connection = control.connection().unwrap();
    for change in 0..3 {
        match change {
            0 => control
                .create_browser_source(
                    &connection,
                    "Live",
                    "Chat 2",
                    "http://127.0.0.1:47810/overlay/chat/",
                    (400, 600),
                )
                .await
                .unwrap(),
            1 => control
                .set_input_settings("Chat", serde_json::Map::new())
                .await
                .unwrap(),
            _ => {
                control.remove_item(&connection, "Live", 1).await.unwrap();
            }
        }
        control.recent_browser_sources().await.unwrap();
        control.recent_browser_sources().await.unwrap();
        assert_eq!(lists(), 3 + change);
    }

    // A source renamed in OBS itself: the next read goes to OBS once the event is in.
    fake.event(
        "InputNameChanged",
        json!({"inputUuid": CHAT, "oldInputName": "Chat", "inputName": "Chat 3"}),
    );
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        control.recent_browser_sources().await.unwrap();
        if lists() == 6 {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "not read again after the event"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // After 2 s the list is read again.
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(2)).await;
    tokio::time::resume();
    control.recent_browser_sources().await.unwrap();
    assert_eq!(lists(), 7);

    // A new connection does not reuse the old one's list.
    fake.exit.notify_one();
    reaches(
        &mut status,
        ObsStatus::reconnecting(Some("obs.disconnected")),
    )
    .await;
    assert!(matches!(
        control.recent_browser_sources().await,
        Err(StreamingError::NotConnected)
    ));
    reaches(&mut status, ObsStatus::CONNECTED).await;
    control.recent_browser_sources().await.unwrap();
    assert_eq!(lists(), 8);
}

async fn reaches(rx: &mut watch::Receiver<ObsStatus>, expected: ObsStatus) {
    let reached = tokio::time::timeout(Duration::from_secs(5), rx.wait_for(|s| *s == expected))
        .await
        .is_ok();
    assert!(
        reached,
        "status stayed {:?}, expected {expected:?}",
        *rx.borrow()
    );
}

#[tokio::test]
async fn status_follows_obs_closing_and_coming_back() {
    let fake = FakeObs::default();
    let mut rx = run(start(fake.clone()).await, None);
    reaches(&mut rx, ObsStatus::CONNECTED).await;

    fake.exit.notify_one();
    reaches(&mut rx, ObsStatus::reconnecting(Some("obs.disconnected"))).await;
    // The first retry comes after 1 s.
    reaches(&mut rx, ObsStatus::CONNECTED).await;
    assert_eq!(fake.identify.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_connection_dropped_right_after_connecting_backs_off() {
    let fake = FakeObs::default();
    let mut rx = run(start(fake.clone()).await, None);
    for _ in 0..2 {
        reaches(&mut rx, ObsStatus::CONNECTED).await;
        fake.exit.notify_one();
        reaches(&mut rx, ObsStatus::reconnecting(Some("obs.disconnected"))).await;
    }
    let dropped = tokio::time::Instant::now();
    reaches(&mut rx, ObsStatus::CONNECTED).await;
    // The second retry waits 2 s, not 1 s again.
    assert!(
        dropped.elapsed() >= Duration::from_millis(1800),
        "{:?}",
        dropped.elapsed()
    );
}

#[tokio::test]
async fn a_state_read_that_keeps_failing_backs_off_and_never_shows_connected() {
    let fake = FakeObs {
        fail_read: true,
        ..FakeObs::default()
    };
    let (mut rx, _, control) = run_with_state(start(fake.clone()).await, None);
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    tokio::spawn(async move {
        while rx.changed().await.is_ok() {
            record.lock().unwrap().push(*rx.borrow_and_update());
        }
    });
    let three = async {
        while fake.identified_at.lock().unwrap().len() < 3 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), three)
        .await
        .unwrap();
    let at = fake.identified_at.lock().unwrap().clone();
    // The retries back off (1 s, then 2 s) as for a failed connection.
    assert!(
        at[2] - at[1] >= Duration::from_millis(1800),
        "{:?}",
        at[2] - at[1]
    );
    assert_eq!(
        control.switch_scene("Live").await,
        Err(StreamingError::NotConnected),
        "nor does it take commands"
    );
    assert!(
        !seen.lock().unwrap().contains(&ObsStatus::CONNECTED),
        "{:?}",
        seen.lock().unwrap()
    );
}

#[tokio::test]
async fn a_silent_obs_fails_the_command_and_is_reconnected() {
    let fake = FakeObs {
        flood: true,
        ..FakeObs::default()
    };
    let (mut rx, _, control) = run_with_state(start(fake.clone()).await, None);
    reaches(&mut rx, ObsStatus::CONNECTED).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(control.meters().len(), 1);
    fake.mute.store(true, std::sync::atomic::Ordering::SeqCst);
    let asked = tokio::time::Instant::now();
    assert_eq!(
        control.switch_scene("Live").await,
        Err(StreamingError::Failed)
    );
    assert!(
        control.meters().is_empty(),
        "no levels of a dead connection"
    );
    assert!(
        asked.elapsed() < Duration::from_secs(3),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(
        control.switch_scene("Live").await,
        Err(StreamingError::NotConnected),
        "the stuck connection takes no more commands"
    );
    reaches(&mut rx, ObsStatus::reconnecting(Some("obs.disconnected"))).await;
    fake.mute.store(false, std::sync::atomic::Ordering::SeqCst);
    reaches(&mut rx, ObsStatus::CONNECTED).await;
    assert_eq!(control.switch_scene("Live").await, Ok(()));
}

#[tokio::test]
async fn stalled_handshake_times_out_and_retries() {
    let fake = FakeObs {
        stall: true,
        ..FakeObs::default()
    };
    let mut rx = run(start(fake.clone()).await, None);
    reaches(
        &mut rx,
        ObsStatus::reconnecting(Some("obs.handshake_failed")),
    )
    .await;
    // The 1 s backoff, then another attempt that stalls again.
    let retried = async {
        while fake.identify.lock().unwrap().len() < 2 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    assert!(
        tokio::time::timeout(Duration::from_secs(5), retried)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn closed_obs_is_reported_as_reconnecting() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut rx = run(port, None);
    reaches(&mut rx, ObsStatus::reconnecting(Some("obs.unreachable"))).await;
}

#[tokio::test]
async fn wrong_password_is_an_error_with_its_reason() {
    let fake = FakeObs {
        require_auth: true,
        ..FakeObs::default()
    };
    let mut rx = run(start(fake.clone()).await, Some("hunter2"));
    reaches(&mut rx, ObsStatus::error("obs.auth_failed")).await;
    let identify = fake.identify.lock().unwrap()[0].to_string();
    assert!(identify.contains("authentication"));
    assert!(
        !identify.contains("hunter2"),
        "only the challenge response is sent"
    );
}

#[tokio::test]
async fn missing_password_is_its_own_reason() {
    let fake = FakeObs {
        require_auth: true,
        ..FakeObs::default()
    };
    let mut rx = run(start(fake).await, None);
    reaches(&mut rx, ObsStatus::error("obs.password_required")).await;
}

#[test]
fn alignment_round_trips_through_obs_flags() {
    for align in [
        Align::TopLeft,
        Align::Top,
        Align::TopRight,
        Align::Left,
        Align::Center,
        Align::Right,
        Align::BottomLeft,
        Align::Bottom,
        Align::BottomRight,
    ] {
        assert_eq!(align_of(alignment_of(align)), align);
    }
}

#[test]
fn the_size_on_the_canvas_leaves_out_the_crop_and_the_flip_or_is_the_bounding_box() {
    let t = |extra: Value| {
        let mut v = json!({"sourceWidth": 1920.0, "sourceHeight": 1080.0, "positionX": 0.0, "positionY": 0.0,
            "rotation": 0.0, "scaleX": -0.5, "scaleY": 0.5, "width": -960.0, "height": 540.0, "alignment": 5,
            "boundsType": "OBS_BOUNDS_NONE", "boundsAlignment": 0, "boundsWidth": 0.0, "boundsHeight": 0.0,
            "cropLeft": 100, "cropRight": 100, "cropTop": 0, "cropBottom": 80});
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value::<obws::responses::scene_items::SceneItemTransform>(v).unwrap()
    };
    assert_eq!(
        shown_size(&t(json!({}))),
        ItemSize {
            width: 860.0,
            height: 500.0
        }
    );
    assert_eq!(
        shown_size(&t(
            json!({"boundsType": "OBS_BOUNDS_STRETCH", "boundsWidth": 300.0, "boundsHeight": 200.0})
        )),
        ItemSize {
            width: 300.0,
            height: 200.0
        }
    );
}

#[test]
fn an_item_in_a_group_changes_in_every_scene_holding_the_group() {
    let item = |id, source: &str, kind: &str, children| SceneItem {
        id,
        source: source.into(),
        enabled: true,
        locked: false,
        kind: kind.into(),
        children,
    };
    let group = item(
        3,
        "Cam set",
        "group",
        vec![item(1, "Webcam", "dshow_input", vec![])],
    );
    let mut state = StreamingState {
        scenes: ["Live", "BRB"]
            .map(|name| Scene {
                name: name.into(),
                items: vec![group.clone(), item(1, "Capture", "spout_capture", vec![])],
            })
            .into(),
        ..StreamingState::default()
    };
    assert_eq!(
        update_item(&mut state, "Cam set", 1, |i| i.enabled = false),
        Change::Updated
    );
    for s in &state.scenes {
        assert!(!s.items[0].children[0].enabled, "{}", s.name);
        assert!(s.items[1].enabled, "the scene's own item 1 stays");
    }
    assert_eq!(
        update_item(&mut state, "Cam set", 9, |i| i.enabled = false),
        Change::None
    );
}

#[test]
fn an_input_is_in_the_scenes_that_reach_it_through_groups_and_nested_scenes() {
    let contents = |list: &[(&str, &[&str])]| -> Vec<(String, Vec<String>)> {
        list.iter()
            .map(|(s, items)| (s.to_string(), items.iter().map(|i| i.to_string()).collect()))
            .collect()
    };
    // "Game" holds the game audio inside a group ("Game set" lists the group's children after it); "Duo" nests
    // "Game"; "Loop" nests itself and "Duo"; "Chat" has nothing of it.
    let c = contents(&[
        ("Game", &["Game set", "Game audio", "Cam"]),
        ("Duo", &["Game", "Discord"]),
        ("Loop", &["Loop", "Duo"]),
        ("Chat", &["Cam", "Missing scene"]),
    ]);
    assert_eq!(scenes_with(&c, "Game audio"), ["Game", "Duo", "Loop"]);
    assert_eq!(scenes_with(&c, "Discord"), ["Duo", "Loop"]);
    assert!(scenes_with(&c, "Mic").is_empty());
}

#[test]
fn a_meter_is_the_loudest_peak_in_db() {
    let m = |levels: Vec<[f32; 3]>| {
        meter_of(
            &serde_json::from_value(json!({"inputName": "Mic", "inputLevelsMul": levels})).unwrap(),
        )
    };
    // Channels as [magnitude, peak, input peak]: the louder peak (0.5, about -6 dB) wins.
    assert!((m(vec![[0.1, 0.25, 0.3], [0.2, 0.5, 0.6]]).peak_db + 6.02).abs() < 0.01);
    assert_eq!(m(vec![[0.0, 0.0, 0.0]]).peak_db, -100.0);
    assert_eq!(m(vec![]).peak_db, -100.0);
}

#[test]
fn timeout_means_unreachable() {
    assert_eq!(
        classify(&ObwsError::Timeout, true),
        ObsStatus::reconnecting(Some("obs.unreachable"))
    );
}

#[test]
fn status_serializes_for_the_status_light() {
    assert_eq!(
        serde_json::to_value(ObsStatus::error("obs.auth_failed")).unwrap(),
        json!({"state": "error", "reason": "obs.auth_failed"})
    );
}
