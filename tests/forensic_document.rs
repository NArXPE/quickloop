//! Forensic/binary and package cards: headers parsed from generated inputs, never real files.

mod support;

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

fn elf64() -> Vec<u8> {
    let mut b = vec![0u8; 64 + 56 * 2];
    b[..4].copy_from_slice(b"\x7fELF");
    b[4] = 2; // 64-bit
    b[5] = 1; // little endian
    b[16..18].copy_from_slice(&2u16.to_le_bytes()); // EXEC
    b[18..20].copy_from_slice(&62u16.to_le_bytes()); // x86-64
    b[24..32].copy_from_slice(&0x401000u64.to_le_bytes()); // entry
    b[32..40].copy_from_slice(&64u64.to_le_bytes()); // phoff
    b[54..56].copy_from_slice(&56u16.to_le_bytes());
    b[56..58].copy_from_slice(&2u16.to_le_bytes());
    b
}

#[test]
fn elf_headers_show_class_machine_and_entry() {
    let dir = TempDir::new("forensic-elf");
    let mut doc = open(&dir, "prog.elf", &elf64());
    assert_eq!(doc.kind(), "forensic");
    let t = shown(&mut doc);
    for want in ["64-bit", "Little endian", "Executable", "x86-64", "0x401000", "2 x 56"] {
        assert!(t.contains(want), "missing {want:?} in {t:?}");
    }
}

#[test]
fn macho_prefetch_dump_and_lnk_headers_are_read() {
    let dir = TempDir::new("forensic-misc");
    // Mach-O 64-bit little endian, ARM64 executable.
    let mut macho = vec![0u8; 32];
    macho[..4].copy_from_slice(&0xFEEDFACFu32.to_le_bytes());
    macho[4..8].copy_from_slice(&0x0100_000Cu32.to_le_bytes());
    macho[12..16].copy_from_slice(&2u32.to_le_bytes());
    let t = shown(&mut open(&dir, "a.macho", &macho));
    assert!(t.contains("ARM64") && t.contains("Executable"), "{t}");

    // Prefetch (uncompressed): version 30, SCCA, executable name in UTF-16.
    let mut pf = vec![0u8; 256];
    pf[0..4].copy_from_slice(&30u32.to_le_bytes());
    pf[4..8].copy_from_slice(b"SCCA");
    pf[12..16].copy_from_slice(&1234u32.to_le_bytes());
    for (i, u) in "NOTEPAD.EXE".encode_utf16().enumerate() {
        pf[16 + i * 2..18 + i * 2].copy_from_slice(&u.to_le_bytes());
    }
    let t = shown(&mut open(&dir, "game.pf", &pf));
    assert!(t.contains("SCCA") && t.contains("NOTEPAD.EXE") && t.contains("30"), "{t}");

    // Minidump.
    let mut dmp = vec![0u8; 32];
    dmp[..4].copy_from_slice(b"MDMP");
    dmp[8..12].copy_from_slice(&5u32.to_le_bytes());
    dmp[12..16].copy_from_slice(&0x20u32.to_le_bytes());
    let t = shown(&mut open(&dir, "crash.dmp", &dmp));
    assert!(t.contains("minidump") && t.contains("5") && t.contains("0x20"), "{t}");

    // Shell link with an ASCII target path.
    let mut lnk = vec![0u8; 0x4C];
    lnk[..4].copy_from_slice(&0x4Cu32.to_le_bytes());
    lnk[20..24].copy_from_slice(&2u32.to_le_bytes()); // HasLinkInfo
    lnk.extend_from_slice(b"\0C:\\Tools\\app.exe\0");
    lnk.resize(lnk.len() + 16, 0);
    let t = shown(&mut open(&dir, "app.lnk", &lnk));
    assert!(t.contains("HasLinkInfo") && t.contains(r"C:\Tools\app.exe"), "{t}");
}

#[test]
fn raw_binaries_get_a_hex_view() {
    let dir = TempDir::new("forensic-hex");
    let mut doc = open(&dir, "blob.hex", b"Hello, hex world!\x00\x01\x02\xFF");
    assert_eq!(doc.kind(), "hex");
    let t = shown(&mut doc);
    assert!(t.contains("00000000") && t.contains("48 65 6C 6C 6F") && t.contains("Hello, hex world") && t.contains("00000010"), "{t}");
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
