//! 機器人帳號: a second Twitch account the chat bot can speak as, signed in with its own Device Code Flow and kept
//! in its own secret slot. `settings.json` remembers only who it is, so a lost sign-in reads as 需重新登入 rather than
//! as never set up, until the broadcaster signs it out.

use std::{path::Path, time::Duration};

use integrations::{
    secrets::SecretStore,
    tls::HttpsClient,
    twitch::{
        auth::{AuthStatus, TwitchAuth},
        helix::HelixError,
    },
};
use toolkit_core::settings::{BotAccount, ExternalService};

use super::{
    chat_send::{DropReason, Posted},
    *,
};

/// The bot only speaks.
use toolkit_core::twitch::scopes;
const BOT_SCOPES: &[&str] = &[scopes::USER_WRITE_CHAT];
/// How often the bot's token is checked: Twitch asks apps to validate hourly.
const REVALIDATE: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum BotAccountStatus {
    /// Never set up, or signed out by hand; `error`: why the last sign-in failed.
    SignedOut { error: Option<String> },
    Pending {
        user_code: String,
        verification_uri: String,
        /// Unix time, ms.
        expires_at_ms: u64,
    },
    SignedIn {
        login: String,
        error: Option<String>,
        /// Why Twitch refused the last message the account tried to send; gone at the next one that goes out.
        refusal: Option<BotRefusal>,
    },
    /// 需重新登入: set up, but without a working token.
    Expired {
        login: String,
        error: Option<String>,
    },
}

/// Why Twitch refused a message from the bot account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub(crate) struct BotRefusal {
    reason: RefusalReason,
    /// Twitch's own words, shown when the reason is not one the toolkit knows.
    message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RefusalReason {
    FollowersOnly,
    SubscribersOnly,
    EmoteOnly,
    SlowMode,
    /// The chat asks for a verified email or phone number.
    Verification,
    /// Twitch answered 403 without saying more.
    NotPermitted,
    Banned,
    TimedOut,
    Other,
}

impl BotRefusal {
    /// What a send says about the account: `None` when it says nothing (no network, rate limit, sign-in),
    /// `Some(None)` when the message went out.
    pub(crate) fn of(result: &Result<Posted, HelixError>) -> Option<Option<Self>> {
        let plain = |reason| {
            Some(Some(Self {
                reason,
                message: String::new(),
            }))
        };
        match result {
            Ok(Posted::Sent(_)) => Some(None),
            Ok(Posted::Dropped(why)) => Some(Some(Self::dropped(why.as_ref()))),
            Err(HelixError::Refused(403)) => plain(RefusalReason::NotPermitted),
            Err(HelixError::Refused(400)) => plain(RefusalReason::Other),
            Err(_) => None,
        }
    }

    // shortcut: matched by words, as Twitch does not list its drop reason codes; an unknown one shows Twitch's text.
    fn dropped(why: Option<&DropReason>) -> Self {
        use RefusalReason::*;
        let message = why.map(|w| w.message.clone()).unwrap_or_default();
        let said = why
            .map(|w| format!("{} {}", w.code, w.message).to_lowercase())
            .unwrap_or_default();
        let reason = [
            ("banned", Banned),
            ("timed_out", TimedOut),
            ("timedout", TimedOut),
            ("timed out", TimedOut),
            ("follower", FollowersOnly),
            ("subscriber", SubscribersOnly),
            ("subsonly", SubscribersOnly),
            ("emote", EmoteOnly),
            ("slow", SlowMode),
            ("verif", Verification),
        ]
        .into_iter()
        .find(|(word, _)| said.contains(word))
        .map_or(Other, |(_, reason)| reason);
        Self { reason, message }
    }
}

/// The last refusal and whose it is (the bot account's user ID).
pub(crate) type BotRefusals = tokio::sync::watch::Sender<Option<(String, BotRefusal)>>;

/// The bot account's sign-in, its secret slot and its last refusal: shared by the chat bot and the admin routes.
#[derive(Clone)]
pub(crate) struct BotAccountPorts {
    pub(crate) auth: Arc<tokio::sync::RwLock<TwitchAuth>>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) refused: BotRefusals,
    pub(crate) user: BotUser,
}

/// The bot account's Twitch user ID while it is set up (empty: none), kept in memory as every chat message asks.
pub(crate) type BotUser = Arc<Mutex<String>>;

pub(crate) fn bot_id(user: &BotUser) -> Option<String> {
    Some(user.lock().unwrap().clone()).filter(|id| !id.is_empty())
}

impl BotAccountPorts {
    pub(crate) fn new(
        data_dir: &Path,
        oauth: &str,
        http: HttpsClient,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        let saved = settings::load(data_dir);
        let user = saved.bot_account.map(|b| b.user_id).unwrap_or_default();
        let client_id = saved.twitch_client_id;
        let auth = bot_auth(client_id, oauth, http, secrets.clone());
        Self {
            auth: Arc::new(tokio::sync::RwLock::new(auth)),
            secrets,
            refused: Default::default(),
            user: Arc::new(Mutex::new(user)),
        }
    }
}

