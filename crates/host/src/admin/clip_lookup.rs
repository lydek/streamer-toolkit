//! The clip queue's lookup port: clips and labels on Helix. Also the shoutout port: channels, recent clips and
//! Twitch shoutouts on Helix.

use std::sync::Arc;

use axum::http::StatusCode;
use integrations::{
    tls::HttpsClient,
    twitch::{
        auth::{AuthError, TwitchAuth},
        helix::{Helix, HelixError},
    },
};
use tokio::sync::RwLock;
use toolkit_core::time;

use super::{
    auth_status,
    rewards::{Denied, broadcaster_with},
};

/// Sending a Twitch shoutout needs it; looking channels and clips up needs no scope.
use toolkit_core::twitch::scopes;
const SHOUTOUT_SCOPE: &str = scopes::MODERATOR_MANAGE_SHOUTOUTS;

type Answer<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

/// Clips for the SO clip queue, from Helix Get Clips and Get Channel
/// Information with the broadcaster's sign-in (no scope needed).
pub(crate) struct TwitchClips {
    pub(crate) helix: String,
    pub(crate) http: HttpsClient,
    pub(crate) twitch: Arc<RwLock<TwitchAuth>>,
}

impl clips::ClipLookup for TwitchClips {
    fn clip<'a>(
        &'a self,
        id: &'a clips::ClipId,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<clips::Clip, clips::LookupError>> + Send + 'a>,
    > {
        Box::pin(async move {
            let auth = self.twitch.read().await.clone();
            // `ClipId` only holds letters, digits, `_` and `-`, so it needs no escaping.
            let body = Helix::new(&self.helix, auth, self.http.clone())
                .get_json(&format!("/clips?id={}", id.as_str()))
                .await
                .map_err(lookup_error)?;
            clip_from_helix(&body)
        })
    }

    fn labels<'a>(
        &'a self,
        broadcaster_id: &'a str,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Vec<String>, clips::LookupError>> + Send + 'a>,
    > {
        Box::pin(async move {
            if !numeric_id(broadcaster_id) {
                return Err(invalid_response());
            }
            let auth = self.twitch.read().await.clone();
            let body = Helix::new(&self.helix, auth, self.http.clone())
                .get_json(&format!("/channels?broadcaster_id={broadcaster_id}"))
                .await
                .map_err(lookup_error)?;
            labels_from_helix(&body)
        })
    }
}

impl clips::ShoutoutTwitch for TwitchClips {
    fn channel<'a>(
        &'a self,
        login: &'a str,
    ) -> Answer<'a, Result<Option<clips::Channel>, clips::LookupError>> {
        Box::pin(async move {
            // The clips module only passes logins of letters, digits and `_`, so it needs no escaping.
            let auth = self.twitch.read().await.clone();
            let body = Helix::new(&self.helix, auth, self.http.clone())
                .get_json(&format!("/users?login={login}"))
                .await
                .map_err(lookup_error)?;
            channel_from_helix(&body)
        })
    }

    fn recent_clips<'a>(
        &'a self,
        broadcaster_id: &'a str,
        days: u32,
    ) -> Answer<'a, Result<Vec<(clips::Clip, u64)>, clips::LookupError>> {
        Box::pin(async move {
            if !numeric_id(broadcaster_id) {
                return Err(invalid_response());
            }
            let auth = self.twitch.read().await.clone();
            let body = Helix::new(&self.helix, auth, self.http.clone())
                .get_json(&recent_clips_path(
                    broadcaster_id,
                    days,
                    time::Timestamp::now(),
                ))
                .await
                .map_err(lookup_error)?;
            recent_from_helix(&body)
        })
    }

    fn shoutout<'a>(&'a self, to_broadcaster_id: &'a str) -> Answer<'a, Result<(), String>> {
        Box::pin(async move {
            let auth = self.twitch.read().await.clone();
            let me = broadcaster_with(&auth, SHOUTOUT_SCOPE).map_err(|d| match d {
                Denied::SignedOut => AuthError::SignInRequired.to_string(),
                Denied::NoScope => "twitch.scope_required".to_owned(),
            })?;
            if !numeric_id(to_broadcaster_id) {
                return Err(AuthError::InvalidResponse.to_string());
            }
            // Twitch refuses this too, but its 400 does not say why; known here, it gets its own message.
            if to_broadcaster_id == me {
                return Err("shoutout.self".to_owned());
            }
            Helix::new(&self.helix, auth, self.http.clone())
                .post_json(
                    &format!(
                        "/chat/shoutouts?from_broadcaster_id={me}&to_broadcaster_id={to_broadcaster_id}&moderator_id={me}"
                    ),
                    &serde_json::json!({}),
                )
                .await
                .map_err(shoutout_code)
        })
    }
}

