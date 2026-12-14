//! `template.json` and `vars.json` checks (docs/design/overlay-templates.md §5 and §6): parts, vars and layers.
//! Whatever fails here never reaches CSS: a bad part or var declaration is an error, a bad layer is left out whole,
//! and a bad var value falls back to the declared `default`.

use std::collections::{BTreeMap, HashSet};

use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Issue, Kind, Level};
use crate::file_checks::{is_font, is_image};

pub(super) const MAX_LAYERS: usize = 20;
const TEXT_MAX: usize = 200;
const LABEL_MAX: usize = 100;
const KEY_MAX: usize = 40;
/// The fonts the toolkit ships (a `font` variable or text layer may name one instead of a font file).
const BUILT_IN_FONTS: [&str; 3] = ["noto", "round", "serif"];
const UNITS: [&str; 10] = ["", "px", "%", "em", "rem", "vw", "vh", "deg", "s", "ms"];
const STROKES: [&str; 3] = ["none", "stroke", "shadow"];
/// The part the overlay produces itself (design §5, §7): never declared, never in `template.html`.
pub(super) const RUNTIME_PARTS: [&str; 1] = ["title-name"];

/// `^[a-z0-9-]{1,40}$`: part keys and layer IDs.
pub(super) fn part_key_ok(s: &str) -> bool {
    (1..=KEY_MAX).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `^[A-Za-z0-9-]{1,40}$`: variable keys, which become `--v-<key>`.
fn var_key_ok(s: &str) -> bool {
    (1..=KEY_MAX).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// `^[A-Za-z0-9._-]{1,100}$`: a file name a variable or layer may point at; none of `)`, quotes, `;`, `\`, space.
pub(super) fn file_name_ok(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// `#rrggbb` or `#rrggbbaa`.
fn color_ok(s: &str) -> bool {
    matches!(s.len(), 7 | 9) && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum VarType {
    Color,
    Number,
    Select,
    Toggle,
    Font,
    Image,
    Text,
}

#[derive(Debug, Deserialize)]
struct RawVar {
    key: String,
    #[serde(rename = "type")]
    ty: VarType,
    label: String,
    default: Value,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    unit: Option<String>,
    options: Option<Vec<String>>,
}

/// A declared variable that passed its checks, `default` included.
#[derive(Debug, Clone)]
pub(crate) struct Var {
    pub(crate) key: String,
    pub(crate) ty: VarType,
    pub(crate) label: String,
    pub(crate) default: Value,
    min: f64,
    max: f64,
    step: Option<f64>,
    unit: String,
    options: Vec<String>,
}

impl Var {
    /// Whether `v` is a legal value: the type's own check, a file only if it is in the template folder.
    fn accepts(&self, v: &Value, files: &HashSet<String>) -> bool {
        let text = v.as_str();
        match self.ty {
            VarType::Color => text.is_some_and(color_ok),
            VarType::Number => v.as_f64().is_some_and(|n| {
                let off = self.step.map_or(0.0, |s| {
                    let q = (n - self.min) / s;
                    (q - q.round()).abs()
                });
                (self.min..=self.max).contains(&n) && off < 1e-6
            }),
            VarType::Select => text.is_some_and(|s| self.options.iter().any(|o| o == s)),
            VarType::Toggle => v.is_boolean(),
            VarType::Text => text.is_some_and(|s| s.chars().count() <= TEXT_MAX),
            // An empty image is "none".
            VarType::Image => text.is_some_and(|s| {
                s.is_empty() || (file_name_ok(s) && is_image(s) && files.contains(s))
            }),
            VarType::Font => text.is_some_and(|s| font_ok(s, files)),
        }
    }
}

fn font_ok(s: &str, files: &HashSet<String>) -> bool {
    BUILT_IN_FONTS.contains(&s) || (file_name_ok(s) && is_font(s) && files.contains(s))
}

#[derive(Debug, Deserialize)]
struct RawPart {
    key: String,
    label: String,
    #[serde(default)]
    vars: Vec<String>,
    #[serde(default)]
    movable: bool,
    #[serde(default)]
    resizable: bool,
    size: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Part {
    pub(crate) key: String,
    pub(crate) label: String,
    pub(crate) vars: Vec<String>,
    pub(crate) movable: bool,
    pub(crate) resizable: bool,
    /// The number variable the resize handle changes.
    pub(crate) size: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LayerKind {
    Image {
        file: String,
        opacity: f64,
        radius: f64,
    },
    Text {
        text: String,
        font: String,
        size: f64,
        color: String,
        stroke: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Layer {
    pub(crate) id: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) h: Option<f64>,
    pub(crate) z: f64,
    pub(crate) visible: bool,
    pub(crate) kind: LayerKind,
}

/// A template that passed `template.json`; `values` hold every variable's checked value.
#[derive(Debug)]
pub(crate) struct Template {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) base: String,
    pub(crate) parts: Vec<Part>,
    pub(crate) vars: Vec<Var>,
    pub(crate) values: BTreeMap<String, Value>,
    pub(crate) layers: Vec<Layer>,
}

impl Template {
    /// The variables as `:root` custom properties. Colors, numbers, selects and toggles only, each already checked
    /// to be plain tokens; images, fonts and text never go through CSS (the overlay builds `url()` and
    /// `@font-face` itself and fills text with `textContent`).
    pub(crate) fn vars_css(&self) -> String {
        let mut css = String::from(":root {");
        for var in &self.vars {
            let value = &self.values[&var.key];
            let text = match var.ty {
                VarType::Color | VarType::Select => value.as_str().unwrap_or_default().to_owned(),
                VarType::Number => format!("{}{}", value.as_f64().unwrap_or_default(), var.unit),
                VarType::Toggle => u8::from(value.as_bool().unwrap_or_default()).to_string(),
                _ => continue,
            };
            css.push_str(&format!(" --v-{}: {text};", var.key));
        }
        css.push_str(" }");
        css
    }
}

fn error(code: &'static str, file: &str, detail: impl Into<String>) -> Issue {
    Issue::new(Level::Error, code, file, None, detail)
}

fn skipped(code: &'static str, file: &str, detail: impl Into<String>) -> Issue {
    Issue::new(Level::Skipped, code, file, None, detail)
}

/// The text of `template.json`, the HTML's part keys (with line and column) and the folder's top-level files.
pub(super) struct Inputs<'a> {
    pub(super) kind: Kind,
    pub(super) json: &'a [u8],
    pub(super) vars_json: Option<&'a [u8]>,
    pub(super) html_parts: &'a [(String, usize, usize)],
    pub(super) files: &'a HashSet<String>,
}

pub(super) fn check(input: &Inputs, issues: &mut Vec<Issue>) -> Option<Template> {
    const FILE: &str = "template.json";
    let Ok(Value::Object(root)) = serde_json::from_slice::<Value>(input.json) else {
        issues.push(error("template.json", FILE, "not a JSON object"));
        return None;
    };
    let mut fatal = false;
    let name = root
        .get("name")
        .and_then(Value::as_str)
        .map(|n| n.trim().to_owned())
        .filter(|n| (1..=LABEL_MAX).contains(&n.chars().count()));
    if name.is_none() {
        fatal = true;
        issues.push(error(
            "template.json",
            FILE,
            "name must be 1–100 characters",
        ));
    }
    if root.get("kind").and_then(Value::as_str) != Some(input.kind.name()) {
        fatal = true;
        issues.push(error(
            "template.json",
            FILE,
            format!(
                "kind must be \"{}\", the folder it is in",
                input.kind.name()
            ),
        ));
    }
    if root.get("format").and_then(Value::as_u64) != Some(1) {
        fatal = true;
        issues.push(error("template.json", FILE, "format must be 1"));
    }
    let base = match root.get("base") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(b)) if b.is_empty() || part_key_ok(b) => b.clone(),
        Some(_) => {
            fatal = true;
            issues.push(error(
                "template.json",
                FILE,
                "base must be a built-in template ID",
            ));
            String::new()
        }
    };
    let vars = vars(&root, input.files, issues);
    let parts = parts(&root, &vars, input.html_parts, issues);
    let layers = layers(&root, &parts, input.files, issues);
    let values = values(&vars, input.vars_json, input.files, issues);
    let name = name.filter(|_| !fatal)?;
    Some(Template {
        name,
        kind: input.kind,
        base,
        parts,
        vars,
        values,
        layers,
    })
}

/// A list field; anything but an array (or nothing) is an error.
fn list<'a>(root: &'a Map<String, Value>, field: &str, issues: &mut Vec<Issue>) -> &'a [Value] {
    match root.get(field) {
        None | Some(Value::Null) => &[],
        Some(Value::Array(items)) => items,
        Some(_) => {
            issues.push(error(
                "template.json",
                "template.json",
                format!("{field} must be a list"),
            ));
            &[]
        }
    }
}

fn vars(root: &Map<String, Value>, files: &HashSet<String>, issues: &mut Vec<Issue>) -> Vec<Var> {
    let mut seen = HashSet::new();
    let mut vars = Vec::new();
    for (i, item) in list(root, "vars", issues).iter().enumerate() {
        let at = format!("vars[{i}]");
        let raw = match serde_json::from_value::<RawVar>(item.clone()) {
            Ok(raw) => raw,
            Err(_) => {
                issues.push(error(
                    "template.var",
                    "template.json",
                    format!("{at}: not a valid declaration"),
                ));
                continue;
            }
        };
        let at = format!("vars.{}", raw.key);
        if !var_key_ok(&raw.key) || !seen.insert(raw.key.clone()) {
            issues.push(error(
                "template.var",
                "template.json",
                format!("{at}: the key is invalid or used twice"),
            ));
            continue;
        }
        match declare(raw, files) {
            Ok(var) => vars.push(var),
            Err(why) => issues.push(error(
                "template.var",
                "template.json",
                format!("{at}: {why}"),
            )),
        }
    }
    vars
}

fn declare(raw: RawVar, files: &HashSet<String>) -> Result<Var, &'static str> {
    if raw.label.trim().is_empty() || raw.label.chars().count() > LABEL_MAX {
        return Err("the label must be 1–100 characters");
    }
    let (min, max) = (raw.min.unwrap_or(0.0), raw.max.unwrap_or(0.0));
    let unit = raw.unit.unwrap_or_default();
    let options = raw.options.unwrap_or_default();
    match raw.ty {
        VarType::Number => {
            let ok = raw.min.is_some()
                && raw.max.is_some()
                && min.is_finite()
                && max.is_finite()
                && min <= max
                && raw.step.is_none_or(|s| s.is_finite() && s > 0.0)
                && UNITS.contains(&unit.as_str());
            if !ok {
                return Err("a number needs min <= max, a positive step and a known unit");
            }
        }
        VarType::Select => {
            let tokens = options
                .iter()
                .all(|o| (1..=KEY_MAX).contains(&o.len()) && file_name_ok(o));
            let unique = options.iter().collect::<HashSet<_>>().len() == options.len();
            if options.is_empty() || options.len() > 50 || !tokens || !unique {
                return Err("options must be 1–50 different names of letters, digits, . _ -");
            }
        }
        _ => {}
    }
    let var = Var {
        key: raw.key,
        ty: raw.ty,
        label: raw.label,
        default: raw.default,
        min,
        max,
        step: raw.step,
        unit,
        options,
    };
    if var.accepts(&var.default, files) {
        Ok(var)
    } else {
        Err("the default is not a legal value of its type")
    }
}

