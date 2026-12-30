//! App and package viewers (QuickLook's "AppViewer" style cards): ASAR archives, LZ packages,
//! OLE compound files (.cfb, Visio .vsd), disk images (.dmg), Linux packages (.deb, .rpm),
//! AppImage and zip-based mobile/widget packages (.ipa, .hap, .wgt), Visio .vsdx and simple
//! .pak files. Header-level, read-only cards; nothing is installed or run.

use std::io::Cursor;
use std::path::Path;

use super::cards::{Cards, Source};
use super::{theme, Document, Format, OpenContext};
use crate::i18n;

pub const EXTENSIONS: &[&str] = &["asar", "lz", "pak", "cfb", "dmg", "deb", "rpm", "apk", "ipa", "hap", "appimage", "wgt", "vsd", "vsdx"];

pub const FORMAT: Format = Format { name: "package", extensions: EXTENSIONS, folders: false, open };

fn open(path: &Path, ctx: &OpenContext) -> Result<Box<dyn Document>, String> {
    let ext = super::extension(path);
    let read_err = |e: std::io::Error| i18n::tf("file.read_failed", &[&e.to_string()]);
    let file = crate::documents::file_access::open(path).map_err(read_err)?;
    let len = file.metadata().map_err(read_err)?.len();
    let bytes = if len == 0 { super::FileBytes::Owned(Box::new([])) } else { crate::documents::map_file(file.file(), ctx).map_err(read_err)? };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut rows: Vec<(&str, String)> = vec![(i18n::t("package.size"), i18n::tf("package.bytes", &[&bytes.len().to_string()]))];
    let title;
    let kind;
    match ext.as_str() {
        "asar" => {
            let what = i18n::t("package.what_asar");
            title = i18n::tf("package.title_what", &[what, &name]);
            kind = what;
            rows.extend(asar_rows(&bytes));
        }
        "lz" => {
            title = i18n::tf("package.title_what", &[i18n::t("package.what_lz"), &name]);
            kind = i18n::t("package.kind_compressed");
            rows.extend(lz_rows(&bytes));
        }
        "pak" => {
            title = i18n::tf("package.title_what", &[i18n::t("package.what_pak"), &name]);
            kind = i18n::t("package.what_package");
            rows.push((i18n::t("package.magic"), format!("{:02X?}", &bytes[..bytes.len().min(8)])));
            if bytes.starts_with(b"PK\x03\x04") {
                rows.extend(zip_rows(&bytes));
            }
        }
        "cfb" | "vsd" => {
            let what = if ext == "vsd" { i18n::t("package.what_vsd") } else { i18n::t("package.what_ole") };
            title = i18n::tf("package.title_what", &[what, &name]);
            kind = i18n::t("package.kind_compound");
            rows.extend(cfb_rows(&bytes));
        }
        "dmg" => {
            title = i18n::tf("package.title_what", &[i18n::t("package.what_dmg"), &name]);
            kind = i18n::t("package.kind_udif");
            rows.extend(dmg_rows(&bytes));
        }
        "deb" => {
            let what = i18n::t("package.what_deb");
            title = i18n::tf("package.title_what", &[what, &name]);
            kind = what;
            rows.extend(deb_rows(&bytes));
        }
        "rpm" => {
            let what = i18n::t("package.what_rpm");
            title = i18n::tf("package.title_what", &[what, &name]);
            kind = what;
            rows.extend(rpm_rows(&bytes));
        }
        "apk" => {
            let what = i18n::t("package.what_apk");
            title = i18n::tf("package.title_what", &[what, &name]);
            kind = what;
            rows.extend(apk_rows(&bytes));
        }
        "ipa" | "hap" | "wgt" | "vsdx" => {
            let what = match ext.as_str() {
                "ipa" => i18n::t("package.what_ipa"),
                "hap" => i18n::t("package.what_hap"),
                "wgt" => i18n::t("package.what_wgt"),
                _ => i18n::t("package.what_vsdx"),
            };
            title = i18n::tf("package.title_what", &[what, &name]);
            kind = what;
            rows.extend(zip_rows(&bytes));
        }
        "appimage" => {
            let what = i18n::t("package.what_appimage");
            title = i18n::tf("package.title_what", &[what, &name]);
            kind = what;
            rows.extend(appimage_rows(&bytes));
        }
        _ => {
            title = name.clone();
            kind = i18n::t("package.what_package");
        }
    }
    drop((bytes, file));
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
        return vec![(i18n::t("package.status"), i18n::t("package.truncated_asar").to_string())];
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
        (i18n::t("package.format"), i18n::t("package.asar_format").to_string()),
        (i18n::t("package.json_header"), i18n::tf("package.bytes", &[&header_size.to_string()])),
        (i18n::t("package.files_recorded"), entries.to_string()),
        (i18n::t("package.top_level_entries"), names.join(", ")),
    ]
}

fn lz_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.starts_with(b"LZIP") && b.len() >= 6 {
        let dict = b[5];
        vec![
            (i18n::t("package.format"), "lzip".to_string()),
            (i18n::t("package.version"), b[4].to_string()),
            (i18n::t("package.dictionary"), i18n::tf("package.kib", &[&((1u32 << (dict & 0x1F)) / 1024).to_string()])),
        ]
    } else if b.starts_with(&[0x5D, 0x00, 0x00]) {
        vec![(i18n::t("package.format"), i18n::t("package.lzma_alone").to_string())]
    } else {
        vec![
            (i18n::t("package.format"), i18n::t("package.unknown_lz").to_string()),
            (i18n::t("package.first_bytes"), format!("{:02X?}", &b[..b.len().min(12)])),
        ]
    }
}

