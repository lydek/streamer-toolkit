use super::*;
use axum::body::Body;
use std::io::Write;
use tower::ServiceExt;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const HTML: &str = "<link rel=\"stylesheet\" href=\"style.css\">\n<div data-card-stage></div>\n<template data-card><div class=\"card\"><b data-field=\"title\"></b></div></template>\n";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n rest";

fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in files {
        out.start_file(*name, opts).unwrap();
        out.write_all(bytes).unwrap();
    }
    out.finish().unwrap().into_inner()
}

fn good() -> Vec<(&'static str, &'static [u8])> {
    vec![
        ("pack.json", r#"{"name": "星星"}"#.as_bytes()),
        ("index.html", HTML.as_bytes()),
        ("style.css", b".card { color: gold; }"),
        ("img/star.png", PNG),
    ]
}

fn refused_with(files: &[(&str, &[u8])]) -> PackRefused {
    read_pack(&zip_of(files)).unwrap_err()
}

#[test]
fn a_good_pack_is_read_with_its_name_and_files() {
    let (name, files) = read_pack(&zip_of(&good())).unwrap();
    assert_eq!(name, "星星");
    assert_eq!(files.len(), 4);
}

#[test]
fn the_sample_packs_upload_as_they_are() {
    for (journal, name) in [(false, "範例：簡約"), (true, "範例：手帳")] {
        let (read, files) = read_pack(&sample_zip(journal).unwrap()).unwrap();
        assert_eq!((read.as_str(), files.len()), (name, 3));
    }
}

#[test]
fn scripts_are_refused_naming_the_file_or_the_place() {
    let mut files = good();
    files.push(("fx/run.js", b"alert(1)"));
    assert_eq!(
        refused_with(&files),
        refused("card_pack.script", "fx/run.js")
    );
    let mut files = good();
    files.push(("a.MJS", b"export {}"));
    assert_eq!(refused_with(&files).detail, "a.MJS");

    for (html, at) in [
        ("<div>\n  <SCRIPT>alert(1)</SCRIPT>", "index.html:2:3"),
        ("<img src=x onerror = alert(1)>", "index.html:1:12"),
        ("<a href=\"javascript:alert(1)\">x</a>", "index.html:1:10"),
    ] {
        let mut files = good();
        files[1] = ("index.html", html.as_bytes());
        assert_eq!(
            refused_with(&files),
            refused("card_pack.script", at),
            "{html}"
        );
    }

    // Frames, a base URL or a meta tag (refresh, CSP) are refused too, whichever comes first is named.
    for (html, code, at) in [
        (
            "<div>\n<IFRAME src=\"https://example.com\"></iframe>",
            "card_pack.markup",
            "index.html:2:1",
        ),
        (
            "<base href=\"https://example.com/\">",
            "card_pack.markup",
            "index.html:1:1",
        ),
        (
            "<p>x</p><Meta http-equiv=\"refresh\" content=\"0\">",
            "card_pack.markup",
            "index.html:1:9",
        ),
        (
            "<meta charset=utf-8><script></script>",
            "card_pack.markup",
            "index.html:1:1",
        ),
        (
            "<script></script><meta charset=utf-8>",
            "card_pack.script",
            "index.html:1:1",
        ),
    ] {
        let mut files = good();
        files[1] = ("index.html", html.as_bytes());
        assert_eq!(refused_with(&files), refused(code, at), "{html}");
    }
}

#[test]
fn types_and_magic_bytes_are_checked_and_svg_is_refused() {
    for (name, bytes) in [
        ("x.svg", b"<svg/>".as_slice()),
        ("x.png", b"GIF89a".as_slice()),
        ("x.exe", b"MZ".as_slice()),
    ] {
        let mut files = good();
        files.push((name, bytes));
        let r = refused_with(&files);
        let code = if name == "x.png" {
            "card_pack.content_mismatch"
        } else {
            "card_pack.type_not_allowed"
        };
        assert_eq!(r, refused(code, name));
    }
}

#[test]
fn what_is_missing_or_unreadable_is_named_by_its_own_code() {
    for missing in ["pack.json", "index.html"] {
        let mut files = good();
        files.retain(|(n, _)| *n != missing);
        assert_eq!(
            refused_with(&files),
            refused("card_pack.missing_file", missing)
        );
    }
    let long = format!(r#"{{"name": "{}"}}"#, "字".repeat(NAME_MAX + 1));
    for (json, refusal) in [
        (r#"{"title": "x"}"#, refused("card_pack.no_name", "")),
        (
            r#"{"name": " "}"#,
            refused("card_pack.name_length", "").over(100),
        ),
        (&long, refused("card_pack.name_length", "").over(100)),
    ] {
        let mut files = good();
        files[0] = ("pack.json", json.as_bytes());
        assert_eq!(refused_with(&files), refusal, "{json}");
    }
    let mut files = good();
    files[1] = ("index.html", &[0xff, 0xfe]);
    assert_eq!(
        refused_with(&files),
        refused("card_pack.not_utf8", "index.html")
    );
    assert_eq!(
        read_pack(b"not a zip").unwrap_err(),
        refused("card_pack.not_zip", "")
    );
    let names: Vec<String> = (0..=MAX_ENTRIES).map(|i| format!("{i}.css")).collect();
    let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    assert_eq!(
        refused_with(&files),
        refused("card_pack.too_many_files", "").over(200)
    );
}

#[test]
fn duplicate_names_are_refused_whatever_their_case() {
    for (first, second) in [
        ("index.html", "Index.html"),
        ("Index.html", "index.html"),
        ("pack.json", "PACK.JSON"),
        ("img/star.png", "IMG/Star.png"),
    ] {
        let mut files = good();
        files.retain(|(n, _)| !n.eq_ignore_ascii_case(first));
        files.push((first, b"{}"));
        if first.ends_with(".png") {
            files.last_mut().unwrap().1 = PNG;
        }
        files.push((second, b"<script></script>"));
        let r = refused_with(&files);
        assert_eq!(r.code, "card_pack.duplicate", "{first} {second}");
        assert_eq!(r.detail, second);
    }
    // The very same name twice: `ZipWriter` refuses to write it, so rename one afterwards.
    let mut files = good();
    files.push(("index.htmX", b"<script></script>"));
    let mut zip = zip_of(&files);
    while let Some(at) = zip.windows(10).position(|w| w == b"index.htmX") {
        zip[at..at + 10].copy_from_slice(b"index.html");
    }
    assert_eq!(
        read_pack(&zip).unwrap_err(),
        refused("card_pack.same_name", "")
    );
}

#[test]
fn paths_never_leave_the_pack() {
    for name in [
        "../evil.css",
        "/abs.css",
        "a/../../b.css",
        "c:/x.css",
        "a\\b.css",
        "img./star.png",
        "img /star.png",
        "star.png.",
        // Windows device names, also with an extension or in a folder, and characters Windows refuses.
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
    ] {
        let mut files = good();
        files.push((name, b"x"));
        let r = refused_with(&files);
        assert_eq!(r, refused("card_pack.bad_path", name));
    }
}

#[test]
fn a_zip_bomb_stops_at_the_unpacked_limit() {
    let zeros = vec![0u8; (MAX_UNPACKED_BYTES + 1) as usize];
    let mut files = good();
    files.push(("big.css", &zeros));
    let zip = zip_of(&files);
    assert!(zip.len() < MAX_ZIP_BYTES, "deflate makes it small");
    assert_eq!(
        read_pack(&zip).unwrap_err(),
        refused("card_pack.unpacked_too_large", "").over(20)
    );
}

#[tokio::test]
async fn installed_packs_are_listed_served_and_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let app = routes(dir.clone()).merge(file_routes(dir.clone()));
    let send = |req: axum::http::Request<Body>| {
        let app = app.clone();
        async move {
            let res = app.oneshot(req).await.unwrap();
            let status = res.status();
            let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, bytes)
        }
    };
    let upload = |zip: Vec<u8>| {
        axum::http::Request::post("/api/admin/checkin/packs")
            .body(Body::from(zip))
            .unwrap()
    };

    let (status, body) = send(upload(zip_of(&good()))).await;
    assert_eq!(status, StatusCode::OK);
    let pack: CardPack = serde_json::from_slice(&body).unwrap();
    assert_eq!(pack.name, "星星");
    assert_eq!(
        list(&dir),
        vec![CardPack {
            id: pack.id.clone(),
            name: "星星".into()
        }]
    );

    let get = |p: String| axum::http::Request::get(p).body(Body::empty()).unwrap();
    let (status, body) = send(get(format!("/templates/checkin/{}/img/star.png", pack.id))).await;
    assert_eq!((status, body.as_ref()), (StatusCode::OK, PNG));
    let (status, _) = send(get(format!(
        "/templates/checkin/{}/../../settings.json",
        pack.id
    )))
    .await;
    assert_ne!(status, StatusCode::OK);

    let (status, sample) = send(get("/api/admin/checkin/packs/sample?preset=journal".into())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(read_pack(&sample).unwrap().0, "範例：手帳");

    let mut bad = good();
    bad.push(("x.js", b"1"));
    let (status, body) = send(upload(zip_of(&bad))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["detail"],
        "x.js"
    );
    assert_eq!(list(&dir).len(), 1, "a refused pack writes nothing");

    let del = |id: &str| {
        axum::http::Request::delete(format!("/api/admin/checkin/packs/{id}"))
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(send(del(&pack.id)).await.0, StatusCode::NO_CONTENT);
    assert!(list(&dir).is_empty());
    assert_eq!(send(del(&pack.id)).await.0, StatusCode::NOT_FOUND);
}
