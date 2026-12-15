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
pub(crate) use overlay_sources::own_overlay;
pub(crate) use routes::{command_response, console_routes, error_code, routes};

#[cfg(test)]
mod tests {
    use super::*;
    use super::{
        events::{STATE_EVENT, STATUS_EVENT},
        overlay_sources::{Hold, Via, free_name, hold, removable, sources_of, valid_overlay},
        routes::valid_host,
    };
    use integrations::{
        obs::ObsStatus,
        secrets::{SecretStore, SecretStoreError},
    };
    use std::{sync::Arc, time::Duration};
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