/// Why Twitch did not send a shoutout: 429 is its cooldown (2 minutes between any two, an hour for the same
/// channel); 400 a channel that is not live or has no viewers (the broadcaster's own is caught before asking).
fn shoutout_code(e: HelixError) -> String {
    match e {
        HelixError::Refused(429) => "shoutout.cooldown".into(),
        HelixError::Refused(400) => "shoutout.refused".into(),
        HelixError::Refused(401 | 403) => "twitch.scope_required".into(),
        e => e.to_string(),
    }
}

/// The first user of a Get Users response; an empty `data` means Twitch has no such channel.
fn channel_from_helix(
    body: &serde_json::Value,
) -> Result<Option<clips::Channel>, clips::LookupError> {
    let data = body["data"].as_array().ok_or_else(invalid_response)?;
    let Some(user) = data.first() else {
        return Ok(None);
    };
    let text = |key: &str| {
        user[key]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(invalid_response)
    };
    let id = text("id")?;
    if !numeric_id(&id) {
        return Err(invalid_response());
    }
    Ok(Some(clips::Channel {
        id,
        login: text("login")?,
        display_name: text("display_name")?,
    }))
}

/// Get Clips for the last `days` days up to `now`. Twitch reads a missing `ended_at` as a week after `started_at`, so
/// both are sent.
fn recent_clips_path(broadcaster_id: &str, days: u32, now: time::Timestamp) -> String {
    let since = now
        .checked_sub(time::days(days.into()))
        .unwrap_or(time::Timestamp::UNIX_EPOCH);
    format!(
        "/clips?broadcaster_id={broadcaster_id}&started_at={}&ended_at={}&first=100",
        time::secs(since),
        time::secs(now)
    )
}

/// Every clip of a Get Clips response with its view count; a malformed one is left out rather than losing the rest.
fn recent_from_helix(
    body: &serde_json::Value,
) -> Result<Vec<(clips::Clip, u64)>, clips::LookupError> {
    Ok(body["data"]
        .as_array()
        .ok_or_else(invalid_response)?
        .iter()
        .filter_map(|c| Some((clip_item(c).ok()?, c["view_count"].as_u64()?)))
        .collect())
}

fn lookup_error(e: HelixError) -> clips::LookupError {
    let status = match &e {
        HelixError::Auth(a) => auth_status(a),
        HelixError::RateLimited(_) | HelixError::Refused(_) => StatusCode::BAD_GATEWAY,
    };
    clips::LookupError::Twitch {
        status: status.as_u16(),
        code: e.to_string(),
    }
}

/// Twitch user IDs go into Helix queries as they are, so only plain digits are taken.
fn numeric_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

fn invalid_response() -> clips::LookupError {
    clips::LookupError::Twitch {
        status: auth_status(&AuthError::InvalidResponse).as_u16(),
        code: AuthError::InvalidResponse.to_string(),
    }
}

/// The first clip of a Get Clips response, without labels; an empty `data` means Twitch has no such clip.
fn clip_from_helix(body: &serde_json::Value) -> Result<clips::Clip, clips::LookupError> {
    let data = body["data"].as_array().ok_or_else(invalid_response)?;
    let Some(clip) = data.first() else {
        return Err(clips::LookupError::NotFound);
    };
    clip_item(clip)
}

