//! Twitch sign-in with the Device Code Flow (public client, no client secret) and single-flight token refresh.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use bytes::Bytes;
use http::{Method, Request, header};
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{secrets::SecretStore, tls::HttpsClient};

pub const OAUTH_BASE: &str = "https://id.twitch.tv/oauth2";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// How long a device code can be used (Twitch documents 30 minutes).
const DEVICE_CODE_LIFETIME: Duration = Duration::from_secs(30 * 60);
/// How long to poll for a device code: what Twitch says, but never longer than a device code lives.
fn code_lifetime(expires_in_secs: u64) -> Duration {
    Duration::from_secs(expires_in_secs).min(DEVICE_CODE_LIFETIME)
}

/// A Twitch request with no answer by then fails as unreachable, so a dead connection (sleep, a network switch)
/// never holds the refresh lock or EventSub forever.
pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// The most of a Twitch response body that is read; its answers are a few KB, so more is a broken or hostile peer.
pub(super) const MAX_BODY: usize = 1024 * 1024;

/// Reads a response body up to [`MAX_BODY`]: a longer one is [`AuthError::InvalidResponse`], not read into memory.
pub(super) async fn read_body(
    body: impl BodyExt<Data = Bytes, Error: Into<Box<dyn std::error::Error + Send + Sync>>>,
) -> Result<Bytes, AuthError> {
    match Limited::new(body, MAX_BODY).collect().await {
        Ok(body) => Ok(body.to_bytes()),
        Err(e) if e.downcast_ref::<LengthLimitError>().is_some() => Err(AuthError::InvalidResponse),
        Err(_) => Err(AuthError::Unreachable),
    }
}

/// How many times a finished sign-in asks whose token it got before giving up.
const IDENTIFY_ATTEMPTS: u32 = 5;

/// Stable error codes; the admin UI translates them.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("twitch.client_id_required")]
    ClientIdRequired,
    #[error("twitch.sign_in_required")]
    SignInRequired,
    #[error("twitch.sign_in_expired")]
    SignInExpired,
    #[error("twitch.sign_in_refused")]
    SignInRefused,
    #[error("twitch.unreachable")]
    Unreachable,
    #[error("twitch.invalid_response")]
    InvalidResponse,
    #[error("twitch.storage_failed")]
    StorageFailed,
    /// The sign-in was for an account that may not use this slot.
    #[error("twitch.bot_same_account")]
    SameAccount,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct DeviceLogin {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in_secs: u64,
}

/// What the admin UI may see; never contains tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AuthStatus {
    SignedOut,
    Pending {
        user_code: String,
        verification_uri: String,
        /// When the code stops working (Unix time, ms), for the countdown beside it.
        expires_at_ms: u64,
    },
    SignedIn {
        user_id: String,
        login: String,
    },
    Failed {
        code: String,
    },
}

#[derive(Clone)]
pub struct Token {
    pub access: SecretString,
    refresh: SecretString,
    pub user_id: String,
    pub login: String,
    pub scopes: Vec<String>,
}

/// Serialized form kept only in the secret store.
#[derive(Serialize, Deserialize)]
struct StoredToken {
    /// The app registration the token was issued to; empty for tokens stored before this field existed.
    #[serde(default)]
    client_id: String,
    access_token: String,
    refresh_token: String,
    user_id: String,
    login: String,
    scopes: Vec<String>,
}

impl Token {
    fn to_stored(&self, client_id: &str) -> StoredToken {
        StoredToken {
            client_id: client_id.into(),
            access_token: self.access.expose_secret().into(),
            refresh_token: self.refresh.expose_secret().into(),
            user_id: self.user_id.clone(),
            login: self.login.clone(),
            scopes: self.scopes.clone(),
        }
    }

    fn from_stored(s: StoredToken) -> Self {
        Self {
            access: s.access_token.into(),
            refresh: s.refresh_token.into(),
            user_id: s.user_id,
            login: s.login,
            scopes: s.scopes,
        }
    }
}

#[derive(Deserialize)]
struct DeviceResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: u64,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
}

