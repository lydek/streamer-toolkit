use super::*;
use serde_json::{Value, json};

pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\n rest";
pub(crate) const FONT: &[u8] = b"wOF2 rest";
pub(crate) const HTML: &str =
    "<div data-part=\"card\"><b data-part=\"title\" data-field=\"title\"></b></div>\n";
pub(crate) const CSS: &str = ".card { color: red; }\n";

pub(crate) fn good_json() -> Value {
    json!({
        "name": "我的樣板", "kind": "chat", "base": "default", "format": 1,
        "parts": [
            { "key": "card", "label": "卡片", "vars": ["bg", "w"], "movable": true, "resizable": true, "size": "w" },
            { "key": "title", "label": "標題" }
        ],
        "vars": [
            { "key": "bg", "type": "color", "label": "背景", "default": "#112233" },
            { "key": "w", "type": "number", "label": "寬", "default": 10, "min": 0, "max": 100, "step": 5, "unit": "px" },
            { "key": "side", "type": "select", "label": "側", "default": "left", "options": ["left", "right"] },
            { "key": "on", "type": "toggle", "label": "開", "default": true },
            { "key": "font", "type": "font", "label": "字型", "default": "noto" },
            { "key": "logo", "type": "image", "label": "圖", "default": "" },
            { "key": "hello", "type": "text", "label": "字", "default": "hi" }
        ],
        "layers": [
            { "id": "badge", "type": "image", "file": "logo.png", "x": 0, "y": 0, "w": 10, "h": 10, "z": 1 },
            { "id": "note", "type": "text", "text": "<b>hi</b>", "x": 5, "y": 5, "w": 40 }
        ]
    })
}

/// A template folder that passes every check.
pub(crate) fn write_good(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("template.json"), good_json().to_string()).unwrap();
    std::fs::write(
        dir.join("vars.json"),
        json!({ "bg": "#445566", "side": "right" }).to_string(),
    )
    .unwrap();
    std::fs::write(dir.join("template.html"), HTML).unwrap();
    std::fs::write(dir.join("style.css"), CSS).unwrap();
    std::fs::write(dir.join("logo.png"), PNG).unwrap();
    std::fs::write(dir.join("my.woff2"), FONT).unwrap();
}

struct Fixture {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("t");
    write_good(&dir);
    Fixture { _tmp: tmp, dir }
}

impl Fixture {
    fn put(&self, name: &str, bytes: impl AsRef<[u8]>) -> &Self {
        let path = self.dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
        self
    }

    fn edit(&self, change: impl FnOnce(&mut Value)) -> &Self {
        let mut json = good_json();
        change(&mut json);
        self.put("template.json", json.to_string())
    }

    fn vars(&self, vars: Value) -> &Self {
        self.put("vars.json", vars.to_string())
    }

    fn load(&self) -> Loaded {
        load(&self.dir, Kind::Chat)
    }
}

fn codes(l: &Loaded) -> Vec<(Level, &'static str)> {
    l.issues.iter().map(|i| (i.level, i.code)).collect()
}

fn has(l: &Loaded, code: &str, needle: &str) -> bool {
    l.issues
        .iter()
        .any(|i| i.code == code && (i.detail.contains(needle) || i.file.contains(needle)))
}

#[test]
fn a_good_template_is_usable_with_its_values_and_css() {
    let t = fixture().load();
    assert!(t.issues.is_empty(), "{:?}", t.issues);
    assert!(t.usable());
    let t = t.template.unwrap();
    assert_eq!(
        (t.name.as_str(), t.kind, t.base.as_str()),
        ("我的樣板", Kind::Chat, "default")
    );
    assert_eq!((t.parts.len(), t.vars.len(), t.layers.len()), (2, 7, 2));
    // vars.json overrides; the rest are the defaults. Image, font and text never reach CSS.
    assert_eq!(
        t.vars_css(),
        ":root { --v-bg: #445566; --v-w: 10px; --v-side: right; --v-on: 1; }"
    );
    assert_eq!(t.values["hello"], "hi");
}

