//! The file checks animation packs and overlay templates share: the type allowlist (no SVG), magic bytes, `<script>`
//! and `on*` refusal in HTML, and plain Windows-safe paths. Callers map [`Refusal`] to their own error codes.

use crate::file_name::safe_segment;

/// What kind of file was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// A script file, `<script>`, an `on*` attribute or `javascript:`.
    Script,
    /// `<iframe>`, `<base>` or `<meta>`.
    Markup,
    /// Not an allowed type, content that does not match its extension, or a bad path.
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) kind: Refused,
    /// The file, and the line and column for HTML.
    pub(crate) detail: String,
}

fn refusal(kind: Refused, detail: impl Into<String>) -> Refusal {
    Refusal {
        kind,
        detail: detail.into(),
    }
}

/// The served type of an allowed file name: HTML, CSS, images, fonts, audio; none can run. No SVG, AVIF or ICO.
pub(crate) fn content_type(path: &str) -> Option<&'static str> {
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        _ => return None,
    })
}

/// An image or a font by extension, for template variables and layers that take one kind only.
pub(crate) fn is_image(name: &str) -> bool {
    content_type(name).is_some_and(|t| t.starts_with("image/"))
}

pub(crate) fn is_font(name: &str) -> bool {
    content_type(name).is_some_and(|t| t.starts_with("font/"))
}

/// Assets besides the entry HTML, by extension; none can run.
pub(crate) fn asset_ok(name: &str, bytes: &[u8]) -> Result<(), Refusal> {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    let starts = |magic: &[u8]| bytes.starts_with(magic);
    let ok = match ext.as_deref() {
        Some("js" | "mjs") => return Err(refusal(Refused::Script, name)),
        Some("css") => std::str::from_utf8(bytes).is_ok(),
        Some("png") => starts(b"\x89PNG\r\n\x1a\n"),
        Some("jpg" | "jpeg") => starts(&[0xFF, 0xD8, 0xFF]),
        Some("gif") => starts(b"GIF87a") || starts(b"GIF89a"),
        Some("webp") => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        Some("woff") => starts(b"wOFF"),
        Some("woff2") => starts(b"wOF2"),
        Some("ttf") => starts(&[0, 1, 0, 0]) || starts(b"true"),
        Some("otf") => starts(b"OTTO"),
        Some("mp3") => {
            starts(b"ID3") || (bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0)
        }
        Some("ogg") => starts(b"OggS"),
        Some("wav") => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE",
        _ => {
            return Err(refusal(
                Refused::Invalid,
                format!("{name}: not an allowed type"),
            ));
        }
    };
    if ok {
        Ok(())
    } else {
        Err(refusal(
            Refused::Invalid,
            format!("{name}: the content does not match its extension"),
        ))
    }
}

/// Line and column (1-based) of byte `at` in `text`.
pub(crate) fn place(text: &str, at: usize) -> (usize, usize) {
    let before = &text[..at];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, column)
}

/// Refuses `<script` and `javascript:` text, `on*=` attributes and attribute values that are `javascript:` once
/// character references and the characters browsers ignore are gone ([`Refused::Script`]), and `<iframe`, `<base`
/// and `<meta` ([`Refused::Markup`]) anywhere in `text`, naming `file` and where the first one is.
/// shortcut: a tokenizer for tags and attributes, not an HTML parser; it errs on the side of refusing, and the
/// Overlay CSP blocks inline script and outside frames anyway.
pub(crate) fn html_ok(file: &str, text: &str) -> Result<(), Refusal> {
    match html_scan(text) {
        None => Ok(()),
        Some((kind, line, column)) => Err(refusal(kind, format!("{file}:{line}:{column}"))),
    }
}

/// HTML whitespace: tab, line feed, form feed, carriage return and space.
fn ws(b: u8) -> bool {
    matches!(b, b'\t' | b'\n' | 0x0c | b'\r' | b' ')
}

