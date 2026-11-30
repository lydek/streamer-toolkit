//! The clip queue's lookup port: Helix for clips and labels, Twitch's web GQL (anonymous) for video files.

use std::sync::Arc;

use axum::http::StatusCode;
use integrations::{
    tls::HttpsClient,
    twitch::{
        auth::{AuthError, TwitchAuth},
        gql,
        helix::{Helix, HelixError},
    },
};
use tokio::sync::RwLock;

use super::auth_status;

/// Clips for the SO clip queue, from Helix Get Clips and Get Channel
/// Information with the broadcaster's sign-in (no scope needed). Video files come from `gql` without it.
pub(crate) struct TwitchClips {
    pub(crate) helix: String,
    pub(crate) gql: String,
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

    fn video_url<'a>(
        &'a self,
        id: &'a clips::ClipId,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<String, clips::LookupError>> + Send + 'a>,
    > {
        // Never through `Helix`: it would send the user's token.
        Box::pin(async move {
            gql::clip_video_url(&self.http, &self.gql, id.as_str())
                .await
                .map_err(|e| clips::LookupError::Twitch {
                    status: StatusCode::BAD_GATEWAY.as_u16(),
                    code: e.to_string(),
                })
        })
    }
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
