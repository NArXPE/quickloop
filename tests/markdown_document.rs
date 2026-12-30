//! Markdown, tested through the document layer: given a .md file and a viewport, what is
//! laid out where and how it is styled.

mod support;

use quickloop::{
    documents::{self, markdown, Family, FixedMeasure, Frame, Item, Measure, OpenContext, Rect, TextStyle, Viewport},
    preview::Preview,
};
use support::TempDir;

fn open_with(dir: &TempDir, text: &str, ctx: &OpenContext) -> Box<dyn documents::Document> {
    let p = dir.join("readme.md");
    std::fs::write(&p, text).unwrap();
    documents::open(&p, ctx)
}

fn open(dir: &TempDir, text: &str) -> Box<dyn documents::Document> {
    open_with(dir, text, &OpenContext::default())
}

fn view(doc: &mut Box<dyn documents::Document>) -> Frame {
    doc.view(&Viewport::new(900, 3000), &FixedMeasure)
}

fn texts(f: &Frame) -> Vec<(Rect, &str, TextStyle)> {
    f.items
        .iter()
        .filter_map(|i| match i {
            Item::Text { rect, text, style } => Some((*rect, text.as_str(), *style)),
            _ => None,
        })
        .collect()
}

fn find<'f>(f: &'f Frame, needle: &str) -> (Rect, &'f str, TextStyle) {
    texts(f).into_iter().find(|(_, t, _)| t.contains(needle)).unwrap_or_else(|| panic!("no {needle:?} in {:?}", f.texts()))
}

#[test]
fn headings_emphasis_code_and_links_are_styled() {
    let dir = TempDir::new("md");
    let mut doc = open(&dir, "# Title\n\nSome **bold** and *slanted* and `code` and [a link](https://example.com).\n\n### Small\n");
    assert_eq!(doc.kind(), "markdown");
    let f = view(&mut doc);
    let (title, body) = (find(&f, "Title").2, find(&f, "Some").2);
    assert!(title.bold && title.size > body.size);
    assert!(find(&f, "Small").2.size < title.size);
    assert!(find(&f, "bold").2.bold);
    assert!(find(&f, "slanted").2.italic);
    assert_eq!(find(&f, "code").2.family, Family::Mono);
    assert!(find(&f, "a link").2.underline);
    assert!(!f.texts().iter().any(|t| t.contains('*') || t.contains('#') || t.contains('`')), "{:?}", f.texts());
}

#[test]
fn lists_get_bullets_numbers_and_task_boxes() {
    let dir = TempDir::new("md");
    let mut doc = open(&dir, "- one\n- two\n  - nested\n\n3. three\n4. four\n\n- [x] done\n- [ ] todo\n");
    let f = view(&mut doc);
    let t = f.texts();
    for label in ["\u{2022}", "\u{25E6}", "3.", "4.", "\u{2611}", "\u{2610}"] {
        assert!(t.contains(&label), "label {label:?} in {t:?}");
    }
    assert!(find(&f, "nested").0.x > find(&f, "two").0.x);
}

#[test]
fn code_blocks_keep_their_lines_in_a_shaded_box() {
    let dir = TempDir::new("md");
    let mut doc = open(&dir, "Before\n\n```rust\nfn main() {\n    let x = 1;\n}\n```\n\nAfter\n");
    let f = view(&mut doc);
    let (a, b) = (find(&f, "fn main").0, find(&f, "let x").0);
    assert!(b.y > a.y && b.x == a.x, "lines kept: {a:?} {b:?}");
    assert_eq!(find(&f, "let x").1, "    let x = 1;", "indent kept");
    assert_eq!(find(&f, "fn main").2.family, Family::Mono);
    assert!(f.items.iter().any(|i| matches!(i, Item::Fill { rect, .. } if rect.y < a.y && rect.bottom() > b.bottom())));
}

#[test]
fn tables_lay_out_in_columns_with_a_bold_header() {
    let dir = TempDir::new("md");
    let mut doc = open(&dir, "| Name | Qty |\n|------|----:|\n| Apples | 3 |\n| Pears | 12 |\n");
    let f = view(&mut doc);
    let (name, qty, apples) = (find(&f, "Name"), find(&f, "Qty"), find(&f, "Apples"));
    assert!(name.2.bold && !apples.2.bold);
    assert_eq!(name.0.y, qty.0.y);
    assert!(qty.0.x > name.0.x && apples.0.y > name.0.y);
}

