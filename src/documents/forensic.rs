//! Forensics and binary formats: ELF, Mach-O, Windows Prefetch, crash dumps, shell links
//! (.lnk), .NET metadata (winmd), managed resources, and a generic hex viewer for raw
//! binaries. Parsing is header-level, read-only and self-contained; nothing is executed.

use std::path::Path;

use super::cards::{Cards, Source};
use super::{theme, Document, Family, Format, Frame, Measure, OpenContext, Rect, TextStyle, Viewport};
use crate::i18n;

pub const EXTENSIONS: &[&str] = &["elf", "so", "ko", "macho", "dylib", "pf", "dmp", "lnk", "winmd", "resources", "hex", "clsid"];

pub const FORMAT: Format = Format { name: "forensic", extensions: EXTENSIONS, folders: false, open };

fn open(path: &Path, ctx: &OpenContext) -> Result<Box<dyn Document>, String> {
    let ext = super::extension(path);
    let bytes = crate::documents::file_access::read(path).map_err(|e| i18n::tf("file.read_failed", &[&e.to_string()]))?;
    if ext == "hex" && !starts(&bytes, b"\x7fELF") {
        return Ok(Box::new(HexDocument::open(path, ctx)?));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let rows: Vec<(&str, String)>;
    let title;
    if starts(&bytes, b"\x7fELF") {
        title = i18n::tf("forensic.title_elf", &[&name]);
        rows = elf_rows(&bytes);
    } else if is_macho(&bytes) || ext == "macho" || ext == "dylib" {
        title = i18n::tf("forensic.title_macho", &[&name]);
        rows = macho_rows(&bytes);
    } else if ext == "pf" || (bytes.len() > 8 && &bytes[4..8] == b"SCCA") {
        title = i18n::tf("forensic.title_prefetch", &[&name]);
        rows = prefetch_rows(&bytes);
    } else if ext == "dmp" || starts(&bytes, b"MDMP") || starts(&bytes, b"PAGEDU") {
        title = i18n::tf("forensic.title_dump", &[&name]);
        rows = dump_rows(&bytes);
    } else if ext == "lnk" {
        title = i18n::tf("forensic.title_lnk", &[&name]);
        rows = lnk_rows(&bytes);
    } else if ext == "winmd" || ext == "resources" || ext == "clsid" {
        title = name.clone();
        rows = resource_rows(&bytes, &ext);
    } else {
        title = i18n::tf("forensic.title_binary", &[&name]);
        rows = vec![(i18n::t("forensic.size"), bytes.len().to_string()), (i18n::t("forensic.first_bytes"), head_hex(&bytes, 32))];
    }
    let src = Source::open(path, "cards.what_file", ctx)?;
    let mut c = Cards::for_all(&theme::palette(), ctx.show_all);
    c.start(Some(i18n::t("forensic.binary_info")), &title);
    for (label, value) in rows {
        c.row(label, &value);
    }
    Ok(c.document("forensic", src, ctx.host))
}

fn starts(b: &[u8], p: &[u8]) -> bool {
    b.starts_with(p)
}

fn head_hex(b: &[u8], n: usize) -> String {
    b.iter().take(n).map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(" ")
}

fn rd16(b: &[u8], at: usize, le: bool) -> u16 {
    let Some(s) = b.get(at..at + 2) else { return 0 };
    if le {
        u16::from_le_bytes([s[0], s[1]])
    } else {
        u16::from_be_bytes([s[0], s[1]])
    }
}
fn rd32(b: &[u8], at: usize, le: bool) -> u32 {
    let Some(s) = b.get(at..at + 4) else { return 0 };
    let a = [s[0], s[1], s[2], s[3]];
    if le {
        u32::from_le_bytes(a)
    } else {
        u32::from_be_bytes(a)
    }
}
fn rd64(b: &[u8], at: usize, le: bool) -> u64 {
    let Some(s) = b.get(at..at + 8) else { return 0 };
    let a = [s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]];
    if le {
        u64::from_le_bytes(a)
    } else {
        u64::from_be_bytes(a)
    }
}

