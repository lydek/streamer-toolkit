use super::*;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct Overview {
    client_id: String,
    status: AuthStatus,
    /// The EventSub session is connected and subscribed (chat, alerts, redemptions arrive).
    eventsub_connected: bool,
    /// Twitch's first-chat mark can be read (anonymous IRC joined); otherwise 第一次聊天 is the toolkit's first
    /// sighting of the viewer.
    irc_connected: bool,
    /// The scopes the current sign-in granted; empty while signed out. Features check theirs against it.
    scopes: Vec<String>,
    /// Present while a chat record or moderation update is waiting for storage to recover.
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_write_delayed: Option<bool>,
    /// Storage operations refused since launch after the bounded chat queue filled.
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_missed_writes: Option<u64>,
    /// 機器人帳號; absent while never set up and no sign-in failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    bot_account: Option<BotAccountStatus>,
}

#[utoipa::path(get, path = "/api/admin/twitch", tag = "admin", responses((status = 200, body = Overview)))]
pub(super) async fn twitch_overview(State(s): State<Arc<AdminState>>) -> Json<Overview> {
    Json(overview(&s).await)
}

async fn overview(s: &AdminState) -> Overview {
    let twitch = s.twitch.read().await;
    // Awaited first: the struct below holds locks no await may cross.
    let bot_account = bot_account::status(&*s.bot_auth.read().await, &s.data_dir, &s.bot_refused);
    Overview {
        client_id: twitch.client_id().to_owned(),
        status: twitch.status(),
        eventsub_connected: s.eventsub_connected.lock().unwrap().1,
        irc_connected: s.irc_connected.lock().unwrap().1,
        scopes: twitch.token().map(|t| t.scopes).unwrap_or_default(),
        chat_write_delayed: s.chat.write_delayed().then_some(true),
        chat_missed_writes: Some(s.chat.missed_writes()).filter(|n| *n > 0),
        bot_account,
    }
}

const STATUS_EVENT: &str = "twitch.status";
const STATUS_VERSION: u32 = 1;
/// A burst of changes (many missed chat writes at once) becomes one event.
const STATUS_SETTLE: Duration = Duration::from_millis(100);

/// A `twitch.status` event exactly as `/ws/admin` sends it whenever the Twitch overview changes (the same body as
/// `GET /api/admin/twitch`). Admin only: overlay sockets never get it.
// The bus serializes its own envelope; a test keeps this type in step with it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TwitchStatusEvent {
    id: String,
    #[serde(rename = "type")]
    event_type: TwitchStatusType,
    version: u32,
    seq: u64,
    occurred_at: String,
    source: Source,
    payload: Overview,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
enum TwitchStatusType {
    #[serde(rename = "twitch.status")]
    TwitchStatus,
}