fn zip_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    match zip::ZipArchive::new(Cursor::new(b)) {
        Ok(mut z) => zip_summary(&mut z),
        Err(e) => vec![(i18n::t("package.container"), i18n::tf("package.zip_unreadable", &[&e.to_string()]))],
    }
}

fn zip_summary<R: std::io::Read + std::io::Seek>(z: &mut zip::ZipArchive<R>) -> Vec<(&'static str, String)> {
    let n = z.len();
    let mut names = Vec::new();
    for i in 0..n.min(12) {
        if let Ok(f) = z.by_index_raw(i) {
            names.push(f.name().map(|n| n.into_owned()).unwrap_or_default());
        }
    }
    vec![(i18n::t("package.container"), "ZIP".to_string()), (i18n::t("package.entries"), n.to_string()), (i18n::t("package.first_entries"), names.join(", "))]
}

fn apk_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    let mut z = match zip::ZipArchive::new(Cursor::new(b)) {
        Ok(z) => z,
        Err(e) => return vec![(i18n::t("package.container"), i18n::tf("package.zip_unreadable", &[&e.to_string()]))],
    };
    let mut rows = zip_summary(&mut z);
    let (mut manifest, mut dex, mut res, mut assets) = (false, 0usize, 0usize, 0usize);
    let mut abis: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for i in 0..z.len() {
        let Ok(f) = z.by_index_raw(i) else { continue };
        let Ok(name) = f.name() else { continue };
        if name.ends_with('/') {
            continue;
        }
        if name == "AndroidManifest.xml" {
            manifest = true;
        } else if let Some(rest) = name.strip_prefix("classes").and_then(|s| s.strip_suffix(".dex")) {
            if rest.bytes().all(|c| c.is_ascii_digit()) {
                dex += 1;
            }
        } else if let Some(rest) = name.strip_prefix("lib/") {
            if let Some((abi, file)) = rest.split_once('/') {
                if file.ends_with(".so") {
                    *abis.entry(abi.to_string()).or_default() += 1;
                }
            }
        } else if name.starts_with("res/") {
            res += 1;
        } else if name.starts_with("assets/") {
            assets += 1;
        }
    }
    rows.push((i18n::t("package.manifest"), if manifest { i18n::t("package.manifest_present") } else { i18n::t("package.manifest_missing") }.to_string()));
    rows.push((i18n::t("package.dex_files"), dex.to_string()));
    let libs =
        if abis.is_empty() { i18n::t("package.none").to_string() } else { abis.iter().map(|(abi, n)| format!("{abi}: {n}")).collect::<Vec<_>>().join(", ") };
    rows.push((i18n::t("package.native_libs"), libs));
    rows.push((i18n::t("package.resources"), res.to_string()));
    rows.push((i18n::t("package.assets"), assets.to_string()));
    rows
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
            vec![(i18n::t("package.container"), i18n::t("package.what_ole").to_string()), (i18n::t("package.streams_storages"), names.join(", "))]
        }
        Err(e) => vec![(i18n::t("package.container"), i18n::tf("package.ole_unreadable", &[&e.to_string()]))],
    }
}

fn dmg_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.len() >= 512 && &b[b.len() - 512..b.len() - 508] == b"koly" {
        let ver = u32::from_be_bytes([b[b.len() - 508], b[b.len() - 507], b[b.len() - 506], b[b.len() - 505]]);
        vec![(i18n::t("package.format"), i18n::t("package.udif_format").to_string()), (i18n::t("package.trailer_version"), ver.to_string())]
    } else if b.starts_with(b"PK\x03\x04") {
        zip_rows(b)
    } else {
        vec![(i18n::t("package.format"), i18n::t("package.unrecognised_disk").to_string())]
    }
}

fn deb_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if !b.starts_with(b"!<arch>\n") {
        return vec![(i18n::t("package.format"), i18n::t("package.not_ar").to_string())];
    }
    let mut members = Vec::new();
    let mut i = 8usize;
    while i + 60 <= b.len() && members.len() < 12 {
        let name = String::from_utf8_lossy(&b[i..i + 16]).trim().trim_end_matches('/').to_string();
        let size = String::from_utf8_lossy(&b[i + 48..i + 58]).trim().parse::<usize>().unwrap_or(0);
        if !name.is_empty() {
            members.push(i18n::tf("package.member", &[&name, &size.to_string()]));
        }
        i += 60 + size + (size & 1);
    }
    vec![(i18n::t("package.format"), i18n::t("package.deb_format").to_string()), (i18n::t("package.members"), members.join(", "))]
}

fn rpm_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.starts_with(&[0xED, 0xAB, 0xEE, 0xDB]) {
        let major = b.get(4).copied().unwrap_or(0);
        let minor = b.get(5).copied().unwrap_or(0);
        let arch = u16::from_be_bytes([*b.get(10).unwrap_or(&0), *b.get(11).unwrap_or(&0)]);
        vec![
            (i18n::t("package.format"), i18n::t("package.what_rpm").to_string()),
            (i18n::t("package.rpm_version"), format!("{major}.{minor}")),
            (i18n::t("package.package_type"), if b.get(6) == Some(&1) { i18n::t("package.binary") } else { i18n::t("package.source") }.to_string()),
            (i18n::t("package.arch_number"), arch.to_string()),
        ]
    } else {
        vec![(i18n::t("package.format"), i18n::t("package.not_rpm").to_string())]
    }
}

fn appimage_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    let magic = b.get(8..11);
    vec![
        (
            i18n::t("package.format"),
            if b.starts_with(b"\x7fELF") { i18n::t("package.appimage_format") } else { i18n::t("package.unrecognised_appimage") }.to_string(),
        ),
        (
            i18n::t("package.appimage_marker"),
            match magic {
                Some(m) => format!("{:02X?}", m),
                None => i18n::t("package.missing").to_string(),
            },
        ),
    ]
}
