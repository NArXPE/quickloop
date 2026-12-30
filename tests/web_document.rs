//! Web documents rendered natively: HTML, MHTML, .url, CHM text and gzipped SVG.

mod support;

use quickloop::documents::{self, FixedMeasure, OpenContext, Viewport};
use support::TempDir;

fn open(dir: &TempDir, name: &str, bytes: &[u8]) -> Box<dyn documents::Document> {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    documents::open(&p, &OpenContext::default())
}

fn view(doc: &mut Box<dyn documents::Document>) -> documents::Frame {
    doc.view(&Viewport::new(900, 3000), &FixedMeasure)
}

#[test]
fn html_is_rendered_as_a_flow_document_without_scripts_or_tags() {
    let dir = TempDir::new("web-html");
    let mut doc = open(
        &dir,
        "page.html",
        b"<!doctype html><html><head><title>Hidden</title><style>p{color:red}</style></head><body><h1>Quarterly report</h1><p>Some <b>bold</b> text and a <a href=\"https://example.com\">link</a>.</p><ul><li>One</li><li>Two</li></ul><script>alert(1)</script></body></html>",
    );
    assert_eq!(doc.kind(), "web");
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.contains(&"Quarterly report"), "{t:?}");
    let joined = t.join("");
    assert!(joined.contains("Some bold text and a link"), "{t:?}");
    assert!(t.contains(&"One") && t.contains(&"Two"), "{t:?}");
    assert!(!joined.contains("<h1>") && !joined.contains("alert(1)"), "no raw tags or scripts: {t:?}");
}

#[test]
fn mhtml_takes_its_html_part_base64_and_quoted_printable() {
    let dir = TempDir::new("web-mhtml");
    let mhtml = "MIME-Version: 1.0\r\nContent-Type: multipart/related; boundary=\"BOUND\"\r\n\r\n--BOUND\r\nContent-Type: image/png\r\nContent-Transfer-Encoding: base64\r\n\r\naGVsbG8=\r\n--BOUND\r\nContent-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n<h1>Saved page</h1><p>One =3D two</p>\r\n--BOUND--\r\n";
    let mut doc = open(&dir, "saved.mhtml", mhtml.as_bytes());
    assert_eq!(doc.kind(), "web");
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.contains(&"Saved page"), "{t:?}");
    assert!(t.iter().any(|s| s.contains("One = two")), "{t:?}");

    let b64 = "MIME-Version: 1.0\r\nContent-Type: multipart/related; boundary=X\r\n\r\n--X\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: base64\r\n\r\nPGgxPkJhc2U2NCBwYWdlPC9oMT4=\r\n--X--\r\n";
    let mut doc = open(&dir, "b64.mht", b64.as_bytes());
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.contains(&"Base64 page"), "{t:?}");
}

#[test]
fn url_shortcuts_show_their_target_link() {
    let dir = TempDir::new("web-url");
    let mut doc = open(&dir, "site.url", b"[InternetShortcut]\r\nURL=https://example.com/docs\r\n");
    assert_eq!(doc.kind(), "web");
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.iter().any(|s| s.contains("https://example.com/docs")), "{t:?}");

    let mut empty = open(&dir, "none.url", b"[InternetShortcut]\r\n");
    let f = view(&mut empty);
    let t = f.texts();
    assert!(t.iter().any(|s| s.contains("names no URL")), "{t:?}");
}

#[test]
fn chm_shows_its_name_and_any_uncompressed_html() {
    let dir = TempDir::new("web-chm");
    let mut chm = b"ITSF\x03\x00\x00\x00binary header".to_vec();
    chm.extend_from_slice(b"<html><body><h1>Help topic</h1><p>Readable text</p></body></html>");
    chm.extend_from_slice(&[0u8; 64]);
    let mut doc = open(&dir, "guide.chm", &chm);
    assert_eq!(doc.kind(), "web");
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.iter().any(|s| s.contains("guide.chm")), "{t:?}");
    assert!(t.contains(&"Help topic") && t.iter().any(|s| s.contains("Readable text")), "{t:?}");

    let mut header_only = open(&dir, "packed.chm", b"ITSF\x03\x00\x00\x00\x00\x00\x00\x00");
    let f = view(&mut header_only);
    let t = f.texts();
    let joined = t.join(" ");
    assert!(joined.contains("packed.chm") && joined.contains("CHM help file"), "{t:?}");
}

#[test]
fn a_web_file_over_the_limit_shows_its_first_part_with_a_note() {
    use quickloop::documents::web;
    let dir = TempDir::new("web-large");
    let mut bytes = b"<!doctype html><html><body><h1>Start of huge page</h1><p>First part body</p>".to_vec();
    bytes.resize(web::MAX_BYTES as usize, b' ');
    bytes.extend_from_slice(b"<p>Past the limit</p>");
    let mut doc = open(&dir, "huge.html", &bytes);
    assert_eq!(doc.kind(), "web");
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.contains(&"Start of huge page"), "{t:?}");
    let joined = t.join(" | ");
    assert!(joined.contains("First part body"), "{t:?}");
    assert!(joined.contains("This file is larger than 16 MB; only its first part is shown."), "{t:?}");
    assert!(!joined.contains("Past the limit"), "only the first part is read: {t:?}");
}

#[test]
fn a_web_file_at_the_limit_has_no_truncated_note() {
    use quickloop::documents::web;
    let dir = TempDir::new("web-limit");
    let mut bytes = b"<!doctype html><html><body><h1>Whole page</h1><p>Body at the limit</p>".to_vec();
    bytes.resize(web::MAX_BYTES as usize, b' ');
    let mut doc = open(&dir, "limit.html", &bytes);
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.contains(&"Whole page"), "{t:?}");
    let joined = t.join(" | ");
    assert!(joined.contains("Body at the limit"), "{joined}");
    assert!(!joined.contains("larger than 16 MB"), "exactly at the limit is not truncated: {joined}");
}

#[test]
fn svgz_is_unpacked_and_drawn_like_svg() {
    use std::io::Write;
    let dir = TempDir::new("web-svgz");
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#3366cc"/></svg>"##;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(svg).unwrap();
    let bytes = gz.finish().unwrap();
    let mut doc = open(&dir, "drawing.svgz", &bytes);
    assert_eq!(doc.kind(), "image");
    let f = view(&mut doc);
    assert!(!f.items.is_empty());
}