/// Publishes `twitch.status` now and again whenever the overview changes: a sign-in step, a refresh or logout
/// (`TwitchAuth::changes`), chat storage falling behind (`ChatService::write_changes`), a connection or the Client ID
/// (`AdminState::status_changed`). Retained, so every snapshot carries the latest. Needs a Tokio runtime.
pub(crate) fn publish_twitch_status(s: Arc<AdminState>, bus: Arc<toolkit_core::bus::EventBus>) {
    bus.retain(STATUS_EVENT, 1);
    tokio::spawn(async move {
        let mut chat = s.chat.write_changes();
        let mut status = s.status_changes();
        let mut refused = s.bot_refused.subscribe();
        let mut last: Option<Overview> = None;
        loop {
            // Subscribed (or marked seen) before reading, so a change while reading is not missed.
            let mut auth = s.twitch.read().await.changes();
            let mut bot = s.bot_auth.read().await.changes();
            status.borrow_and_update();
            chat.borrow_and_update();
            refused.borrow_and_update();
            let now = overview(&s).await;
            if last.as_ref() != Some(&now) {
                bus.publish(toolkit_core::bus::Event {
                    id: uuid::Uuid::now_v7().to_string(),
                    event_type: STATUS_EVENT,
                    version: STATUS_VERSION,
                    occurred_at: toolkit_core::time::millis(toolkit_core::time::Timestamp::now()),
                    source: Source::System,
                    payload: serde_json::to_value(&now).expect("overview serializes"),
                });
                last = Some(now);
            }
            // A replaced sign-in ends its signal at once; the next turn follows the new one.
            tokio::select! {
                _ = auth.changed() => {}
                _ = bot.changed() => {}
                _ = chat.changed() => {}
                _ = status.changed() => {}
                _ = refused.changed() => {}
            }
            tokio::time::sleep(STATUS_SETTLE).await;
        }
    });
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct ClientIdBody {
    client_id: String,
}

/// Twitch Client IDs are short ASCII alphanumerics; anything else is rejected before it reaches settings.
fn valid_client_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

#[utoipa::path(
    put,
    path = "/api/admin/twitch/client-id",
    tag = "admin",
    request_body = ClientIdBody,
    responses(
        (status = 204),
        (status = 400, description = "`admin.invalid_client_id`, or `twitch.unknown_client_id` when Twitch does not know it", body = ErrorBody),
        (status = 500, body = ErrorBody),
        (status = 502, description = "Twitch could not be reached to check it", body = ErrorBody),
    )
)]
pub(super) async fn set_client_id(
    State(s): State<Arc<AdminState>>,
    Json(body): Json<ClientIdBody>,
) -> Response {
    let client_id = body.client_id.trim().to_owned();
    if !valid_client_id(&client_id) {
        return error(StatusCode::BAD_REQUEST, "admin.invalid_client_id");
    }
    if s.twitch.read().await.client_id() == client_id {
        return StatusCode::NO_CONTENT.into_response();
    }
    // Asked before saving, so a mistyped ID is turned down with a reason; no lock is held while Twitch answers.
    let check = s.twitch.read().await.clone();
    match check.client_id_known(&client_id).await {
        Ok(true) => {}
        Ok(false) => return error(StatusCode::BAD_REQUEST, "twitch.unknown_client_id"),
        Err(e) => return auth_error(e),
    }
    // A shortcut still pausing with the old ID ends first, so it adds nothing to the list cleared below.
    let _pause = s.reward_pause.lock().await;
    // Write lock now so two saves cannot interleave; an unchanged ID keeps the current sign-in.
    let mut twitch = s.twitch.write().await;
    if twitch.client_id() == client_id {
        return StatusCode::NO_CONTENT.into_response();
    }
    let saved = settings::update(&s.data_dir, |set| {
        set.twitch_client_id = client_id.clone();
        // Only the app registration that made a reward can resume it.
        set.hotkey_paused_rewards.clear();
    });
    if saved.is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    // Tokens belong to the previous app registration, so a new Client ID starts signed out.
    let _ = twitch.logout();
    *twitch = TwitchAuth::new(
        client_id,
        &s.endpoints.oauth,
        s.http.clone(),
        s.secrets.clone(),
    );
    // The bot's tokens belong to it too; who the bot is stays, so it reads as 需重新登入.
    let mut bot = s.bot_auth.write().await;
    let _ = bot.logout();
    *bot = bot_account::bot_auth(
        twitch.client_id().to_owned(),
        &s.endpoints.oauth,
        s.http.clone(),
        s.bot_secrets.clone(),
    );
    drop(bot);
    // The rewards the toolkit manages belong to the app registration, so the same account's list is read again.
    s.forget_rewards();
    s.start_eventsub(twitch.clone());
    s.status_changed.send_replace(());
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct LoginBody {
    /// Every scope the streamer picked, which replaces the saved feature scopes once Twitch grants them. The base
    /// scopes are always asked for, listed here or not; each entry must be a base scope or in `FEATURE_SCOPES`.
    /// Absent: the saved feature scopes.
    #[serde(default)]
    scopes: Option<Vec<String>>,
}

#[utoipa::path(
    post,
    path = "/api/admin/twitch/login",
    tag = "admin",
    request_body(content = Option<LoginBody>, description = "Absent, or without `scopes`: sign in with the base and the saved feature scopes."),
    responses(
        (status = 200, body = DeviceLogin),
        (status = 400, description = "`twitch.unknown_scope`, or a sign-in error", body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 500, description = "`settings.save_failed`", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn login(
    State(s): State<Arc<AdminState>>,
    body: Option<Json<LoginBody>>,
) -> Response {
    let picked = body.and_then(|Json(b)| b.scopes);
    let known = |x: &str| MVP_SCOPES.contains(&x) || FEATURE_SCOPES.contains(&x);
    if picked.iter().flatten().any(|x| !known(x)) {
        return error(StatusCode::BAD_REQUEST, "twitch.unknown_scope");
    }
    let wanted = picked.unwrap_or_else(|| settings::load(&s.data_dir).twitch_scopes);
    // The base scopes cannot be left out; saved scopes outside the list (an edited settings.json) are left out
    // rather than sent to Twitch.
    let mut scopes: Vec<&str> = MVP_SCOPES.to_vec();
    for x in wanted.iter().map(String::as_str) {
        if FEATURE_SCOPES.contains(&x) && !scopes.contains(&x) {
            scopes.push(x);
        }
    }
    let twitch = s.twitch.read().await.clone();
    // Subscribed before the flow starts, so a sign-in that finishes at once is still seen.
    let account = twitch.account();
    match twitch.start_login(&scopes).await {
        Ok(device) => {
            let wait = Duration::from_secs(device.expires_in_secs);
            tokio::spawn(keep_granted_scopes(
                s.data_dir.clone(),
                twitch,
                account,
                wait,
            ));
            Json(device).into_response()
        }
        Err(e) => auth_error(e),
    }
}

/// Once the sign-in finishes, saves the feature scopes Twitch granted, in place of the old ones, for every later
/// sign-in: one that left a scope out drops it. A sign-in that is declined or expires changes nothing, so a feature
/// never counts as granted before it is.
async fn keep_granted_scopes(
    data_dir: PathBuf,
    twitch: TwitchAuth,
    mut account: tokio::sync::watch::Receiver<Option<String>>,
    wait: Duration,
) {
    if !matches!(
        tokio::time::timeout(wait, account.changed()).await,
        Ok(Ok(()))
    ) {
        return;
    }
    // A logout (or a new Client ID) meanwhile also changes the account, but leaves no sign-in: nothing to keep.
    let Some(token) = twitch.token() else {
        return;
    };
    let granted: Vec<String> = token
        .scopes
        .into_iter()
        .filter(|x| FEATURE_SCOPES.contains(&x.as_str()))
        .collect();
    let mut kept = settings::load(&data_dir).twitch_scopes;
    kept.sort();
    let mut now = granted.clone();
    now.sort();
    if kept == now {
        return;
    }
    let saved = settings::update(&data_dir, |set| set.twitch_scopes = granted);
    if let Err(e) = saved {
        tracing::warn!(error = %e, "could not keep the granted Twitch scopes");
    }
}

#[utoipa::path(
    post,
    path = "/api/admin/twitch/logout",
    tag = "admin",
    responses(
        (status = 204),
        (status = 500, description = "`twitch.storage_failed`: signed out, but the stored token could not be deleted, so the next start would sign in again", body = ErrorBody),
    )
)]
pub(super) async fn logout(State(s): State<Arc<AdminState>>) -> Response {
    match s.twitch.read().await.logout() {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => auth_error(e),
    }
}

/// Profile images for the stamp card overlay, from Helix Get Users with the broadcaster's sign-in.
pub(crate) struct TwitchProfiles {
    pub(crate) helix: String,
    pub(crate) http: HttpsClient,
    pub(crate) twitch: Arc<RwLock<TwitchAuth>>,
    pub(crate) data_dir: PathBuf,
}

impl TwitchProfiles {
    /// The broadcaster chose not to use Twitch: nothing is asked of it.
    fn unused(&self) -> bool {
        settings::load(&self.data_dir).unused(ExternalService::Twitch)
    }
}

impl checkin::ProfileImages for TwitchProfiles {
    fn profile_image<'a>(
        &'a self,
        twitch_user_id: &'a str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async move {
            if self.unused()
                || twitch_user_id.is_empty()
                || !twitch_user_id.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let auth = self.twitch.read().await.clone();
            let body = Helix::new(&self.helix, auth, self.http.clone())
                .get_json(&format!("/users?id={twitch_user_id}"))
                .await
                .ok()?;
            body["data"][0]["profile_image_url"]
                .as_str()
                .map(str::to_owned)
        })
    }

    fn profile_images<'a>(
        &'a self,
        ids: &'a [String],
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = toolkit_core::twitch::ProfileBatch> + Send + 'a>,
    > {
        Box::pin(async move {
            use std::time::Duration;

            if self.unused() {
                // Asked again later, in case the service is turned on.
                return Err(Duration::from_secs(60));
            }
            let query = ids
                .iter()
                .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
                .map(|id| format!("id={id}"))
                .collect::<Vec<_>>()
                .join("&");
            if query.is_empty() {
                return Ok(Default::default());
            }
            let auth = self.twitch.read().await.clone();
            let body = Helix::new(&self.helix, auth, self.http.clone())
                .get_json(&format!("/users?{query}"))
                .await
                .map_err(|err| match err {
                    HelixError::RateLimited(Some(wait)) => wait,
                    _ => Duration::from_secs(30),
                })?;
            Ok(body["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|user| {
                    Some((
                        user["id"].as_str()?.to_owned(),
                        user["profile_image_url"].as_str()?.to_owned(),
                    ))
                })
                .collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_id_validation() {
        assert!(valid_client_id("abc123XYZ"));
        assert!(!valid_client_id(""));
        assert!(!valid_client_id("has space"));
        assert!(!valid_client_id("<script>"));
        assert!(!valid_client_id(&"a".repeat(65)));
    }

    #[tokio::test]
    async fn nothing_is_looked_up_while_twitch_is_not_used() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        std::fs::write(
            dir.join("settings.json"),
            r#"{"services":{"unused":["twitch"],"parked":[]}}"#,
        )
        .unwrap();
        let http = integrations::tls::https_client(integrations::tls::client_config().unwrap());
        let auth = TwitchAuth::new(
            "cid".into(),
            "http://127.0.0.1:1",
            http.clone(),
            Arc::new(integrations::secrets::InMemory::default()),
        );
        let profiles = TwitchProfiles {
            helix: "http://127.0.0.1:1".into(),
            http,
            twitch: Arc::new(RwLock::new(auth)),
            data_dir: dir.clone(),
        };
        let ids = ["7".to_owned()];
        // A failed request would ask to wait 30 seconds; this one was never made.
        let batch = checkin::ProfileImages::profile_images(&profiles, &ids).await;
        assert_eq!(batch, Err(Duration::from_secs(60)));
    }
}