fn elf_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.len() < 0x40 {
        return vec![(i18n::t("forensic.status"), i18n::t("forensic.elf_truncated").to_string())];
    }
    let class = b[4];
    let le = b[5] == 1;
    let (entry, phoff, shoff) =
        if class == 2 { (rd64(b, 24, le), rd64(b, 32, le), rd64(b, 40, le)) } else { (rd32(b, 24, le) as u64, rd32(b, 28, le) as u64, rd32(b, 32, le) as u64) };
    let (phentsize, phnum, shentsize, shnum) = if class == 2 {
        (rd16(b, 54, le), rd16(b, 56, le), rd16(b, 58, le), rd16(b, 60, le))
    } else {
        (rd16(b, 42, le), rd16(b, 44, le), rd16(b, 46, le), rd16(b, 48, le))
    };
    let typ = match rd16(b, 16, le) {
        1 => i18n::t("forensic.relocatable"),
        2 => i18n::t("forensic.executable"),
        3 => i18n::t("forensic.shared_object"),
        4 => i18n::t("forensic.core_dump"),
        _ => i18n::t("forensic.other"),
    };
    let machine = match rd16(b, 18, le) {
        3 => "x86",
        40 => "ARM",
        62 => "x86-64",
        183 => "AArch64",
        243 => "RISC-V",
        _ => i18n::t("forensic.other"),
    };
    let mut rows = vec![
        (i18n::t("forensic.class"), if class == 2 { i18n::t("forensic.bit_64") } else { i18n::t("forensic.bit_32") }.to_string()),
        (i18n::t("forensic.byte_order"), if le { i18n::t("forensic.little_endian") } else { i18n::t("forensic.big_endian") }.to_string()),
        (i18n::t("forensic.type"), typ.to_string()),
        (i18n::t("forensic.machine"), machine.to_string()),
        (i18n::t("forensic.entry_point"), format!("0x{entry:X}")),
        (i18n::t("forensic.program_headers"), i18n::tf("forensic.program_headers_value", &[&phnum.to_string(), &phentsize.to_string(), &format!("{phoff:X}")])),
        (i18n::t("forensic.sections"), i18n::tf("forensic.sections_value", &[&shnum.to_string(), &shentsize.to_string(), &format!("{shoff:X}")])),
    ];
    if shnum > 0 && shnum < 256 && (shoff as usize) < b.len() {
        let mut names = Vec::new();
        for i in 0..shnum.min(12) as usize {
            let ent = shoff as usize + i * shentsize as usize;
            let strtab = rd32(b, ent + if class == 2 { 24 } else { 16 }, le) as usize;
            if let Some(sh) = b.get(strtab..shoff as usize + shnum as usize * shentsize as usize) {
                // Section names come from the string table named by e_shstrndx; show offsets as fallback.
                let _ = sh;
            }
            names.push(format!("#{i}"));
        }
        rows.push((i18n::t("forensic.section_table"), names.join(", ")));
    }
    rows
}

fn is_macho(b: &[u8]) -> bool {
    matches!(
        b.get(..4),
        Some([0xFE, 0xED, 0xFA, 0xCE] | [0xCE, 0xFA, 0xED, 0xFE] | [0xFE, 0xED, 0xFA, 0xCF] | [0xCF, 0xFA, 0xED, 0xFE] | [0xCA, 0xFE, 0xBA, 0xBE])
    )
}

fn macho_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.len() < 32 || !is_macho(b) {
        return vec![(i18n::t("forensic.status"), i18n::t("forensic.macho_not_header").to_string()), (i18n::t("forensic.first_bytes"), head_hex(b, 16))];
    }
    let magic = rd32(b, 0, true);
    let le = matches!(b[..4], [0xCE, 0xFA, 0xED, 0xFE] | [0xCF, 0xFA, 0xED, 0xFE]);
    let (magic, b64, universal) = match magic {
        0xFEEDFACE => (i18n::t("forensic.macho_32_le"), false, false),
        0xCEFAEDFE => (i18n::t("forensic.macho_32_be"), false, false),
        0xFEEDFACF => (i18n::t("forensic.macho_64_le"), true, false),
        0xCFFAEDFE => (i18n::t("forensic.macho_64_be"), true, false),
        _ => (i18n::t("forensic.universal"), false, true),
    };
    let _ = le;
    if universal {
        let n = rd32(b, 4, false) as usize;
        return vec![
            (i18n::t("forensic.magic"), magic.to_string()),
            (i18n::t("forensic.architectures"), n.to_string()),
            (i18n::t("forensic.first_bytes"), head_hex(b, 24)),
        ];
    }
    let cpu = rd32(b, 4, le);
    let cpu_name = match cpu {
        0x01000007 => "x86-64",
        7 => "x86",
        0x0100000C => "ARM64",
        12 => "ARM",
        _ => i18n::t("forensic.other"),
    };
    let filetype = match rd32(b, 12, le) {
        1 => i18n::t("forensic.object_file"),
        2 => i18n::t("forensic.executable"),
        6 => i18n::t("forensic.dynamic_library"),
        8 => i18n::t("forensic.bundle"),
        10 => i18n::t("forensic.debug_companion"),
        _ => i18n::t("forensic.other"),
    };
    vec![
        (i18n::t("forensic.magic"), magic.to_string()),
        (i18n::t("forensic.cpu"), cpu_name.to_string()),
        (i18n::t("forensic.file_type"), filetype.to_string()),
        (i18n::t("forensic.commands"), rd32(b, 16, le).to_string()),
        (i18n::t("forensic.command_bytes"), rd32(b, 20, le).to_string()),
        (i18n::t("forensic.bit_64"), b64.to_string()),
    ]
}

