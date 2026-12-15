//! Pausing rewards from a mode or a shortcut, and resuming the ones the toolkit paused.

use super::*;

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
pub(super) fn forget_paused(s: &AdminState, reward: &str) -> Result<(), String> {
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