/// One attribute of a start tag.
pub(crate) struct Attr {
    /// Lowercase.
    pub(crate) name: String,
    /// With character references decoded; `None` when there is no `=`.
    pub(crate) value: Option<String>,
    /// Byte offsets of the name and of the value.
    pub(crate) at: usize,
    pub(crate) value_at: usize,
}

/// A start tag outside comments.
pub(crate) struct Tag {
    pub(crate) attrs: Vec<Attr>,
    pub(crate) at: usize,
}

impl Tag {
    pub(crate) fn attr(&self, name: &str) -> Option<&Attr> {
        self.attrs.iter().find(|a| a.name == name)
    }
}

/// The start tags of `html` with their attributes, the way a browser reads them: comments are skipped, names are
/// lowercase, any HTML whitespace separates, values are quoted or bare, and character references are decoded.
pub(crate) fn tags(html: &str) -> Vec<Tag> {
    let b = html.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
        } else if html[i..].starts_with("<!--") {
            i = html[i + 4..].find("-->").map_or(b.len(), |e| i + 4 + e + 3);
        } else if b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
            let at = i;
            i += 1;
            while i < b.len() && !ws(b[i]) && b[i] != b'/' && b[i] != b'>' {
                i += 1;
            }
            let mut attrs = Vec::new();
            loop {
                while i < b.len() && (ws(b[i]) || b[i] == b'/') {
                    i += 1;
                }
                if i >= b.len() || b[i] == b'>' {
                    break;
                }
                let start = i;
                // A leading `=` is part of the name, as in browsers.
                i += 1;
                while i < b.len() && !ws(b[i]) && !matches!(b[i], b'/' | b'>' | b'=') {
                    i += 1;
                }
                let name = html[start..i].to_ascii_lowercase();
                let mut j = i;
                while j < b.len() && ws(b[j]) {
                    j += 1;
                }
                let (mut value, mut value_at) = (None, start);
                if b.get(j) == Some(&b'=') {
                    j += 1;
                    while j < b.len() && ws(b[j]) {
                        j += 1;
                    }
                    value_at = j;
                    let raw = match b.get(j) {
                        Some(&q @ (b'"' | b'\'')) => {
                            let end = html[j + 1..].find(q as char).map_or(b.len(), |e| j + 1 + e);
                            value_at = j + 1;
                            let raw = &html[j + 1..end];
                            j = (end + 1).min(b.len());
                            raw
                        }
                        _ => {
                            let from = j;
                            while j < b.len() && !ws(b[j]) && b[j] != b'>' {
                                j += 1;
                            }
                            &html[from..j]
                        }
                    };
                    value = Some(decode(raw));
                    i = j;
                }
                attrs.push(Attr {
                    name,
                    value,
                    at: start,
                    value_at,
                });
            }
            out.push(Tag { attrs, at });
        } else {
            i += 1;
        }
    }
    out
}

/// Character references in an attribute value: numeric ones (with or without the closing `;`) and the named ones
/// that can hide a scheme (`&colon;`, `&Tab;`, `&NewLine;`) or another reference (`&amp;`).
fn decode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let named = [
            ("colon;", ':'),
            ("Tab;", '\t'),
            ("NewLine;", '\n'),
            ("amp;", '&'),
            ("lt;", '<'),
            ("gt;", '>'),
            ("quot;", '"'),
            ("apos;", '\''),
            ("sol;", '/'),
        ];
        if let Some(num) = rest.strip_prefix('#') {
            let (hex, digits) = match num.strip_prefix(['x', 'X']) {
                Some(h) => (true, h),
                None => (false, num),
            };
            let len = digits
                .bytes()
                .take_while(|c| {
                    if hex {
                        c.is_ascii_hexdigit()
                    } else {
                        c.is_ascii_digit()
                    }
                })
                .count();
            let code = u32::from_str_radix(&digits[..len], if hex { 16 } else { 10 }).ok();
            if let Some(c) = code.map(|c| {
                if c == 0 {
                    '\u{fffd}'
                } else {
                    char::from_u32(c).unwrap_or('\u{fffd}')
                }
            }) {
                out.push(c);
                let skip = rest.len() - digits.len() + len;
                rest = &rest[skip..];
                rest = rest.strip_prefix(';').unwrap_or(rest);
                continue;
            }
        } else if let Some((name, c)) = named.iter().find(|(n, _)| rest.starts_with(n)) {
            out.push(*c);
            rest = &rest[name.len()..];
            continue;
        }
        out.push('&');
    }
    out.push_str(rest);
    out
}

