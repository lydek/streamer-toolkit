//! 頻道點數獎勵: the channel's custom rewards, read through Helix, and changed when the toolkit made them (Twitch lets
//! an app change only the rewards created with its own Client ID; `channel:manage:redemptions` to write).

use super::*;
use std::{collections::HashSet, time::Duration};
use tokio::time::Instant;

/// Asked for before any write, so a Twitch 403 afterwards means the reward is not the toolkit's.
const MANAGE_SCOPE: &str = "channel:manage:redemptions";

/// A custom reward. `title` and `prompt` are raw Twitch text.
#[derive(Clone, Serialize, ToSchema)]
pub(crate) struct ChannelReward {
    id: String,
    title: String,
    prompt: String,
    cost: u64,
    /// `#RRGGBB`.
    background_color: String,
    is_enabled: bool,
    is_paused: bool,
    is_user_input_required: bool,
    /// Redemptions are marked fulfilled at once instead of waiting in the queue.
    skip_queue: bool,
    /// `None`: no cooldown.
    cooldown_seconds: Option<u64>,
    /// `None`: no limit.
    max_per_stream: Option<u64>,
    /// `None`: no limit.
    max_per_user_per_stream: Option<u64>,
    /// Made by the toolkit, so it can change the reward and its redemptions; others are read-only here.
    manageable: bool,
}

#[derive(Deserialize)]
struct HelixRewardList {
    data: Vec<HelixReward>,
}

#[derive(Deserialize)]
struct Setting {
    is_enabled: bool,
    #[serde(
        alias = "max_per_stream",
        alias = "max_per_user_per_stream",
        alias = "global_cooldown_seconds"
    )]
    value: u64,
}

impl Setting {
    fn get(&self) -> Option<u64> {
        self.is_enabled.then_some(self.value)
    }
}

#[derive(Deserialize)]
struct HelixReward {
    id: String,
    title: String,
    #[serde(default)]
    prompt: String,
    cost: u64,
    #[serde(default)]
    background_color: String,
    is_enabled: bool,
    is_paused: bool,
    is_user_input_required: bool,
    should_redemptions_skip_request_queue: bool,
    global_cooldown_setting: Setting,
    max_per_stream_setting: Setting,
    max_per_user_per_stream_setting: Setting,
}

impl HelixReward {
    fn into_reward(self, manageable: bool) -> ChannelReward {
        ChannelReward {
            cooldown_seconds: self.global_cooldown_setting.get(),
            max_per_stream: self.max_per_stream_setting.get(),
            max_per_user_per_stream: self.max_per_user_per_stream_setting.get(),
            id: self.id,
            title: self.title,
            prompt: self.prompt,
            cost: self.cost,
            background_color: self.background_color,
            is_enabled: self.is_enabled,
            is_paused: self.is_paused,
            is_user_input_required: self.is_user_input_required,
            skip_queue: self.should_redemptions_skip_request_queue,
            manageable,
        }
    }
}

/// Twitch reward and redemption IDs are UUIDs; checked before one goes into a Helix URL.
pub(super) fn valid_twitch_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(super) fn rewards_error(e: HelixError) -> Response {
    match e {
        HelixError::Auth(e) => auth_error(e),
        // The scope was checked first: Twitch refuses a reward another app (or the dashboard) made.
        HelixError::Refused(403) => error(StatusCode::FORBIDDEN, "rewards.not_ours"),
        HelixError::Refused(404) => error(StatusCode::NOT_FOUND, "rewards.not_found"),
        HelixError::Refused(400) => error(StatusCode::BAD_REQUEST, "rewards.refused"),
        e @ (HelixError::RateLimited(_) | HelixError::Refused(_)) => {
            error(StatusCode::BAD_GATEWAY, &e.to_string())
        }
    }
}

/// Errors reading the channel's rewards. A 403 there means a channel without channel points (not an affiliate or
/// partner), not someone else's reward; a 401 after the refresh means the sign-in lacks the read scope.
fn list_error(e: HelixError) -> Response {
    match e {
        HelixError::Auth(e) => auth_error(e),
        HelixError::Refused(401) => error(StatusCode::FORBIDDEN, "twitch.scope_required"),
        e @ (HelixError::RateLimited(_) | HelixError::Refused(_)) => {
            error(StatusCode::BAD_GATEWAY, &e.to_string())
        }
    }
}

/// Why a reward cannot be changed before anything is sent to Twitch.
pub(crate) enum Denied {
    SignedOut,
    NoScope,
}

impl Denied {
    pub(super) fn response(self) -> Response {
        match self {
            Denied::SignedOut => auth_error(AuthError::SignInRequired),
            Denied::NoScope => error(StatusCode::FORBIDDEN, "twitch.scope_required"),
        }
    }
}

/// The signed-in broadcaster, when the sign-in has `channel:manage:redemptions`.
pub(super) fn manager(twitch: &TwitchAuth) -> Result<String, Denied> {
    broadcaster_with(twitch, MANAGE_SCOPE)
}

/// The signed-in broadcaster, when the sign-in has `scope`; checked before anything is sent to Twitch.
pub(crate) fn broadcaster_with(twitch: &TwitchAuth, scope: &str) -> Result<String, Denied> {
    let token = twitch.token().ok_or(Denied::SignedOut)?;
    if token.user_id.is_empty() || !token.user_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Denied::SignedOut);
    }
    if !token.scopes.iter().any(|s| s == scope) {
        return Err(Denied::NoScope);
    }
    Ok(token.user_id)
}