fn parts(
    root: &Map<String, Value>,
    vars: &[Var],
    html: &[(String, usize, usize)],
    issues: &mut Vec<Issue>,
) -> Vec<Part> {
    let mut seen = HashSet::new();
    let mut parts = Vec::new();
    for (i, item) in list(root, "parts", issues).iter().enumerate() {
        let Ok(raw) = serde_json::from_value::<RawPart>(item.clone()) else {
            issues.push(error(
                "template.part",
                "template.json",
                format!("parts[{i}]: not a valid declaration"),
            ));
            continue;
        };
        let at = format!("parts.{}", raw.key);
        let mut bad = |why: &str| {
            issues.push(error(
                "template.part",
                "template.json",
                format!("{at}: {why}"),
            ));
            false
        };
        let ok = if !part_key_ok(&raw.key) {
            bad("the key must be 1–40 characters of a-z, 0-9 and -")
        } else if RUNTIME_PARTS.contains(&raw.key.as_str()) {
            bad("the overlay makes this part itself; it cannot be declared")
        } else if !seen.insert(raw.key.clone()) {
            bad("declared twice")
        } else if raw.label.trim().is_empty() || raw.label.chars().count() > LABEL_MAX {
            bad("the label must be 1–100 characters")
        } else if let Some(v) = raw.vars.iter().find(|v| !vars.iter().any(|d| &d.key == *v)) {
            bad(&format!("the variable \"{v}\" is not declared"))
        } else if raw
            .size
            .as_ref()
            .is_some_and(|s| !vars.iter().any(|d| &d.key == s && d.ty == VarType::Number))
        {
            bad("size must be a declared number variable")
        } else {
            true
        };
        if ok {
            parts.push(Part {
                key: raw.key,
                label: raw.label,
                vars: raw.vars,
                movable: raw.movable,
                resizable: raw.resizable,
                size: raw.size,
            });
        }
    }
    // The HTML and the declarations must name the same parts.
    for (key, line, column) in html {
        if RUNTIME_PARTS.contains(&key.as_str()) {
            issues.push(Issue::new(
                Level::Error,
                "template.part",
                "template.html",
                Some((*line, *column)),
                format!("\"{key}\" is made by the overlay and must not be in template.html"),
            ));
        } else if !part_key_ok(key) {
            issues.push(Issue::new(
                Level::Error,
                "template.part",
                "template.html",
                Some((*line, *column)),
                format!("data-part \"{key}\" must be 1–40 characters of a-z, 0-9 and -"),
            ));
        } else if !parts.iter().any(|p| &p.key == key) {
            issues.push(Issue::new(
                Level::Error,
                "template.part",
                "template.html",
                Some((*line, *column)),
                format!("data-part \"{key}\" is not declared in template.json"),
            ));
        }
    }
    for part in &parts {
        if !html.iter().any(|(k, ..)| *k == part.key) {
            issues.push(error(
                "template.part",
                "template.json",
                format!(
                    "parts.{}: template.html has no data-part=\"{}\"",
                    part.key, part.key
                ),
            ));
        }
    }
    parts
}