fn prefetch_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.len() < 16 {
        return vec![(i18n::t("forensic.status"), i18n::t("forensic.prefetch_truncated").to_string())];
    }
    let compressed = &b[..4] == b"MAM\x04" || &b[..4] == b"MAM\x84";
    let version = rd32(b, 0, true);
    let magic = String::from_utf8_lossy(&b[4..8]).into_owned();
    let exe_raw = b.get(16..76).unwrap_or(&[]);
    let units: Vec<u16> = exe_raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    let exe = String::from_utf16_lossy(&units[..len]);
    let mut rows = vec![
        (i18n::t("forensic.signature"), if compressed { i18n::t("forensic.mam_compressed").to_string() } else { i18n::tf("forensic.uncompressed", &[&magic]) }),
        (i18n::t("forensic.format_version"), version.to_string()),
        (i18n::t("forensic.executable"), exe),
        (i18n::t("forensic.file_size"), i18n::tf("forensic.bytes", &[&rd32(b, 12, true).to_string()])),
        (i18n::t("forensic.prefetch_hash"), format!("0x{:08X}", rd32(b, 76, true))),
    ];
    if b.len() >= 128 {
        rows.push((i18n::t("forensic.last_run"), format!("0x{:016X}", rd64(b, 128, true))));
    }
    rows
}

fn dump_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if starts(b, b"MDMP") {
        let streams = rd32(b, 8, true);
        let dir_rva = rd32(b, 12, true);
        let checksum = rd32(b, 16, true);
        let ts = rd32(b, 20, true);
        let flags = rd64(b, 24, true);
        return vec![
            (i18n::t("forensic.kind"), i18n::t("forensic.minidump").to_string()),
            (i18n::t("forensic.version"), format!("0x{:08X}", rd32(b, 4, true))),
            (i18n::t("forensic.streams"), streams.to_string()),
            (i18n::t("forensic.stream_rva"), format!("0x{dir_rva:X}")),
            (i18n::t("forensic.checksum"), format!("0x{checksum:08X}")),
            (i18n::t("forensic.timestamp"), format!("0x{ts:08X}")),
            (i18n::t("forensic.flags"), format!("0x{flags:X}")),
            (i18n::t("forensic.size"), i18n::tf("forensic.bytes", &[&b.len().to_string()])),
        ];
    }
    if starts(b, b"PAGEDU64") || starts(b, b"PAGEDUMP") {
        return vec![
            (i18n::t("forensic.kind"), i18n::t("forensic.kernel_dump").to_string()),
            (i18n::t("forensic.signature"), String::from_utf8_lossy(&b[..8]).trim_end_matches('\0').to_string()),
            (i18n::t("forensic.size"), i18n::tf("forensic.bytes", &[&b.len().to_string()])),
        ];
    }
    vec![(i18n::t("forensic.kind"), i18n::t("forensic.unrecognised_dump").to_string()), (i18n::t("forensic.first_bytes"), head_hex(b, 16))]
}