fn reward_list(body: serde_json::Value) -> Result<Vec<HelixReward>, HelixError> {
    serde_json::from_value::<HelixRewardList>(body)
        .map(|l| l.data)
        .map_err(|_| HelixError::Auth(AuthError::InvalidResponse))
}

fn rewards_path(id: &str) -> String {
    format!("/channel_points/custom_rewards?broadcaster_id={id}")
}

/// Every custom reward of the channel as Helix has it: one request, for checking titles and the limit.
async fn channel_rewards(helix: &Helix, id: &str) -> Result<Vec<HelixReward>, HelixError> {
    reward_list(helix.get_json(&rewards_path(id)).await?)
}

/// Every custom reward of the channel, each marked whether the toolkit made it.
pub(super) async fn fetch_rewards(
    helix: &Helix,
    id: &str,
) -> Result<Vec<ChannelReward>, HelixError> {
    let path = rewards_path(id);
    let all = channel_rewards(helix, id).await?;
    let own: HashSet<String> = reward_list(
        helix
            .get_json(&format!("{path}&only_manageable_rewards=true"))
            .await?,
    )?
    .into_iter()
    .map(|r| r.id)
    .collect();
    Ok(all
        .into_iter()
        .map(|r| {
            let manageable = own.contains(&r.id);
            r.into_reward(manageable)
        })
        .collect())
}

/// How long `GET /api/admin/rewards` reuses its last answer: rewards edited in the Twitch dashboard show up after this.
const LIST_FRESH: Duration = Duration::from_secs(30);
/// How long after Twitch failed to give the toolkit's rewards it is not asked again.
const MANAGED_RETRY: Duration = Duration::from_secs(30);

/// What was last read of the channel's rewards, each for the broadcaster it was read for.
#[derive(Default)]
pub(crate) struct RewardsCache {
    /// Bumped by [`AdminState::forget_rewards`], so a read that started before a change is not kept.
    generation: u64,
    /// The ids of the rewards the toolkit made.
    managed: Option<(String, HashSet<String>)>,
    /// When reading them last failed.
    managed_failed: Option<(String, Instant)>,
    /// `GET /api/admin/rewards`'s answer and when it was read.
    list: Option<(String, Instant, Vec<ChannelReward>)>,
}

impl AdminState {
    /// The rewards the toolkit made, for the redemption module's [`redemption::ManagedRewards`] port: `None` while
    /// unknown (signed out, `channel:manage:redemptions` missing, Twitch failing). Read from Helix once per
    /// broadcaster and kept until a reward changes here; after a failure Twitch is not asked again for 30 seconds.
    /// shortcut: a reward another copy of the toolkit (same Client ID) adds is not seen until a restart or a change
    /// here; read again on a timer if that ever matters.
    pub(crate) async fn managed_rewards(&self) -> Option<HashSet<String>> {
        let twitch = self.twitch.read().await.clone();
        let id = manager(&twitch).ok()?;
        let generation = {
            let kept = self.rewards.lock().unwrap();
            if let Some((who, ids)) = &kept.managed
                && *who == id
            {
                return Some(ids.clone());
            }
            if let Some((who, at)) = &kept.managed_failed
                && *who == id
                && at.elapsed() < MANAGED_RETRY
            {
                return None;
            }
            kept.generation
        };
        let helix = Helix::new(&self.endpoints.helix, twitch, self.http.clone());
        let path = format!("{}&only_manageable_rewards=true", rewards_path(&id));
        let read = helix.get_json(&path).await.and_then(reward_list);
        let mut kept = self.rewards.lock().unwrap();
        let current = kept.generation == generation;
        match read {
            Ok(list) => {
                let ids: HashSet<String> = list.into_iter().map(|r| r.id).collect();
                if current {
                    kept.managed = Some((id, ids.clone()));
                }
                Some(ids)
            }
            Err(e) => {
                tracing::warn!(error = %e, "the toolkit's rewards could not be read");
                if current {
                    kept.managed_failed = Some((id, Instant::now()));
                }
                None
            }
        }
    }

    /// A reward was added, edited, taken over or deleted here, or the Client ID changed (Twitch ties the rewards to
    /// it): the next [`Self::managed_rewards`] and `GET /api/admin/rewards` read Twitch again.
    pub(super) fn forget_rewards(&self) {
        let mut kept = self.rewards.lock().unwrap();
        *kept = RewardsCache {
            generation: kept.generation + 1,
            ..RewardsCache::default()
        };
    }
}

