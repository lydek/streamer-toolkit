use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n rest";

#[test]
fn scripts_are_refused_naming_the_file_or_the_place() {
    assert_eq!(
        asset_ok("fx/run.js", b"alert(1)"),
        Err(refusal(Refused::Script, "fx/run.js"))
    );
    assert_eq!(asset_ok("a.MJS", b"export {}").unwrap_err().detail, "a.MJS");
    for (html, at) in [
        ("<div>\n  <SCRIPT>alert(1)</SCRIPT>", "t.html:2:3"),
        ("<img src=x onerror = alert(1)>", "t.html:1:12"),
        ("<a href=\"javascript:alert(1)\">x</a>", "t.html:1:10"),
        // Whole comments to a browser, so the tag after them is live.
        ("<!--><img src=x onerror=alert(1)>", "t.html:1:17"),
        ("<!---><img src=x onerror=alert(1)>", "t.html:1:18"),
        ("<!-- a --!><img src=x onerror=alert(1)>", "t.html:1:23"),
    ] {
        assert_eq!(
            html_ok("t.html", html),
            Err(refusal(Refused::Script, at)),
            "{html}"
        );
    }
    // Frames, a base URL or a meta tag are refused too; whichever comes first is named.
    for (html, kind, at) in [
        (
            "<div>\n<IFRAME src=\"https://example.com\"></iframe>",
            Refused::Markup,
            "t.html:2:1",
        ),
        (
            "<base href=\"https://example.com/\">",
            Refused::Markup,
            "t.html:1:1",
        ),
        (
            "<p>x</p><Meta http-equiv=\"refresh\" content=\"0\">",
            Refused::Markup,
            "t.html:1:9",
        ),
        (
            "<meta charset=utf-8><script></script>",
            Refused::Markup,
            "t.html:1:1",
        ),
        (
            "<script></script><meta charset=utf-8>",
            Refused::Script,
            "t.html:1:1",
        ),
    ] {
        assert_eq!(html_ok("t.html", html), Err(refusal(kind, at)), "{html}");
    }
    for fine in [
        "<div data-part=\"a\">hi</div>",
        "<!-- <img onerror=x> --><p>",
        "<!-- <img onerror=x>",
    ] {
        assert_eq!(html_ok("t.html", fine), Ok(()), "{fine}");
    }
}