#[test]
fn a_part_that_is_not_declared_or_not_in_the_html_is_an_error() {
    let f = fixture();
    f.put(
        "template.html",
        "<div data-part=\"card\"><i data-part=\"stray\"></i></div>",
    );
    let l = f.load();
    assert!(!l.usable());
    assert!(has(&l, "template.part", "\"stray\" is not declared"));
    assert!(has(&l, "template.part", "no data-part=\"title\""));
    let stray = l
        .issues
        .iter()
        .find(|i| i.detail.contains("stray"))
        .unwrap();
    assert_eq!(
        (stray.file.as_str(), stray.at),
        ("template.html", Some((1, 26)))
    );

    for (declared, why) in [
        ("Bad Key", "the key must be"),
        ("title-name", "cannot be declared"),
        ("card", "declared twice"),
    ] {
        let f = fixture();
        f.edit(|j| {
            j["parts"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "key": declared, "label": "x" }))
        });
        let l = f.load();
        assert!(has(&l, "template.part", why), "{declared}: {:?}", l.issues);
        assert!(!l.usable(), "{declared}");
    }
    // An undeclared variable, a size that is not a number variable.
    for part in [
        json!({ "key": "x", "label": "x", "vars": ["nope"] }),
        json!({ "key": "x", "label": "x", "size": "bg" }),
    ] {
        let f = fixture();
        f.put("template.html", format!("{HTML}<i data-part=\"x\"></i>"));
        f.edit(|j| j["parts"].as_array_mut().unwrap().push(part));
        assert!(!f.load().usable());
    }
}

#[test]
fn title_name_is_made_by_the_overlay_so_html_may_not_have_it_and_its_absence_is_no_gap() {
    let l = fixture().load();
    assert!(l.usable(), "no title-name is not missing: {:?}", l.issues);
    let f = fixture();
    f.put(
        "template.html",
        format!("{HTML}<span data-part=\"title-name\"></span>"),
    );
    let l = f.load();
    assert!(!l.usable());
    assert!(has(&l, "template.part", "made by the overlay"));
}

#[test]
fn template_json_must_name_its_kind_and_format() {
    for edit in [
        (|j: &mut Value| j["kind"] = json!("alerts")) as fn(&mut Value),
        |j| j["format"] = json!(2),
        |j| j["name"] = json!(" "),
        |j| j["name"] = json!("x".repeat(101)),
        |j| j["base"] = json!("Not A Key"),
    ] {
        let f = fixture();
        f.edit(edit);
        let l = f.load();
        assert!(l.template.is_none() && !l.usable(), "{:?}", l.issues);
    }
    let f = fixture();
    f.put("template.json", "[1]");
    assert!(f.load().template.is_none());
    std::fs::remove_file(f.dir.join("template.json")).unwrap();
    assert!(has(&f.load(), "template.missing", "template.json"));
}

#[test]
fn layers_that_break_the_rules_are_left_out_whole_with_the_reason() {
    let image = |id: &str, file: &str| json!({ "id": id, "type": "image", "file": file, "x": 0, "y": 0, "w": 5, "h": 5 });
    let cases = [
        // image and font swapped, a file that is not there, a name with a quote or a path.
        image("a", "my.woff2"),
        image("a", "missing.png"),
        image("a", "lo'go.png"),
        image("a", "../logo.png"),
        json!({ "id": "a", "type": "text", "text": "x".repeat(201), "x": 0, "y": 0, "w": 5 }),
        json!({ "id": "a", "type": "text", "text": "x", "font": "logo.png", "x": 0, "y": 0, "w": 5 }),
        json!({ "id": "a", "type": "text", "text": "x", "color": "red", "x": 0, "y": 0, "w": 5 }),
        json!({ "id": "a", "type": "gif", "x": 0, "y": 0, "w": 5 }),
        json!({ "id": "BAD", "type": "text", "text": "x", "x": 0, "y": 0, "w": 5 }),
        json!({ "id": "card", "type": "text", "text": "x", "x": 0, "y": 0, "w": 5 }),
        json!({ "id": "badge", "type": "text", "text": "x", "x": 0, "y": 0, "w": 5 }),
        json!({ "id": "a", "type": "text", "text": "x", "x": "0", "y": 0, "w": 5 }),
        json!({ "id": "a", "type": "text", "text": "x", "x": 0, "y": 0, "w": -5 }),
    ];
    for layer in cases {
        let f = fixture();
        f.edit(|j| j["layers"].as_array_mut().unwrap().push(layer.clone()));
        let l = f.load();
        assert_eq!(l.template.as_ref().unwrap().layers.len(), 2, "{layer}");
        assert_eq!(codes(&l), [(Level::Skipped, "template.layer")], "{layer}");
        assert!(
            l.issues[0].detail.contains("layers[2]: left out"),
            "{}",
            l.issues[0].detail
        );
        assert!(l.usable(), "a skipped layer does not stop the template");
    }
}