fn lnk_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.len() < 0x4C {
        return vec![(i18n::t("forensic.status"), i18n::t("forensic.shortcut_truncated").to_string())];
    }
    let size = rd32(b, 0, true);
    if size != 0x4C {
        return vec![(i18n::t("forensic.status"), i18n::tf("forensic.not_shell_link", &[&format!("{size:X}")]))];
    }
    let flags = rd32(b, 20, true);
    let mut f = Vec::new();
    for (bit, name) in [
        (1, "HasLinkTargetIDList"),
        (2, "HasLinkInfo"),
        (4, "HasName"),
        (8, "HasRelativePath"),
        (16, "HasWorkingDir"),
        (32, "HasArguments"),
        (64, "HasIconLocation"),
        (128, "IsUnicode"),
        (256, "ForceNoLinkInfo"),
        (512, "HasExpString"),
        (1024, "RunInSeparateProcess"),
        (4096, "HasDarwinID"),
        (8192, "HasExpIcon"),
    ] {
        if flags & bit != 0 {
            f.push(name);
        }
    }
    let strings = find_paths(b);
    let mut rows = vec![
        (i18n::t("forensic.flags"), if f.is_empty() { i18n::t("forensic.none").to_string() } else { f.join(", ") }),
        (i18n::t("forensic.target_size"), i18n::tf("forensic.bytes", &[&rd32(b, 52, true).to_string()])),
        (
            i18n::t("forensic.window_state"),
            match rd32(b, 60, true) {
                1 => i18n::t("forensic.normal").to_string(),
                3 => i18n::t("forensic.maximized").to_string(),
                7 => i18n::t("forensic.minimized").to_string(),
                n => n.to_string(),
            },
        ),
        (i18n::t("forensic.created"), format!("0x{:016X}", rd64(b, 28, true))),
        (i18n::t("forensic.modified"), format!("0x{:016X}", rd64(b, 36, true))),
    ];
    for (i, p) in strings.iter().take(5).enumerate() {
        rows.push((if i == 0 { i18n::t("forensic.target_path") } else { i18n::t("forensic.path_or_argument") }, p.clone()));
    }
    if strings.is_empty() {
        rows.push((i18n::t("forensic.target_path"), i18n::t("forensic.not_plain_text").to_string()));
    }
    rows
}

/// Absolute-looking paths inside a binary: ASCII `X:\...` / `\\...` runs and their UTF-16LE form.
fn find_paths(b: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    for start in 0..b.len().saturating_sub(4) {
        let ascii = (b[start].is_ascii_alphabetic() && b[start + 1] == b':' && b[start + 2] == b'\\')
            || (b[start] == b'\\' && b[start + 1] == b'\\' && b[start + 2].is_ascii_alphanumeric());
        if ascii {
            let end = b[start..].iter().position(|&c| c == 0 || c < 0x20 || c == 0x7F).map_or(b.len(), |e| start + e);
            let s: String = String::from_utf8_lossy(&b[start..end]).into_owned();
            if s.len() >= 4 && !out.contains(&s) {
                out.push(s);
            }
        }
    }
    // UTF-16LE paths: letter, 0, ':', 0, '\', 0
    if b.len() > 16 {
        let mut i = 0;
        while i + 6 <= b.len() {
            if b[i].is_ascii_alphabetic() && b[i + 1] == 0 && b[i + 2] == b':' && b[i + 3] == 0 && b[i + 4] == b'\\' && b[i + 5] == 0 {
                let mut units = Vec::new();
                let mut j = i;
                while j + 1 < b.len() {
                    let u = u16::from_le_bytes([b[j], b[j + 1]]);
                    if u == 0 || u < 0x20 {
                        break;
                    }
                    units.push(u);
                    j += 2;
                }
                let s = String::from_utf16_lossy(&units);
                if s.len() >= 4 && !out.contains(&s) {
                    out.push(s);
                }
                i = j;
            } else {
                i += 2;
            }
        }
    }
    out
}