fn layers(
    root: &Map<String, Value>,
    parts: &[Part],
    files: &HashSet<String>,
    issues: &mut Vec<Issue>,
) -> Vec<Layer> {
    let mut ids = HashSet::new();
    let mut layers = Vec::new();
    for (i, item) in list(root, "layers", issues).iter().enumerate() {
        let at = format!("layers[{i}]");
        if i >= MAX_LAYERS {
            issues.push(skipped(
                "template.layer",
                "template.json",
                format!("{at}: a template has at most {MAX_LAYERS} layers"),
            ));
            continue;
        }
        match layer(item, parts, files, &mut ids) {
            Ok(layer) => layers.push(layer),
            Err(why) => issues.push(skipped(
                "template.layer",
                "template.json",
                format!("{at}: left out, {why}"),
            )),
        }
    }
    layers
}

fn layer(
    item: &Value,
    parts: &[Part],
    files: &HashSet<String>,
    ids: &mut HashSet<String>,
) -> Result<Layer, &'static str> {
    let obj = item.as_object().ok_or("not an object")?;
    // A missing text field is `None`; one that is there must be a string.
    let text = |f: &str| match obj.get(f) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err("a text field is not a string"),
    };
    let id = text("id")?
        .filter(|id| part_key_ok(id))
        .ok_or("the id is invalid")?;
    if parts.iter().any(|p| p.key == id) || RUNTIME_PARTS.contains(&id) {
        return Err("the id is a part key");
    }
    if ids.contains(id) {
        return Err("the id is used twice");
    }
    // A missing field takes the default; a present one must be right.
    let num = |f: &str, default: Option<f64>| match obj.get(f) {
        None => default.ok_or("a number is missing"),
        Some(v) => v.as_f64().ok_or("a number is wrong"),
    };
    let (x, y, w) = (num("x", None)?, num("y", None)?, num("w", None)?);
    let z = num("z", Some(0.0))?;
    let visible = match obj.get("visible") {
        None => true,
        Some(v) => v.as_bool().ok_or("visible must be true or false")?,
    };
    let in_range = |n: f64, lo: f64, hi: f64| (lo..=hi).contains(&n);
    let kind = match text("type")? {
        Some("image") => {
            let file = text("file")?.ok_or("the image file is missing")?;
            if !file_name_ok(file) || !is_image(file) || !files.contains(file) {
                return Err("the file is not an image in the template folder");
            }
            let (opacity, radius) = (num("opacity", Some(100.0))?, num("radius", Some(0.0))?);
            if !in_range(opacity, 0.0, 100.0) || !in_range(radius, 0.0, 10_000.0) {
                return Err("opacity or radius is out of range");
            }
            LayerKind::Image {
                file: file.to_owned(),
                opacity,
                radius,
            }
        }
        Some("text") => {
            let body = text("text")?.ok_or("the text is missing")?;
            if body.chars().count() > TEXT_MAX {
                return Err("the text is longer than 200 characters");
            }
            let font = text("font")?.unwrap_or("noto");
            let color = text("color")?.unwrap_or("#ffffff");
            let stroke = text("stroke")?.unwrap_or("none");
            let size = num("size", Some(24.0))?;
            if !font_ok(font, files)
                || !color_ok(color)
                || !STROKES.contains(&stroke)
                || !in_range(size, 1.0, 1000.0)
            {
                return Err("the font, size, color or stroke is not allowed");
            }
            LayerKind::Text {
                text: body.to_owned(),
                font: font.to_owned(),
                size,
                color: color.to_owned(),
                stroke: stroke.to_owned(),
            }
        }
        _ => return Err("the type must be image or text"),
    };
    // A text layer's height follows its text; an image layer needs one.
    let h = match (obj.get("h"), &kind) {
        (None, LayerKind::Text { .. }) => None,
        (_, _) => Some(num("h", None)?),
    };
    if [x, y, w, z].iter().chain(&h).any(|n| !n.is_finite())
        || w <= 0.0
        || h.is_some_and(|h| h <= 0.0)
    {
        return Err("the position or size is not a usable number");
    }
    ids.insert(id.to_owned());
    Ok(Layer {
        id: id.to_owned(),
        x,
        y,
        w,
        h,
        z,
        visible,
        kind,
    })
}

