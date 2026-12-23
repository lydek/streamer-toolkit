//! Taking over a reward another app made: a copy the toolkit owns, with the old one's uses moved over.

use super::*;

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
    Avatar,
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
/// VTuber Plus interactions, the reward sound and the reward video or GIF at it. The original is left as it is: the toolkit cannot change it.
/// It goes on when the page reloads meanwhile: half done, the settings would point at both rewards.
pub(in crate::admin) async fn take_over_reward(
    State(s): State<Arc<AdminState>>,
    Path(original): Path<String>,
    Json(body): Json<TakeoverBody>,
) -> Response {
    tokio::spawn(take_over(s, original, body))
        .await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn take_over(s: Arc<AdminState>, original: String, body: TakeoverBody) -> Response {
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
    let title = body.title.trim().to_owned();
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
    let avatar = s.avatar.repoint_reward(&original, &new_id, &title).await;
    note(RewardUse::Avatar, avatar.map_err(|e| e.to_string()));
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
