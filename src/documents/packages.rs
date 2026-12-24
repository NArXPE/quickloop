//! App and package viewers (QuickLook's "AppViewer" style cards): ASAR archives, LZ packages,
//! OLE compound files (.cfb, Visio .vsd), disk images (.dmg), Linux packages (.deb, .rpm),
//! AppImage and zip-based mobile/widget packages (.ipa, .hap, .wgt), Visio .vsdx and simple
//! .pak files. Header-level, read-only cards; nothing is installed or run.

use std::io::Cursor;
use std::path::Path;

use super::cards::{Cards, Source};
use super::{theme, Document, Format, OpenContext};

pub const EXTENSIONS: &[&str] = &["asar", "lz", "pak", "cfb", "dmg", "deb", "rpm", "ipa", "hap", "appimage", "wgt", "vsd", "vsdx"];

pub const FORMAT: Format = Format { name: "package", extensions: EXTENSIONS, folders: false, open };

fn open(path: &Path, ctx: &OpenContext) -> Result<Box<dyn Document>, String> {
    let ext = super::extension(path);
    let bytes = crate::documents::file_access::read(path).map_err(|e| format!("This file can't be read: {e}"))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut rows: Vec<(&str, String)> = vec![("Size", format!("{} bytes", bytes.len()))];
    let title;
    let kind;
    match ext.as_str() {
        "asar" => {
            title = format!("ASAR archive: {name}");
            kind = "ASAR archive";
            rows.extend(asar_rows(&bytes));
        }
        "lz" => {
            title = format!("LZ package: {name}");
            kind = "Compressed package";
            rows.extend(lz_rows(&bytes));
        }
        "pak" => {
            title = format!("PAK package: {name}");
            kind = "Package";
            rows.push(("Magic", format!("{:02X?}", &bytes[..bytes.len().min(8)])));
            if bytes.starts_with(b"PK\x03\x04") {
                rows.extend(zip_rows(&bytes));
            }
        }
        "cfb" | "vsd" => {
            title = format!("{}: {name}", if ext == "vsd" { "Visio drawing" } else { "OLE compound file" });
            kind = "Compound file";
            rows.extend(cfb_rows(&bytes));
        }
        "dmg" => {
            title = format!("Disk image: {name}");
            kind = "Apple UDIF disk image";
            rows.extend(dmg_rows(&bytes));
        }
        "deb" => {
            title = format!("Debian package: {name}");
            kind = "Debian package";
            rows.extend(deb_rows(&bytes));
        }
        "rpm" => {
            title = format!("RPM package: {name}");
            kind = "RPM package";
            rows.extend(rpm_rows(&bytes));
        }
        "ipa" | "hap" | "wgt" | "vsdx" => {
            let what = match ext.as_str() {
                "ipa" => "iOS app package",
                "hap" => "HarmonyOS package",
                "wgt" => "Web widget package",
                _ => "Visio drawing (OpenXML)",
            };
            title = format!("{what}: {name}");
            kind = what;
            rows.extend(zip_rows(&bytes));
        }
        "appimage" => {
            title = format!("AppImage: {name}");
            kind = "AppImage";
            rows.extend(appimage_rows(&bytes));
        }
        _ => {
            title = name.clone();
            kind = "Package";
        }
    }
    let src = Source::open(path, "package", ctx)?;
    let mut c = Cards::for_all(&theme::palette(), ctx.show_all);
    c.start(Some(kind), &title);
    for (label, value) in rows {
        c.row(label, &value);
    }
    Ok(c.document("package", src, ctx.host))
}

