//! Picture files the toolkit imports (stamp card images, credits backgrounds): the formats it accepts, checked by
//! extension and content, and the names it stores them under.

/// Image formats the toolkit accepts (never SVG, which can carry script).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpg,
    Gif,
    Webp,
}

impl ImageFormat {
    const ALL: [Self; 4] = [Self::Png, Self::Jpg, Self::Gif, Self::Webp];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpg => "jpg",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpg => "image/jpeg",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        let ext = ext.to_ascii_lowercase();
        let ext = if ext == "jpeg" { "jpg" } else { ext.as_str() };
        Self::ALL.into_iter().find(|f| f.extension() == ext)
    }

    /// The format `file_name`'s extension names, if the content starts the way that format does.
    pub fn detect(file_name: &str, bytes: &[u8]) -> Option<Self> {
        let format = Self::from_extension(file_name.rsplit_once('.')?.1)?;
        let magic = match format {
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            Self::Jpg => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
            Self::Gif => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
            Self::Webp => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        };
        magic.then_some(format)
    }

    /// A stored image's file name: a UUID and one of the extensions; anything else is never served.
    pub fn of_file(name: &str) -> Option<Self> {
        let (stem, ext) = name.split_once('.')?;
        if !is_uuid(stem) {
            return None;
        }
        Self::ALL.into_iter().find(|f| f.extension() == ext)
    }
}

/// A lowercase, hyphenated UUID, as the toolkit names stored files.
pub fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b) || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0190a1b2-0000-7000-8000-000000000001";

    #[test]
    fn images_need_matching_extension_and_magic_bytes() {
        assert_eq!(
            ImageFormat::detect("a.png", b"\x89PNG\r\n\x1a\n.."),
            Some(ImageFormat::Png)
        );
        assert_eq!(
            ImageFormat::detect("a.JPEG", &[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(ImageFormat::Jpg)
        );
        assert_eq!(
            ImageFormat::detect("a.gif", b"GIF89a"),
            Some(ImageFormat::Gif)
        );
        assert_eq!(
            ImageFormat::detect("a.webp", b"RIFF\0\0\0\0WEBPVP8 "),
            Some(ImageFormat::Webp)
        );
        assert_eq!(ImageFormat::detect("a.png", b"GIF89a"), None);
        assert_eq!(ImageFormat::detect("a.svg", b"<svg"), None);
        assert_eq!(
            ImageFormat::of_file(&format!("{UUID}.png")),
            Some(ImageFormat::Png)
        );
        assert_eq!(ImageFormat::of_file("../settings.json"), None);
        assert_eq!(ImageFormat::of_file(&format!("{UUID}.svg")), None);
    }
}
