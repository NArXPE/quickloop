//! Package cards: headers and listings parsed from generated inputs, never real files.

mod support;

use std::io::Write;
use std::path::Path;

use quickloop::documents::{self, FixedMeasure, OpenContext, Viewport};
use support::TempDir;

fn open(dir: &TempDir, name: &str, bytes: &[u8]) -> Box<dyn documents::Document> {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    documents::open(&p, &OpenContext::default())
}

fn shown(doc: &mut Box<dyn documents::Document>) -> String {
    let f = doc.view(&Viewport::new(900, 3000), &FixedMeasure);
    f.texts().join(" ")
}

#[test]
fn package_cards_parse_headers_and_listings() {
    let dir = TempDir::new("packages");
    // ASAR header: pickle sizes then JSON with files.
    let json = br#"{"files":{"main.js":{"size":12,"offset":"0"},"package.json":{"size":34,"offset":"12"}}}"#;
    let mut asar = Vec::new();
    asar.extend_from_slice(&4u32.to_le_bytes());
    asar.extend_from_slice(&(8 + json.len() as u32).to_le_bytes());
    asar.extend_from_slice(&4u32.to_le_bytes());
    asar.extend_from_slice(&(json.len() as u32).to_le_bytes());
    asar.extend_from_slice(json);
    let t = shown(&mut open(&dir, "app.asar", &asar));
    assert!(t.contains("ASAR") && t.contains("main.js") && t.contains("package.json"), "{t}");

    // lzip header.
    let t = shown(&mut open(&dir, "data.lz", b"LZIP\x01\x0c"));
    assert!(t.contains("lzip") && t.contains("4 KiB"), "{t}");

    // deb ar archive with two members.
    let mut deb = b"!<arch>\n".to_vec();
    for (name, body) in [("debian-binary/", "2.0\n"), ("control.tar/", "abc")] {
        let mut hdr = format!("{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", "0", "0", "0", "100644", body.len());
        hdr.truncate(60);
        deb.extend_from_slice(hdr.as_bytes());
        deb.extend_from_slice(body.as_bytes());
        if body.len() % 2 == 1 {
            deb.push(b'\n');
        }
    }
    let t = shown(&mut open(&dir, "tool.deb", &deb));
    assert!(t.contains("Debian package") && t.contains("control.tar"), "{t}");

    // RPM lead.
    let mut rpm = vec![0u8; 96];
    rpm[..4].copy_from_slice(&[0xED, 0xAB, 0xEE, 0xDB]);
    rpm[4] = 4;
    rpm[6] = 1;
    rpm[10..12].copy_from_slice(&1u16.to_be_bytes());
    let t = shown(&mut open(&dir, "pkg.rpm", &rpm));
    assert!(t.contains("RPM package") && t.contains("4.0") && t.contains("Binary"), "{t}");

    // DMG trailer.
    let mut dmg = vec![0u8; 1024];
    let n = dmg.len();
    dmg[n - 512..n - 508].copy_from_slice(b"koly");
    dmg[n - 508..n - 504].copy_from_slice(&4u32.to_be_bytes());
    let t = shown(&mut open(&dir, "disk.dmg", &dmg));
    assert!(t.contains("UDIF") && t.contains("version") && t.contains("4"), "{t}");

    // AppImage marker on an ELF.
    let mut ai = vec![0u8; 32];
    ai[..4].copy_from_slice(b"\x7fELF");
    ai[8..11].copy_from_slice(b"AI\x02");
    let t = shown(&mut open(&dir, "tool.appimage", &ai));
    assert!(t.contains("AppImage"), "{t}");

    // Zip-based package (.vsdx / .ipa).
    let p = dir.join("drawing.vsdx");
    support::write_zip(&p, &[("visio/document.xml", b"<x/>"), ("[Content_Types].xml", b"<Types/>")]);
    let mut doc = documents::open(&p, &OpenContext::default());
    assert_eq!(doc.kind(), "package");
    let t = shown(&mut doc);
    assert!(t.contains("Visio") && t.contains("visio/document.xml") && t.contains("2"), "{t}");
}