#[test]
fn quotes_and_rules() {
    let dir = TempDir::new("md");
    let mut doc = open(&dir, "Plain\n\n> Quoted words\n\n---\n\nEnd\n");
    let f = view(&mut doc);
    assert!(find(&f, "Quoted").0.x > find(&f, "Plain").0.x);
    assert_ne!(find(&f, "Quoted").2.color, find(&f, "Plain").2.color);
}

#[test]
fn local_pictures_are_sized_from_their_header_and_web_pictures_show_their_description() {
    let dir = TempDir::new("md");
    // A PNG header saying 120 x 60 (the rest is missing, so it draws as a labelled box).
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend_from_slice(&120u32.to_be_bytes());
    png.extend_from_slice(&60u32.to_be_bytes());
    std::fs::create_dir_all(dir.join("img")).unwrap();
    std::fs::write(dir.join("img/pic one.png"), &png).unwrap();
    let mut doc = open(&dir, "Above\n\n![local](img/pic%20one.png)\n\n![a cat](https://example.com/cat.png)\n\nBelow\n");
    let f = support::view_until(|| view(&mut doc), |f| f.texts().contains(&"Picture"));
    assert!(f.texts().contains(&"Picture"), "{:?}", f.texts());
    assert!(find(&f, "[a cat]").2.italic);
    let gap = find(&f, "[a cat]").0.y - find(&f, "Above").0.bottom();
    assert!(gap >= 60, "the 60 px picture sits between them: {gap}");
}

#[test]
fn pictures_on_other_computers_are_not_opened() {
    let dir = TempDir::new("md");
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend_from_slice(&120u32.to_be_bytes());
    png.extend_from_slice(&60u32.to_be_bytes());
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::write(dir.join("pic.png"), &png).unwrap();
    // A link to another computer is never opened (opening it signs in to that computer): it
    // shows where it points, and a strip offers to load it.
    for (link, server) in [
        ("\\\\server\\share\\pic.png", "\\\\server"),
        ("/\\server/share/pic.png", "\\\\server"),
        ("//Server/share/pic.png", "\\\\server"),
        ("%5C%5Cserver%5Cshare%5Cpic.png", "\\\\server"),
        ("file://server/share/pic.png", "\\\\server"),
        ("\\\\?\\UNC\\fs01\\share\\pic.png", "\\\\fs01"),
    ] {
        // Markdown reads `\\` as an escaped `\`.
        let mut doc = open(&dir, &format!("![far](<{}>)\n", link.replace('\\', "\\\\")));
        let t = view(&mut doc).texts().join(" | ");
        assert!(t.contains(&format!("[far on {server}, not loaded]")), "{link}: {t}");
        assert!(t.contains(&format!("Pictures on {server} weren't loaded")), "{link}: {t}");
        assert!(t.contains("Load pictures"), "{link}: {t}");
    }
    // Web addresses, devices and streams are never opened, and need no strip.
    for link in ["https://server/pic.png", "\\\\.\\pipe\\x", "pic.png:stream", "file:///nowhere/pic.png"] {
        let mut doc = open(&dir, &format!("![far](<{}>)\n", link.replace('\\', "\\\\")));
        assert_eq!(view(&mut doc).texts(), vec!["[far]"], "{link}");
    }
    // Relative links still work, also up and back down.
    let mut doc = open(&dir, "![near](docs/../pic.png)\n");
    let f = support::view_until(|| view(&mut doc), |f| f.texts().contains(&"Picture"));
    assert!(f.texts().contains(&"Picture"), "{:?}", f.texts());
}

#[test]
fn trusted_servers_and_load_pictures_reach_the_link() {
    let dir = TempDir::new("md");
    let text = "![far](<//fs07/share/pic.png>)\n";
    // Trusted: looked for there (and missing from here), so no strip.
    let ctx = OpenContext { trusted_servers: vec!["FS07".into()], ..OpenContext::default() };
    let mut doc = open_with(&dir, text, &ctx);
    assert_eq!(view(&mut doc).texts(), vec!["[far]"]);
    // Not trusted: the strip, then Load pictures and Load anyway open it again with fs07 allowed.
    let mut doc = open(&dir, text);
    let vp = Viewport::new(900, 600);
    for label in ["Load pictures", "Load anyway"] {
        let f = doc.view(&vp, &FixedMeasure);
        let (r, _, _) = find(&f, label);
        doc.click(&vp, &FixedMeasure, r.x + r.w / 2, r.y + r.h / 2);
    }
    assert_eq!(doc.view(&vp, &FixedMeasure).texts(), vec!["[far]"]);
}