/// Whether an attribute value is a `javascript:` URL as a browser takes it: leading control characters and spaces
/// and every tab and line break are ignored, the scheme is case-insensitive.
fn is_script_url(value: &str) -> bool {
    let url: String = value
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    url.get(..11)
        .is_some_and(|s| s.eq_ignore_ascii_case("javascript:"))
}

/// What [`html_ok`] refuses first in `text`, with its line and column.
pub(crate) fn html_scan(text: &str) -> Option<(Refused, usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let markup = ["<iframe", "<base", "<meta"]
        .into_iter()
        .filter_map(|tag| lower.find(tag))
        .min();
    let mut found = [lower.find("<script"), lower.find("javascript:")]
        .into_iter()
        .flatten()
        .min();
    for tag in tags(text) {
        for a in &tag.attrs {
            let handler = a
                .name
                .strip_prefix("on")
                .is_some_and(|r| !r.is_empty() && r.bytes().all(|c| c.is_ascii_alphabetic()))
                && a.value.is_some();
            let at = if handler {
                Some(a.at)
            } else {
                a.value
                    .as_deref()
                    .filter(|v| is_script_url(v))
                    .map(|_| a.value_at)
            };
            if let Some(at) = at {
                found = Some(found.map_or(at, |f| f.min(at)));
            }
        }
    }
    let (kind, at) = match (found, markup) {
        (Some(s), Some(m)) if m < s => (Refused::Markup, m),
        (Some(s), _) => (Refused::Script, s),
        (None, Some(m)) => (Refused::Markup, m),
        (None, None) => return None,
    };
    let (line, column) = place(text, at);
    Some((kind, line, column))
}

/// The final path of an open file, as the system resolved it (every link and junction followed).
#[cfg(windows)]
fn final_path(file: &std::fs::File) -> Option<std::path::PathBuf> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut buf = vec![0u16; 1024];
    loop {
        // SAFETY: the handle belongs to `file`, which lives through the call; `buf` has the length given.
        let n = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle() as _,
                buf.as_mut_ptr(),
                buf.len() as u32,
                0,
            )
        } as usize;
        match n {
            0 => return None,
            n if n > buf.len() => buf.resize(n, 0),
            n => return Some(std::ffi::OsString::from_wide(&buf[..n]).into()),
        }
    }
}

#[cfg(unix)]
fn final_path(file: &std::fs::File) -> Option<std::path::PathBuf> {
    use std::os::fd::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
}

/// Reads `rel` under `base` (a folder already resolved with `canonicalize`) from one open handle: the file is opened
/// once, the handle's own final path must be inside `base`, and the bytes come from that same handle, so a folder or
/// file swapped for a link or junction after any earlier check cannot redirect the read. At most `limit` bytes; a
/// larger file is `None`.
pub(crate) fn read_in(base: &std::path::Path, rel: &str, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = std::fs::File::open(base.join(rel)).ok()?;
    if !final_path(&file)?.starts_with(base) || !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// A path inside a zip or folder as plain `/`-separated segments Windows creates as written: no `..`, no absolute
/// path, no device names (`CON`, `NUL`…) or characters Windows refuses. A trailing dot or space is refused too:
/// Windows drops it, so `img./a.png` would land on `img/a.png` past the duplicate check.
pub(crate) fn plain_path(name: &str) -> bool {
    !name.starts_with('/') && name.split('/').all(safe_segment)
}

#[cfg(test)]
mod tests;