#[test]
fn a_file_full_of_comments_is_checked_quickly() {
    let comments = "<!-- a --->".repeat(100_000);
    let started = std::time::Instant::now();
    assert_eq!(html_ok("t.html", &comments), Ok(()));
    let script = comments + "<b onclick=x>";
    assert!(html_ok("t.html", &script).is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn types_and_magic_bytes_are_checked_and_svg_is_refused() {
    for (name, bytes) in [
        ("x.svg", b"<svg/>".as_slice()),
        ("x.avif", b"....ftypavif".as_slice()),
        ("x.ico", b"\0\0\x01\0".as_slice()),
        ("x.png", b"GIF89a".as_slice()),
        ("x.exe", b"MZ".as_slice()),
        ("x.json", b"{}".as_slice()),
        ("x.html", b"<p>".as_slice()),
    ] {
        let r = asset_ok(name, bytes).unwrap_err();
        let kind = if name == "x.png" {
            Refused::Content
        } else {
            Refused::Type
        };
        assert_eq!(r, refusal(kind, name), "{name}");
    }
    for (name, bytes) in [
        ("a.png", PNG),
        ("a.css", b".a { color: red }"),
        ("a.woff2", b"wOF2"),
    ] {
        assert_eq!(asset_ok(name, bytes), Ok(()), "{name}");
    }
    // What is served is what may be uploaded (plus HTML): no SVG, AVIF or ICO.
    for name in ["x.svg", "x.avif", "x.ico", "x.json", "x.js"] {
        assert_eq!(content_type(name), None, "{name}");
    }
    assert!(is_image("a.PNG") && !is_image("a.woff2") && is_font("a.woff2") && !is_font("a.png"));
}

#[test]
fn paths_never_leave_the_folder() {
    for name in [
        "../evil.css",
        "/abs.css",
        "a/../../b.css",
        "c:/x.css",
        "a\\b.css",
        "img./star.png",
        "img /star.png",
        "star.png.",
        "con.css",
        "img/NUL.css",
        "Com1/a.css",
        "lpt9.tar.css",
        "a<b.css",
        "a|b.css",
        "a?.css",
        "a\"b.css",
        "COM\u{b9}.css",
        "LPT\u{b2}/a.css",
        "a//b.css",
    ] {
        assert!(!plain_path(name), "{name}");
    }
    assert!(plain_path("img/star.png") && plain_path("圖片/貓.png"));
}

#[test]
fn script_urls_and_handlers_browsers_run_are_refused_however_they_are_written() {
    for html in [
        "<a href=\"java&#x73;cript:alert(1)\">",
        "<a href=\"java&#115;cript:alert(1)\">",
        "<a href=jav&#97script:alert(1)>",
        "<img src=x\x0conerror=alert(1)>",
        "<img src=x\x0c\x0conerror\x0c=\x0calert(1)>",
        "<A HREF=\"JaVaScRiPt:alert(1)\">",
        "<a href=\"java\tscript:alert(1)\">",
        "<a href=\"java\nscript:alert(1)\">",
        "<a href=\"java&Tab;script&colon;alert(1)\">",
        "<a href=\"java&NewLine;script:alert(1)\">",
        "<a href=\"  \u{1}javascript:alert(1)\">",
        "<a href=\"&#106;avascript&#58;alert(1)\">",
        "<img/onerror=alert(1)>",
        "<img src=\"x\"onerror=alert(1)>",
        "<IMG ONERROR=alert(1)>",
    ] {
        assert_eq!(
            html_ok("t.html", html).unwrap_err().kind,
            Refused::Script,
            "{html:?}"
        );
    }
    for html in [
        "<p>onclick = x and javascript</p>",
        "<!-- <b onclick=x> -->",
        "<a href=\"https://example.com/?q=javascript\" data-online=x>",
    ] {
        assert_eq!(html_ok("t.html", html), Ok(()), "{html:?}");
    }
}

#[test]
fn the_tokenizer_reads_attributes_like_a_browser() {
    let t = tags(
        "<!-- <i data-part=\"no\"> --><div DATA-PART = 'c&#97;rd' title=\"data-part=x\" hidden>",
    );
    assert_eq!(t.len(), 1);
    let a = t[0].attr("data-part").unwrap();
    assert_eq!(a.value.as_deref(), Some("card"));
    assert_eq!(
        t[0].attr("title").unwrap().value.as_deref(),
        Some("data-part=x")
    );
    assert!(t[0].attr("hidden").unwrap().value.is_none());
}

/// A directory link: a junction on Windows (no privilege needed), a symlink elsewhere.
pub(crate) fn link_dir(link: &std::path::Path, target: &std::path::Path) {
    #[cfg(windows)]
    {
        let done = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link.to_string_lossy().replace('/', "\\"))
            .arg(target.to_string_lossy().replace('/', "\\"))
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn a_file_is_read_from_the_handle_inside_the_folder_and_only_up_to_the_limit() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().join("t");
    std::fs::create_dir_all(base.join("sub")).unwrap();
    std::fs::write(base.join("a.css"), "hello").unwrap();
    std::fs::write(base.join("sub/b.css"), "sub").unwrap();
    let base = base.canonicalize().unwrap();
    assert_eq!(read_in(&base, "a.css", 5).unwrap(), b"hello");
    assert_eq!(read_in(&base, "sub/b.css", 5).unwrap(), b"sub");
    assert_eq!(read_in(&base, "a.css", 4), None, "one byte over");
    assert_eq!(read_in(&base, "missing.css", 5), None);
    assert_eq!(read_in(&base, "sub", 5), None, "a folder");
    // The folder was approved, then swapped for a link to somewhere else before the read.
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("a.css"), "secret").unwrap();
    std::fs::rename(&base, tmp.path().join("moved")).unwrap();
    link_dir(&base, &outside);
    assert_eq!(read_in(&base, "a.css", 100), None);
    // A file inside swapped for a link out of the folder.
    let moved = tmp.path().join("moved");
    std::fs::create_dir_all(moved.join("x")).unwrap();
    link_dir(&moved.join("leak"), &outside);
    assert_eq!(
        read_in(&moved.canonicalize().unwrap(), "leak/a.css", 100),
        None
    );
}

#[test]
fn a_comment_opened_in_raw_text_hides_nothing() {
    for bad in [
        "<style><!--</style><img src=x onerror=alert(1)>",
        "<TITLE><!--</Title><img src=x onerror=alert(1)>",
        "<textarea><!--</textarea><img src=x onerror=alert(1)>",
        "<style></stylex><!--</style><img src=x onerror=alert(1)>",
        "<style><a b=\"</style><img src=x onerror=alert(1)>",
        "<style></style a=\"<!--\"><img src=x onerror=alert(1)>",
        "</p a=\"<!--\"><img src=x onerror=alert(1)>",
        "<?<b c=\"><img src=x onerror=alert(1)>",
        "</ <b c=\"><img src=x onerror=alert(1)>",
        // In an SVG, a browser reads what is in a <style> as tags.
        "<svg><style><img src=x onerror=alert(1)></style></svg>",
        "<svg><style><!-- <a b=\" --><img src=x onerror=alert(1)></style></svg>",
        "<svg><title><!-- <a b=\" --><img src=x onerror=alert(1)></title></svg>",
        "<svg><style></p a=\"</style><!--\"><img onerror=1></svg>",
        "<svg><![CDATA[><a b=\"]]><img src=x onerror=alert(1)></svg>",
        "<svg><![CDATA[><a b=\"]]></svg><style>\" x><!-- </style><img src=x onerror=alert(1)>-->",
        // Read as tags too where scripts are off, and in a <select>, which ignores the <title>.
        "<noscript><!-- <a b=\" --><img src=x onerror=alert(1)></noscript>",
        "<select><title><!-- <a b=\" --><img src=x\nONERROR\n=alert(1)>",
        "<svg><style><!-- <a b=\" --><a href = ' &#106;ava&Tab;script&colon;alert(1)'>",
    ] {
        assert!(html_ok("a.html", bad).is_err(), "{bad}");
    }
    for fine in [
        "<style>a{}</style><!-- <img onerror=1> --><p>",
        "<style>/* <b> */ a[href=\"on\"]{}</style><p title=\"=\">on = 1</p><a href=\"https://a.b\">",
    ] {
        assert_eq!(html_ok("a.html", fine), Ok(()), "{fine}");
    }
}
