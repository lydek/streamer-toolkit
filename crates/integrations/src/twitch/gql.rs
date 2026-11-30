//! Twitch's undocumented web GQL, used anonymously for one thing only: a clip's signed video file URL for SO clip
//! playback. This breaks Twitch's terms and can stop working at any time, so every failure means the official
//! embed plays instead. It never sends the user's token: no `Authorization`, only the web player's public
//! Client-ID, which nothing else uses (Helix and sign-in take the user's own Client ID).

use std::time::Duration;

use http::{Request, header};
use http_body_util::{BodyExt, Full, Limited};

use crate::tls::HttpsClient;

pub const GQL_URL: &str = "https://gql.twitch.tv/gql";
/// The Client-ID of Twitch's own web player.
const WEB_CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";
/// The only host a clip video URL is accepted from: Twitch's clip CDN, as found in November 2026. The clip
/// overlay's CSP allows `media-src` for this host only.
pub const CLIP_CDN_HOST: &str = "d1ndex63qxojbr.cloudfront.net";

/// Short: the clip overlay shows nothing while the lookup runs, and the embed is there to fall back to.
const TIMEOUT: Duration = Duration::from_secs(4);
/// The answer is about 1 KB; anything far larger is not one.
const MAX_BODY: usize = 64 * 1024;
const CLIP_QUERY: &str = "query($slug:ID!){clip(slug:$slug){\
    playbackAccessToken(params:{platform:\"web\",playerBackend:\"mediaplayer\",playerType:\"site\"}){signature value} \
    videoQualities{sourceURL quality}}}";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClipVideoError {
    #[error("twitch.unreachable")]
    Unreachable,
    #[error("twitch.request_refused")]
    Refused(u16),
    /// Not the expected shape, no such clip, or a video URL off the CDN host.
    #[error("twitch.invalid_response")]
    InvalidResponse,
}

/// The signed video file URL of clip `slug` (letters, digits, `_` and `-` only), from one anonymous request.
pub async fn clip_video_url(
    http: &HttpsClient,
    url: &str,
    slug: &str,
) -> Result<String, ClipVideoError> {
    let body = serde_json::json!({ "query": CLIP_QUERY, "variables": { "slug": slug } });
    let req = Request::post(url)
        .header("Client-Id", WEB_CLIENT_ID)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Full::new(body.to_string().into()))
        .map_err(|_| ClipVideoError::InvalidResponse)?;
    let body = tokio::time::timeout(TIMEOUT, async {
        let res = http
            .request(req)
            .await
            .map_err(|_| ClipVideoError::Unreachable)?;
        if !res.status().is_success() {
            return Err(ClipVideoError::Refused(res.status().as_u16()));
        }
        Limited::new(res.into_body(), MAX_BODY)
            .collect()
            .await
            .map(|b| b.to_bytes())
            .map_err(|_| ClipVideoError::Unreachable)
    })
    .await
    .map_err(|_| ClipVideoError::Unreachable)??;
    let body = serde_json::from_slice(&body).map_err(|_| ClipVideoError::InvalidResponse)?;
    parse_clip_video(&body)
}

/// `<source>?sig=<signature>&token=<value>` from a clip query answer. The source is the highest listed quality,
/// else the token's `clip_uri` (Twitch puts its lowest quality there), and must be on [`CLIP_CDN_HOST`].
pub fn parse_clip_video(body: &serde_json::Value) -> Result<String, ClipVideoError> {
    let invalid = || ClipVideoError::InvalidResponse;
    let clip = &body["data"]["clip"];
    let token = &clip["playbackAccessToken"];
    let signature = token["signature"].as_str().ok_or_else(invalid)?;
    let value = token["value"].as_str().ok_or_else(invalid)?;
    if signature.is_empty() || !signature.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let best = clip["videoQualities"].as_array().and_then(|qualities| {
        qualities
            .iter()
            .filter_map(|q| {
                let quality = q["quality"].as_str()?.parse::<u32>().ok()?;
                Some((quality, q["sourceURL"].as_str()?))
            })
            .max_by_key(|(quality, _)| *quality)
            .map(|(_, source)| source.to_owned())
    });
    let source = match best {
        Some(source) => source,
        None => serde_json::from_str::<serde_json::Value>(value)
            .ok()
            .and_then(|v| v["clip_uri"].as_str().map(str::to_owned))
            .ok_or_else(invalid)?,
    };
    if !on_clip_cdn(&source) {
        return Err(invalid());
    }
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("sig", signature)
        .append_pair("token", value)
        .finish();
    Ok(format!("{source}?{query}"))
}