fn asar_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.len() < 16 {
        return vec![("Status", "Truncated ASAR header".to_string())];
    }
    let header_size = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
    let json_end = (16 + header_size).min(b.len());
    let json = String::from_utf8_lossy(&b[16..json_end]);
    let files = json.find("\"files\"").unwrap_or(0);
    let mut names: Vec<String> = Vec::new();
    let mut depth = 0i32;
    let mut i = files;
    let bytes = json.as_bytes();
    while i < bytes.len() && names.len() < 12 {
        match bytes[i] {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            b'"' if depth == 1 => {
                let start = i + 1;
                if let Some(end) = json[start..].find('"') {
                    let key = &json[start..start + end];
                    if !matches!(key, "files" | "size" | "offset" | "integrity" | "unpacked" | "link" | "executable") && !key.is_empty() {
                        names.push(key.to_string());
                    }
                    i = start + end;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let entries = json.matches("\"size\":").count();
    vec![
        ("Format", "ASAR (Chromium pickle + JSON header)".to_string()),
        ("JSON header", format!("{header_size} bytes")),
        ("Files recorded", entries.to_string()),
        ("Top-level entries", names.join(", ")),
    ]
}

fn lz_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.starts_with(b"LZIP") && b.len() >= 6 {
        let dict = b[5];
        vec![("Format", "lzip".to_string()), ("Version", b[4].to_string()), ("Dictionary", format!("{} KiB", (1u32 << (dict & 0x1F)) / 1024))]
    } else if b.starts_with(&[0x5D, 0x00, 0x00]) {
        vec![("Format", "LZMA alone".to_string())]
    } else {
        vec![("Format", "Unknown .lz package".to_string()), ("First bytes", format!("{:02X?}", &b[..b.len().min(12)]))]
    }
}

fn zip_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    match zip::ZipArchive::new(Cursor::new(b)) {
        Ok(mut z) => {
            let n = z.len();
            let mut names = Vec::new();
            for i in 0..n.min(12) {
                if let Ok(f) = z.by_index_raw(i) {
                    names.push(f.name().map(|n| n.into_owned()).unwrap_or_default());
                }
            }
            vec![("Container", "ZIP".to_string()), ("Entries", n.to_string()), ("First entries", names.join(", "))]
        }
        Err(e) => vec![("Container", format!("ZIP (can't read: {e})"))],
    }
}

fn cfb_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    match cfb::CompoundFile::open(Cursor::new(b)) {
        Ok(cf) => {
            let mut names: Vec<String> = Vec::new();
            for entry in cf.walk() {
                let p = entry.path().to_string_lossy().into_owned();
                if p != "/" && !names.contains(&p) && names.len() < 16 {
                    names.push(p);
                }
            }
            vec![("Container", "OLE compound file".to_string()), ("Streams and storages", names.join(", "))]
        }
        Err(e) => vec![("Container", format!("OLE compound file (can't read: {e})"))],
    }
}

fn dmg_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.len() >= 512 && &b[b.len() - 512..b.len() - 508] == b"koly" {
        let ver = u32::from_be_bytes([b[b.len() - 508], b[b.len() - 507], b[b.len() - 506], b[b.len() - 505]]);
        vec![("Format", "Apple UDIF disk image (koly trailer)".to_string()), ("Trailer version", ver.to_string())]
    } else if b.starts_with(b"PK\x03\x04") {
        zip_rows(b)
    } else {
        vec![("Format", "Unrecognised disk image".to_string())]
    }
}

fn deb_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if !b.starts_with(b"!<arch>\n") {
        return vec![("Format", "Not an ar archive".to_string())];
    }
    let mut members = Vec::new();
    let mut i = 8usize;
    while i + 60 <= b.len() && members.len() < 12 {
        let name = String::from_utf8_lossy(&b[i..i + 16]).trim().trim_end_matches('/').to_string();
        let size = String::from_utf8_lossy(&b[i + 48..i + 58]).trim().parse::<usize>().unwrap_or(0);
        if !name.is_empty() {
            members.push(format!("{name} ({size} B)"));
        }
        i += 60 + size + (size & 1);
    }
    vec![("Format", "Debian package (ar archive)".to_string()), ("Members", members.join(", "))]
}

fn rpm_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.starts_with(&[0xED, 0xAB, 0xEE, 0xDB]) {
        let major = b.get(4).copied().unwrap_or(0);
        let minor = b.get(5).copied().unwrap_or(0);
        let arch = u16::from_be_bytes([*b.get(10).unwrap_or(&0), *b.get(11).unwrap_or(&0)]);
        vec![
            ("Format", "RPM package".to_string()),
            ("RPM version", format!("{major}.{minor}")),
            ("Package type", if b.get(6) == Some(&1) { "Binary".to_string() } else { "Source".to_string() }),
            ("Architecture number", arch.to_string()),
        ]
    } else {
        vec![("Format", "Not an RPM package".to_string())]
    }
}

fn appimage_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    let magic = b.get(8..11);
    vec![
        ("Format", if b.starts_with(b"\x7fELF") { "AppImage (ELF bundled with a squashfs image)" } else { "Unrecognised AppImage file" }.to_string()),
        (
            "AppImage marker",
            match magic {
                Some(m) => format!("{:02X?}", m),
                None => "missing".to_string(),
            },
        ),
    ]
}