#[utoipa::path(
    get,
    path = "/api/admin/rewards",
    tag = "admin",
    responses(
        (status = 200, body = Vec<ChannelReward>),
        (status = 400, description = "Not signed in", body = ErrorBody),
        (status = 502, description = "`twitch.request_refused` (e.g. a channel without channel points), `twitch.rate_limited` or `twitch.unreachable`", body = ErrorBody),
    )
)]
pub(super) async fn list_rewards(State(s): State<Arc<AdminState>>) -> Response {
    let twitch = s.twitch.read().await.clone();
    let Some(id) = twitch
        .token()
        .map(|t| t.user_id)
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    else {
        return auth_error(AuthError::SignInRequired);
    };
    let generation = {
        let kept = s.rewards.lock().unwrap();
        if let Some((who, at, list)) = &kept.list
            && *who == id
            && at.elapsed() < LIST_FRESH
        {
            return Json(list.clone()).into_response();
        }
        kept.generation
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    match fetch_rewards(&helix, &id).await {
        Ok(list) => {
            let mut kept = s.rewards.lock().unwrap();
            if kept.generation == generation {
                kept.list = Some((id, Instant::now(), list.clone()));
            }
            Json(list).into_response()
        }
        Err(e) => list_error(e),
    }
}

/// Twitch's limits for custom rewards, checked here so the broadcaster is told before anything is sent.
const MAX_REWARDS: usize = 50;
const TITLE_MAX_CHARS: usize = 45;
const PROMPT_MAX_CHARS: usize = 200;
const COOLDOWN_MAX_SECONDS: u64 = 604_800;
/// Twitch takes these as 32-bit integers.
const COUNT_MAX: u64 = i32::MAX as u64;

/// A reward's settings; fields left out stay as they are (when editing) or take Twitch's defaults (when adding,
/// which needs `title` and `cost`).
#[derive(Deserialize, ToSchema, Default)]
pub(crate) struct RewardChange {
    /// Up to 45 characters; unique in the channel (Twitch ignores case).
    title: Option<String>,
    /// Up to 200 characters.
    prompt: Option<String>,
    /// At least 1.
    cost: Option<u64>,
    /// `#RRGGBB`.
    background_color: Option<String>,
    is_enabled: Option<bool>,
    is_paused: Option<bool>,
    is_user_input_required: Option<bool>,
    skip_queue: Option<bool>,
    /// 0: no cooldown; at most 7 days.
    cooldown_seconds: Option<u64>,
    /// 0: no limit.
    max_per_stream: Option<u64>,
    /// 0: no limit.
    max_per_user_per_stream: Option<u64>,
}

impl RewardChange {
    /// The Helix body, or `None` when a value is outside Twitch's limits.
    fn helix_body(&self) -> Option<serde_json::Map<String, serde_json::Value>> {
        let mut m = serde_json::Map::new();
        if let Some(t) = &self.title {
            let t = t.trim();
            if t.is_empty() || t.chars().count() > TITLE_MAX_CHARS {
                return None;
            }
            m.insert("title".into(), t.into());
        }
        if let Some(p) = &self.prompt {
            let p = p.trim();
            if p.chars().count() > PROMPT_MAX_CHARS {
                return None;
            }
            m.insert("prompt".into(), p.into());
        }
        if let Some(c) = self.cost {
            if c == 0 || c > COUNT_MAX {
                return None;
            }
            m.insert("cost".into(), c.into());
        }
        if let Some(c) = &self.background_color {
            let hex = c
                .strip_prefix('#')
                .filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
            m.insert(
                "background_color".into(),
                format!("#{}", hex?.to_ascii_uppercase()).into(),
            );
        }
        for (key, v) in [
            ("is_enabled", self.is_enabled),
            ("is_paused", self.is_paused),
            ("is_user_input_required", self.is_user_input_required),
            ("should_redemptions_skip_request_queue", self.skip_queue),
        ] {
            if let Some(v) = v {
                m.insert(key.into(), v.into());
            }
        }
        if let Some(s) = self.cooldown_seconds {
            if s > COOLDOWN_MAX_SECONDS {
                return None;
            }
            m.insert("is_global_cooldown_enabled".into(), (s > 0).into());
            if s > 0 {
                m.insert("global_cooldown_seconds".into(), s.into());
            }
        }
        for (flag, key, v) in [
            (
                "is_max_per_stream_enabled",
                "max_per_stream",
                self.max_per_stream,
            ),
            (
                "is_max_per_user_per_stream_enabled",
                "max_per_user_per_stream",
                self.max_per_user_per_stream,
            ),
        ] {
            if let Some(n) = v {
                if n > COUNT_MAX {
                    return None;
                }
                m.insert(flag.into(), (n > 0).into());
                if n > 0 {
                    m.insert(key.into(), n.into());
                }
            }
        }
        Some(m)
    }
}

/// Another reward of the channel (`(id, title)` pairs) already has this title (Twitch refuses a second one,
/// ignoring case).
fn title_taken<'a>(
    rewards: impl IntoIterator<Item = (&'a str, &'a str)>,
    title: &str,
    except: Option<&str>,
) -> bool {
    let title = title.trim().to_lowercase();
    rewards
        .into_iter()
        .any(|(id, t)| Some(id) != except && t.trim().to_lowercase() == title)
}

/// Why a new reward was not made.
pub(super) enum CreateError {
    Limit,
    DuplicateTitle,
    Helix(HelixError),
}

impl CreateError {
    pub(super) fn response(self) -> Response {
        match self {
            CreateError::Limit => error(StatusCode::CONFLICT, "rewards.limit"),
            CreateError::DuplicateTitle => error(StatusCode::CONFLICT, "rewards.duplicate_title"),
            CreateError::Helix(e) => rewards_error(e),
        }
    }
}

/// A reward made on Twitch.
pub(super) struct Created {
    id: String,
    /// It was to start paused, but pausing it failed: viewers can redeem it until it is paused.
    pause_failed: bool,
}

