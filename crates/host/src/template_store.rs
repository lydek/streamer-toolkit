//! The overlay template store (docs/design/overlay-templates.md §4, §6, §9): `<data>/templates/<kind>/<UUID>/` folders,
//! their checks, and the read-only routes that serve them. Until the apply step exists (segment 4) OBS reads only the
//! built-in templates; the preview reads a folder as it is (the draft).
//! Not yet used outside tests and the routes: the admin API and the editor build on [`load`].
// The loader has no caller until the admin API (segment 4); remove this then.
#![allow(dead_code)]

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use axum::{
    Router,
    extract::{Path as UrlPath, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};

use crate::{
    file_checks::{Refused, asset_ok, content_type, html_scan, plain_path, read_in, tags},
    templates::MAX_SERVED_BYTES,
};
use validate::{Inputs, Template};

mod validate;

/// The most files, bytes and folder depth one template folder may hold.
const MAX_FILES: usize = 200;
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const MAX_DEPTH: usize = 8;
/// The metadata files' own size limits.
const MAX_JSON_BYTES: u64 = 256 * 1024;
const MAX_HTML_BYTES: u64 = 1024 * 1024;

/// The overlays that keep templates here. The stamp card keeps its animation packs (`card_packs`) until its
/// template replaces them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Chat,
    Alerts,
}

impl Kind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Alerts => "alerts",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        [Self::Chat, Self::Alerts]
            .into_iter()
            .find(|k| k.name() == name)
    }
}

/// A template folder name: a UUID in its canonical lowercase form.
pub(crate) fn is_uuid(s: &str) -> bool {
    uuid::Uuid::parse_str(s).is_ok_and(|u| u.hyphenated().to_string() == s)
}

/// A UUID in any spelling (case, braces, no hyphens), also with the trailing dots and spaces Windows drops: the
/// old folder route must never reach a template folder by one of them.
fn looks_like_uuid(s: &str) -> bool {
    uuid::Uuid::parse_str(s.trim_end_matches(['.', ' '])).is_ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    /// The template cannot be used until this is fixed.
    Error,
    /// A layer left out or a variable value replaced by its default; the rest works.
    Skipped,
}

/// One thing wrong, naming the file and, for HTML and CSS, the place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Issue {
    pub(crate) level: Level,
    /// `template.missing`, `template.file`, `template.script`, `template.markup`, `template.css`, `template.json`,
    /// `template.part`, `template.var`, `template.vars` or `template.layer`.
    pub(crate) code: &'static str,
    pub(crate) file: String,
    /// Line and column, 1-based.
    pub(crate) at: Option<(usize, usize)>,
    pub(crate) detail: String,
}

impl Issue {
    fn new(
        level: Level,
        code: &'static str,
        file: &str,
        at: Option<(usize, usize)>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            level,
            code,
            file: file.to_owned(),
            at,
            detail: detail.into(),
        }
    }
}

/// What a template folder holds: the checked template (none when `template.json` is unusable) and every issue.
#[derive(Debug)]
pub(crate) struct Loaded {
    pub(crate) template: Option<Template>,
    pub(crate) issues: Vec<Issue>,
}

impl Loaded {
    /// No error: the template may be used. Skipped layers and replaced values do not stop it.
    pub(crate) fn usable(&self) -> bool {
        self.template.is_some() && self.issues.iter().all(|i| i.level != Level::Error)
    }
}

/// The folder `templates/<kind>/<id>` itself, only if it is a real folder there: a link or junction in its place
/// would point reads somewhere else.
fn template_dir(data_dir: &Path, kind: Kind, id: &str) -> Option<PathBuf> {
    if !is_uuid(id) {
        return None;
    }
    let kind_dir = data_dir
        .join(toolkit_core::paths::TEMPLATES)
        .join(kind.name())
        .canonicalize()
        .ok()?;
    let dir = kind_dir.join(id).canonicalize().ok()?;
    (dir.parent() == Some(kind_dir.as_path())).then_some(dir)
}

struct Folder {
    /// Path inside the folder, `/` separated, and content.
    files: Vec<(String, Vec<u8>)>,
    total: u64,
}