#[test]
fn raw_html_shows_its_text() {
    let dir = TempDir::new("md");
    let mut doc = open(&dir, "<p align=\"center\">\n  <b>Centered</b> words\n</p>\n\nNext\n");
    let f = view(&mut doc);
    let all = f.texts().concat();
    assert!(all.contains("Centered words") && !all.contains('<'), "{all}");
}

#[test]
fn off_or_too_big_shows_plain_text() {
    let dir = TempDir::new("md");
    let off = OpenContext { types: quickloop::settings::TypeSet::default().without("markdown"), ..OpenContext::default() };
    let mut doc = open_with(&dir, "# Title\n", &off);
    assert_eq!(doc.kind(), "text");
    assert_eq!(view(&mut doc).texts(), vec!["# Title"]);
    // On Windows the mapped file can't be rewritten until the first document is dropped.
    drop(doc);
    let big = "word ".repeat(markdown::MAX_BYTES as usize / 5 + 10);
    assert_eq!(open(&dir, &big).kind(), "text");
}

#[test]
fn outline_lists_headings_and_click_scrolls_to_them() {
    let dir = TempDir::new("md-outline");
    let mut text = String::from("# First Section\n\n");
    text.push_str(&"alpha ".repeat(300));
    text.push_str("\n\n## Second Section\n\n");
    text.push_str(&"beta ".repeat(600));
    text.push_str("\n\n### Third Section\n\nEnd.\n");
    let mut doc = open(&dir, &text);
    let vp = Viewport::new(900, 600);
    assert_eq!(view(&mut doc).texts().iter().filter(|t| **t == "First Section").count(), 1);
    assert!(doc.toggle_outline(&vp, &FixedMeasure));
    let f = doc.view(&vp, &FixedMeasure);
    for title in ["First Section", "Second Section", "Third Section"] {
        assert!(texts(&f).iter().any(|(r, t, _)| *t == title && r.x < 220), "{title} in the outline panel: {:?}", f.texts());
    }
    let (rect, ..) = texts(&f).into_iter().filter(|(r, t, _)| *t == "Third Section" && r.x < 220).min_by_key(|(r, _, _)| r.x).expect("outline entry");
    let moved = doc.click(&vp, &FixedMeasure, rect.x + rect.w / 2, rect.y + rect.h / 2).expect("clicking an outline entry scrolls");
    assert!(moved.scroll_y > 0, "scrolls down to the heading");
    let f2 = doc.view(&moved, &FixedMeasure);
    assert!(
        texts(&f2).iter().any(|(r, t, _)| *t == "Third Section" && r.x > 150 && r.y < 200),
        "heading near the top: {:?}",
        texts(&f2).into_iter().filter(|(_, t, _)| *t == "Third Section").collect::<Vec<_>>()
    );
    assert!(doc.toggle_outline(&moved, &FixedMeasure), "toggles off");
    let f3 = doc.view(&moved, &FixedMeasure);
    assert!(texts(&f3).iter().all(|(r, _, _)| r.x >= 28), "panel hidden: {:?}", f3.texts());
    // A document without headings has no outline.
    let mut plain = open(&dir, "Just text\n");
    assert!(!plain.toggle_outline(&vp, &FixedMeasure));
}

#[test]
fn outline_keeps_content_geometry_in_text_only_views_and_hides_the_panel() {
    let dir = TempDir::new("md-outline-geom");
    let mut text = String::from("# Outline Heading\n\n");
    text.push_str(&"alpha bravo charlie ".repeat(40));
    text.push_str("\n\n## Second Heading\n\nTail text.\n");
    let mut doc = open(&dir, &text);
    let vp = Viewport::new(700, 500);
    assert!(doc.toggle_outline(&vp, &FixedMeasure));
    let normal = doc.view(&vp, &FixedMeasure);
    let only_text = doc.view(&vp.text(), &FixedMeasure);

    assert_eq!(find(&normal, "alpha").0, find(&only_text, "alpha").0, "same text rect in both views");
    assert_eq!(normal.extent.height, only_text.extent.height, "same wrapping in both views");

    let title_rects = |f: &Frame| -> Vec<Rect> { texts(f).into_iter().filter(|(_, t, _)| *t == "Second Heading").map(|(r, _, _)| r).collect() };
    let normal_rects = title_rects(&normal);
    let only_rects = title_rects(&only_text);
    assert_eq!(normal_rects.len(), 2, "panel and content in the normal view: {normal_rects:?}");
    assert_eq!(only_rects.len(), 1, "no panel heading in the text-only view: {only_rects:?}");
    let content_x = normal_rects.iter().map(|r| r.x).max().unwrap();
    assert!(normal_rects.iter().any(|r| r.x < content_x));
    assert_eq!(only_rects[0].x, content_x);
}

