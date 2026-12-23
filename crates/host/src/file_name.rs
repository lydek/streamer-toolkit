//! File and folder names that are safe to create on Windows, for paths read from zips (backups, card packs).

/// Windows also takes the superscript digits as digits here (`COM¹`).
const RESERVED: [&str; 28] = [
    "CON",
    "PRN",
    "AUX",
    "NUL",
    "COM1",
    "COM2",
    "COM3",
    "COM4",
    "COM5",
    "COM6",
    "COM7",
    "COM8",
    "COM9",
    "COM\u{b9}",
    "COM\u{b2}",
    "COM\u{b3}",
    "LPT1",
    "LPT2",
    "LPT3",
    "LPT4",
    "LPT5",
    "LPT6",
    "LPT7",
    "LPT8",
    "LPT9",
    "LPT\u{b9}",
    "LPT\u{b2}",
    "LPT\u{b3}",
];

/// One path segment that Windows creates as written: not empty, `.` or `..`, at most 255 UTF-16 units, no trailing dot or
/// space (Windows drops them), none of `\ : * ? " < > |` or control characters, and not a device name (`CON`, `NUL`,
/// `COM1`…, also with an extension, in any case).
pub(crate) fn safe_segment(s: &str) -> bool {
    let stem = s.split('.').next().unwrap_or_default();
    !s.is_empty()
        && s.encode_utf16().count() <= 255
        && s != "."
        && s != ".."
        && !s.ends_with(['.', ' '])
        && !s.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
        && !s.chars().any(char::is_control)
        && !RESERVED.iter().any(|r| stem.eq_ignore_ascii_case(r))
}

/// [`toolkit_core::files::write_new`] off the async threads; it runs to its end even when the request is gone.
pub(crate) async fn write_new(
    path: std::path::PathBuf,
    bytes: axum::body::Bytes,
) -> std::io::Result<()> {
    tokio::task::spawn_blocking(move || toolkit_core::files::write_new(&path, &bytes)).await?
}

#[cfg(test)]
mod tests {
    use super::safe_segment;

    #[test]
    fn only_names_windows_creates_as_written_pass() {
        for ok in [
            "a.png",
            "style.css",
            "con2.txt",
            "my file.woff2",
            "COM10",
            ".hidden",
        ] {
            assert!(safe_segment(ok), "{ok}");
        }
        for bad in [
            "",
            ".",
            "..",
            "a.",
            "a ",
            "a\\b",
            "a:b",
            "a*b",
            "a?b",
            "a\"b",
            "a<b",
            "a>b",
            "a|b",
            "a\0b",
            "a\nb",
            "CON",
            "con",
            "Nul.txt",
            "com1.png",
            "LPT9",
            "aux.tar.gz",
            "COM\u{b9}.css",
            "lpt\u{b2}",
            "LPT\u{b3}.txt",
        ] {
            assert!(!safe_segment(bad), "{bad:?}");
        }
        assert!(safe_segment(&"a".repeat(255)));
        assert!(safe_segment(&"字".repeat(255)));
        assert!(!safe_segment(&"字".repeat(256)));
        assert!(!safe_segment(&"a".repeat(256)));
    }
}