/// A sign-in for the bot account, also made again when the Client ID changes.
pub(super) fn bot_auth(
    client_id: String,
    oauth: &str,
    http: HttpsClient,
    secrets: Arc<dyn SecretStore>,
) -> TwitchAuth {
    TwitchAuth::requiring(BOT_SCOPES, client_id, oauth, http, secrets)
}

/// `None` while there is nothing to say: never set up and no sign-in failed.
pub(super) fn status(
    bot: &TwitchAuth,
    data_dir: &Path,
    refused: &BotRefusals,
) -> Option<BotAccountStatus> {
    let error = match bot.status() {
        AuthStatus::Pending {
            user_code,
            verification_uri,
            expires_at_ms,
        } => {
            return Some(BotAccountStatus::Pending {
                user_code,
                verification_uri,
                expires_at_ms,
            });
        }
        AuthStatus::Failed { code } => Some(code),
        AuthStatus::SignedOut | AuthStatus::SignedIn { .. } => None,
    };
    if let Some(token) = bot.token() {
        let refusal = refused
            .borrow()
            .as_ref()
            .filter(|(id, _)| *id == token.user_id)
            .map(|(_, refusal)| refusal.clone());
        return Some(BotAccountStatus::SignedIn {
            login: token.login,
            error,
            refusal,
        });
    }
    match settings::load(data_dir).bot_account {
        Some(marker) => Some(BotAccountStatus::Expired {
            login: marker.login,
            error,
        }),
        None => error.map(|e| BotAccountStatus::SignedOut { error: Some(e) }),
    }
}

impl AdminState {
    /// Brings the marker up to the token held, and signs the bot out when the broadcaster is that same account.
    async fn reconcile_bot(&self) {
        let streamer = self.twitch.read().await.token().map(|t| t.user_id);
        let bot = self.bot_auth.read().await.clone();
        let current = settings::load(&self.data_dir).bot_account;
        let held = bot.token().map(|t| t.user_id);
        let marked = current.as_ref().map(|m| m.user_id.clone());
        if streamer.is_some() && (streamer == held || (held.is_none() && streamer == marked)) {
            if let Err(e) = self.sign_bot_out().await {
                tracing::error!(code = %e, "the broadcaster's own account left as the bot");
            }
            return;
        }
        self.set_bot_user(held.or(marked));
        let stale = bot
            .token()
            .is_some_and(|t| current.is_none_or(|m| m.user_id != t.user_id || m.login != t.login));
        if !stale {
            return;
        }
        // Read again under the settings lock: a sign-out meanwhile must not be written back.
        let saved = settings::update(&self.data_dir, |s| {
            if let Some(t) = bot.token() {
                s.bot_account = Some(BotAccount {
                    login: t.login,
                    user_id: t.user_id,
                });
            }
        });
        match saved {
            Ok(_) => {
                self.status_changed.send_replace(());
            }
            Err(e) => {
                tracing::warn!(code = "settings.save_failed", error = %e, "bot account not remembered")
            }
        }
    }

    /// The account whose chat messages nothing acts on; kept in memory, as every chat message asks.
    fn set_bot_user(&self, id: Option<String>) {
        *self.bot_user.lock().unwrap() = id.unwrap_or_default();
    }

    /// The explicit sign-out: the token and the marker.
    async fn sign_bot_out(&self) -> Result<(), String> {
        let deleted = self.bot_auth.read().await.logout();
        self.set_bot_user(None);
        self.bot_refused.send_replace(None);
        settings::update(&self.data_dir, |s| s.bot_account = None)
            .map_err(|_| "settings.save_failed".to_owned())?;
        self.status_changed.send_replace(());
        deleted.map_err(|e| e.to_string())
    }
}

/// Asks Twitch whether the broadcaster's and the bot's tokens still work, unless Twitch is not used. Twitch wants
/// every user token validated hourly; a revoked grant shows as 需重新登入 now, not at the next failed call. Each
/// check runs on its own, so a slow one does not hold up the other or the watcher (a newly signed-in bot would
/// stay unexcluded).
async fn revalidate_tokens(
    data_dir: &Path,
    broadcaster: &RwLock<TwitchAuth>,
    bot: &RwLock<TwitchAuth>,
) {
    if settings::load(data_dir).unused(ExternalService::Twitch) {
        return;
    }
    for (who, auth) in [("broadcaster", broadcaster), ("bot", bot)] {
        let auth = auth.read().await.clone();
        tokio::spawn(async move {
            if let Err(e) = auth.revalidate().await {
                tracing::warn!(code = %e, "{who} account check failed");
            }
        });
    }
}