#[test]
fn outline_does_not_shift_selection_or_copy() {
    let dir = TempDir::new("md-outline-select");
    let p = dir.join("notes.md");
    let mut text = String::from("# Notes\n\nAlpha bravo charlie delta echo foxtrot golf hotel india.\n\n");
    text.push_str(&"filler words that wrap around the narrow column ".repeat(30));
    std::fs::write(&p, text).unwrap();
    let mut pv = Preview::new(documents::open(&p, &OpenContext::default()));
    let vp = pv.viewport();
    assert!(pv.document_mut().toggle_outline(&vp, &FixedMeasure));

    let (f, _) = pv.paint(600, 300, &FixedMeasure);
    let (rect, line, style) = texts(&f).into_iter().find(|(_, t, _)| t.contains("Alpha")).expect("body line");
    let start = line.find("bravo").unwrap();
    let point = |prefix: &str| (rect.x + FixedMeasure.text_width(prefix, &style), rect.y + rect.h / 2);
    let from = point(&line[..start]);
    let to = point(&line[..start + "bravo".len()]);
    pv.press(from.0, from.1, false, &FixedMeasure);
    pv.drag(to.0, to.1, &FixedMeasure);
    assert_eq!(pv.copy(&FixedMeasure).as_deref(), Some("bravo"));
    let (frame, _) = pv.paint(600, 300, &FixedMeasure);
    let width = FixedMeasure.text_width("bravo", &style);
    assert!(
        frame.marks.iter().any(|m| m.x <= from.0 && m.right() >= to.0 && (to.0 - from.0 - width).abs() <= 1),
        "selection highlight over the word: {:?}",
        frame.marks
    );
}

#[test]
fn outline_clicks_only_inside_its_headings() {
    let dir = TempDir::new("md-outline-hit");
    let mut text = String::new();
    for i in 1..=3 {
        text.push_str(&format!("{} Heading {i}\n\n", "#".repeat(i)));
        text.push_str(&"body words ".repeat(80));
        text.push('\n');
    }
    let mut doc = open(&dir, &text);
    let vp = Viewport::new(900, 320);
    assert!(doc.toggle_outline(&vp, &FixedMeasure));
    let f = doc.view(&vp, &FixedMeasure);
    let rows: Vec<Rect> = texts(&f).into_iter().filter(|(r, t, _)| r.x < 220 && t.contains("Heading")).map(|(r, _, _)| r).collect();
    assert_eq!(rows.len(), 3, "three headings in the panel: {rows:?}");
    let (x, y) = (rows[1].x + rows[1].w / 2, rows[1].y + rows[1].h / 2);
    assert!(doc.clickable_at(&vp, &FixedMeasure, x, y));
    assert!(doc.click(&vp, &FixedMeasure, x, y).is_some(), "listed heading navigates");
    // Outside the panel on the content side never navigates.
    assert!(!doc.clickable_at(&vp, &FixedMeasure, 300, y));
    assert!(doc.click(&vp, &FixedMeasure, 300, y).is_none());
    // Inside the panel but above the rows or below the last row is empty space.
    assert!(doc.click(&vp, &FixedMeasure, 30, 2).is_none(), "top padding");
    let below = rows.iter().map(|r| r.bottom()).max().unwrap() + 4;
    assert!(below < vp.height);
    assert!(!doc.clickable_at(&vp, &FixedMeasure, 30, below));
    assert!(doc.click(&vp, &FixedMeasure, 30, below).is_none(), "empty panel area");
    // A text-only view exposes no panel area at all.
    assert!(doc.click(&vp.text(), &FixedMeasure, x, y).is_none());
    assert!(!doc.clickable_at(&vp.text(), &FixedMeasure, x, y));
}

