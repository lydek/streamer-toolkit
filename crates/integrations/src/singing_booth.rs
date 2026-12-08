//! 雷虎練唱台's local API: a separate program on this machine with its own song library and accompaniment jobs. The
//! toolkit reads the library and the jobs, asks it to prepare a YouTube song, and opens a song in it. Only this
//! machine is ever addressed.

use std::time::Duration;

use http::{Method, Request, StatusCode, header};
use http_body_util::{BodyExt, Full, Limited};
use serde::{Deserialize, de::DeserializeOwned};

use crate::tls::HttpsClient;

/// Reads answer at once on this machine; preparing only queues a job.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Finding videos searches YouTube for each line, four at a time.
const FIND_TIMEOUT: Duration = Duration::from_secs(60);
/// Lines sent to find videos at once.
pub const FIND_MAX: usize = 5;
/// The library lists every song with up to 3,000 characters of lyrics each.
const MAX_BODY: usize = 32 * 1024 * 1024;

/// `http://<host>:<port>` for `address` (`<host>:<port>`) when the host is this machine exactly (`127.0.0.1` or
/// `localhost`), so a setting can never send requests elsewhere.
pub fn base_url(address: &str) -> Option<String> {
    Some(format!("http://{}", normalized_address(address)?))
}

/// `address` as kept: `<host>:<port>` with the host on this machine and the port in plain digits (no sign or leading
/// zero); `None` otherwise.
pub fn normalized_address(address: &str) -> Option<String> {
    let (host, port) = address.trim().rsplit_once(':')?;
    let plain =
        !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) && !port.starts_with('0');
    let port = port.parse::<u16>().ok().filter(|_| plain)?;
    (host == "127.0.0.1" || host == "localhost").then(|| format!("{host}:{port}"))
}

/// A song in the booth's library.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BoothSong {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: String,
    /// `https://www.youtube.com/watch?v=<id>` for a song from YouTube.
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub steps: Steps,
    /// `queued`, `failed`, `cancelled` or `paused` while its download is not done; absent once it is.
    #[serde(default)]
    pub dl_state: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Steps {
    #[serde(default)]
    pub import: bool,
    /// The accompaniment is ready.
    #[serde(default)]
    pub separate: bool,
}

/// One of the booth's recent jobs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Job {
    /// `process` (download and accompaniment) or `variant` (another key or speed).
    pub kind: String,
    /// The song's ID.
    pub song: String,
    /// `queued`, `running`, `done`, `error` or `cancelled`.
    pub status: String,
}

#[derive(Deserialize)]
struct Status {
    #[serde(default)]
    jobs: Vec<Job>,
}

/// A YouTube video the booth found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video {
    /// `https://www.youtube.com/watch?v=<id>`.
    pub url: String,
    pub title: String,
    pub channel: String,
}

#[derive(Deserialize)]
struct Found {
    #[serde(default)]
    items: Vec<FoundItem>,
}

#[derive(Deserialize)]
struct FoundItem {
    #[serde(default)]
    input: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    channel: String,
    #[serde(default)]
    error: Option<String>,
}