/// Every variable's value: the one in `vars.json` if it passes its type, else the `default`.
fn values(
    vars: &[Var],
    json: Option<&[u8]>,
    files: &HashSet<String>,
    issues: &mut Vec<Issue>,
) -> BTreeMap<String, Value> {
    const FILE: &str = "vars.json";
    let saved = match json.map(serde_json::from_slice::<Value>) {
        None => Map::new(),
        Some(Ok(Value::Object(map))) => map,
        Some(_) => {
            issues.push(skipped(
                "template.vars",
                FILE,
                "not a JSON object; every variable uses its default",
            ));
            Map::new()
        }
    };
    for key in saved.keys().filter(|k| !vars.iter().any(|v| &v.key == *k)) {
        issues.push(skipped(
            "template.vars",
            FILE,
            format!("{key}: not a declared variable"),
        ));
    }
    vars.iter()
        .map(|var| {
            let value = match saved.get(&var.key) {
                Some(v) if var.accepts(v, files) => v.clone(),
                Some(_) => {
                    issues.push(skipped(
                        "template.vars",
                        FILE,
                        format!("{}: not a legal value, using the default", var.key),
                    ));
                    var.default.clone()
                }
                None => var.default.clone(),
            };
            (var.key.clone(), value)
        })
        .collect()
}
