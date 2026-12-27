//! Settling redemptions: marking them fulfilled or refunded, on request or by themselves.

use super::*;
use toolkit_core::events::{ChannelPointsRedemption, RedemptionStatus};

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
        (status = 400, description = "`rewards.invalid`", body = ErrorBody),
        (status = 403, description = "`twitch.scope_required` or `rewards.not_ours` (Twitch lets only the app that made a reward handle its redemptions)", body = ErrorBody),
        (status = 404, description = "`redemptions.not_pending`: not found, or already fulfilled or refunded", body = ErrorBody),
        (status = 409, description = "Not signed in", body = ErrorBody),
        (status = 502, body = ErrorBody),
    )
)]
/// Marks a redemption of one of the toolkit's rewards fulfilled or refunds it on Twitch, then hands Twitch's answer to
/// the redemption records as an update, so the record changes at once (the EventSub update that follows is a
/// repeat).
pub(in crate::admin) async fn set_redemption_status(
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
        // Twitch answers 404 for a redemption that is no longer waiting, too: no update is coming for it, so the
        // record takes what Twitch says now.
        Err(HelixError::Refused(404)) => {
            match read_redemption(&helix, &id, &redemption, &body.reward_id).await {
                Ok(Some(r)) => s.redemption.receive(r, Source::Twitch),
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(error = %e, "could not read a redemption settled on Twitch")
                }
            }
            error(StatusCode::NOT_FOUND, "redemptions.not_pending")
        }
        Err(e) => rewards_error(e),
    }
}

/// One redemption as Twitch has it now; `None` when Twitch no longer has it, and an error when its answer cannot be
/// read.
async fn read_redemption(
    helix: &Helix,
    broadcaster: &str,
    redemption: &str,
    reward: &str,
) -> Result<Option<ChannelPointsRedemption>, HelixError> {
    let path = format!(
        "{CUSTOM_REWARDS}/redemptions?id={redemption}&broadcaster_id={broadcaster}&reward_id={reward}"
    );
    match helix.get_json(&path).await {
        Ok(answer) => {
            let unreadable = || HelixError::Auth(AuthError::InvalidResponse);
            let found = answer["data"].as_array().ok_or_else(unreadable)?;
            found
                .first()
                .cloned()
                .map(|r| integrations::twitch::eventsub::helix_redemption(r).ok_or_else(unreadable))
                .transpose()
        }
        Err(HelixError::Refused(404)) => Ok(None),
        Err(e) => Err(e),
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
        "{CUSTOM_REWARDS}/redemptions?id={redemption}&broadcaster_id={broadcaster}&reward_id={reward}"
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
    use redemption::SettleOutcome::{Done, Elsewhere, Failed, Refused};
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
                Ok(_) => Done,
                // 404: no longer waiting, so handled on Twitch already; how, for the record.
                Err(HelixError::Refused(404)) => {
                    match read_redemption(&helix, &id, &r.twitch_redemption_id, &r.reward_id).await
                    {
                        Ok(Some(found))
                            if matches!(
                                found.status,
                                RedemptionStatus::Fulfilled | RedemptionStatus::Canceled
                            ) =>
                        {
                            Elsewhere(found.status)
                        }
                        // Not settled after all, as far as Twitch can tell now.
                        Ok(Some(_)) => Failed("twitch.request_refused".into()),
                        // Not this channel's (another account signed in since), or its reward was deleted: the
                        // points may not be back, so it is told, never taken as done.
                        Ok(None) => Refused("rewards.not_found".into()),
                        Err(e) => Failed(e.to_string()),
                    }
                }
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
pub(in crate::admin) async fn auto_settle(State(s): State<Arc<AdminState>>) -> Json<bool> {
    Json(settles(&s.data_dir))
}

pub(in crate::admin) fn settles(data_dir: &std::path::Path) -> bool {
    toolkit_core::settings::load(data_dir)
        .settle_redemptions
        .unwrap_or(true)
}

/// Whether a redemption of `reward_id` arriving now is settled by what it played: the switch is on, and it is
/// neither the check-in reward (check-ins keep their own records and rules) nor a song reward (settled once sung
/// or refunded).
pub(in crate::admin) fn settles_reward(data_dir: &std::path::Path, reward_id: &str) -> bool {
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
pub(in crate::admin) async fn set_auto_settle(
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
    use super::settles_reward;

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
}
