//! YouTube video addresses, parsed in one place for the song list and the singing booth.

/// The 11-character video ID in a `youtube.com/watch?v=…` or `youtu.be/…` address.
pub fn video_id(url: &str) -> Option<&str> {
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

#[cfg(test)]
mod tests {
    use super::video_id;

    #[test]
    fn takes_the_id_from_youtube_video_addresses() {
        for (url, id) in [
            ("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "dQw4w9WgXcQ"),
            (
                "https://youtube.com/watch?list=x&v=dQw4w9WgXcQ&t=10",
                "dQw4w9WgXcQ",
            ),
            ("https://youtu.be/dQw4w9WgXcQ?si=abc", "dQw4w9WgXcQ"),
            ("http://m.youtube.com/watch?v=dQw4w9WgXcQ", "dQw4w9WgXcQ"),
            (
                "https://www.youtube.com/watch?v=SX_ViT4Ra7k&t=3",
                "SX_ViT4Ra7k",
            ),
        ] {
            assert_eq!(video_id(url), Some(id), "{url}");
        }
    }

    #[test]
    fn refuses_anything_but_youtube_video_addresses() {
        for bad in [
            "https://www.youtube.com/channel/UC123",
            "https://youtu.be/short",
            "https://example.com/watch?v=dQw4w9WgXcQ",
            "javascript:alert(1)",
            "youtu.be/dQw4w9WgXcQ",
            // A longer ID is another video; only YouTube's own addresses count.
            "https://youtu.be/SX_ViT4Ra7kX",
            "https://youtu.be/SX_ViT4Ra7k.mp4",
            "https://evil.com/r?u=youtu.be/SX_ViT4Ra7k",
            "https://evil.com/youtube.com/watch?v=SX_ViT4Ra7k",
        ] {
            assert_eq!(video_id(bad), None, "{bad}");
        }
    }
}