#[test]
fn text_of_200_characters_passes_and_more_than_20_layers_are_cut() {
    let f = fixture();
    f.edit(|j| {
        j["layers"] = json!([{ "id": "t", "type": "text", "text": "字".repeat(200), "x": 0, "y": 0, "w": 5 }]);
    });
    assert!(f.load().issues.is_empty());
    f.edit(|j| {
        j["layers"] = (0..22)
            .map(|i| json!({ "id": format!("t{i}"), "type": "text", "text": "x", "x": 0, "y": 0, "w": 5 }))
            .collect();
    });
    let l = f.load();
    assert_eq!(l.template.as_ref().unwrap().layers.len(), 20);
    assert_eq!(l.issues.len(), 2);
    assert!(
        l.issues.iter().all(|i| i.detail.contains("at most 20")),
        "{:?}",
        l.issues
    );
}

#[test]
fn a_bad_variable_value_falls_back_to_the_default() {
    let f = fixture();
    f.vars(json!({
        "bg": "red",
        "w": 12,         // off the step of 5
        "side": "up",
        "on": "yes",
        "font": "logo.png",   // an image in a font variable
        "logo": "my.woff2",   // a font in an image variable
        "hello": 5,
        "ghost": 1
    }));
    let l = f.load();
    let t = l.template.as_ref().unwrap();
    assert_eq!(t.values["bg"], "#112233");
    assert_eq!(t.values["w"], 10);
    assert_eq!(t.values["side"], "left");
    assert_eq!(t.values["on"], true);
    assert_eq!(t.values["font"], "noto");
    assert_eq!(t.values["logo"], "");
    assert_eq!(t.values["hello"], "hi");
    assert_eq!(l.issues.len(), 8, "{:?}", l.issues);
    assert!(
        l.issues
            .iter()
            .all(|i| i.level == Level::Skipped && i.file == "vars.json")
    );
    assert!(l.usable());
    // Right kinds in the right variables are taken.
    f.vars(json!({ "font": "my.woff2", "logo": "logo.png", "w": 55 }));
    let t = f.load();
    assert!(t.issues.is_empty());
    assert_eq!(t.template.unwrap().values["w"], 55);
    // Not an object: all defaults.
    f.put("vars.json", "[1]");
    assert_eq!(codes(&f.load()), [(Level::Skipped, "template.vars")]);
}

#[test]
fn a_variable_value_that_could_break_css_is_never_written_to_it() {
    let f = fixture();
    for evil in [
        "red;} body{display:none",
        "#112233}",
        "#11223)",
        "#112233\"",
        "#112233'",
        "#1122;3",
        "url(x)",
    ] {
        f.vars(json!({ "bg": evil, "side": evil }));
        let l = f.load();
        let css = l.template.unwrap().vars_css();
        assert_eq!(
            css, ":root { --v-bg: #112233; --v-w: 10px; --v-side: left; --v-on: 1; }",
            "{evil}"
        );
    }
    // Files that do not exist, or whose names carry CSS, never become a value either.
    for name in [
        "gone.png",
        "a;b.png",
        "a)b.png",
        "a\"b.png",
        "a b.png",
        "x/logo.png",
        "logo.png ",
    ] {
        f.vars(json!({ "logo": name, "font": name }));
        let t = f.load().template.unwrap();
        assert_eq!(
            (&t.values["logo"], &t.values["font"]),
            (&json!(""), &json!("noto")),
            "{name}"
        );
    }
}