/// An `https://` URL on [`CLIP_CDN_HOST`] exactly (no port, user info, query or fragment), in printable ASCII.
fn on_clip_cdn(url: &str) -> bool {
    let Some((host, path)) = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
    else {
        return false;
    };
    host.eq_ignore_ascii_case(CLIP_CDN_HOST)
        && path
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'?' | b'#' | b'\\'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tls::{client_config, https_client};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    const SOURCE: &str =
        "https://d1ndex63qxojbr.cloudfront.net/nauth/28003ace/landscape/avc/720/index.mp4";
    const VALUE: &str = r#"{"authorization":{"forbidden":false,"reason":""},"clip_uri":"https://d1ndex63qxojbr.cloudfront.net/nauth/28003ace/landscape/avc/360/index.mp4","clip_slug":"Clip","expires":1796117008,"user_id":"","version":3}"#;

    fn answer(qualities: serde_json::Value, value: &str) -> serde_json::Value {
        serde_json::json!({ "data": { "clip": {
            "playbackAccessToken": { "signature": "41df60c6fb", "value": value },
            "videoQualities": qualities } } })
    }

    fn signed(source: &str) -> String {
        let token = form_urlencoded::byte_serialize(VALUE.as_bytes()).collect::<String>();
        format!("{source}?sig=41df60c6fb&token={token}")
    }

    #[test]
    fn the_highest_quality_is_signed_else_the_clip_uri() {
        let qualities = serde_json::json!([
            { "sourceURL": SOURCE.replace("720", "480"), "quality": "480" },
            { "sourceURL": SOURCE, "quality": "720" },
        ]);
        assert_eq!(
            parse_clip_video(&answer(qualities, VALUE)),
            Ok(signed(SOURCE))
        );
        let clip_uri = SOURCE.replace("720", "360");
        for empty in [serde_json::json!([]), serde_json::Value::Null] {
            assert_eq!(
                parse_clip_video(&answer(empty, VALUE)),
                Ok(signed(&clip_uri))
            );
        }
    }

    #[test]
    fn unexpected_answers_and_other_hosts_fail() {
        let quality = |url: &str| serde_json::json!([{ "sourceURL": url, "quality": "720" }]);
        let mut cases = vec![
            serde_json::json!({ "data": { "clip": null } }),
            serde_json::json!({ "errors": [{ "message": "service error" }] }),
            answer(serde_json::json!([]), "not json"),
            answer(serde_json::json!([]), r#"{"clip_uri":""}"#),
        ];
        for url in [
            "http://d1ndex63qxojbr.cloudfront.net/a.mp4",
            "https://evil.cloudfront.net/a.mp4",
            "https://d1ndex63qxojbr.cloudfront.net.evil.example/a.mp4",
            "https://d1ndex63qxojbr.cloudfront.net:8443/a.mp4",
            "https://user@d1ndex63qxojbr.cloudfront.net/a.mp4",
            "https://d1ndex63qxojbr.cloudfront.net/a.mp4?x=1",
            "https://d1ndex63qxojbr.cloudfront.net/a b.mp4",
            "https://d1ndex63qxojbr.cloudfront.net",
            "javascript:alert(1)",
        ] {
            cases.push(answer(quality(url), VALUE));
        }
        let mut bad_signature = answer(quality(SOURCE), VALUE);
        bad_signature["data"]["clip"]["playbackAccessToken"]["signature"] = "a&b".into();
        cases.push(bad_signature);
        for body in cases {
            assert_eq!(
                parse_clip_video(&body),
                Err(ClipVideoError::InvalidResponse),
                "{body}"
            );
        }
    }

    /// Answers one request with `status` and `body`; hands over the request it read.
    async fn fake_gql(
        status: &'static str,
        body: String,
    ) -> (String, tokio::sync::oneshot::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::oneshot::channel();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0; 8192];
            let n = socket.read(&mut buf).await.unwrap();
            let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
            let res = format!(
                "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(res.as_bytes()).await;
        });
        (format!("http://{address}/gql"), rx)
    }

    #[tokio::test]
    async fn the_request_is_anonymous_and_names_the_clip() {
        let http = https_client(client_config().unwrap());
        let ok = answer(
            serde_json::json!([{ "sourceURL": SOURCE, "quality": "720" }]),
            VALUE,
        );
        let (url, request) = fake_gql("200 OK", ok.to_string()).await;
        assert_eq!(
            clip_video_url(&http, &url, "Clip-1").await,
            Ok(signed(SOURCE))
        );
        let request = request.await.unwrap().to_ascii_lowercase();
        assert!(request.starts_with("post /gql "), "{request}");
        assert!(request.contains(&format!("client-id: {WEB_CLIENT_ID}")));
        assert!(!request.contains("authorization"), "never the user's token");
        assert!(
            request.contains(r#""variables":{"slug":"clip-1"}"#),
            "{request}"
        );

        let (url, _) = fake_gql("500 Internal Server Error", String::new()).await;
        assert_eq!(
            clip_video_url(&http, &url, "a").await,
            Err(ClipVideoError::Refused(500))
        );
        let (url, _) = fake_gql("200 OK", "not json".into()).await;
        assert_eq!(
            clip_video_url(&http, &url, "a").await,
            Err(ClipVideoError::InvalidResponse)
        );
    }

    #[tokio::test]
    async fn no_service_is_unreachable() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        let http = https_client(client_config().unwrap());
        let url = format!("http://{address}/gql");
        assert_eq!(
            clip_video_url(&http, &url, "a").await,
            Err(ClipVideoError::Unreachable)
        );
    }
}