#[test]
fn apk_is_shown_as_an_android_package_card() {
    let dir = TempDir::new("apk");
    let p = dir.join("app.apk");
    support::write_zip(
        &p,
        &[
            ("AndroidManifest.xml", b"manifest"),
            ("classes.dex", b"dex"),
            ("classes2.dex", b"dex"),
            ("lib/arm64-v8a/libfoo.so", b"so"),
            ("lib/armeabi-v7a/libbar.so", b"so"),
            ("res/layout/main.xml", b"<layout/>"),
            ("assets/config.json", b"{}"),
        ],
    );
    let mut doc = documents::open(&p, &OpenContext::default());
    assert_eq!(doc.kind(), "package");
    let t = shown(&mut doc);
    assert!(t.contains("Android package"), "{t}");
    assert!(t.contains("AndroidManifest.xml present"), "{t}");
    assert!(t.contains("DEX files 2"), "{t}");
    assert!(t.contains("arm64-v8a: 1") && t.contains("armeabi-v7a: 1"), "{t}");
    assert!(t.contains("Resources 1") && t.contains("Assets 1"), "{t}");
    assert!(t.contains("Entries 7"), "{t}");
}

fn write_apk(path: &Path, dirs: &[&str], files: &[(&str, &[u8])]) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for d in dirs {
        z.add_directory(*d, opts).unwrap();
    }
    for (name, body) in files {
        z.start_file(*name, opts).unwrap();
        z.write_all(body).unwrap();
    }
    z.finish().unwrap();
}

#[test]
fn apk_counts_only_files_not_directories() {
    let dir = TempDir::new("apk-dirs");
    let p = dir.join("app.apk");
    write_apk(
        &p,
        &["res/", "res/layout/", "assets/", "lib/", "lib/arm64-v8a/"],
        &[
            ("AndroidManifest.xml", b"manifest"),
            ("classes.dex", b"dex"),
            ("lib/arm64-v8a/libfoo.so", b"so"),
            ("res/layout/main.xml", b"<layout/>"),
            ("res/values/strings.xml", b"<resources/>"),
            ("assets/config.json", b"{}"),
        ],
    );
    let mut doc = documents::open(&p, &OpenContext::default());
    assert_eq!(doc.kind(), "package");
    let t = shown(&mut doc);
    assert!(t.contains("AndroidManifest.xml present"), "{t}");
    assert!(t.contains("DEX files 1"), "{t}");
    assert!(t.contains("arm64-v8a: 1"), "{t}");
    assert!(t.contains("Resources 2") && t.contains("Assets 1"), "{t}");
    assert!(t.contains("Entries 11"), "{t}");
}

#[test]
fn apk_without_manifest_dex_or_libs_still_shows_a_coherent_card() {
    let dir = TempDir::new("apk-bare");
    let p = dir.join("plain.apk");
    write_apk(&p, &["assets/"], &[("assets/readme.txt", b"hi")]);
    let mut doc = documents::open(&p, &OpenContext::default());
    assert_eq!(doc.kind(), "package");
    let t = shown(&mut doc);
    assert!(t.contains("Android package"), "{t}");
    assert!(t.contains("AndroidManifest.xml missing"), "{t}");
    assert!(t.contains("DEX files 0"), "{t}");
    assert!(t.contains("Native libs none"), "{t}");
    assert!(t.contains("Resources 0") && t.contains("Assets 1"), "{t}");
    assert!(t.contains("Entries 2"), "{t}");
}

#[test]
fn apk_that_is_not_a_zip_shows_a_package_card_without_panicking() {
    let dir = TempDir::new("apk-bad");
    let mut doc = open(&dir, "broken.apk", b"this is not a zip archive");
    assert_eq!(doc.kind(), "package");
    let t = shown(&mut doc);
    assert!(t.contains("Android package"), "{t}");
    assert!(t.contains("can't read"), "{t}");
}