#[test]
fn a_default_that_is_not_legal_drops_the_variable_and_stops_the_template() {
    for (var, why) in [
        (
            json!({ "key": "bad", "type": "color", "label": "x", "default": "nope" }),
            "default",
        ),
        (
            json!({ "key": "bad", "type": "image", "label": "x", "default": "my.woff2" }),
            "default",
        ),
        (
            json!({ "key": "bad", "type": "font", "label": "x", "default": "logo.png" }),
            "default",
        ),
        (
            json!({ "key": "bad", "type": "image", "label": "x", "default": "gone.png" }),
            "default",
        ),
        (
            json!({ "key": "bad", "type": "number", "label": "x", "default": 500, "min": 0, "max": 9 }),
            "default",
        ),
        (
            json!({ "key": "bad", "type": "select", "label": "x", "default": "c", "options": ["a", "b"] }),
            "default",
        ),
        (
            json!({ "key": "bad", "type": "select", "label": "x", "default": "a b", "options": ["a b"] }),
            "options",
        ),
        (
            json!({ "key": "bad", "type": "number", "label": "x", "default": 1 }),
            "number needs",
        ),
        (
            json!({ "key": "bad", "type": "gradient", "label": "x", "default": 1 }),
            "not a valid declaration",
        ),
        (
            json!({ "key": "bad key", "type": "toggle", "label": "x", "default": true }),
            "key is invalid",
        ),
        (
            json!({ "key": "bg", "type": "toggle", "label": "x", "default": true }),
            "used twice",
        ),
    ] {
        let f = fixture();
        f.edit(|j| j["vars"].as_array_mut().unwrap().push(var.clone()));
        let l = f.load();
        assert!(has(&l, "template.var", why), "{var}: {:?}", l.issues);
        assert!(!l.usable(), "{var}");
        let t = l.template.unwrap();
        assert!(!t.values.contains_key("bad") && t.vars.len() == 7, "{var}");
    }
}

#[test]
fn files_outside_the_allowlist_and_markup_that_can_run_are_errors_naming_file_and_place() {
    for (name, bytes, code) in [
        ("logo.svg", b"<svg/>".as_slice(), "template.file"),
        ("x.avif", b"x".as_slice(), "template.file"),
        ("x.ico", b"x".as_slice(), "template.file"),
        ("fx.js", b"1".as_slice(), "template.script"),
        ("other.json", b"{}".as_slice(), "template.file"),
        ("layout.json", b"{}".as_slice(), "template.file"),
        ("sub/template.json", b"{}".as_slice(), "template.file"),
        ("page.html", b"<p>".as_slice(), "template.file"),
        ("fake.png", b"not a png".as_slice(), "template.file"),
    ] {
        let f = fixture();
        f.put(name, bytes);
        let l = f.load();
        assert!(!l.usable(), "{name}");
        assert!(
            l.issues
                .iter()
                .any(|i| i.code == code && i.file.contains(name.split('/').next().unwrap())),
            "{name}: {:?}",
            l.issues
        );
    }
    for (html, code, at) in [
        (
            "<div data-part=\"card\"></div><script>1</script>",
            "template.script",
            Some((1, 29)),
        ),
        (
            "<div data-part=\"card\" onclick=\"x()\"></div>",
            "template.script",
            Some((1, 23)),
        ),
        (
            "<a href=\"javascript:x\"></a>",
            "template.script",
            Some((1, 10)),
        ),
        (
            "<iframe src=\"https://e\"></iframe>",
            "template.markup",
            Some((1, 1)),
        ),
    ] {
        let f = fixture();
        f.put("template.html", html);
        let l = f.load();
        assert!(!l.usable(), "{html}");
        let issue = l
            .issues
            .iter()
            .find(|i| i.code == code)
            .unwrap_or_else(|| panic!("{html}: {:?}", l.issues));
        assert_eq!(
            (issue.file.as_str(), issue.at),
            ("template.html", at),
            "{html}"
        );
    }
}