#[derive(Deserialize)]
struct ValidateResponse {
    user_id: String,
    login: String,
    #[serde(default)]
    scopes: Vec<String>,
}

#[derive(Deserialize)]
struct ErrorResponse {
    #[serde(default)]
    message: String,
}

#[derive(Default)]
struct State {
    token: Option<Token>,
    status_override: Option<AuthStatus>,
    /// Bumped on every new login or logout so a stale polling task cannot overwrite newer state.
    generation: u64,
}

struct Inner {
    client_id: String,
    /// A sign-in without all of these counts as `twitch.scopes_missing`.
    required: &'static [&'static str],
    oauth_base: String,
    http: HttpsClient,
    store: Arc<dyn SecretStore>,
    state: Mutex<State>,
    refresh_lock: tokio::sync::Mutex<()>,
    helix_resets: Mutex<HashMap<String, tokio::time::Instant>>,
    /// Signed-in user ID; adapters such as EventSub watch it to connect after login and stop after logout.
    account: tokio::sync::watch::Sender<Option<String>>,
    /// Ticks whenever `status` or the token may have changed (a sign-in step, a refresh, a logout).
    changes: tokio::sync::watch::Sender<()>,
}

#[derive(Clone)]
pub struct TwitchAuth(Arc<Inner>);

impl TwitchAuth {
    /// Loads a previously stored token; an unreadable entry, a missing Client ID or a token issued to another
    /// Client ID counts as signed out. The entry itself is left alone, so nothing is deleted by mistake.
    pub fn new(
        client_id: String,
        oauth_base: &str,
        http: HttpsClient,
        store: Arc<dyn SecretStore>,
    ) -> Self {
        Self::requiring(super::MVP_SCOPES, client_id, oauth_base, http, store)
    }