/// Text as compared for [`sure`]: letters and digits only (full-width ones as half-width), lower case.
fn bare(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            _ => c,
        })
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `video` is surely the song `title` by `artist`: its title holds the whole song title (2 characters or
/// more), and the artist, when there is one, is in its title or channel name. Anything less is for the streamer to
/// check.
pub fn sure(title: &str, artist: &str, video: &Video) -> bool {
    let (title, artist) = (bare(title), bare(artist));
    let (named, channel) = (bare(&video.title), bare(&video.channel));
    title.chars().count() >= 2
        && named.contains(&title)
        && (artist.is_empty() || named.contains(&artist) || channel.contains(&artist))
}

#[derive(Deserialize)]
struct Refusal {
    error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BoothError {
    /// Not running, or not answering as the booth does.
    #[error("singing_booth.unreachable")]
    Unreachable,
    /// It answered no, with its own (Chinese) reason.
    #[error("singing_booth.refused")]
    Refused(String),
}

/// The booth's song IDs: lower-case letters and digits, 6–16 of them; nothing else goes back into a request.
pub fn is_song_id(id: &str) -> bool {
    (6..=16).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// The 11-character video ID in a `youtube.com/watch?v=…` or `youtu.be/…` address.
fn video_id(url: &str) -> Option<&str> {
    let url = url.trim();
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let rest = match rest.strip_prefix("youtu.be/") {
        Some(r) => r,
        None => ["www.youtube.com/", "m.youtube.com/", "youtube.com/"]
            .iter()
            .find_map(|host| rest.strip_prefix(host))?
            .strip_prefix("watch?")?
            .split('&')
            .find_map(|kv| kv.strip_prefix("v="))?,
    };
    let id = rest.get(..11)?;
    let id_char = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    let ends = matches!(
        rest.as_bytes().get(11),
        None | Some(b'?' | b'&' | b'#' | b'/')
    );
    (id.bytes().all(id_char) && ends).then_some(id)
}

/// Lower case, blanks trimmed and runs of blanks as one.
fn folded(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A song the toolkit wants an accompaniment for.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    pub title: &'a str,
    /// Empty: no artist.
    pub artist: &'a str,
    pub youtube_url: Option<&'a str>,
}

/// The booth's song for `wanted`: the one from the same YouTube video, else one with the same title (and artist, when
/// both have one).
// shortcut: titles must match after folding case and blanks; match more loosely if streamers' libraries need it.
pub fn find<'a>(library: &'a [BoothSong], wanted: Wanted<'_>) -> Option<&'a BoothSong> {
    let video = wanted.youtube_url.and_then(video_id);
    video
        .and_then(|v| {
            library
                .iter()
                .find(|s| s.source_url.as_deref().and_then(video_id) == Some(v))
        })
        .or_else(|| {
            let (title, artist) = (folded(wanted.title), folded(wanted.artist));
            library.iter().find(|s| {
                folded(&s.title) == title
                    && (artist.is_empty() || s.artist.is_empty() || folded(&s.artist) == artist)
            })
        })
}

/// Where a wanted song's accompaniment stands in the booth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accompaniment {
    Ready,
    /// Downloading or being prepared.
    Preparing,
    /// The download or the preparing stopped; it can be tried again.
    Failed,
    /// Not in the library, but it has a YouTube link to prepare it from.
    Missing,
    /// Not in the library and no link: the booth cannot prepare it.
    NoLink,
}

/// How `song` (the booth's match for a wanted song, if any) stands, given the booth's recent `jobs`.
pub fn accompaniment(song: Option<&BoothSong>, jobs: &[Job], has_link: bool) -> Accompaniment {
    let Some(song) = song else {
        return if has_link {
            Accompaniment::Missing
        } else {
            Accompaniment::NoLink
        };
    };
    let working = jobs.iter().any(|j| {
        j.song == song.id
            && j.kind == "process"
            && matches!(j.status.as_str(), "queued" | "running")
    });
    match song.dl_state.as_deref() {
        _ if working => Accompaniment::Preparing,
        Some("queued" | "paused") => Accompaniment::Preparing,
        None if song.steps.separate => Accompaniment::Ready,
        // Failed or cancelled downloads, and imported songs whose preparing stopped.
        _ => Accompaniment::Failed,
    }
}

pub struct Booth {
    http: HttpsClient,
    base: String,
}

impl Booth {
    /// `None` when `address` is not on this machine.
    pub fn new(http: HttpsClient, address: &str) -> Option<Self> {
        Some(Self {
            http,
            base: base_url(address)?,
        })
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<T, BoothError> {
        self.call_within(TIMEOUT, method, path, body).await
    }

    async fn call_within<T: DeserializeOwned>(
        &self,
        timeout: Duration,
        method: Method,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<T, BoothError> {
        let mut req = Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.base))
            .header(header::ACCEPT, "application/json");
        if body.is_some() {
            req = req.header(header::CONTENT_TYPE, "application/json");
        }
        // No Origin header: the booth refuses requests from web pages on it, and this is a program.
        let req = req
            .body(Full::from(body.map(|b| b.to_string()).unwrap_or_default()))
            .map_err(|_| BoothError::Unreachable)?;
        let (status, bytes) = tokio::time::timeout(timeout, async {
            let res = self.http.request(req).await.ok()?;
            let status = res.status();
            let bytes = Limited::new(res.into_body(), MAX_BODY)
                .collect()
                .await
                .ok()?
                .to_bytes();
            Some((status, bytes))
        })
        .await
        .ok()
        .flatten()
        .ok_or(BoothError::Unreachable)?;
        if status == StatusCode::BAD_REQUEST
            && let Ok(r) = serde_json::from_slice::<Refusal>(&bytes)
        {
            return Err(BoothError::Refused(r.error));
        }
        if !status.is_success() {
            return Err(BoothError::Unreachable);
        }
        serde_json::from_slice(&bytes).map_err(|_| BoothError::Unreachable)
    }

    /// The library and the recent jobs.
    pub async fn library(&self) -> Result<(Vec<BoothSong>, Vec<Job>), BoothError> {
        let songs = self.call(Method::GET, "/api/songs", None).await?;
        let status: Status = self.call(Method::GET, "/api/status", None).await?;
        Ok((songs, status.jobs))
    }

    /// Asks the booth to download the YouTube video `url` and prepare its accompaniment. It refuses one it has or is
    /// downloading already.
    pub async fn prepare(&self, url: &str) -> Result<(), BoothError> {
        self.call::<serde_json::Value>(
            Method::POST,
            "/api/youtube",
            Some(serde_json::json!({ "url": url })),
        )
        .await
        .map(|_| ())
    }

    /// Prepares the accompaniment of song `id`, already in the library, again.
    pub async fn reprocess(&self, id: &str) -> Result<(), BoothError> {
        if !is_song_id(id) {
            return Err(BoothError::Unreachable);
        }
        self.call::<serde_json::Value>(
            Method::POST,
            &format!("/api/songs/{id}/process"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|_| ())
    }

    /// Opens the booth's own window.
    pub async fn open_window(&self) -> Result<(), BoothError> {
        self.call::<serde_json::Value>(Method::POST, "/api/open-app", Some(serde_json::json!({})))
            .await
            .map(|_| ())
    }

    /// The first YouTube video the booth finds for each of `queries` (at most [`FIND_MAX`]), in their order; `None` for
    /// none. A query naming a YouTube address finds nothing (the booth would read a whole playlist for one).
    pub async fn find_videos(&self, queries: &[String]) -> Result<Vec<Option<Video>>, BoothError> {
        let lines: Vec<String> = queries
            .iter()
            .take(FIND_MAX)
            .map(|q| q.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();
        let asked: Vec<&String> = lines
            .iter()
            .filter(|l| {
                let lower = l.to_lowercase();
                !l.is_empty() && !lower.contains("youtube.com") && !lower.contains("youtu.be")
            })
            .collect();
        if asked.is_empty() {
            return Ok(vec![None; lines.len()]);
        }
        let found: Found = self
            .call_within(
                FIND_TIMEOUT,
                Method::POST,
                "/api/youtube/resolve",
                Some(serde_json::json!({ "lines": asked })),
            )
            .await?;
        Ok(lines
            .iter()
            .map(|line| {
                found
                    .items
                    .iter()
                    .find(|it| &it.input == line && it.error.is_none())
                    .and_then(|it| {
                        let url = it.url.as_deref()?;
                        let id = video_id(url)?;
                        Some(Video {
                            url: format!("https://www.youtube.com/watch?v={id}"),
                            title: it.title.clone(),
                            channel: it.channel.clone(),
                        })
                    })
            })
            .collect())
    }

    /// Opens song `id` in the booth's own window, `key` semitones up (+) or down (−) from its original key; the booth
    /// takes −6 to +6.
    pub async fn open(&self, id: &str, key: i8) -> Result<(), BoothError> {
        if !is_song_id(id) {
            return Err(BoothError::Unreachable);
        }
        self.call::<serde_json::Value>(
            Method::POST,
            "/api/remote/open",
            Some(serde_json::json!({ "id": id, "key": key })),
        )
        .await
        .map(|_| ())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex};

    use axum::{
        Json, Router,
        extract::State,
        http::HeaderMap,
        response::IntoResponse,
        routing::{get, post},
    };

    use super::*;
    use crate::tls::{client_config, https_client};

    /// What the fake booth was sent: (path, body, had an Origin header).
    type Seen = Arc<Mutex<Vec<(String, serde_json::Value, bool)>>>;

    async fn fake_booth(seen: Seen) -> String {
        async fn youtube(
            State(seen): State<Seen>,
            headers: HeaderMap,
            Json(body): Json<serde_json::Value>,
        ) -> axum::response::Response {
            let known = body["url"] == "https://www.youtube.com/watch?v=known000000";
            seen.lock().unwrap().push((
                "/api/youtube".into(),
                body,
                headers.contains_key("origin"),
            ));
            if known {
                (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "這首歌已經在歌曲庫裡：Lemon" })),
                )
                    .into_response()
            } else {
                Json(serde_json::json!({ "id": "abc123def4", "job": "j1" })).into_response()
            }
        }
        async fn open(
            State(seen): State<Seen>,
            headers: HeaderMap,
            Json(body): Json<serde_json::Value>,
        ) -> Json<serde_json::Value> {
            seen.lock().unwrap().push((
                "/api/remote/open".into(),
                body,
                headers.contains_key("origin"),
            ));
            Json(serde_json::json!({ "seq": 1 }))
        }
        async fn resolve(
            State(seen): State<Seen>,
            headers: HeaderMap,
            Json(body): Json<serde_json::Value>,
        ) -> Json<serde_json::Value> {
            seen.lock().unwrap().push((
                "/api/youtube/resolve".into(),
                body.clone(),
                headers.contains_key("origin"),
            ));
            let items: Vec<_> = body["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|line| match line.as_str().unwrap() {
                    "米津玄師 Lemon" => serde_json::json!({
                        "id": "SX_ViT4Ra7k", "url": "https://www.youtube.com/watch?v=SX_ViT4Ra7k",
                        "title": "米津玄師 MV「Lemon」", "channel": "米津玄師", "duration": 276,
                        "from": "搜尋：米津玄師 Lemon", "input": line, "sheet": null, "row": null, "dup": null }),
                    "not a video" => serde_json::json!({
                        "url": "https://example.com/x", "title": "x", "channel": "", "input": line }),
                    _ => serde_json::json!({ "input": line, "error": "找不到符合的影片", "row": null }),
                })
                .collect();
            Json(serde_json::json!({ "items": items }))
        }
        let app = Router::new()
            .route(
                "/api/songs",
                get(|| async {
                    Json(serde_json::json!([
                        { "id": "abc123def4", "title": "Lemon", "artist": "米津玄師",
                          "source_url": "https://www.youtube.com/watch?v=known000000",
                          "steps": { "import": true, "separate": true, "pitch": true, "lyrics": true },
                          "takes": 2, "lyrics_text": "…" },
                        { "id": "fff000aaa1", "title": "YouTube 影片（排隊下載）", "dl_state": "queued", "steps": {} }
                    ]))
                }),
            )
            .route(
                "/api/status",
                get(|| async {
                    Json(serde_json::json!({ "version": "2.0.0", "queued_total": 1, "jobs": [
                        { "id": "j1", "kind": "process", "song": "fff000aaa1", "label": "youtube",
                          "status": "queued", "step": "排隊中", "progress": 0.0, "error": null, "order": 1 }
                    ] }))
                }),
            )
            .route("/api/youtube", post(youtube))
            .route("/api/remote/open", post(open))
            .route("/api/youtube/resolve", post(resolve))
            .with_state(seen);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        addr.to_string()
    }

    #[test]
    fn only_addresses_on_this_machine_are_used() {
        assert_eq!(
            base_url(" 127.0.0.1:8765 ").as_deref(),
            Some("http://127.0.0.1:8765")
        );
        assert_eq!(
            base_url("localhost:9000").as_deref(),
            Some("http://localhost:9000")
        );
        assert_eq!(
            normalized_address(" localhost:9000 ").as_deref(),
            Some("localhost:9000")
        );
        for bad in [
            "127.0.0.1:+8765",
            "127.0.0.1:08765",
            "user@127.0.0.1:8765",
            "127.0.0.1:8765/x",
            "[::1]:8765",
            "192.168.1.5:8765",
            "example.com:8765",
            "127.0.0.1",
            "127.0.0.1:0",
            "127.0.0.1:99999",
            "127.0.0.1.evil.com:80",
            "",
        ] {
            assert_eq!(base_url(bad), None, "{bad}");
        }
    }

    fn song(id: &str, title: &str, artist: &str, url: Option<&str>) -> BoothSong {
        BoothSong {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            source_url: url.map(Into::into),
            steps: Steps {
                import: true,
                separate: true,
            },
            dl_state: None,
        }
    }

    #[test]
    fn a_wanted_song_is_found_by_its_video_then_by_title_and_artist() {
        let library = [
            song(
                "aaaaaa1",
                "Lemon (MV)",
                "",
                Some("https://www.youtube.com/watch?v=SX_ViT4Ra7k"),
            ),
            song("aaaaaa2", "晴天", "周杰倫", None),
            song("aaaaaa3", "小幸運", "", None),
        ];
        let wanted = |title, artist, url| Wanted {
            title,
            artist,
            youtube_url: url,
        };
        let id = |w| find(&library, w).map(|s| s.id.as_str());
        assert_eq!(
            id(wanted(
                "Lemon",
                "米津玄師",
                Some("https://youtu.be/SX_ViT4Ra7k?t=3")
            )),
            Some("aaaaaa1")
        );
        assert_eq!(
            id(wanted(
                "Lemon",
                "",
                Some("https://m.youtube.com/watch?list=x&v=SX_ViT4Ra7k")
            )),
            Some("aaaaaa1")
        );
        assert_eq!(
            id(wanted(
                " 晴天 ",
                "周杰倫",
                Some("https://youtu.be/other000000")
            )),
            Some("aaaaaa2")
        );
        assert_eq!(id(wanted("晴天", "五月天", None)), None);
        assert_eq!(id(wanted("小幸運", "田馥甄", None)), Some("aaaaaa3"));
        assert_eq!(id(wanted("Lemon", "", None)), None);
        // A longer ID is another video; only YouTube's own addresses count.
        assert_eq!(video_id("https://youtu.be/SX_ViT4Ra7kX"), None);
        assert_eq!(video_id("https://youtu.be/SX_ViT4Ra7k.mp4"), None);
        assert_eq!(video_id("https://evil.com/r?u=youtu.be/SX_ViT4Ra7k"), None);
        assert_eq!(
            video_id("https://evil.com/youtube.com/watch?v=SX_ViT4Ra7k"),
            None
        );
        assert_eq!(
            video_id("https://www.youtube.com/watch?v=SX_ViT4Ra7k&t=3"),
            Some("SX_ViT4Ra7k")
        );
    }

    #[test]
    fn the_accompaniment_follows_the_library_and_the_jobs() {
        use Accompaniment::*;
        let job = |status: &str| Job {
            kind: "process".into(),
            song: "aaaaaa1".into(),
            status: status.into(),
        };
        let mut s = song("aaaaaa1", "Lemon", "", None);
        assert_eq!(accompaniment(None, &[], true), Missing);
        assert_eq!(accompaniment(None, &[], false), NoLink);
        assert_eq!(accompaniment(Some(&s), &[], false), Ready);
        assert_eq!(accompaniment(Some(&s), &[job("done")], false), Ready);
        s.steps.separate = false;
        assert_eq!(accompaniment(Some(&s), &[job("running")], false), Preparing);
        assert_eq!(accompaniment(Some(&s), &[job("error")], false), Failed);
        assert_eq!(accompaniment(Some(&s), &[], false), Failed);
        s.dl_state = Some("queued".into());
        assert_eq!(accompaniment(Some(&s), &[], false), Preparing);
        s.dl_state = Some("cancelled".into());
        assert_eq!(accompaniment(Some(&s), &[], false), Failed);
    }

    #[test]
    fn a_video_is_sure_only_with_the_whole_title_and_the_artist() {
        let video = |title: &str, channel: &str| Video {
            url: "https://www.youtube.com/watch?v=SX_ViT4Ra7k".into(),
            title: title.into(),
            channel: channel.into(),
        };
        let mv = video("米津玄師 MV「Lemon」", "米津玄師");
        assert!(sure("Lemon", "米津玄師", &mv));
        assert!(sure("ＬＥＭＯＮ", "", &mv));
        assert!(sure(
            "Lemon",
            "米津玄師",
            &video("Lemon (Official)", "Kenshi Yonezu 米津玄師")
        ));
        // Not the artist, part of the title only, or too short to tell.
        assert!(!sure("Lemon", "YOASOBI", &mv));
        assert!(!sure("Lemon Tree", "", &mv));
        assert!(!sure("愛", "", &video("愛", "")));
    }

    #[test]
    fn song_ids_are_short_lower_case_letters_and_digits() {
        assert!(is_song_id("abc123def4"));
        for bad in [
            "abc12",
            "ABC123def4",
            "abc123def4/../x",
            "a".repeat(17).as_str(),
        ] {
            assert!(!is_song_id(bad), "{bad}");
        }
    }

    #[tokio::test]
    async fn reads_the_library_prepares_youtube_songs_and_opens_one_without_an_origin() {
        let seen: Seen = Arc::default();
        let addr = fake_booth(seen.clone()).await;
        let booth = Booth::new(https_client(client_config().unwrap()), &addr).unwrap();
        let (songs, jobs) = booth.library().await.unwrap();
        assert_eq!(songs.len(), 2);
        assert!(songs[0].steps.separate);
        assert_eq!(songs[1].dl_state.as_deref(), Some("queued"));
        assert_eq!(jobs[0].song, "fff000aaa1");

        booth
            .prepare("https://www.youtube.com/watch?v=new00000000")
            .await
            .unwrap();
        assert_eq!(
            booth
                .prepare("https://www.youtube.com/watch?v=known000000")
                .await,
            Err(BoothError::Refused("這首歌已經在歌曲庫裡：Lemon".into()))
        );
        booth.open("abc123def4", -3).await.unwrap();
        assert_eq!(
            booth.open("../status", 0).await,
            Err(BoothError::Unreachable)
        );
        assert_eq!(
            booth.reprocess("../status").await,
            Err(BoothError::Unreachable)
        );
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 3);
        assert!(seen.iter().all(|(_, _, origin)| !origin));
        assert_eq!(
            seen[2].1,
            serde_json::json!({ "id": "abc123def4", "key": -3 })
        );
    }

    #[tokio::test]
    async fn finds_videos_in_order_and_never_asks_with_a_youtube_address() {
        let seen: Seen = Arc::default();
        let addr = fake_booth(seen.clone()).await;
        let booth = Booth::new(https_client(client_config().unwrap()), &addr).unwrap();
        let found = booth
            .find_videos(&[
                "nothing here".into(),
                " 米津玄師   Lemon ".into(),
                "list https://YouTube.com/playlist?list=PL1".into(),
                "not a video".into(),
            ])
            .await
            .unwrap();
        assert_eq!(
            found,
            [
                None,
                Some(Video {
                    url: "https://www.youtube.com/watch?v=SX_ViT4Ra7k".into(),
                    title: "米津玄師 MV「Lemon」".into(),
                    channel: "米津玄師".into(),
                }),
                None,
                None,
            ]
        );
        assert_eq!(
            seen.lock().unwrap()[0].1,
            serde_json::json!({ "lines": ["nothing here", "米津玄師 Lemon", "not a video"] })
        );
        // Nothing to ask: no request at all.
        assert_eq!(
            booth
                .find_videos(&["https://youtu.be/x".into()])
                .await
                .unwrap(),
            [None]
        );
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_booth_that_is_not_running_is_unreachable() {
        let free = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = free.local_addr().unwrap().to_string();
        drop(free);
        let booth = Booth::new(https_client(client_config().unwrap()), &addr).unwrap();
        assert_eq!(booth.library().await, Err(BoothError::Unreachable));
    }
}