/// Keeps the marker current, and checks both tokens at startup and hourly while Twitch is used: nothing else
/// spends the bot's until it speaks. Needs a Tokio runtime.
pub(crate) fn watch_bot_account(s: Arc<AdminState>) {
    tokio::spawn(async move {
        let mut due = tokio::time::interval(REVALIDATE);
        let mut status = s.status_changes();
        loop {
            // Subscribed before reading, so a change while working is not missed; a new Client ID replaces both.
            let mut streamer = s.twitch.read().await.account();
            let mut bot = s.bot_auth.read().await.changes();
            status.borrow_and_update();
            s.reconcile_bot().await;
            tokio::select! {
                _ = due.tick() => revalidate_tokens(&s.data_dir, &s.twitch, &s.bot_auth).await,
                _ = streamer.changed() => {}
                _ = bot.changed() => {}
                _ = status.changed() => {}
            }
        }
    });
}

#[utoipa::path(
    post,
    path = "/api/admin/twitch/bot/login",
    tag = "admin",
    responses(
        (status = 200, body = DeviceLogin),
        (status = 400, body = ErrorBody),
        (status = 409, description = "`twitch.sign_in_required`: the broadcaster signs in first", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn bot_login(State(s): State<Arc<AdminState>>) -> Response {
    let Some(streamer) = s.twitch.read().await.token().map(|t| t.user_id) else {
        return auth_error(AuthError::SignInRequired);
    };
    let bot = s.bot_auth.read().await.clone();
    match bot.start_login_refusing(BOT_SCOPES, Some(streamer)).await {
        Ok(device) => Json(device).into_response(),
        Err(e) => auth_error(e),
    }
}

/// Gives up the waiting sign-in; who the bot is stays.
#[utoipa::path(post, path = "/api/admin/twitch/bot/cancel", tag = "admin", responses((status = 204)))]
pub(super) async fn bot_cancel(State(s): State<Arc<AdminState>>) -> StatusCode {
    s.bot_auth.read().await.cancel_login();
    StatusCode::NO_CONTENT
}

#[utoipa::path(
    post,
    path = "/api/admin/twitch/bot/logout",
    tag = "admin",
    responses((status = 204), (status = 500, body = ErrorBody))
)]
pub(super) async fn bot_logout(State(s): State<Arc<AdminState>>) -> Response {
    match s.sign_bot_out().await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(code) => error(StatusCode::INTERNAL_SERVER_ERROR, &code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Twitch revoked every token: `/validate` and the refresh both refuse.
    async fn revoking_twitch() -> String {
        let app = axum::Router::new()
            .route(
                "/validate",
                axum::routing::get(|| async { axum::http::StatusCode::UNAUTHORIZED }),
            )
            .route(
                "/token",
                axum::routing::post(|| async { axum::http::StatusCode::BAD_REQUEST }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        base
    }

    fn signed_in(base: &str) -> Arc<RwLock<TwitchAuth>> {
        let stored = r#"{"client_id":"cid","access_token":"a","refresh_token":"r","user_id":"42","login":"s","scopes":[]}"#;
        Arc::new(RwLock::new(TwitchAuth::new(
            "cid".into(),
            base,
            integrations::tls::https_client(integrations::tls::client_config().unwrap()),
            Arc::new(integrations::secrets::InMemory::with(stored.into())),
        )))
    }

    #[tokio::test]
    async fn the_hourly_check_signs_out_a_revoked_broadcaster_token() {
        let base = revoking_twitch().await;
        let dir = tempfile::tempdir().unwrap();
        let (broadcaster, bot) = (signed_in(&base), signed_in(&base));
        revalidate_tokens(dir.path(), &broadcaster, &bot).await;
        for auth in [&broadcaster, &bot] {
            let auth = auth.read().await.clone();
            tokio::time::timeout(Duration::from_secs(5), async {
                while auth.token().is_some() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .expect("a revoked token is signed out");
        }
    }

    #[tokio::test]
    async fn the_hourly_check_is_skipped_while_twitch_is_not_used() {
        let base = revoking_twitch().await;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("settings.json"),
            r#"{"services":{"unused":["twitch"],"parked":[]}}"#,
        )
        .unwrap();
        let broadcaster = signed_in(&base);
        revalidate_tokens(dir.path(), &broadcaster, &signed_in(&base)).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(broadcaster.read().await.token().is_some());
    }

    #[test]
    fn a_refusal_is_named_from_what_twitch_says() {
        use RefusalReason::*;
        let dropped = |code: &str, message: &str| {
            let why = DropReason {
                code: code.into(),
                message: message.into(),
            };
            BotRefusal::dropped(Some(&why)).reason
        };
        for (code, message, reason) in [
            ("msg_banned", "", Banned),
            ("msg_timedout", "", TimedOut),
            ("", "This room is in followers-only mode.", FollowersOnly),
            ("msg_subsonly", "", SubscribersOnly),
            ("msg_emoteonly", "", EmoteOnly),
            ("msg_slowmode", "", SlowMode),
            ("msg_verified_email", "", Verification),
            ("msg_duplicate", "Your message is identical.", Other),
        ] {
            assert_eq!(dropped(code, message), reason, "{code} {message}");
        }
        // Nothing about the account: the shown refusal stays as it was.
        assert_eq!(BotRefusal::of(&Err(HelixError::RateLimited(None))), None);
    }
}