fn resource_rows(b: &[u8], ext: &str) -> Vec<(&'static str, String)> {
    let mut rows = vec![(i18n::t("forensic.size"), i18n::tf("forensic.bytes", &[&b.len().to_string()]))];
    if ext == "winmd" && starts(b, b"MZ") {
        let pe = rd32(b, 0x3C, true) as usize;
        if b.get(pe..pe + 4) == Some(b"PE\0\0") {
            let machine = rd16(b, pe + 4, true);
            let sections = rd16(b, pe + 6, true);
            rows.push((i18n::t("forensic.pe_signature"), "PE".to_string()));
            rows.push((
                i18n::t("forensic.machine"),
                match machine {
                    0x14C => "x86".to_string(),
                    0x8664 => "x86-64".to_string(),
                    0xAA64 => "ARM64".to_string(),
                    m => format!("0x{m:04X}"),
                },
            ));
            rows.push((i18n::t("forensic.sections"), sections.to_string()));
        }
        rows.push((i18n::t("forensic.kind"), i18n::t("forensic.winrt_metadata").to_string()));
    } else if ext == "resources" {
        let magic = rd32(b, 0, true);
        rows.push((i18n::t("forensic.magic"), if magic == 0xBEEF_CACE { i18n::t("forensic.managed_resources").to_string() } else { format!("0x{magic:08X}") }));
        let mut ascii = Vec::new();
        for w in b.windows(5) {
            if w.iter().all(|c| c.is_ascii_graphic() || *c == b' ')
                && !ascii.last().is_some_and(|s: &String| s.ends_with(&String::from_utf8_lossy(w).into_owned()))
            {
                let s = String::from_utf8_lossy(w).into_owned();
                if !ascii.contains(&s) {
                    ascii.push(s);
                }
            }
        }
        rows.push((i18n::t("forensic.readable_fragments"), ascii.into_iter().take(8).collect::<Vec<_>>().join(", ")));
    } else {
        let text = String::from_utf8_lossy(&b[..b.len().min(64 * 1024)]);
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).take(20).collect();
        rows.push((i18n::t("forensic.lines"), lines.join("; ")));
    }
    rows
}

// ---------------------------------------------------------------------------------------------
// Generic hex viewer.

struct HexDocument {
    bytes: super::FileBytes,
    len: usize,
}

impl HexDocument {
    fn open(path: &Path, ctx: &OpenContext) -> Result<Self, String> {
        let file = crate::documents::file_access::open(path).map_err(|e| i18n::tf("file.read_failed", &[&e.to_string()]))?;
        let len = file.metadata().map_err(|e| i18n::tf("file.read_failed", &[&e.to_string()]))?.len() as usize;
        let bytes = if len == 0 {
            super::FileBytes::Owned(Box::new([]))
        } else {
            crate::documents::map_file(file.file(), ctx).map_err(|e| i18n::tf("file.read_failed", &[&e.to_string()]))?
        };
        Ok(HexDocument { bytes, len })
    }
}

impl Document for HexDocument {
    fn kind(&self) -> &'static str {
        "hex"
    }

    fn view(&mut self, vp: &Viewport, m: &dyn Measure) -> Frame {
        let pal = theme::palette();
        let style = TextStyle { family: Family::Mono, ..TextStyle::sized(vp.px(12)).colored(pal.text) };
        let dim = TextStyle { color: pal.muted, ..style };
        let lh = m.line_height(&style).max(1);
        let margin = vp.px(8);
        let advance = m.text_width("0", &style).max(1);
        let rows = self.len.div_ceil(16).max(1);
        let height = (rows as i64 * lh as i64 + 2 * margin as i64).min(i32::MAX as i64) as i32;
        let steps = super::Steps { line_x: advance * 4, line_y: lh, page_y: (vp.height - lh).max(lh), wheel_y: 3 * lh };
        let mut f = Frame::new(pal.paper, super::Size { width: vp.width, height }, steps);
        let first = (vp.scroll_y - margin).max(0) as usize / lh as usize;
        let count = ((vp.height + margin) as usize / lh as usize).max(1);
        let b = &self.bytes[..self.len];
        for r in first..(first + count).min(rows) {
            let y = margin + (r * lh as usize) as i32 - vp.scroll_y;
            let start = r * 16;
            let chunk = &b[start..(start + 16).min(self.len)];
            let hex: Vec<String> = chunk.iter().map(|x| format!("{x:02X}")).collect();
            let ascii: String = chunk.iter().map(|&c| if (0x20..0x7F).contains(&c) { c as char } else { '.' }).collect();
            f.text(Rect::new(margin, y, 14 * advance, lh), format!("{start:08X}"), dim);
            f.text(Rect::new(margin + 10 * advance, y, 48 * advance, lh), hex.join(" "), style);
            f.text(Rect::new(margin + 58 * advance, y, 17 * advance, lh), ascii, style);
        }
        f
    }
}