#[test]
fn important_and_style_attributes_on_parts_are_errors() {
    let f = fixture();
    f.put("style.css", ".a { color: red ! important; }");
    assert!(has(&f.load(), "template.css", "!important"));
    let f = fixture();
    f.put(
        "template.html",
        "<div data-part=\"card\" style=\"color:red\"><b data-part=\"title\"></b></div>",
    );
    let l = f.load();
    assert!(!l.usable());
    assert!(has(&l, "template.css", "style attribute"));
    // A `style` word elsewhere is no attribute.
    let f = fixture();
    f.put(
        "template.html",
        "<div data-part=\"card\" data-style=\"x\"><b data-part=\"title\">style=</b></div>",
    );
    assert!(f.load().usable());
}

#[test]
fn too_many_or_too_big_things_are_errors() {
    let f = fixture();
    f.put("template.json", " ".repeat(300 * 1024));
    assert!(has(&f.load(), "template.file", "256 KB"));
    let f = fixture();
    for i in 0..201 {
        f.put(&format!("f{i}.css"), "a");
    }
    assert!(has(&f.load(), "template.file", "200 files"));
    assert!(has(
        &load(Path::new("no/such/folder"), Kind::Chat),
        "template.missing",
        "does not exist"
    ));
}

#[test]
fn only_canonical_lowercase_uuids_are_template_ids() {
    assert!(is_uuid("0190a1b2-0000-7000-8000-000000000001"));
    for bad in [
        "0190A1B2-0000-7000-8000-000000000001",
        "0190a1b20000700080000000000001",
        "{0190a1b2-0000-7000-8000-000000000001}",
        "default",
        "",
        "../0190a1b2-0000-7000-8000-00000000000",
    ] {
        assert!(!is_uuid(bad), "{bad}");
    }
}

#[test]
fn only_real_data_part_attributes_count_and_their_references_are_decoded() {
    let f = fixture();
    f.put(
        "template.html",
        "<div data-part=\"c&#97;rd\" title='data-part=\"y\"'><b data-part=title></b><!-- <i data-part=\"x\"></i> --></div>",
    );
    let l = f.load();
    assert!(l.usable(), "{:?}", l.issues);
    // A declared part that only appears in a comment or inside another attribute's value is missing.
    let f = fixture();
    f.put(
        "template.html",
        "<div data-part=\"card\" title='data-part=\"title\"'><!-- <b data-part=\"title\"></b> --></div>",
    );
    let l = f.load();
    assert!(
        has(&l, "template.part", "no data-part=\"title\""),
        "{:?}",
        l.issues
    );
    assert!(!has(&l, "template.part", "not declared"));
}

#[test]
fn a_layer_field_of_the_wrong_type_leaves_the_layer_out_instead_of_taking_the_default() {
    for (field, value) in [
        ("font", json!(3)),
        ("color", json!(false)),
        ("stroke", json!([])),
        ("font", json!(null)),
        ("type", json!(5)),
        ("text", json!({})),
        ("visible", json!("yes")),
        ("z", json!("1")),
        ("size", json!("big")),
        ("id", json!(7)),
    ] {
        let mut layer = json!({ "id": "a", "type": "text", "text": "x", "x": 0, "y": 0, "w": 5 });
        layer[field] = value.clone();
        let f = fixture();
        f.edit(|j| j["layers"].as_array_mut().unwrap().push(layer.clone()));
        let l = f.load();
        assert_eq!(
            l.template.as_ref().unwrap().layers.len(),
            2,
            "{field} {value}"
        );
        assert_eq!(
            codes(&l),
            [(Level::Skipped, "template.layer")],
            "{field} {value}"
        );
    }
    let mut image =
        json!({ "id": "a", "type": "image", "file": 4, "x": 0, "y": 0, "w": 5, "h": 5 });
    let f = fixture();
    f.edit(|j| j["layers"].as_array_mut().unwrap().push(image.take()));
    assert_eq!(f.load().template.unwrap().layers.len(), 2);
}

#[test]
fn a_file_over_the_limit_is_not_read() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("f"), "abcd").unwrap();
    assert_eq!(read_limited(&tmp.path().join("f"), 4).unwrap(), b"abcd");
    assert_eq!(read_limited(&tmp.path().join("f"), 3), None);
}
