//! The file checks animation packs and overlay templates share: the type allowlist (no SVG), magic bytes, `<script>`
//! and `on*` refusal in HTML, and plain Windows-safe paths. Callers map [`Refusal`] to their own error codes.

use crate::file_name::safe_segment;
use toolkit_core::{audio, image::ImageFormat};

/// What kind of file was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// A script file, `<script>`, an `on*` attribute or `javascript:`.
    Script,
    /// `<iframe>`, `<base>` or `<meta>`.
    Markup,
    /// Not an allowed type.
    Type,
    /// The content does not match the extension.
    Content,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) kind: Refused,
    /// The file, and the line and column for HTML; no words.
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
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => {
            return ImageFormat::from_extension(&ext)
                .map(ImageFormat::content_type)
                .or_else(|| audio::Format::from_extension(&ext).map(audio::Format::content_type));
        }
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
        Some("woff") => starts(b"wOFF"),
        Some("woff2") => starts(b"wOF2"),
        Some("ttf") => starts(&[0, 1, 0, 0]) || starts(b"true"),
        Some("otf") => starts(b"OTTO"),
        Some(e) if ImageFormat::from_extension(e).is_some() => {
            ImageFormat::detect(name, bytes).is_some()
        }
        Some(e) if audio::Format::from_extension(e).is_some() => {
            audio::Format::detect(name, bytes).is_some()
        }
        _ => return Err(refusal(Refused::Type, name)),
    };
    if ok {
        Ok(())
    } else {
        Err(refusal(Refused::Content, name))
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

/// Elements whose content a browser reads as text up to their end tag: a `<!--` in them opens no comment.
const RAW_TEXT: [&str; 7] = [
    "style", "title", "textarea", "xmp", "noembed", "noframes", "noscript",
];

/// The start tags of `html` with their attributes, the way a browser reads them: comments are skipped, names are
/// lowercase, any HTML whitespace separates, values are quoted or bare, and character references are decoded. Tags in
/// [`RAW_TEXT`] are listed too: inside an SVG, a browser does read them as tags.
/// An end tag has attributes as well, which are read over, not listed.
pub(crate) fn tags(html: &str) -> Vec<Tag> {
    read(html).0
}

/// [`tags`], and from where on they cannot be trusted. What is in a [`RAW_TEXT`] element is text in HTML and tags in
/// an SVG or a `<select>`, and a `<![CDATA[` ends elsewhere in each; telling them apart takes a whole HTML parser, and
/// a quote or comment opened there hides what follows from one reading or the other.
fn read(html: &str) -> (Vec<Tag>, Option<usize>) {
    let b = html.as_bytes();
    let mut unsure = None;
    let mut out = Vec::new();
    let mut i = 0;
    let mut raw_text: Option<&str> = None;
    // Whether the end tag of `name` starts at `at`.
    let ends = |name: &str, at: usize| {
        let end = at + 2 + name.len();
        html[at..].starts_with("</")
            && (html.get(at + 2..end)).is_some_and(|n| n.eq_ignore_ascii_case(name))
            && b.get(end)
                .is_none_or(|&c| ws(c) || matches!(c, b'/' | b'>'))
    };
    while i < b.len() {
        if b[i] != b'<' {
            i += 1;
            continue;
        }
        let ended = raw_text.is_some_and(|name| ends(name, i));
        if ended {
            raw_text = None;
        }
        if raw_text.is_some() || starts_with_ignoring_case(&html[i..], "<![CDATA[") {
            unsure = unsure.or(Some(i));
        }
        let closes = b.get(i + 1) == Some(&b'/');
        let named = b
            .get(i + 1 + usize::from(closes))
            .is_some_and(u8::is_ascii_alphabetic);
        if raw_text.is_none()
            && let Some(comment) = html[i..].strip_prefix("<!--")
        {
            i = b.len() - after_comment(comment).len();
        } else if raw_text.is_none()
            && !named
            && (closes || matches!(b.get(i + 1), Some(b'!' | b'?')))
        {
            // A comment to a browser, which ends at the first `>`.
            i = html[i..].find('>').map_or(b.len(), |end| i + end + 1);
        } else if named && (raw_text.is_none() || !closes) {
            let at = i;
            i += 1 + usize::from(closes);
            let named_at = i;
            while i < b.len() && !ws(b[i]) && b[i] != b'/' && b[i] != b'>' {
                i += 1;
            }
            let name = &html[named_at..i];
            let inside = raw_text;
            if !closes && raw_text.is_none() {
                raw_text = RAW_TEXT
                    .into_iter()
                    .find(|raw| raw.eq_ignore_ascii_case(name));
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
            // In raw text this may be no tag at all: an end tag its attributes seem to hold counts.
            if let Some(name) = inside
                && let Some(end) = (at + 1..i).find(|&j| b[j] == b'<' && ends(name, j))
            {
                i = end;
            }
            if !closes {
                out.push(Tag { attrs, at });
            }
        } else {
            i += 1;
        }
    }
    (out, unsure)
}

fn starts_with_ignoring_case(text: &str, start: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(start))
}

/// Where anything that could be an `on*=` attribute or a `javascript:` value starts in `text` from `from` on, whatever
/// surrounds it.
fn script_anywhere(text: &str, from: usize) -> Option<usize> {
    let b = text.as_bytes();
    let handler = (from.max(1)..b.len()).find(|&i| {
        let letters = |at: usize| {
            b[at..]
                .iter()
                .take_while(|c| c.is_ascii_alphabetic())
                .count()
        };
        (ws(b[i - 1]) || matches!(b[i - 1], b'/' | b'"' | b'\''))
            && b[i..]
                .get(..2)
                .is_some_and(|on| on.eq_ignore_ascii_case(b"on"))
            && letters(i) > 2
            && b[i + letters(i)..].iter().find(|c| !ws(**c)) == Some(&b'=')
    });
    // A `javascript:` holds no `=`, so each value is read up to the next one.
    let mut at = from;
    let mut url = None;
    for part in text[from..].split('=') {
        let value = part.trim_start_matches(|c: char| c.is_ascii() && ws(c as u8));
        let value = value.strip_prefix(['"', '\'']).unwrap_or(value);
        if at > from && is_script_url(&decode(value)) {
            url = Some(at + part.len() - value.len());
            break;
        }
        at += part.len() + 1;
    }
    handler.into_iter().chain(url).min()
}

/// What follows a comment, given the text after its `<!--`. As in browsers, `<!-->` and `<!--->` are whole comments, and
/// `--!>` ends one as `-->` does.
fn after_comment(text: &str) -> &str {
    if let Some(rest) = text.strip_prefix('>').or_else(|| text.strip_prefix("->")) {
        return rest;
    }
    // One pass to the first end, so a file full of comments is not read to its end for each.
    text.match_indices('-')
        .find_map(|(at, _)| {
            let rest = text[at..].strip_prefix("--")?;
            rest.strip_prefix('>').or_else(|| rest.strip_prefix("!>"))
        })
        .unwrap_or_default()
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
    let (tags, unsure) = read(text);
    if let Some(at) = unsure.and_then(|from| script_anywhere(text, from)) {
        found = Some(found.map_or(at, |f| f.min(at)));
    }
    for tag in tags {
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
pub(crate) mod tests;