/// One clip of a Get Clips response, without labels.
fn clip_item(clip: &serde_json::Value) -> Result<clips::Clip, clips::LookupError> {
    let text = |key: &str| {
        clip[key]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(invalid_response)
    };
    let duration = clip["duration"]
        .as_f64()
        .filter(|d| d.is_finite() && *d > 0.0)
        .ok_or_else(invalid_response)?;
    let broadcaster_id = text("broadcaster_id")?;
    if !numeric_id(&broadcaster_id) {
        return Err(invalid_response());
    }
    Ok(clips::Clip {
        id: text("id")?,
        title: text("title")?,
        broadcaster_name: text("broadcaster_name")?,
        broadcaster_id,
        duration_ms: (duration * 1000.0).round() as u64,
        labels: Vec::new(),
    })
}

/// The content classification labels of a Get Channel Information response; a channel Twitch no longer lists has
/// none.
fn labels_from_helix(body: &serde_json::Value) -> Result<Vec<String>, clips::LookupError> {
    let data = body["data"].as_array().ok_or_else(invalid_response)?;
    let Some(channel) = data.first() else {
        return Ok(Vec::new());
    };
    channel["content_classification_labels"]
        .as_array()
        .ok_or_else(invalid_response)?
        .iter()
        .map(|l| l.as_str().map(str::to_owned).ok_or_else(invalid_response))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_clips_responses_become_clips_or_errors() {
        let clip = serde_json::json!({ "data": [{
            "id": "CrispyJollyGullHassaanChop-nPlLKGxGRcBj37e4", "title": "<b>F1</b>",
            "broadcaster_id": "12826", "broadcaster_name": "Twitch", "duration": 28.4,
            "embed_url": "https://example.com/" }] });
        assert_eq!(
            clip_from_helix(&clip),
            Ok(clips::Clip {
                id: "CrispyJollyGullHassaanChop-nPlLKGxGRcBj37e4".into(),
                title: "<b>F1</b>".into(),
                broadcaster_name: "Twitch".into(),
                broadcaster_id: "12826".into(),
                duration_ms: 28_400,
                labels: Vec::new(),
            })
        );
        assert_eq!(
            clip_from_helix(&serde_json::json!({ "data": [] })),
            Err(clips::LookupError::NotFound)
        );
        let base = serde_json::json!({ "id": "a", "title": "t", "broadcaster_id": "1", "broadcaster_name": "b", "duration": 5 });
        let without = |key: &str| {
            let mut c = base.clone();
            c.as_object_mut().unwrap().remove(key);
            serde_json::json!({ "data": [c] })
        };
        let with = |key: &str, value: serde_json::Value| {
            let mut c = base.clone();
            c[key] = value;
            serde_json::json!({ "data": [c] })
        };
        for body in [
            serde_json::json!({}),
            without("duration"),
            with("duration", serde_json::json!(-1)),
            without("title"),
            without("broadcaster_id"),
            with("broadcaster_id", serde_json::json!("1&first=100")),
            with("broadcaster_id", serde_json::json!("")),
        ] {
            assert_eq!(clip_from_helix(&body), Err(invalid_response()), "{body}");
        }
    }

    #[test]
    fn get_users_responses_become_channels() {
        let user = serde_json::json!({ "data": [{ "id": "12826", "login": "twitch",
            "display_name": "<b>Twitch</b>", "profile_image_url": "https://example.com/" }] });
        assert_eq!(
            channel_from_helix(&user),
            Ok(Some(clips::Channel {
                id: "12826".into(),
                login: "twitch".into(),
                display_name: "<b>Twitch</b>".into(),
            }))
        );
        assert_eq!(
            channel_from_helix(&serde_json::json!({ "data": [] })),
            Ok(None)
        );
        for body in [
            serde_json::json!({}),
            serde_json::json!({ "data": [{ "id": "1&x=2", "login": "a", "display_name": "a" }] }),
            serde_json::json!({ "data": [{ "id": "1", "display_name": "a" }] }),
        ] {
            assert_eq!(channel_from_helix(&body), Err(invalid_response()), "{body}");
        }
    }

    #[test]
    fn recent_clips_keep_their_view_counts() {
        let item = |id: &str, views: serde_json::Value| {
            serde_json::json!({ "id": id, "title": "t", "broadcaster_id": "1",
                "broadcaster_name": "b", "duration": 30.0, "view_count": views })
        };
        let body = serde_json::json!({ "data": [item("a", 5.into()), item("b", 50.into())] });
        let clips = recent_from_helix(&body).unwrap();
        let got: Vec<(&str, u64)> = clips.iter().map(|(c, v)| (c.id.as_str(), *v)).collect();
        assert_eq!(got, [("a", 5), ("b", 50)]);
        assert_eq!(clips[0].0.duration_ms, 30_000);
        assert_eq!(
            recent_from_helix(&serde_json::json!({ "data": [] })),
            Ok(Vec::new())
        );
        assert_eq!(
            recent_from_helix(&serde_json::json!({})),
            Err(invalid_response())
        );
        let body = serde_json::json!({ "data": [
            item("a", serde_json::Value::Null),
            { "id": "b", "view_count": 1 },
            item("c", 7.into()),
        ] });
        let got: Vec<String> = recent_from_helix(&body)
            .unwrap()
            .into_iter()
            .map(|(c, _)| c.id)
            .collect();
        assert_eq!(got, ["c"], "malformed clips are left out, the rest kept");
    }

    #[test]
    fn recent_clips_ask_for_the_whole_window_up_to_now() {
        let now = time::Timestamp::UNIX_EPOCH
            .checked_add(time::days(100))
            .unwrap();
        let path = recent_clips_path("12826", 90, now);
        assert!(path.starts_with("/clips?broadcaster_id=12826&"), "{path}");
        let since = now.checked_sub(time::days(90)).unwrap();
        assert!(
            path.contains(&format!("started_at={}", time::secs(since))),
            "{path}"
        );
        assert!(
            path.contains(&format!("ended_at={}", time::secs(now))),
            "{path}"
        );
    }

    #[tokio::test]
    async fn a_shoutout_to_your_own_channel_says_so_without_asking_twitch() {
        use integrations::twitch::auth::{FAKE_USER_ID, fake_stored_token};
        let http = integrations::tls::https_client(integrations::tls::client_config().unwrap());
        let auth = TwitchAuth::new(
            "cid".into(),
            "http://127.0.0.1:1",
            http.clone(),
            Arc::new(integrations::secrets::InMemory::with(fake_stored_token())),
        );
        // Nothing listens on the Helix address: a request would fail with another code.
        let lookup = TwitchClips {
            helix: "http://127.0.0.1:1".into(),
            http,
            twitch: Arc::new(RwLock::new(auth)),
        };
        assert_eq!(
            clips::ShoutoutTwitch::shoutout(&lookup, FAKE_USER_ID).await,
            Err("shoutout.self".to_owned())
        );
    }

    #[test]
    fn refused_shoutouts_say_why() {
        assert_eq!(shoutout_code(HelixError::Refused(429)), "shoutout.cooldown");
        assert_eq!(shoutout_code(HelixError::Refused(400)), "shoutout.refused");
        assert_eq!(
            shoutout_code(HelixError::Refused(403)),
            "twitch.scope_required"
        );
        assert_eq!(
            shoutout_code(HelixError::Refused(500)),
            "twitch.request_refused"
        );
        assert_eq!(
            shoutout_code(HelixError::RateLimited(None)),
            "twitch.rate_limited"
        );
        assert_eq!(
            shoutout_code(HelixError::Auth(AuthError::SignInRequired)),
            AuthError::SignInRequired.to_string()
        );
    }

    #[test]
    fn channel_responses_give_their_labels() {
        let channel = serde_json::json!({ "data": [{ "broadcaster_id": "1",
            "content_classification_labels": ["Gambling", "ProfanityVulgarity"] }] });
        assert_eq!(
            labels_from_helix(&channel),
            Ok(vec!["Gambling".into(), "ProfanityVulgarity".into()])
        );
        let none = serde_json::json!({ "data": [{ "content_classification_labels": [] }] });
        assert_eq!(labels_from_helix(&none), Ok(Vec::new()));
        assert_eq!(
            labels_from_helix(&serde_json::json!({ "data": [] })),
            Ok(Vec::new())
        );
        for body in [
            serde_json::json!({}),
            serde_json::json!({ "data": [{}] }),
            serde_json::json!({ "data": [{ "content_classification_labels": [1] }] }),
        ] {
            assert_eq!(labels_from_helix(&body), Err(invalid_response()), "{body}");
        }
    }
}