    /// Like [`Self::new`], for a second account that needs other scopes than the broadcaster's.
    pub fn requiring(
        required: &'static [&'static str],
        client_id: String,
        oauth_base: &str,
        http: HttpsClient,
        store: Arc<dyn SecretStore>,
    ) -> Self {
        let token = store
            .read()
            .ok()
            .flatten()
            .and_then(|json| serde_json::from_str::<StoredToken>(&json).ok())
            .filter(|t| {
                !client_id.is_empty() && (t.client_id.is_empty() || t.client_id == client_id)
            })
            .map(Token::from_stored);
        let account = tokio::sync::watch::Sender::new(token.as_ref().map(|t| t.user_id.clone()));
        Self(Arc::new(Inner {
            client_id,
            required,
            oauth_base: oauth_base.trim_end_matches('/').into(),
            http,
            store,
            state: Mutex::new(State {
                token,
                ..State::default()
            }),
            refresh_lock: tokio::sync::Mutex::new(()),
            helix_resets: Mutex::default(),
            account,
            changes: tokio::sync::watch::Sender::new(()),
        }))
    }

    pub fn client_id(&self) -> &str {
        &self.0.client_id
    }

    /// Changes whenever the user signs in or out.
    pub fn account(&self) -> tokio::sync::watch::Receiver<Option<String>> {
        self.0.account.subscribe()
    }

    /// Ticks whenever [`Self::status`], the token or its scopes may have changed.
    pub fn changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.0.changes.subscribe()
    }

    fn changed(&self) {
        self.0.changes.send_replace(());
    }

    pub fn token(&self) -> Option<Token> {
        self.0.state.lock().unwrap().token.clone()
    }

    pub(super) fn helix_wait(&self, user_id: &str) -> Option<Duration> {
        let now = tokio::time::Instant::now();
        let mut resets = self.0.helix_resets.lock().unwrap();
        resets.retain(|_, until| *until > now);
        resets.get(user_id).map(|until| *until - now)
    }

    pub(super) fn pause_helix(&self, user_id: &str, wait: Duration) {
        let until = tokio::time::Instant::now() + wait;
        let mut resets = self.0.helix_resets.lock().unwrap();
        let reset = resets.entry(user_id.into()).or_insert(until);
        *reset = (*reset).max(until);
    }

    pub fn status(&self) -> AuthStatus {
        let state = self.0.state.lock().unwrap();
        if let Some(s) = &state.status_override {
            return s.clone();
        }
        match &state.token {
            // Still signed in (chat keeps working), but the newer scopes need one more sign-in.
            Some(t)
                if !self
                    .0
                    .required
                    .iter()
                    .all(|s| t.scopes.iter().any(|g| g == s)) =>
            {
                AuthStatus::Failed {
                    code: "twitch.scopes_missing".into(),
                }
            }
            Some(t) => AuthStatus::SignedIn {
                user_id: t.user_id.clone(),
                login: t.login.clone(),
            },
            None => AuthStatus::SignedOut,
        }
    }

    /// Whether Twitch knows `client_id`: a device-code request is the cheapest call it refuses for an unknown client
    /// (400); the code is thrown away and this sign-in is left as it is. Not reaching Twitch is an error, not a no.
    pub async fn client_id_known(&self, client_id: &str) -> Result<bool, AuthError> {
        let (status, _) = self
            .form(
                "device",
                &[
                    ("client_id", client_id),
                    ("scopes", toolkit_core::twitch::scopes::USER_READ_CHAT),
                ],
            )
            .await?;
        match status {
            200..=299 => Ok(true),
            400 => Ok(false),
            _ => Err(AuthError::InvalidResponse),
        }
    }

    /// Starts the Device Code Flow and polls in the background until the user approves or the code expires.
    pub async fn start_login(&self, scopes: &[&str]) -> Result<DeviceLogin, AuthError> {
        self.start_login_refusing(scopes, None).await
    }

    /// Like [`Self::start_login`], but an approval by the account `refused` fails as [`AuthError::SameAccount`]
    /// without storing anything.
    pub async fn start_login_refusing(
        &self,
        scopes: &[&str],
        refused: Option<String>,
    ) -> Result<DeviceLogin, AuthError> {
        if self.0.client_id.is_empty() {
            return Err(AuthError::ClientIdRequired);
        }
        // This attempt's number, taken before asking Twitch, so a logout or a newer login meanwhile wins over its
        // answer; the code an older attempt showed goes away at once.
        let generation = {
            let mut state = self.0.state.lock().unwrap();
            state.generation += 1;
            state.status_override = None;
            state.generation
        };
        self.changed();
        let scope_list = scopes.join(" ");
        let (status, body) = self
            .form(
                "device",
                &[("client_id", &self.0.client_id), ("scopes", &scope_list)],
            )
            .await?;
        if is_temporary(status) {
            return Err(AuthError::Unreachable);
        }
        if !(200..300).contains(&status) {
            return Err(AuthError::SignInRefused);
        }
        let device: DeviceResponse = parse(&body)?;
        let login = DeviceLogin {
            user_code: device.user_code.clone(),
            verification_uri: device.verification_uri.clone(),
            expires_in_secs: device.expires_in,
        };

        {
            let mut state = self.0.state.lock().unwrap();
            if state.generation != generation {
                // Superseded while Twitch answered: nothing shows this code or asks for its token.
                return Err(AuthError::SignInExpired);
            }
            let expires_at = std::time::SystemTime::now() + code_lifetime(device.expires_in);
            state.status_override = Some(AuthStatus::Pending {
                user_code: device.user_code,
                verification_uri: device.verification_uri,
                expires_at_ms: expires_at
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as u64),
            });
        }
        self.changed();
        let auth = self.clone();
        tokio::spawn(async move {
            let result = auth
                .poll(
                    &device.device_code,
                    &scope_list,
                    device.interval,
                    device.expires_in,
                    generation,
                    refused,
                )
                .await;
            let mut state = auth.0.state.lock().unwrap();
            if state.generation == generation {
                state.status_override = result.err().map(|e| AuthStatus::Failed {
                    code: e.to_string(),
                });
            }
            drop(state);
            auth.changed();
        });
        Ok(login)
    }

    async fn poll(
        &self,
        device_code: &str,
        scopes: &str,
        interval_secs: u64,
        expires_in_secs: u64,
        generation: u64,
        refused: Option<String>,
    ) -> Result<(), AuthError> {
        let deadline = tokio::time::Instant::now() + code_lifetime(expires_in_secs);
        // Never faster than once a second, whatever Twitch sends.
        let interval = Duration::from_secs(interval_secs.max(1));
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() {
                break;
            }
            tokio::time::sleep(interval.min(left)).await;
            // Superseded by a logout or a newer login: no more questions to Twitch.
            if self.0.state.lock().unwrap().generation != generation {
                return Ok(());
            }
            if tokio::time::Instant::now() >= deadline {
                break;
            }
            let fields = [
                ("client_id", self.0.client_id.as_str()),
                ("scopes", scopes),
                ("device_code", device_code),
                ("grant_type", DEVICE_GRANT),
            ];
            let (status, body) = match self.form("token", &fields).await {
                // A dropped connection or a Twitch outage: the code still works, so ask again next round.
                Err(AuthError::Unreachable) => continue,
                Ok((status, _)) if is_temporary(status) => continue,
                result => result?,
            };
            if (200..300).contains(&status) {
                let tokens: TokenResponse = parse(&body)?;
                let identity = self.identify(&tokens.access_token, interval).await?;
                if refused.as_ref() == Some(&identity.user_id) {
                    return Err(AuthError::SameAccount);
                }
                let token = Token {
                    access: tokens.access_token.into(),
                    refresh: tokens.refresh_token.into(),
                    user_id: identity.user_id,
                    login: identity.login,
                    scopes: identity.scopes,
                };
                // After any refresh in flight, so the refresh can never write over this newer login.
                let _refreshing = self.0.refresh_lock.lock().await;
                if self.0.state.lock().unwrap().generation != generation {
                    return Ok(()); // superseded by a newer login or a logout
                }
                self.persist(&token).await?;
                let user_id = token.user_id.clone();
                let superseded = {
                    let mut state = self.0.state.lock().unwrap();
                    let superseded = state.generation != generation;
                    if !superseded {
                        state.token = Some(token);
                        // Under the lock, so a logout cannot slip in between and be announced before this.
                        self.0.account.send_replace(Some(user_id));
                    }
                    superseded
                };
                if superseded {
                    // A logout, a cancel or a newer login ran while the token was being written.
                    self.restore_store().await;
                    return Ok(());
                }
                self.changed();
                return Ok(());
            }
            let error: ErrorResponse = serde_json::from_slice(&body).unwrap_or(ErrorResponse {
                message: String::new(),
            });
            if error.message != "authorization_pending" {
                return Err(AuthError::SignInRefused);
            }
        }
        Err(AuthError::SignInExpired)
    }

    /// Refreshes after Twitch rejected `rejected_access`. Only one refresh runs at a time; callers that waited
    /// behind it see the token already changed and return without spending the single-use refresh token again.
    /// The result is kept only while `rejected_access` is still the token in use: never over a logout or a newer
    /// login. A sign-in started meanwhile keeps waiting for its own approval.
    ///
    /// Runs as its own task: the request spends the single-use refresh token, so the new pair must be kept and
    /// stored even when the caller stops waiting.
    pub async fn refresh(&self, rejected_access: &str) -> Result<(), AuthError> {
        let auth = self.clone();
        let rejected_access = rejected_access.to_owned();
        tokio::spawn(async move { auth.run_refresh(&rejected_access).await })
            .await
            .unwrap_or(Err(AuthError::InvalidResponse))
    }

    async fn run_refresh(&self, rejected_access: &str) -> Result<(), AuthError> {
        let _guard = self.0.refresh_lock.lock().await;
        let token = self.0.state.lock().unwrap().token.clone();
        let token = token.ok_or(AuthError::SignInRequired)?;
        if token.access.expose_secret() != rejected_access {
            return Ok(());
        }
        let still_current = |state: &State| {
            state
                .token
                .as_ref()
                .is_some_and(|t| t.access.expose_secret() == rejected_access)
        };
        let fields = [
            ("client_id", self.0.client_id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", token.refresh.expose_secret()),
        ];
        let (status, body) = self.form("token", &fields).await?;
        if matches!(status, 400 | 401) {
            let mut state = self.0.state.lock().unwrap();
            if still_current(&state) {
                state.token = None;
                if let Err(e) = self.0.store.delete() {
                    tracing::error!(code = "twitch.storage_failed", error = %e, "rejected token left stored");
                }
                self.0.account.send_replace(None);
                drop(state);
                self.changed();
            }
            return Err(AuthError::SignInRequired);
        }
        // Twitch is down or busy, not refusing: whoever asked can try again.
        if is_temporary(status) {
            return Err(AuthError::Unreachable);
        }
        if !(200..300).contains(&status) {
            return Err(AuthError::InvalidResponse);
        }
        let tokens: TokenResponse = parse(&body)?;
        let updated = Token {
            access: tokens.access_token.into(),
            refresh: tokens.refresh_token.into(),
            ..token
        };
        {
            let mut state = self.0.state.lock().unwrap();
            if !still_current(&state) {
                return Err(AuthError::SignInRequired); // signed out while refreshing
            }
            // The old refresh token is already spent: keep the new pair in memory even if persisting fails.
            state.token = Some(updated.clone());
        }
        self.changed();
        let persisted = self.persist(&updated).await;
        self.undo_write(&self.0.state.lock().unwrap());
        persisted
    }

    /// Called after writing a token that a logout may have superseded: if the user is now signed out, the entry
    /// just written must not survive. A newer login keeps its own entry.
    fn undo_write(&self, state: &State) {
        if state.token.is_none()
            && let Err(e) = self.0.store.delete()
        {
            tracing::error!(code = "twitch.storage_failed", error = %e, "signed-out token left stored");
        }
    }

    /// Puts the secret store back in line with memory after writing a token that was superseded meanwhile: the
    /// token still held is written back (a cancelled sign-in leaves the earlier one), or the entry goes when none
    /// is held; when that write fails, the entry goes too. Runs under the refresh lock, so no refresh changes the held token in between.
    async fn restore_store(&self) {
        let held = self.0.state.lock().unwrap().token.clone();
        if let Some(token) = held
            && self.persist(&token).await.is_err()
        {
            // The earlier token could not be put back: the cancelled one must not stay, or the next start signs in
            // as it. Deleting signs the broadcaster out after a restart.
            tracing::error!(
                code = "twitch.storage_failed",
                "cancelled sign-in's token could not be replaced, removing it"
            );
            if let Err(e) = self.0.store.delete() {
                tracing::error!(code = "twitch.storage_failed", error = %e, "cancelled sign-in's token left stored");
            }
        }
        // A logout may have run during that write.
        self.undo_write(&self.0.state.lock().unwrap());
    }

    /// Gives up the sign-in that is waiting for approval; a token already held stays.
    pub fn cancel_login(&self) {
        let mut state = self.0.state.lock().unwrap();
        state.generation += 1;
        state.status_override = None;
        drop(state);
        self.changed();
    }

    /// Asks Twitch whether the token still works, so a revoked grant shows before the token is next needed: a rejected
    /// one goes through [`Self::refresh`], which signs out when the refresh is refused too.
    pub async fn revalidate(&self) -> Result<(), AuthError> {
        let Some(token) = self.token() else {
            return Ok(());
        };
        let access = token.access.expose_secret();
        match self.validate(access).await? {
            Some(_) => Ok(()),
            None => self.refresh(access).await,
        }
    }

    /// Signs out in memory at once; fails with [`AuthError::StorageFailed`] when the stored token could not be
    /// deleted, which would sign in again on the next start.
    pub fn logout(&self) -> Result<(), AuthError> {
        let mut state = self.0.state.lock().unwrap();
        state.token = None;
        state.status_override = None;
        state.generation += 1;
        let deleted = self.0.store.delete();
        self.0.account.send_replace(None);
        drop(state);
        self.changed();
        deleted.map_err(|e| {
            tracing::error!(code = "twitch.storage_failed", error = %e, "stored token not deleted");
            AuthError::StorageFailed
        })
    }

    /// Writes the token to the secret store, retrying briefly before giving up. Credential Manager calls block,
    /// so they run on the blocking pool instead of an async worker.
    async fn persist(&self, token: &Token) -> Result<(), AuthError> {
        let json = serde_json::to_string(&token.to_stored(&self.0.client_id))
            .map_err(|_| AuthError::StorageFailed)?;
        let store = self.0.store.clone();
        tokio::task::spawn_blocking(move || {
            for attempt in 0..3 {
                if attempt > 0 {
                    std::thread::sleep(Duration::from_millis(50));
                }
                if store.write(&json).is_ok() {
                    return Ok(());
                }
            }
            Err(AuthError::StorageFailed)
        })
        .await
        .map_err(|_| AuthError::StorageFailed)?
    }

    /// Asks whose token a finished sign-in got. The device code is spent once Twitch hands out tokens, so a
    /// temporary failure is retried here with the tokens in hand instead of polling again.
    async fn identify(
        &self,
        access: &str,
        interval: Duration,
    ) -> Result<ValidateResponse, AuthError> {
        let mut attempt = 1;
        loop {
            match self.validate(access).await {
                Err(AuthError::Unreachable) if attempt < IDENTIFY_ATTEMPTS => {
                    attempt += 1;
                    tokio::time::sleep(interval).await;
                }
                result => return result?.ok_or(AuthError::InvalidResponse),
            }
        }
    }

    /// `Ok(None)` when Twitch rejects the token; a temporary failure counts as unreachable.
    async fn validate(&self, access: &str) -> Result<Option<ValidateResponse>, AuthError> {
        let req = Request::builder()
            .uri(format!("{}/validate", self.0.oauth_base))
            .header(header::AUTHORIZATION, format!("OAuth {access}"))
            .body(Full::new(Bytes::new()))
            .map_err(|_| AuthError::InvalidResponse)?;
        let (status, body) = self.send(req).await?;
        match status {
            401 => Ok(None),
            200..=299 => Ok(Some(parse(&body)?)),
            status if is_temporary(status) => Err(AuthError::Unreachable),
            _ => Err(AuthError::InvalidResponse),
        }
    }

    async fn form(
        &self,
        endpoint: &str,
        fields: &[(&str, &str)],
    ) -> Result<(u16, Bytes), AuthError> {
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish();
        let req = Request::builder()
            .method(Method::POST)
            .uri(format!("{}/{endpoint}", self.0.oauth_base))
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Full::new(Bytes::from(body)))
            .map_err(|_| AuthError::InvalidResponse)?;
        self.send(req).await
    }

    async fn send(&self, req: Request<Full<Bytes>>) -> Result<(u16, Bytes), AuthError> {
        tokio::time::timeout(REQUEST_TIMEOUT, async {
            let res = self
                .0
                .http
                .request(req)
                .await
                .map_err(|_| AuthError::Unreachable)?;
            let status = res.status().as_u16();
            let body = read_body(res.into_body()).await?;
            Ok((status, body))
        })
        .await
        .map_err(|_| AuthError::Unreachable)?
    }
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, AuthError> {
    serde_json::from_slice(body).map_err(|_| AuthError::InvalidResponse)
}

/// The fake Twitch's broadcaster (`crates/fakes` keeps the same values; its tests check they match).
pub const FAKE_USER_ID: &str = "1000";
pub const FAKE_LOGIN: &str = "fake_streamer";

/// Whether the same request can work later: Twitch is down (5xx) or asks to slow down (429).
fn is_temporary(status: u16) -> bool {
    status == 429 || (500..600).contains(&status)
}

/// A stored token for the fake Twitch (`crates/fakes`) only: its broadcaster, every scope the app asks for and no
/// Client ID, so any Client ID accepts it. Never written for a real account.
pub fn fake_stored_token() -> String {
    let token = StoredToken {
        client_id: String::new(),
        access_token: "fake-access".into(),
        refresh_token: "fake-refresh".into(),
        user_id: FAKE_USER_ID.into(),
        login: FAKE_LOGIN.into(),
        scopes: super::MVP_SCOPES
            .iter()
            .chain(super::FEATURE_SCOPES)
            .map(|s| s.to_string())
            .collect(),
    };
    serde_json::to_string(&token).expect("a stored token serializes")
}

#[cfg(test)]
mod tests;
