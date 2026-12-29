//! OBS connection: runs the `integrations` adapter, publishes its status as `obs.status` and the streaming-software
//! state as `obs.state` (both kept in the WebSocket snapshot), and lets the admin API change host, port and
//! password, and lists the browser sources that show this Host's overlays. Admin routes; the caller adds the token
//! check.

mod events;
mod link;
pub(crate) mod overlay_sources;
pub(crate) mod routes;

pub(crate) use events::{ObsStateEvent, ObsStatusEvent};
#[cfg(test)]
pub(crate) use events::{publish, publish_state, retain};
pub(crate) use link::ObsLink;
pub(crate) use overlay_sources::{own_overlay, refresh_blank};
pub(crate) use routes::{command_response, console_routes, error_code, routes};

#[cfg(test)]
mod tests {
    use super::*;
    use super::{
        events::{STATE_EVENT, STATUS_EVENT},
        overlay_sources::{
            DropExtrasBody, Extra, Hold, Via, drop_extras, free_name, hold, removable,
            source_to_keep, sources_of, valid_overlay,
        },
        routes::valid_host,
    };
    use crate::overlay::OverlayKind;
    use axum::{
        Json,
        extract::{Query, State},
    };
    use fakes::{
        metrics::{Fault, Recorder},
        obs::FakeObs,
    };
    use integrations::{
        obs::ObsStatus,
        secrets::{SecretStore, SecretStoreError},
    };
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        task::Poll::Ready,
        time::Duration,
    };
    use toolkit_core::{
        bus::EventBus,
        settings::{self, ExternalService},
        streaming::{BrowserSource, StreamingError, StreamingState},
    };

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

    /// A password slot whose write of "A" takes a while.
    #[derive(Default)]
    struct SlowStore(std::sync::Mutex<Option<String>>);
    impl SecretStore for SlowStore {
        fn read(&self) -> Result<Option<String>, SecretStoreError> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn write(&self, value: &str) -> Result<(), SecretStoreError> {
            if value == "A" {
                std::thread::sleep(Duration::from_millis(300));
            }
            *self.0.lock().unwrap() = Some(value.to_owned());
            Ok(())
        }
        fn delete(&self) -> Result<(), SecretStoreError> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn two_saves_at_once_keep_one_address_and_its_own_password() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let secrets = Arc::new(SlowStore::default());
        let link = ObsLink::start(
            dir.clone(),
            0,
            secrets.clone(),
            Arc::new(EventBus::default()),
        );
        let save = |host: &'static str, password: &'static str| {
            let link = link.clone();
            tokio::spawn(async move {
                let body = serde_json::from_value(
                    serde_json::json!({"host": host, "port": 4455, "password": password}),
                )
                .unwrap();
                routes::update_obs(axum::extract::State(link), axum::Json(body)).await
            })
        };
        let first = save("a.local", "A");
        tokio::time::sleep(Duration::from_millis(100)).await;
        let second = save("b.local", "B");
        first.await.unwrap();
        second.await.unwrap();
        let host = settings::read(&dir).unwrap().obs.host;
        let password = secrets.read().unwrap();
        assert_eq!(
            (host.as_str(), password.as_deref()),
            ("b.local", Some("B")),
            "the later save wins as a whole"
        );
    }

    #[tokio::test]
    async fn status_reaches_the_websocket_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        settings::update(&dir, |s| s.obs.port = port).unwrap();
        let bus = Arc::new(EventBus::default());
        let _link = ObsLink::start(dir.clone(), 0, Arc::new(NoPassword), bus.clone());

        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let (snapshot, _) = bus.subscribe();
            let snapshot: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
            let status = &snapshot["payload"][STATUS_EVENT][0];
            if status["payload"]["reason"] == "obs.unreachable" {
                assert_eq!(status["payload"]["state"], "reconnecting");
                assert_eq!(status["source"], "obs");
                assert_eq!(
                    snapshot["payload"][STATUS_EVENT].as_array().unwrap().len(),
                    1
                );
                break;
            }
            assert!(tokio::time::Instant::now() < deadline, "{snapshot}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    #[tokio::test]
    async fn a_burst_of_state_changes_goes_out_as_few_events_ending_with_the_latest() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        settings::update(&dir, |s| s.obs.port = port).unwrap();
        let bus = Arc::new(EventBus::default());
        let link = ObsLink::start(dir.clone(), 0, Arc::new(NoPassword), bus.clone());
        let (_, mut events) = bus.subscribe();
        for n in 0..50 {
            link.state.send_replace(StreamingState {
                scene: Some(format!("S{n}")),
                ..StreamingState::default()
            });
            tokio::task::yield_now().await;
        }
        // Until the latest goes out; the state from before the burst (no scene) does not count.
        let mut states = Vec::new();
        tokio::time::timeout(Duration::from_secs(5), async {
            while states.last().map(String::as_str) != Some("S49") {
                let e = match events.recv().await {
                    Ok(e) => e,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(e) => panic!("{e}"),
                };
                let e: serde_json::Value = serde_json::from_str(&e).unwrap();
                if let Some(scene) = e["payload"]["scene"].as_str()
                    && e["type"] == STATE_EVENT
                {
                    states.push(scene.to_owned());
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("the latest state never went out: {states:?}"));
        assert!(states.len() <= 3, "{states:?}");
    }

    #[tokio::test]
    async fn items_in_a_group_take_the_group_as_their_scene() {
        use toolkit_core::streaming::{Scene, SceneItem};
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = closed.local_addr().unwrap().port();
        drop(closed);
        settings::update(&dir, |s| s.obs.port = port).unwrap();
        let link = ObsLink::start(
            dir.clone(),
            0,
            Arc::new(NoPassword),
            Arc::new(EventBus::default()),
        );
        let item = |id, source: &str, kind: &str, children| SceneItem {
            id,
            source: source.into(),
            enabled: true,
            locked: false,
            kind: kind.into(),
            children,
        };
        link.state.send_replace(StreamingState {
            scene: Some("Live".into()),
            scenes: vec![Scene {
                name: "Live".into(),
                items: vec![item(
                    3,
                    "Cam set",
                    "group",
                    vec![item(7, "Webcam", "dshow_input", vec![])],
                )],
            }],
            ..StreamingState::default()
        });
        assert_eq!(link.check("Cam set", Some(7)), Ok(()));
        assert_eq!(link.check("Live", Some(3)), Ok(()));
        assert_eq!(
            link.check("Live", Some(7)),
            Err(StreamingError::NotFound),
            "not an item of the scene itself"
        );
        assert_eq!(
            link.check("Cam set", Some(8)),
            Err(StreamingError::NotFound)
        );
        // A group is no scene to switch to or add to, but its items' positions are read like a scene's.
        assert_eq!(link.check("Cam set", None), Err(StreamingError::NotFound));
        assert_eq!(link.check_items("Cam set"), Ok(()));
        assert_eq!(link.check_items("Nowhere"), Err(StreamingError::NotFound));
    }

    #[tokio::test]
    async fn an_unused_obs_gets_no_connection_until_used_again() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        settings::update(&dir, |s| {
            s.services = Some(toolkit_core::settings::ServiceUse {
                unused: vec![ExternalService::Obs],
                parked: vec![],
            })
        })
        .unwrap();
        let bus = Arc::new(EventBus::default());
        let link = ObsLink::start(dir.clone(), 0, Arc::new(NoPassword), bus);
        assert!(
            link.task.lock().unwrap().is_none(),
            "no connection while unused"
        );
        assert_eq!(
            *link.status.borrow(),
            ObsStatus::UNUSED,
            "not a stale connected light"
        );
        settings::update(&dir, |s| s.services = None).unwrap();
        link.restart();
        assert!(
            link.task.lock().unwrap().is_some(),
            "connects once used again"
        );
    }

    /// Runs `work` until it first has to wait, and no further.
    async fn run_to_first_wait(mut work: std::pin::Pin<&mut impl Future>) {
        let answered = std::future::poll_fn(|cx| Ready(work.as_mut().poll(cx).is_ready())).await;
        assert!(!answered, "answered without waiting");
    }

    /// What the streamer confirmed of an overlay's sources.
    fn confirmed(overlay: &str, keep: &str, remove: &[&str]) -> Json<DropExtrasBody> {
        let body = serde_json::json!({"overlay": overlay, "keep": keep, "remove": remove});
        Json(serde_json::from_value(body).unwrap())
    }

    /// The error code of `answer`.
    async fn code_of(answer: axum::response::Response) -> String {
        let body = axum::body::to_bytes(answer.into_body(), 1024).await;
        let body: serde_json::Value = serde_json::from_slice(&body.unwrap()).unwrap();
        body["code"].as_str().unwrap().to_owned()
    }

    /// A link connected to a fake OBS that has `sources` (a name and an overlay each) in its scene Break.
    async fn link_with(dir: &std::path::Path, sources: &[(&str, &str)]) -> (FakeObs, Arc<ObsLink>) {
        let fake = FakeObs::for_host(None, Recorder::default(), 47810);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let obs_port = listener.local_addr().unwrap().port();
        tokio::spawn(fake.clone().serve(listener));
        settings::update(dir, |s| s.obs.port = obs_port).unwrap();
        let bus = Arc::new(EventBus::default());
        let link = ObsLink::start(dir.to_path_buf(), 47810, Arc::new(NoPassword), bus);
        let mut states = link.states();
        states.wait_for(|s| s.scene.is_some()).await.unwrap();
        for (name, overlay) in sources {
            let url = format!("http://127.0.0.1:47810{overlay}");
            let connection = link.control.connection().unwrap();
            (link.control)
                .create_browser_source(&connection, "Break", name, &url, (10, 10))
                .await
                .unwrap();
            let there = |s: &StreamingState| {
                let mut items = s.scenes.iter().flat_map(|s| &s.items);
                items.any(|i| i.source == *name)
            };
            states.wait_for(there).await.unwrap();
        }
        (fake, link)
    }

    #[tokio::test]
    async fn overlays_without_an_open_page_are_loaded_again_once() {
        let tmp = tempfile::tempdir().unwrap();
        let sources = [
            ("Preview", "/overlay/credits/?preview"),
            ("Credits", "/overlay/credits/"),
            ("My board", "/overlay/leaderboard/?board=bits"),
            ("Other page", "/overlay/unknown/"),
        ];
        let (fake, link) = link_with(tmp.path(), &sources).await;
        // Every overlay of the sample scenes but the leaderboard is open. A page loaded again connects at once, and one
        // open page is enough for its kind to count as open.
        let loaded = fake.clone();
        refresh_blank(link.clone(), move |kind| {
            let refreshed = loaded.snapshot().refreshed;
            let one_of = |names: &[&str]| refreshed.iter().any(|n| names.contains(&n.as_str()));
            match kind {
                OverlayKind::Credits => one_of(&["Credits"]),
                OverlayKind::Leaderboard => one_of(&["Leaderboard", "My board"]),
                _ => true,
            }
        });
        let refreshed = async |n: usize| {
            for _ in 0..200 {
                if fake.snapshot().refreshed.len() >= n {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            let mut names = fake.snapshot().refreshed;
            names.sort();
            names
        };
        let expected = ["Credits", "Leaderboard", "My board"];
        assert_eq!(refreshed(3).await, expected);
        // A later connection leaves the pages alone.
        link.restart();
        let mut states = link.states();
        states.wait_for(|s| s.scene.is_some()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(refreshed(3).await, expected);
    }

    /// Makes the fake OBS answer a press on a source's button late, or refuse it with `status`.
    fn press_fault(fake: &FakeObs, status: Option<u16>, delay: Duration) {
        let fault = Fault {
            status,
            close: false,
            delay,
            until: std::time::Instant::now() + Duration::from_secs(60),
        };
        fake.recorder().set_fault(PRESS, fault);
    }
    const PRESS: &str = "PressInputPropertiesButton";

    #[tokio::test]
    async fn overlays_left_when_obs_goes_away_are_loaded_again_once_it_is_back() {
        let tmp = tempfile::tempdir().unwrap();
        // After the Leaderboard of the sample scenes: OBS goes away while Credits is loaded again.
        let sources = [
            ("Credits", "/overlay/credits/"),
            ("My board", "/overlay/leaderboard/?board=bits"),
        ];
        let (fake, link) = link_with(tmp.path(), &sources).await;
        press_fault(&fake, None, Duration::from_millis(100));
        let loaded = fake.clone();
        refresh_blank(link.clone(), move |kind| {
            let refreshed = loaded.snapshot().refreshed;
            match kind {
                OverlayKind::Credits => refreshed.iter().any(|n| n == "Credits"),
                OverlayKind::Leaderboard => refreshed.iter().any(|n| n != "Credits"),
                _ => true,
            }
        });
        let until = async |name: &str| {
            for _ in 0..500 {
                if fake.snapshot().refreshed.iter().any(|n| n == name) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("{name} not loaded again: {:?}", fake.snapshot().refreshed);
        };
        until("Leaderboard").await;
        assert_eq!(fake.snapshot().refreshed, ["Leaderboard"]);
        link.restart();
        // Its kind has an open page by now: the first leaderboard's.
        until("My board").await;
        until("Credits").await;
        let refreshed = fake.snapshot().refreshed;
        let first = refreshed.iter().filter(|n| *n == "Leaderboard").count();
        assert_eq!(first, 1, "already loaded again: {refreshed:?}");
    }

    #[tokio::test]
    async fn an_overlay_obs_refused_to_load_again_is_tried_a_few_times() {
        let tmp = tempfile::tempdir().unwrap();
        let (fake, link) = link_with(tmp.path(), &[("Credits", "/overlay/credits/")]).await;
        // Refused until asked `works_at` times whether the credits are open: once in each round.
        let run = async |works_at: usize| {
            press_fault(&fake, Some(604), Duration::ZERO);
            let asked = Arc::new(AtomicUsize::new(0));
            let (count, obs) = (asked.clone(), fake.clone());
            refresh_blank(link.clone(), move |kind| {
                if kind == OverlayKind::Credits
                    && count.fetch_add(1, Ordering::SeqCst) + 1 == works_at
                {
                    obs.recorder().remove_fault(PRESS);
                }
                kind != OverlayKind::Credits
            });
            tokio::time::sleep(Duration::from_millis(800)).await;
            asked.load(Ordering::SeqCst)
        };
        assert_eq!(run(2).await, 2);
        assert_eq!(fake.snapshot().refreshed, ["Credits"]);
        assert_eq!(run(usize::MAX).await, 3, "gives up");
        assert_eq!(fake.snapshot().refreshed, ["Credits"]);
    }

    #[tokio::test]
    async fn a_preview_address_is_no_source_of_its_overlay() {
        let tmp = tempfile::tempdir().unwrap();
        let sources = [
            ("Sample", "/overlay/wheel/?preview&template=compact"),
            ("Wheel", "/overlay/wheel/?x=preview"),
        ];
        let (fake, link) = link_with(tmp.path(), &sources).await;
        let listed = overlay_sources::overlay_sources(State(link.clone())).await;
        let listed = axum::body::to_bytes(listed.into_body(), 65536).await;
        let listed: serde_json::Value = serde_json::from_slice(&listed.unwrap()).unwrap();
        let named = |name: &str| {
            let mut sources = listed["sources"].as_array().unwrap().iter();
            sources.any(|s| s["name"] == name)
        };
        assert!(named("Wheel") && !named("Sample"), "{listed}");
        // One source shows the wheel, so a clean-up has nothing to remove, and never keeps the preview instead.
        let before = fake.snapshot().scenes;
        let uri = "/?overlay=/overlay/wheel/".parse().unwrap();
        let query = Query::try_from_uri(&uri).unwrap();
        let answer = overlay_sources::extra_sources(State(link.clone()), query).await;
        let answer = axum::body::to_bytes(answer.into_body(), 65536).await;
        let answer: serde_json::Value = serde_json::from_slice(&answer.unwrap()).unwrap();
        assert_eq!(answer, serde_json::json!({"kept": "Wheel", "removed": []}));
        let body = confirmed("/overlay/wheel/", "Wheel", &[]);
        let answer = overlay_sources::remove_extra_sources(State(link), body).await;
        assert_eq!(answer.status(), axum::http::StatusCode::NO_CONTENT);
        assert_eq!(fake.snapshot().scenes, before);
        assert!(!valid_overlay("/overlay/wheel/?preview"), "never added");
    }

    #[tokio::test]
    async fn a_change_says_so_when_new_settings_come_while_it_reads_obs() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let sources = [("One", "/overlay/wheel/"), ("Two", "/overlay/wheel/")];
        let (fake, link) = link_with(&dir, &sources).await;
        let doubled = fake.snapshot().scenes;

        let mut cleaning = std::pin::pin!(overlay_sources::remove_extra_sources(
            State(link.clone()),
            confirmed("/overlay/wheel/", "One", &["Two"]),
        ));
        let uri = "/?scene=Break&overlay=/overlay/wheel/".parse().unwrap();
        let mut removing = std::pin::pin!(overlay_sources::remove_overlay(
            State(link.clone()),
            Query::try_from_uri(&uri).unwrap(),
        ));
        let new = serde_json::json!({"scene": "Break", "overlay": "/overlay/chat/", "name": "Chat", "width": 400, "height": 600});
        let mut adding = std::pin::pin!(overlay_sources::add_overlay(
            State(link.clone()),
            Json(serde_json::from_value(new).unwrap()),
        ));
        // Up to asking OBS for its browser sources.
        run_to_first_wait(adding.as_mut()).await;
        run_to_first_wait(cleaning.as_mut()).await;
        run_to_first_wait(removing.as_mut()).await;
        settings::update(&dir, |s| s.obs.host = "obs-pc.invalid".into()).unwrap();
        link.restart();
        // Not "done": the state they plan from is empty by now.
        let (cleaned, removed, added) = tokio::join!(cleaning, removing, adding);
        assert_eq!(code_of(cleaned).await, "obs.not_connected");
        assert_eq!(code_of(removed).await, "obs.not_connected");
        assert_eq!(code_of(added).await, "obs.not_connected");
        assert_eq!(fake.snapshot().scenes, doubled);
    }

    #[tokio::test]
    async fn a_clean_up_that_waited_asks_again_where_obs_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let bus = Arc::new(EventBus::default());
        let link = ObsLink::start(dir.clone(), 0, Arc::new(NoPassword), bus);
        let first = link.cleaning.lock().await;
        let mut waiting = std::pin::pin!(overlay_sources::remove_extra_sources(
            State(link.clone()),
            confirmed("/overlay/chat/", "Chat", &["Chat 2"]),
        ));
        // Up to the lock held above.
        run_to_first_wait(waiting.as_mut()).await;
        settings::update(&dir, |s| s.obs.host = "obs-pc.invalid".into()).unwrap();
        link.restart();
        drop(first);
        assert_eq!(code_of(waiting.await).await, "obs.not_local");
    }

    #[tokio::test]
    async fn where_obs_runs_does_not_change_when_the_settings_cannot_be_read() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        settings::update(&dir, |s| s.obs.host = "obs-pc.invalid".into()).unwrap();
        let bus = Arc::new(EventBus::default());
        let link = ObsLink::start(dir.clone(), 0, Arc::new(NoPassword), bus);
        assert!(!link.obs_is_local());
        std::fs::write(settings::path(&dir), "{").unwrap();
        assert!(
            !link.obs_is_local(),
            "still connecting to the other computer"
        );
        std::fs::remove_file(settings::path(&dir)).unwrap();
        assert!(
            !link.obs_is_local(),
            "still connecting to the other computer"
        );
        // From here on the connection itself goes to the default address.
        link.restart();
        assert!(link.obs_is_local());
    }

    #[test]
    fn only_own_overlay_addresses_are_kept() {
        let own = |url| own_overlay(url, 47810);
        assert_eq!(
            own("http://127.0.0.1:47810/overlay/chat/").as_deref(),
            Some("/overlay/chat/")
        );
        assert_eq!(
            own("http://localhost:47810/overlay/leaderboard/?board=bits&period=stream").as_deref(),
            Some("/overlay/leaderboard/?board=bits&period=stream")
        );
        for other in [
            "http://127.0.0.1:47811/overlay/chat/",
            "https://127.0.0.1:47810/overlay/chat/",
            "http://example.com:47810/overlay/chat/",
            "http://127.0.0.1:47810/api/admin/obs",
            "https://streamlabs.com/alert-box/v3/secret-token",
            "",
            "not a url",
            "http://user:pass@127.0.0.1:47810/overlay/chat/",
            "http://127.0.0.1:47810/overlay/../admin/",
            "http://127.0.0.1:47810/overlay/%2e%2e/admin/",
            "http://127.0.0.1:47810/overlay/a%2Fb/",
            "http://127.0.0.1:47810/overlay/a%5cb/",
            "http://127.0.0.1:47810/overlay/./chat/",
        ] {
            assert_eq!(own(other), None, "{other}");
        }
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let taken = ["Chat".to_owned(), "Chat 2".to_owned()];
        assert_eq!(free_name("Chat", &taken), "Chat 3");
        assert_eq!(free_name("Cards", &taken), "Cards");
    }

    #[test]
    fn sources_match_an_overlay_as_the_admin_ui_does() {
        let browser = || {
            [
                ("Chat", "http://127.0.0.1:7878/overlay/chat/?x=1"),
                (
                    "Bits",
                    "http://127.0.0.1:7878/overlay/leaderboard/?board=bits&period=stream",
                ),
                ("Chat elsewhere", "http://example.com:7878/overlay/chat/"),
            ]
            .map(|(name, url)| BrowserSource {
                name: name.into(),
                url: url.into(),
            })
            .into()
        };
        assert_eq!(sources_of(browser(), "/overlay/chat/", 7878), ["Chat"]);
        assert_eq!(
            sources_of(
                browser(),
                "/overlay/leaderboard/?board=bits&period=stream",
                7878
            ),
            ["Bits"]
        );
        assert!(
            sources_of(
                browser(),
                "/overlay/leaderboard/?board=chat&period=stream",
                7878
            )
            .is_empty()
        );
    }

    #[test]
    fn overlays_in_groups_and_nested_scenes_are_found_but_never_removed() {
        use axum::http::StatusCode;
        use toolkit_core::streaming::{Scene, SceneItem};
        let item = |id, source: &str, kind: &str, children| SceneItem {
            id,
            source: source.into(),
            enabled: true,
            locked: false,
            kind: kind.into(),
            children,
        };
        let chat = |id| item(id, "Chat", "browser_source", vec![]);
        let nest = |id, scene| item(id, scene, "scene", vec![]);
        let scene = |name: &str, items| Scene {
            name: name.into(),
            items,
        };
        let scenes = [
            scene("Direct", vec![chat(1), nest(2, "Grouped")]),
            scene(
                "Grouped",
                vec![item(3, "Set", "group", vec![chat(4)]), nest(5, "Direct")],
            ),
            scene("Nested", vec![nest(6, "Grouped")]),
            // The scene sits in a group, two levels above the overlay.
            scene(
                "Deep",
                vec![item(7, "Wrap", "group", vec![nest(8, "Nested")])],
            ),
            // Two scenes nesting each other end the walk.
            scene("Loop A", vec![nest(9, "Loop B")]),
            scene("Loop B", vec![nest(10, "Loop A")]),
        ];
        let sources = ["Chat".to_owned()];
        let held: Vec<_> = scenes.iter().map(|s| hold(&scenes, s, &sources)).collect();
        let nested = Some(Hold::Indirect(Via::Nested));
        assert_eq!(
            held,
            [
                Some(Hold::Direct),
                Some(Hold::Indirect(Via::Group)),
                nested,
                nested,
                None,
                None
            ]
        );

        assert_eq!(removable(&scenes, "Direct", &sources), Ok(vec![1]));
        let indirect = Err((StatusCode::CONFLICT, "obs.indirect_source"));
        for name in ["Grouped", "Nested", "Deep"] {
            assert_eq!(removable(&scenes, name, &sources), indirect, "{name}");
        }
        let missing = Err((StatusCode::NOT_FOUND, "obs.not_found"));
        assert_eq!(removable(&scenes, "Loop A", &sources), missing);
        assert_eq!(removable(&scenes, "Nowhere", &sources), missing);
    }

    #[test]
    fn extra_sources_go_and_every_scene_keeps_the_overlay() {
        use axum::http::StatusCode;
        use toolkit_core::streaming::{Scene, SceneItem};
        let item = |id, source: &str, enabled| SceneItem {
            id,
            source: source.into(),
            enabled,
            locked: false,
            kind: "browser_source".into(),
            children: vec![],
        };
        let holding = |id, source: &str, kind: &str, children| SceneItem {
            kind: kind.into(),
            children,
            ..item(id, source, true)
        };
        let scene = |name: &str, items| Scene {
            name: name.into(),
            items,
        };
        let sources = ["A", "B"].map(str::to_owned);
        let plan = |scenes: &[Scene], live| {
            let kept = source_to_keep(scenes, live, &sources).unwrap();
            drop_extras(scenes, kept, &sources).map(|steps| (kept.clone(), steps))
        };
        let remove = |scene: &str, item| Extra::Remove {
            scene: scene.into(),
            item,
        };
        let replace = |scene: &str, item| Extra::Replace {
            scene: scene.into(),
            item,
        };

        let scenes = [
            scene("Both", vec![item(1, "A", true), item(2, "B", true)]),
            scene("Only B", vec![item(3, "Cam", true), item(4, "B", true)]),
            scene("Only A", vec![item(5, "A", true)]),
            scene("Neither", vec![item(6, "Cam", true)]),
        ];
        // The scene on air decides; a tie goes to OBS's order.
        let kept_a = (
            "A".to_owned(),
            vec![remove("Both", 2), replace("Only B", 4)],
        );
        assert_eq!(plan(&scenes, Some("Only A")), Ok(kept_a));
        assert_eq!(plan(&scenes, None).unwrap().0, "A");
        assert_eq!(
            plan(&scenes, Some("Only B")),
            Ok((
                "B".to_owned(),
                vec![remove("Both", 1), replace("Only A", 5)]
            ))
        );

        // Two copies of the extra one: one place is enough.
        let twice = [
            scene("Live", vec![item(1, "A", true)]),
            scene("Twice", vec![item(2, "B", false), item(3, "B", true)]),
        ];
        assert_eq!(
            plan(&twice, Some("Live")).unwrap().1,
            [replace("Twice", 3), remove("Twice", 2)]
        );

        // The one left is hidden here and the extra one shows: the overlay stays on screen. The other way round, and
        // where both are hidden, the extra one goes.
        let hidden = [
            scene("Live", vec![item(1, "A", true)]),
            scene("Shows B", vec![item(2, "A", false), item(3, "B", true)]),
            scene("Shows A", vec![item(4, "A", true), item(5, "B", false)]),
            scene("None", vec![item(6, "A", false), item(7, "B", false)]),
            scene("Hidden B", vec![item(8, "B", false)]),
        ];
        assert_eq!(
            plan(&hidden, Some("Live")).unwrap().1,
            [
                replace("Shows B", 3),
                remove("Shows A", 5),
                remove("None", 7),
                replace("Hidden B", 8),
            ]
        );

        // A nested scene already shows it, unless that scene is hidden.
        let nest = |enabled| SceneItem {
            enabled,
            ..holding(2, "Base", "scene", vec![])
        };
        for (enabled, step) in [(true, remove("Top", 3)), (false, replace("Top", 3))] {
            let nested = [
                scene("Base", vec![item(1, "A", true)]),
                scene("Top", vec![nest(enabled), item(3, "B", true)]),
            ];
            assert_eq!(plan(&nested, Some("Base")).unwrap().1, [step]);
        }
        // Nor does a shown one help when the overlay is hidden in it.
        let nested = [
            scene("Live", vec![item(1, "A", true)]),
            scene("Base", vec![item(2, "A", false)]),
            scene("Top", vec![nest(true), item(3, "B", true)]),
        ];
        assert_eq!(plan(&nested, Some("Live")).unwrap().1, [replace("Top", 3)]);

        // On air through a nested scene counts, and so does every scene that shows it that way.
        let through = [
            scene("Base", vec![item(1, "B", true)]),
            scene("Top", vec![nest(true)]),
            scene("One", vec![item(3, "A", true)]),
        ];
        assert_eq!(plan(&through, Some("Top")).unwrap().0, "B");
        assert_eq!(plan(&through, None).unwrap().0, "B");
        // On air decides, also against more scenes.
        let more = [
            &through[..],
            &[
                scene("Two", vec![item(4, "A", true)]),
                scene("Three", vec![item(5, "A", true)]),
            ],
        ]
        .concat();
        assert_eq!(plan(&more, None).unwrap().0, "A");
        assert_eq!(plan(&more, Some("Top")).unwrap().0, "B");

        // Groups are never edited: the one inside a group stays, and two of them are OBS's to sort out.
        let group = |id, source: &str| holding(id, "Set", "group", vec![item(1, source, true)]);
        let grouped = [
            scene("Live", vec![item(1, "A", true)]),
            scene("Grouped", vec![group(2, "B")]),
        ];
        assert_eq!(
            plan(&grouped, Some("Live")),
            Ok(("B".to_owned(), vec![replace("Live", 1)]))
        );
        // It is hidden in the group: the shown one's place goes to it.
        let set = holding(2, "Set", "group", vec![item(1, "B", false)]);
        let hidden = [scene("Live", vec![set, item(3, "A", true)])];
        assert_eq!(
            plan(&hidden, Some("Live")),
            Ok(("B".to_owned(), vec![replace("Live", 3)]))
        );
        let both = [
            scene("One", vec![group(1, "A")]),
            scene("Two", vec![group(2, "B")]),
        ];
        assert_eq!(
            plan(&both, None),
            Err((StatusCode::CONFLICT, "obs.extra_in_group"))
        );
        assert_eq!(
            drop_extras(&both, "C", &sources),
            Err((StatusCode::NOT_FOUND, "obs.not_found"))
        );
        assert_eq!(source_to_keep(&both, None, &[]), None);
        // The one confirmed stays, also when the scene on air would choose the other by now.
        assert_eq!(
            drop_extras(&scenes, "A", &sources),
            Ok(vec![remove("Both", 2), replace("Only B", 4)])
        );
    }

    #[test]
    fn overlay_paths_are_checked() {
        assert!(valid_overlay(
            "/overlay/leaderboard/?board=bits&period=stream"
        ));
        for bad in [
            "/api/admin/obs",
            "/overlay/chat/ x",
            "/overlay/\nchat",
            "overlay/chat/",
            "/overlay/../admin/",
            "/overlay/%2e%2e/admin/",
            "/overlay/a%2Fb/",
            "/overlay/a\\b/",
            "/overlay/./chat/",
            "/overlay/chat/#top",
            "/overlay/chat/?a=1#top",
        ] {
            assert!(!valid_overlay(bad), "{bad}");
        }
    }

    #[test]
    fn host_validation() {
        assert!(valid_host("127.0.0.1"));
        assert!(valid_host("obs-pc.local"));
        assert!(!valid_host(""));
        assert!(!valid_host("evil.example/path"));
        assert!(!valid_host("user@host"));
        assert!(!valid_host("host:1234"));
        assert!(!valid_host(&"a".repeat(254)));
    }
}