/// Makes a reward on Twitch after checking the limit and the title against `existing` (the channel's rewards as
/// `(id, title)`, read by the caller). Create Custom Reward takes no `is_paused`, so a paused one is paused right
/// after.
pub(super) async fn create_on_twitch(
    helix: &Helix,
    id: &str,
    existing: &[(&str, &str)],
    mut body: serde_json::Map<String, serde_json::Value>,
) -> Result<Created, CreateError> {
    if existing.len() >= MAX_REWARDS {
        return Err(CreateError::Limit);
    }
    let title = body
        .get("title")
        .and_then(|t| t.as_str())
        .unwrap_or_default();
    if title_taken(existing.iter().copied(), title, None) {
        return Err(CreateError::DuplicateTitle);
    }
    let paused = body.remove("is_paused").and_then(|v| v.as_bool()) == Some(true);
    let created = helix
        .post_json_read(&rewards_path(id), &serde_json::Value::Object(body))
        .await
        .map_err(CreateError::Helix)?;
    let new_id = reward_list(created)
        .ok()
        .and_then(|l| l.into_iter().next())
        .map(|r| r.id)
        .ok_or(CreateError::Helix(HelixError::Auth(
            AuthError::InvalidResponse,
        )))?;
    let mut pause_failed = false;
    if paused {
        let pause = helix
            .patch_json(
                &format!("{}&id={new_id}", rewards_path(id)),
                &serde_json::json!({ "is_paused": true }),
            )
            .await;
        if let Err(e) = pause {
            tracing::warn!(error = %e, "a new reward could not be paused");
            pause_failed = true;
        }
    }
    Ok(Created {
        id: new_id,
        pause_failed,
    })
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CreatedReward {
    id: String,
}

#[utoipa::path(
    post,
    path = "/api/admin/rewards",
    tag = "admin",
    request_body = RewardChange,
    responses(
        (status = 200, body = CreatedReward),
        (status = 400, description = "`rewards.invalid` (no title or cost, or over Twitch's limits), `rewards.refused`, or not signed in", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`", body = ErrorBody),
        (status = 409, description = "`rewards.limit` (the channel has 50 rewards) or `rewards.duplicate_title`", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn create_reward(
    State(s): State<Arc<AdminState>>,
    Json(body): Json<RewardChange>,
) -> Response {
    let Some(patch) = body
        .helix_body()
        .filter(|m| m.contains_key("title") && m.contains_key("cost"))
    else {
        return error(StatusCode::BAD_REQUEST, "rewards.invalid");
    };
    let twitch = s.twitch.read().await.clone();
    let id = match manager(&twitch) {
        Ok(id) => id,
        Err(denied) => return denied.response(),
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    let rewards = match channel_rewards(&helix, &id).await {
        Ok(list) => list,
        Err(e) => return list_error(e),
    };
    let existing: Vec<(&str, &str)> = rewards
        .iter()
        .map(|r| (r.id.as_str(), r.title.as_str()))
        .collect();
    match create_on_twitch(&helix, &id, &existing, patch).await {
        Ok(created) => {
            s.forget_rewards();
            Json(CreatedReward { id: created.id }).into_response()
        }
        Err(e) => e.response(),
    }
}

#[utoipa::path(
    delete,
    path = "/api/admin/rewards/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 400, description = "`rewards.invalid`, or not signed in", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required` or `rewards.not_ours`", body = ErrorBody),
        (status = 404, description = "`rewards.not_found`", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn delete_reward(
    State(s): State<Arc<AdminState>>,
    Path(reward): Path<String>,
) -> Response {
    if !valid_twitch_id(&reward) {
        return error(StatusCode::BAD_REQUEST, "rewards.invalid");
    }
    let twitch = s.twitch.read().await.clone();
    let id = match manager(&twitch) {
        Ok(id) => id,
        Err(denied) => return denied.response(),
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    match helix
        .delete(&format!(
            "/channel_points/custom_rewards?broadcaster_id={id}&id={reward}"
        ))
        .await
    {
        Ok(()) => {
            s.forget_rewards();
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => rewards_error(e),
    }
}

#[utoipa::path(
    patch,
    path = "/api/admin/rewards/{id}",
    tag = "admin",
    params(("id" = String, Path)),
    request_body = RewardChange,
    responses(
        (status = 204),
        (status = 400, description = "`rewards.invalid` (nothing to change, or over Twitch's limits), `rewards.refused`, or not signed in", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required` (no `channel:manage:redemptions`) or `rewards.not_ours` (made in the Twitch dashboard or by another app)", body = ErrorBody),
        (status = 404, description = "`rewards.not_found`", body = ErrorBody),
        (status = 409, description = "`rewards.duplicate_title`", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
pub(super) async fn update_reward(
    State(s): State<Arc<AdminState>>,
    Path(reward): Path<String>,
    Json(body): Json<RewardChange>,
) -> Response {
    if !valid_twitch_id(&reward) {
        return error(StatusCode::BAD_REQUEST, "rewards.invalid");
    }
    let Some(patch) = body.helix_body().filter(|m| !m.is_empty()) else {
        return error(StatusCode::BAD_REQUEST, "rewards.invalid");
    };
    let sets_pause = patch.contains_key("is_paused");
    let _pause = match sets_pause {
        true => Some(s.reward_pause.lock().await),
        false => None,
    };
    let twitch = s.twitch.read().await.clone();
    let id = match manager(&twitch) {
        Ok(id) => id,
        Err(denied) => return denied.response(),
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    // A new title must not be another reward's.
    if let Some(title) = patch.get("title").and_then(|t| t.as_str()) {
        match channel_rewards(&helix, &id).await {
            Ok(list)
                if title_taken(
                    list.iter().map(|r| (r.id.as_str(), r.title.as_str())),
                    title,
                    Some(&reward),
                ) =>
            {
                return error(StatusCode::CONFLICT, "rewards.duplicate_title");
            }
            Ok(_) => {}
            Err(e) => return list_error(e),
        }
    }
    match helix
        .patch_json(
            &format!("/channel_points/custom_rewards?broadcaster_id={id}&id={reward}"),
            &serde_json::Value::Object(patch),
        )
        .await
    {
        Ok(()) => {
            s.forget_rewards();
            // The change itself is made; a list that cannot be saved is only logged.
            if sets_pause {
                let _ = forget_paused(&s, &reward);
            }
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => rewards_error(e),
    }
}

/// Helix as the signed-in broadcaster, for pausing from a mode or a shortcut; `Err` is the error code. Checked before
/// anything is sent: Twitch's 403 afterwards then only means the toolkit did not make the reward.
async fn pauser(s: &AdminState) -> Result<(Helix, String), String> {
    let twitch = s.twitch.read().await.clone();
    let id = match manager(&twitch) {
        Ok(id) => id,
        Err(Denied::SignedOut) => return Err("twitch.sign_in_required".into()),
        Err(Denied::NoScope) => return Err("modes.rewards_scope".into()),
    };
    Ok((Helix::new(&s.endpoints.helix, twitch, s.http.clone()), id))
}

fn pause_code(e: HelixError) -> String {
    match e {
        HelixError::Refused(403) => "rewards.not_ours".into(),
        HelixError::Refused(404) => "rewards.not_found".into(),
        HelixError::Refused(400) => "rewards.refused".into(),
        e => e.to_string(),
    }
}

async fn set_paused(helix: &Helix, id: &str, reward: &str, paused: bool) -> Result<(), String> {
    let path = format!("/channel_points/custom_rewards?broadcaster_id={id}&id={reward}");
    helix
        .patch_json(&path, &serde_json::json!({ "is_paused": paused }))
        .await
        .map_err(pause_code)
}

/// Changes the list of rewards the shortcut may resume. Only with `reward_pause` held.
fn remember_paused(s: &AdminState, change: impl FnOnce(&mut Vec<String>)) -> Result<(), String> {
    settings::update(&s.data_dir, |s| change(&mut s.hotkey_paused_rewards))
        .map(|_| ())
        .map_err(|e| {
            tracing::error!(code = "settings.save_failed", error = %e, "paused rewards not saved");
            "settings.save_failed".into()
        })
}

/// A mode or the rewards page has said whether this reward is paused: the shortcut leaves it alone from now on.
fn forget_paused(s: &AdminState, reward: &str) -> Result<(), String> {
    if !settings::load(&s.data_dir)
        .hotkey_paused_rewards
        .iter()
        .any(|r| r == reward)
    {
        return Ok(());
    }
    remember_paused(s, |list| list.retain(|r| r != reward))
}

/// 模式's 點歌獎勵: pauses or resumes the rewards the song rules use now; none set does nothing. `Err` is the error
/// code; the other reward is still tried.
pub(crate) async fn pause_song_rewards(s: &AdminState, paused: bool) -> Result<(), String> {
    let _pause = s.reward_pause.lock().await;
    let rules = settings::load(&s.data_dir).songs.rules;
    let rewards: Vec<String> = [rules.reward_id, rules.random_reward_id]
        .into_iter()
        .flatten()
        .filter(|id| valid_twitch_id(id))
        .collect();
    if rewards.is_empty() {
        return Ok(());
    }
    let (helix, id) = pauser(s).await?;
    let mut done = Ok(());
    for reward in rewards {
        let set = set_paused(&helix, &id, &reward, paused).await;
        done = done.and(set.and_then(|()| forget_paused(s, &reward)));
    }
    s.forget_rewards();
    done
}

/// The shortcut's 暫停所有獎勵: pauses every reward the toolkit made that is not paused, and remembers which. A reward
/// that fails does not stop the others.
pub(crate) async fn pause_all_rewards(s: &AdminState) -> Result<(), String> {
    let _pause = s.reward_pause.lock().await;
    let (helix, id) = pauser(s).await?;
    let path = format!("{}&only_manageable_rewards=true", rewards_path(&id));
    let list = helix
        .get_json(&path)
        .await
        .and_then(reward_list)
        .map_err(pause_code)?;
    let mut done = Ok(());
    for reward in list
        .into_iter()
        .filter(|r| !r.is_paused && valid_twitch_id(&r.id))
    {
        let set = set_paused(&helix, &id, &reward.id, true).await;
        done = done.and(set.and_then(|()| {
            remember_paused(s, |list| {
                if !list.contains(&reward.id) {
                    list.push(reward.id);
                }
            })
        }));
    }
    s.forget_rewards();
    done
}

/// The shortcut's 恢復: resumes only what it paused. One that fails stays on the list, unless the reward is gone.
pub(crate) async fn resume_paused_rewards(s: &AdminState) -> Result<(), String> {
    let _pause = s.reward_pause.lock().await;
    let rewards = settings::load(&s.data_dir).hotkey_paused_rewards;
    if rewards.is_empty() {
        return Ok(());
    }
    let (helix, id) = pauser(s).await?;
    let mut done = Ok(());
    for reward in rewards {
        let set = match set_paused(&helix, &id, &reward, false).await {
            Err(code) if code != "rewards.not_found" => Err(code),
            _ => forget_paused(s, &reward),
        };
        done = done.and(set);
    }
    s.forget_rewards();
    done
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct TakeoverBody {
    /// The new reward's title; Twitch refuses the original's while that one exists.
    title: String,
}

/// A setting that used the original reward.
#[derive(Serialize, ToSchema, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RewardUse {
    Checkin,
    Sound,
    Media,
    Songs,
    RandomSong,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct TakenOver {
    /// The new reward's ID.
    id: String,
    /// Settings now pointing at the new reward.
    moved: Vec<RewardUse>,
    /// Settings that still point at the original: saving them failed, so the broadcaster picks the new reward there.
    not_moved: Vec<RewardUse>,
    /// The original is paused, but pausing the new reward failed: viewers can redeem it until it is paused here.
    pause_failed: bool,
}

#[utoipa::path(
    post,
    path = "/api/admin/rewards/{id}/takeover",
    tag = "admin",
    params(("id" = String, Path, description = "The reward made in the Twitch dashboard")),
    request_body = TakeoverBody,
    responses(
        (status = 200, body = TakenOver),
        (status = 400, description = "`rewards.invalid` (a bad title, or the reward is already the toolkit's), `rewards.refused`, or not signed in", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required`", body = ErrorBody),
        (status = 404, description = "`rewards.not_found`", body = ErrorBody),
        (status = 409, description = "`rewards.duplicate_title` (still the original's, or another reward's) or `rewards.limit`", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
/// Makes a toolkit reward with the original's settings under a new title, then points check-in, 點歌, 隨機點歌, the
/// reward sound and the reward video or GIF at it. The original is left as it is: the toolkit cannot change it.
pub(super) async fn take_over_reward(
    State(s): State<Arc<AdminState>>,
    Path(original): Path<String>,
    Json(body): Json<TakeoverBody>,
) -> Response {
    if !valid_twitch_id(&original) {
        return error(StatusCode::BAD_REQUEST, "rewards.invalid");
    }
    let twitch = s.twitch.read().await.clone();
    let id = match manager(&twitch) {
        Ok(id) => id,
        Err(denied) => return denied.response(),
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    let rewards = match fetch_rewards(&helix, &id).await {
        Ok(list) => list,
        Err(e) => return list_error(e),
    };
    let Some(from) = rewards.iter().find(|r| r.id == original) else {
        return error(StatusCode::NOT_FOUND, "rewards.not_found");
    };
    if from.manageable {
        return error(StatusCode::BAD_REQUEST, "rewards.invalid");
    }
    let change = RewardChange {
        title: Some(body.title),
        prompt: Some(from.prompt.clone()),
        cost: Some(from.cost),
        background_color: Some(from.background_color.clone()).filter(|c| !c.is_empty()),
        is_enabled: Some(from.is_enabled),
        is_paused: Some(from.is_paused),
        is_user_input_required: Some(from.is_user_input_required),
        skip_queue: Some(from.skip_queue),
        cooldown_seconds: Some(from.cooldown_seconds.unwrap_or(0)),
        max_per_stream: Some(from.max_per_stream.unwrap_or(0)),
        max_per_user_per_stream: Some(from.max_per_user_per_stream.unwrap_or(0)),
    };
    let Some(patch) = change.helix_body() else {
        return error(StatusCode::BAD_REQUEST, "rewards.invalid");
    };
    let existing: Vec<(&str, &str)> = rewards
        .iter()
        .map(|r| (r.id.as_str(), r.title.as_str()))
        .collect();
    let Created {
        id: new_id,
        pause_failed,
    } = match create_on_twitch(&helix, &id, &existing, patch).await {
        Ok(created) => created,
        Err(e) => return e.response(),
    };
    s.forget_rewards();
    let (mut moved, mut not_moved) = (Vec::new(), Vec::new());
    let mut note = |what: RewardUse, result: Result<bool, String>| match result {
        Ok(true) => moved.push(what),
        Ok(false) => {}
        Err(e) => {
            tracing::warn!(error = %e, "a setting still points at a reward taken over");
            not_moved.push(what);
        }
    };
    note(
        RewardUse::Checkin,
        s.checkin.repoint_reward(&original, &new_id),
    );
    let (song, random, saved) = s.songs.repoint_reward(&original, &new_id);
    for (used, what) in [(song, RewardUse::Songs), (random, RewardUse::RandomSong)] {
        if used {
            note(what, saved.clone().map(|()| true));
        }
    }
    let (old_slot, new_slot) = (format!("reward.{original}"), format!("reward.{new_id}"));
    if let Some(sound) = s.sounds.slots().get(&old_slot).cloned() {
        let result = s
            .sounds
            .set_slot(&new_slot, sound.into())
            .and_then(|()| {
                s.sounds
                    .set_slot(&old_slot, sound::application::SlotChoice::Default)
            })
            .map(|()| true)
            .map_err(|e| e.to_string());
        note(RewardUse::Sound, result);
    }
    let rule = s
        .screen_tools
        .media_rules()
        .into_iter()
        .find(|r| r.reward_id == original);
    if let Some(mut rule) = rule {
        rule.reward_id = new_id.clone();
        let result = match s.screen_tools.set_media_rule(rule).await {
            Ok(_) => s
                .screen_tools
                .delete_media_rule(&original)
                .await
                .map(|()| true)
                .map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        note(RewardUse::Media, result);
    }
    Json(TakenOver {
        id: new_id,
        moved,
        not_moved,
        pause_failed,
    })
    .into_response()
}

/// What a redemption becomes: fulfilled, or refunded (Twitch gives the points back).
#[derive(Deserialize, ToSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RedemptionOutcome {
    Fulfilled,
    Canceled,
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct RedemptionStatusBody {
    reward_id: String,
    status: RedemptionOutcome,
}

#[utoipa::path(
    put,
    path = "/api/admin/redemptions/{twitch_id}/status",
    tag = "admin",
    params(("twitch_id" = String, Path, description = "Twitch's redemption ID")),
    request_body = RedemptionStatusBody,
    responses(
        (status = 204, description = "Done on Twitch; the record follows"),
        (status = 400, description = "`rewards.invalid`, or not signed in", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required` or `rewards.not_ours` (Twitch lets only the app that made a reward handle its redemptions)", body = ErrorBody),
        (status = 404, description = "`redemptions.not_pending`: not found, or already fulfilled or refunded", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
/// Marks a redemption of one of the toolkit's rewards fulfilled or refunds it on Twitch, then hands Twitch's answer to
/// the redemption records as an update, so the record changes at once (the EventSub update that follows is a
/// repeat).
pub(super) async fn set_redemption_status(
    State(s): State<Arc<AdminState>>,
    Path(redemption): Path<String>,
    Json(body): Json<RedemptionStatusBody>,
) -> Response {
    if !valid_twitch_id(&redemption) || !valid_twitch_id(&body.reward_id) {
        return error(StatusCode::BAD_REQUEST, "rewards.invalid");
    }
    let twitch = s.twitch.read().await.clone();
    let id = match manager(&twitch) {
        Ok(id) => id,
        Err(denied) => return denied.response(),
    };
    let helix = Helix::new(&s.endpoints.helix, twitch, s.http.clone());
    let fulfil = matches!(body.status, RedemptionOutcome::Fulfilled);
    match patch_redemption(&helix, &id, &redemption, &body.reward_id, fulfil).await {
        Ok(answer) => {
            let updated = answer
                .get("data")
                .and_then(|d| d.get(0))
                .cloned()
                .and_then(integrations::twitch::eventsub::helix_redemption);
            match updated {
                Some(r) => s.redemption.receive(r, Source::Twitch),
                // Done on Twitch all the same; the EventSub update brings the record along.
                None => {
                    tracing::warn!("could not read Twitch's answer to a redemption status change")
                }
            }
            StatusCode::NO_CONTENT.into_response()
        }
        // Twitch answers 404 for a redemption that is no longer waiting, too.
        Err(HelixError::Refused(404)) => error(StatusCode::NOT_FOUND, "redemptions.not_pending"),
        Err(e) => rewards_error(e),
    }
}

/// Marks a redemption fulfilled (`fulfil`) or refunds it on Twitch; the IDs are checked by the caller.
async fn patch_redemption(
    helix: &Helix,
    broadcaster: &str,
    redemption: &str,
    reward: &str,
    fulfil: bool,
) -> Result<serde_json::Value, HelixError> {
    let status = if fulfil { "FULFILLED" } else { "CANCELED" };
    let path = format!(
        "/channel_points/custom_rewards/redemptions?id={redemption}&broadcaster_id={broadcaster}&reward_id={reward}"
    );
    helix
        .patch_json_read(&path, &serde_json::json!({ "status": status }))
        .await
}

/// Settles redemptions on Twitch for the redemption module, as [`set_redemption_status`] does with the
/// broadcaster's sign-in. Twitch refuses rewards the toolkit did not make; that, a sign-in without the scope and
/// signing out are not tried again, while an unreachable or busy Twitch is.
pub(crate) fn settler(
    helix_base: String,
    http: HttpsClient,
    twitch: Arc<RwLock<TwitchAuth>>,
) -> redemption::Settle {
    use redemption::SettleOutcome::{Done, Failed, Refused};
    Arc::new(move |r| {
        let (base, http, twitch) = (helix_base.clone(), http.clone(), twitch.clone());
        Box::pin(async move {
            if !valid_twitch_id(&r.twitch_redemption_id) || !valid_twitch_id(&r.reward_id) {
                return Refused("rewards.invalid".into());
            }
            let twitch = twitch.read().await.clone();
            let id = match manager(&twitch) {
                Ok(id) => id,
                Err(Denied::SignedOut) => return Refused(AuthError::SignInRequired.to_string()),
                Err(Denied::NoScope) => return Refused("twitch.scope_required".into()),
            };
            let helix = Helix::new(&base, twitch, http);
            match patch_redemption(&helix, &id, &r.twitch_redemption_id, &r.reward_id, r.fulfil)
                .await
            {
                // 404: no longer waiting, so handled on Twitch already.
                Ok(_) | Err(HelixError::Refused(404)) => Done,
                Err(HelixError::Refused(403)) => Refused("rewards.not_ours".into()),
                Err(HelixError::Refused(401)) => Refused("twitch.scope_required".into()),
                Err(HelixError::Refused(400)) => Refused("rewards.refused".into()),
                Err(HelixError::Auth(e @ (AuthError::Unreachable | AuthError::StorageFailed))) => {
                    Failed(e.to_string())
                }
                Err(HelixError::Auth(e)) => Refused(e.to_string()),
                // 429 and 5xx.
                Err(e) => Failed(e.to_string()),
            }
        })
    })
}

/// Whether redemptions are settled on Twitch by what they played; on until turned off.
#[utoipa::path(
    get,
    path = "/api/admin/redemptions/auto-settle",
    tag = "admin",
    responses((status = 200, body = bool))
)]
pub(super) async fn auto_settle(State(s): State<Arc<AdminState>>) -> Json<bool> {
    Json(settles(&s.data_dir))
}

pub(super) fn settles(data_dir: &std::path::Path) -> bool {
    toolkit_core::settings::load(data_dir)
        .settle_redemptions
        .unwrap_or(true)
}

/// Whether a redemption of `reward_id` arriving now is settled by what it played: the switch is on, and it is
/// neither the check-in reward (check-ins keep their own records and rules) nor a song reward (settled once sung
/// or refunded).
pub(super) fn settles_reward(data_dir: &std::path::Path, reward_id: &str) -> bool {
    let saved = toolkit_core::settings::load(data_dir);
    let rules = &saved.songs.rules;
    saved.settle_redemptions.unwrap_or(true)
        && [
            &saved.checkin.reward_id,
            &rules.reward_id,
            &rules.random_reward_id,
        ]
        .iter()
        .all(|id| id.as_deref() != Some(reward_id))
}

/// Turns settling redemptions by what they played on or off; it applies to redemptions that arrive from now on.
#[utoipa::path(
    put,
    path = "/api/admin/redemptions/auto-settle",
    tag = "admin",
    request_body = bool,
    responses(
        (status = 204),
        (status = 400, description = "`redemptions.invalid`", body = ErrorBody),
        (status = 500, description = "`settings.save_failed`", body = ErrorBody),
    )
)]
pub(super) async fn set_auto_settle(
    State(s): State<Arc<AdminState>>,
    body: Result<Json<bool>, JsonRejection>,
) -> Response {
    let Ok(Json(on)) = body else {
        return error(StatusCode::BAD_REQUEST, "redemptions.invalid");
    };
    if toolkit_core::settings::update(&s.data_dir, |x| x.settle_redemptions = Some(on)).is_err() {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "settings.save_failed");
    }
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
mod tests {
    use super::{RewardChange, settles_reward, valid_twitch_id};

    #[test]
    fn the_check_in_reward_song_rewards_and_a_switch_turned_off_are_not_settled() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        assert!(settles_reward(&dir, "r-1"), "on when never set");
        toolkit_core::settings::update(&dir, |s| s.checkin.reward_id = Some("r-checkin".into()))
            .unwrap();
        assert!(settles_reward(&dir, "r-1"));
        assert!(!settles_reward(&dir, "r-checkin"));
        toolkit_core::settings::update(&dir, |s| {
            s.songs.rules.reward_id = Some("r-song".into());
            s.songs.rules.random_reward_id = Some("r-random".into());
        })
        .unwrap();
        assert!(settles_reward(&dir, "r-1"));
        assert!(!settles_reward(&dir, "r-song"));
        assert!(!settles_reward(&dir, "r-random"));
        toolkit_core::settings::update(&dir, |s| s.settle_redemptions = Some(false)).unwrap();
        assert!(!settles_reward(&dir, "r-1"));
    }

    #[test]
    fn reward_settings_follow_twitch_limits_and_names() {
        let body = RewardChange {
            title: Some(" 喝水 ".into()),
            cost: Some(200),
            background_color: Some("#1f69ff".into()),
            skip_queue: Some(true),
            cooldown_seconds: Some(0),
            max_per_user_per_stream: Some(3),
            ..RewardChange::default()
        }
        .helix_body()
        .unwrap();
        assert_eq!(
            serde_json::Value::Object(body),
            serde_json::json!({
                "title": "喝水", "cost": 200, "background_color": "#1F69FF",
                "should_redemptions_skip_request_queue": true, "is_global_cooldown_enabled": false,
                "is_max_per_user_per_stream_enabled": true, "max_per_user_per_stream": 3
            })
        );
        for bad in [
            RewardChange {
                title: Some(" ".into()),
                ..RewardChange::default()
            },
            RewardChange {
                title: Some("字".repeat(46)),
                ..RewardChange::default()
            },
            RewardChange {
                prompt: Some("字".repeat(201)),
                ..RewardChange::default()
            },
            RewardChange {
                cost: Some(0),
                ..RewardChange::default()
            },
            RewardChange {
                background_color: Some("blue".into()),
                ..RewardChange::default()
            },
            RewardChange {
                cooldown_seconds: Some(604_801),
                ..RewardChange::default()
            },
        ] {
            assert!(bad.helix_body().is_none());
        }
    }

    #[test]
    fn only_uuid_like_ids_reach_a_helix_url() {
        assert!(valid_twitch_id("92af127c-7326-4483-a52b-b0da0be61c01"));
        for id in ["", "a&id=b", "a/b", "a b", &"a".repeat(65)] {
            assert!(!valid_twitch_id(id), "{id:?}");
        }
    }
}