/// A whole file, at most `limit` bytes, from one open handle.
fn read_limited(path: &Path, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// Reads the folder without following links; a link, a path Windows would change or too much stuff is an issue.
fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Folder, issues: &mut Vec<Issue>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        issues.push(Issue::new(
            Level::Error,
            "template.file",
            rel,
            None,
            "the folder cannot be read",
        ));
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let bad = |why: &str| {
            Issue::new(
                Level::Error,
                "template.file",
                &path,
                None,
                format!("{path}: {why}"),
            )
        };
        let Ok(meta) = entry.metadata() else {
            issues.push(bad("unreadable"));
            continue;
        };
        let kind = meta.file_type();
        if kind.is_symlink() || !plain_path(&path) {
            issues.push(bad("a link or a path Windows would change"));
        } else if kind.is_dir() {
            if depth >= MAX_DEPTH {
                issues.push(bad("folders nested too deep"));
            } else {
                walk(&entry.path(), &path, depth + 1, out, issues);
            }
        } else if out.files.len() >= MAX_FILES || out.total + meta.len() > MAX_BYTES {
            issues.push(bad("more than 200 files or 20 MB"));
            return;
        } else {
            match read_limited(&entry.path(), MAX_BYTES - out.total) {
                Some(bytes) => {
                    out.total += bytes.len() as u64;
                    out.files.push((path, bytes));
                }
                None => issues.push(bad("unreadable or too big")),
            }
        }
    }
}

/// The part keys of real `data-part` attributes in `html` (comments skipped, character references decoded), with
/// their line and column.
fn html_parts(html: &str) -> Vec<(String, usize, usize)> {
    tags(html)
        .iter()
        .filter_map(|t| {
            let a = t.attr("data-part")?;
            let (line, column) = crate::file_checks::place(html, a.at);
            Some((a.value.clone()?, line, column))
        })
        .collect()
}

/// Where a tag carrying `data-part` also has a `style` attribute (it would beat the template's CSS layers).
fn part_with_style_attribute(html: &str) -> Option<usize> {
    tags(html)
        .iter()
        .find(|t| t.attr("data-part").is_some() && t.attr("style").is_some())
        .map(|t| t.at)
}

/// Where `!important` first appears in `css` (comments and strings are not told apart: it errs on refusing).
fn important(css: &str) -> Option<usize> {
    css.match_indices('!').find_map(|(i, _)| {
        css[i + 1..]
            .trim_start()
            .get(..9)
            .filter(|w| w.eq_ignore_ascii_case("important"))
            .map(|_| i)
    })
}