#[test]
fn outline_survives_narrow_windows_and_many_headings() {
    let dir = TempDir::new("md-outline-many");
    let mut text = String::new();
    for i in 0..120 {
        text.push_str(&format!("## Section {i}\n\nSome body text for section {i}.\n\n"));
    }
    let mut doc = open(&dir, &text);
    for width in [200, 80, 20] {
        let vp = Viewport::new(width, 220);
        assert!(doc.toggle_outline(&vp, &FixedMeasure), "outline on at {width}");
        let f = doc.view(&vp, &FixedMeasure);
        assert!(!f.items.is_empty(), "laid out at {width}");
        assert!(f.extent.height > 0, "extent at {width}");
        assert!(doc.toggle_outline(&vp, &FixedMeasure), "outline off at {width}");
    }
    let vp = Viewport::new(900, 220);
    assert!(doc.toggle_outline(&vp, &FixedMeasure));
    let f = doc.view(&vp, &FixedMeasure);
    let panel_rows = texts(&f).into_iter().filter(|(r, t, _)| r.x < 220 && t.starts_with("Section ")).count();
    assert!(panel_rows > 0 && panel_rows < 120, "only the rows that fit are drawn: {panel_rows}");
    let last_y = texts(&f).into_iter().filter(|(r, t, _)| r.x < 220 && t.starts_with("Section ")).map(|(r, _, _)| r.bottom()).max().unwrap();
    assert!(last_y <= vp.height);
    assert!(doc.click(&vp, &FixedMeasure, 30, last_y + 2).is_none(), "empty area below the rows");
}

#[test]
fn header_sizes_of_common_picture_types() {
    let gif = b"GIF89a\x40\x01\xF0\x00";
    assert_eq!(quickloop::documents::codec::picture::header_size(gif), Some((320, 240)));
    let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0, 0, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x01, 0x00, 0x02, 0x00, 0x03];
    assert_eq!(quickloop::documents::codec::picture::header_size(&jpeg), Some((512, 256)));
    assert_eq!(quickloop::documents::codec::picture::header_size(b"nope"), None);
}

#[test]
fn frontmatter_mdx_asciidoc_and_rst_render_as_markdown() {
    let dir = TempDir::new("md-ext");
    let mut doc = open_with(&dir, "---\ntitle: Ignored\n---\n# After frontmatter\n\nBody\n", &OpenContext::default());
    let f = view(&mut doc);
    assert!(f.texts().contains(&"After frontmatter") && f.texts().contains(&"Body"), "{:?}", f.texts());
    assert!(!f.texts().iter().any(|s| s.contains("title: Ignored")), "{:?}", f.texts());
    drop(doc);

    // MDX: imports/exports and JSX tags do not show.
    let p = dir.join("post.mdx");
    std::fs::write(&p, "import X from './x'\nexport const meta = 1\n# MDX title\n\n<Note>Inside note</Note>\n").unwrap();
    let mut doc = documents::open(&p, &OpenContext::default());
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.contains(&"MDX title"), "{t:?}");
    assert!(t.contains(&"Inside note"), "{t:?}");
    assert!(!t.iter().any(|s| s.contains("import ") || s.contains("<Note>")), "{t:?}");
    drop(doc);

    // AsciiDoc: = Heading and url[text] link.
    let p = dir.join("doc.adoc");
    std::fs::write(&p, "= AsciiDoc title\n\nSome text with https://example.com[a link].\n").unwrap();
    let mut doc = documents::open(&p, &OpenContext::default());
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.contains(&"AsciiDoc title"), "{t:?}");
    assert!(t.iter().any(|s| s.contains("a link")), "{t:?}");
    assert!(!t.iter().any(|s| s.contains("https://example.com[a")), "{t:?}");
    drop(doc);

    // reStructuredText: underlined heading.
    let p = dir.join("doc.rst");
    std::fs::write(&p, "RST heading\n===========\n\nA paragraph.\n").unwrap();
    let mut doc = documents::open(&p, &OpenContext::default());
    let f = view(&mut doc);
    let t = f.texts();
    assert!(t.contains(&"RST heading") && t.contains(&"A paragraph."), "{t:?}");
    assert!(!t.iter().any(|s| s.contains("====")), "{t:?}");
}
