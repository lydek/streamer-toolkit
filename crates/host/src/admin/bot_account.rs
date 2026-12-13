//! 機器人帳號: a second Twitch account the chat bot can speak as, signed in with its own Device Code Flow and kept
//! in its own secret slot. `settings.json` remembers only who it is, so a lost sign-in reads as 需重新登入 rather than
//! as never set up, until the broadcaster signs it out.

use std::time::Duration;

use integrations::twitch::auth::{AuthStatus, TwitchAuth};
use toolkit_core::settings::{BotAccount, ExternalService};

use super::*;

/// The bot only speaks.
pub(super) const BOT_SCOPES: &[&str] = &["user:write:chat"];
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
    },
    /// 需重新登入: set up, but without a working token.
    Expired {
        login: String,
        error: Option<String>,
    },
}

/// `None` while there is nothing to say: never set up and no sign-in failed.
pub(super) fn status(bot: &TwitchAuth, data_dir: &std::path::Path) -> Option<BotAccountStatus> {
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
        return Some(BotAccountStatus::SignedIn {
            login: token.login,
            error,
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

    /// The explicit sign-out: the token and the marker.
    async fn sign_bot_out(&self) -> Result<(), String> {
        let deleted = self.bot_auth.read().await.logout();
        settings::update(&self.data_dir, |s| s.bot_account = None)
            .map_err(|_| "settings.save_failed".to_owned())?;
        self.status_changed.send_replace(());
        deleted.map_err(|e| e.to_string())
    }
}

/// Keeps the marker current, and checks the bot's token at startup and hourly while Twitch is used: nothing else
/// spends it until the bot speaks, so a revoked grant would otherwise show only then. Needs a Tokio runtime.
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
                _ = due.tick() => {
                    if !settings::load(&s.data_dir).unused(ExternalService::Twitch) {
                        let auth = s.bot_auth.read().await.clone();
                        if let Err(e) = auth.revalidate().await {
                            tracing::warn!(code = %e, "bot account check failed");
                        }
                    }
                }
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