/// Checks a template folder: every file against the shared checks, `template.html` for script, event attributes and
/// frames, then `template.json` and `vars.json`.
pub(crate) fn load(dir: &Path, kind: Kind) -> Loaded {
    let mut issues = Vec::new();
    let mut folder = Folder {
        files: Vec::new(),
        total: 0,
    };
    if !dir.is_dir() {
        issues.push(Issue::new(
            Level::Error,
            "template.missing",
            "",
            None,
            "the template folder does not exist",
        ));
        return Loaded {
            template: None,
            issues,
        };
    }
    walk(dir, "", 0, &mut folder, &mut issues);
    let file = |name: &str| folder.files.iter().find(|(n, _)| n == name).map(|(_, b)| b);
    let mut push = |level: Level,
                    code: &'static str,
                    file: &str,
                    at: Option<(usize, usize)>,
                    detail: String| {
        issues.push(Issue::new(level, code, file, at, detail));
    };
    for (name, bytes) in &folder.files {
        let len = bytes.len() as u64;
        match name.as_str() {
            "template.json" | "vars.json" if len > MAX_JSON_BYTES => {
                push(
                    Level::Error,
                    "template.file",
                    name,
                    None,
                    format!("{name}: larger than 256 KB"),
                );
            }
            "template.html" if len > MAX_HTML_BYTES => {
                push(
                    Level::Error,
                    "template.file",
                    name,
                    None,
                    "template.html: larger than 1 MB".into(),
                );
            }
            // The template's own metadata; a general asset may not be JSON.
            "template.json" | "vars.json" | "template.html" => {}
            _ => {
                if let Err(r) = asset_ok(name, bytes) {
                    let (code, why) = match r.kind {
                        Refused::Script => ("template.script", ""),
                        Refused::Markup => ("template.markup", ""),
                        Refused::Type => ("template.file", ": not an allowed type"),
                        Refused::Content => (
                            "template.file",
                            ": the content does not match its extension",
                        ),
                    };
                    push(Level::Error, code, name, None, format!("{}{why}", r.detail));
                }
            }
        }
    }
    let html = match file("template.html").map(|b| std::str::from_utf8(b)) {
        Some(Ok(html)) => html,
        Some(Err(_)) => {
            push(
                Level::Error,
                "template.file",
                "template.html",
                None,
                "template.html is not UTF-8".into(),
            );
            ""
        }
        None => {
            push(
                Level::Error,
                "template.missing",
                "template.html",
                None,
                "template.html is missing".into(),
            );
            ""
        }
    };
    if let Some((r, line, column)) = html_scan(html) {
        let code = if r == Refused::Script {
            "template.script"
        } else {
            "template.markup"
        };
        push(
            Level::Error,
            code,
            "template.html",
            Some((line, column)),
            format!("template.html:{line}:{column}"),
        );
    }
    if let Some(at) = part_with_style_attribute(html) {
        let (line, column) = crate::file_checks::place(html, at);
        push(
            Level::Error,
            "template.css",
            "template.html",
            Some((line, column)),
            "a part with a style attribute".into(),
        );
    }
    if let Some(Ok(css)) = file("style.css").map(|b| std::str::from_utf8(b))
        && let Some(at) = important(css)
    {
        let (line, column) = crate::file_checks::place(css, at);
        push(
            Level::Error,
            "template.css",
            "style.css",
            Some((line, column)),
            "!important in style.css".into(),
        );
    }
    let template = match file("template.json") {
        None => {
            push(
                Level::Error,
                "template.missing",
                "template.json",
                None,
                "template.json is missing".into(),
            );
            None
        }
        Some(json) => {
            let files: HashSet<String> = folder
                .files
                .iter()
                .map(|(n, _)| n.clone())
                .filter(|n| !n.contains('/'))
                .collect();
            let parts = html_parts(html);
            validate::check(
                &Inputs {
                    kind,
                    json,
                    vars_json: file("vars.json").map(Vec::as_slice),
                    html_parts: &parts,
                    files: &files,
                },
                &mut issues,
            )
        }
    };
    Loaded { template, issues }
}

/// A file response for the template routes: only allowlisted types, only plain paths, and 404 for anything else, so
/// a probe cannot tell a missing file from a refused one.
fn file_response(path: &str, read: impl FnOnce(&str) -> Option<Vec<u8>>) -> Response {
    let Some(content_type) = content_type(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !plain_path(path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match read(path) {
        Some(data) => ([(header::CONTENT_TYPE, content_type)], data).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `GET /templates/<kind>/{id}/{*path}` for OBS, called by the kind's own `/templates/<kind>/{*path}` route (axum
/// cannot hold both for the one URL). `path` is what follows the kind. `None`: its first segment is not a template
/// ID, so the caller serves it as before. Built-ins only until the apply step exists: a template of the user has a
/// draft but no snapshot, so it is 404.
pub(crate) fn obs_file(
    path: &str,
    is_built_in: impl Fn(&str) -> bool,
    read_built_in: impl FnOnce(&str, &str) -> Option<Vec<u8>>,
) -> Option<Response> {
    let (id, rest) = path.split_once('/')?;
    if is_built_in(id) {
        Some(file_response(rest, |p| read_built_in(id, p)))
    } else {
        looks_like_uuid(id).then(|| StatusCode::NOT_FOUND.into_response())
    }
}

/// `GET /templates/draft/{kind}/{id}/{*path}` for the preview: the working folder as it is, even with errors. The
/// template headers come from `templates::headers`.
pub(crate) fn draft_routes(data_dir: PathBuf) -> Router {
    Router::new()
        .route("/templates/draft/{kind}/{id}/{*path}", get(serve_draft))
        .with_state(data_dir)
}

async fn serve_draft(
    State(data_dir): State<PathBuf>,
    UrlPath((kind, id, path)): UrlPath<(String, String, String)>,
) -> Response {
    let Some(kind) = Kind::from_name(&kind) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    tokio::task::spawn_blocking(move || {
        file_response(&path, |p| {
            read_in(&template_dir(&data_dir, kind, &id)?, p, MAX_SERVED_BYTES)
        })
    })
    .await
    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
pub(crate) mod tests;
