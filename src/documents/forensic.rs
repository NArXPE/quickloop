//! Forensics and binary formats: ELF, Mach-O, Windows Prefetch, crash dumps, shell links
//! (.lnk), .NET metadata (winmd), managed resources, and a generic hex viewer for raw
//! binaries. Parsing is header-level, read-only and self-contained; nothing is executed.

use std::path::Path;

use super::cards::{Cards, Source};
use super::{theme, Document, Family, Format, Frame, Measure, OpenContext, Rect, TextStyle, Viewport};

pub const EXTENSIONS: &[&str] = &["elf", "so", "ko", "macho", "dylib", "pf", "dmp", "lnk", "winmd", "resources", "hex", "clsid"];

pub const FORMAT: Format = Format { name: "forensic", extensions: EXTENSIONS, folders: false, open };

fn open(path: &Path, ctx: &OpenContext) -> Result<Box<dyn Document>, String> {
    let ext = super::extension(path);
    let bytes = crate::documents::file_access::read(path).map_err(|e| format!("This file can't be read: {e}"))?;
    if ext == "hex" && !starts(&bytes, b"\x7fELF") {
        return Ok(Box::new(HexDocument::open(path, ctx)?));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let rows: Vec<(&str, String)>;
    let title;
    if starts(&bytes, b"\x7fELF") {
        title = format!("ELF program: {name}");
        rows = elf_rows(&bytes);
    } else if is_macho(&bytes) || ext == "macho" || ext == "dylib" {
        title = format!("Mach-O program: {name}");
        rows = macho_rows(&bytes);
    } else if ext == "pf" || (bytes.len() > 8 && &bytes[4..8] == b"SCCA") {
        title = format!("Prefetch file: {name}");
        rows = prefetch_rows(&bytes);
    } else if ext == "dmp" || starts(&bytes, b"MDMP") || starts(&bytes, b"PAGEDU") {
        title = format!("Crash dump: {name}");
        rows = dump_rows(&bytes);
    } else if ext == "lnk" {
        title = format!("Windows shortcut: {name}");
        rows = lnk_rows(&bytes);
    } else if ext == "winmd" || ext == "resources" || ext == "clsid" {
        title = name.clone();
        rows = resource_rows(&bytes, &ext);
    } else {
        title = format!("Binary file: {name}");
        rows = vec![("Size", bytes.len().to_string()), ("First bytes", head_hex(&bytes, 32))];
    }
    let src = Source::open(path, "file", ctx)?;
    let mut c = Cards::for_all(&theme::palette(), ctx.show_all);
    c.start(Some("Binary information"), &title);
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
        return vec![("Status", "Truncated ELF header".to_string())];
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
        1 => "Relocatable object",
        2 => "Executable",
        3 => "Shared object / PIE",
        4 => "Core dump",
        _ => "Other",
    };
    let machine = match rd16(b, 18, le) {
        3 => "x86",
        40 => "ARM",
        62 => "x86-64",
        183 => "AArch64",
        243 => "RISC-V",
        _ => "Other",
    };
    let mut rows = vec![
        ("Class", if class == 2 { "64-bit".to_string() } else { "32-bit".to_string() }),
        ("Byte order", if le { "Little endian" } else { "Big endian" }.to_string()),
        ("Type", typ.to_string()),
        ("Machine", machine.to_string()),
        ("Entry point", format!("0x{entry:X}")),
        ("Program headers", format!("{phnum} x {phentsize} bytes at 0x{phoff:X}")),
        ("Sections", format!("{shnum} x {shentsize} bytes at 0x{shoff:X}")),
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
        rows.push(("Section table", names.join(", ")));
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
        return vec![("Status", "Not a Mach-O header (or truncated)".to_string()), ("First bytes", head_hex(b, 16))];
    }
    let magic = rd32(b, 0, true);
    let le = matches!(b[..4], [0xCE, 0xFA, 0xED, 0xFE] | [0xCF, 0xFA, 0xED, 0xFE]);
    let (magic, b64) = match magic {
        0xFEEDFACE => ("32-bit little endian", false),
        0xCEFAEDFE => ("32-bit big endian", false),
        0xFEEDFACF => ("64-bit little endian", true),
        0xCFFAEDFE => ("64-bit big endian", true),
        _ => ("Universal (fat) binary", false),
    };
    let _ = le;
    if magic.starts_with("Universal") {
        let n = rd32(b, 4, false) as usize;
        return vec![("Magic", magic.to_string()), ("Architectures", n.to_string()), ("First bytes", head_hex(b, 24))];
    }
    let cpu = rd32(b, 4, le);
    let cpu_name = match cpu {
        0x01000007 => "x86-64",
        7 => "x86",
        0x0100000C => "ARM64",
        12 => "ARM",
        _ => "Other",
    };
    let filetype = match rd32(b, 12, le) {
        1 => "Object file",
        2 => "Executable",
        6 => "Dynamic library",
        8 => "Bundle",
        10 => "Debug companion",
        _ => "Other",
    };
    vec![
        ("Magic", magic.to_string()),
        ("CPU", cpu_name.to_string()),
        ("File type", filetype.to_string()),
        ("Commands", rd32(b, 16, le).to_string()),
        ("Command bytes", rd32(b, 20, le).to_string()),
        ("64-bit", b64.to_string()),
    ]
}

fn prefetch_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.len() < 16 {
        return vec![("Status", "Truncated Prefetch header".to_string())];
    }
    let compressed = &b[..4] == b"MAM\x04" || &b[..4] == b"MAM\x84";
    let version = rd32(b, 0, true);
    let magic = String::from_utf8_lossy(&b[4..8]).into_owned();
    let exe_raw = b.get(16..76).unwrap_or(&[]);
    let units: Vec<u16> = exe_raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    let exe = String::from_utf16_lossy(&units[..len]);
    let mut rows = vec![
        ("Signature", if compressed { "MAM (compressed)".to_string() } else { format!("{magic} (uncompressed)") }),
        ("Format version", version.to_string()),
        ("Executable", exe),
        ("File size", format!("{} bytes", rd32(b, 12, true))),
        ("Prefetch hash", format!("0x{:08X}", rd32(b, 76, true))),
    ];
    if b.len() >= 128 {
        rows.push(("Last run (FILETIME)", format!("0x{:016X}", rd64(b, 128, true))));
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
            ("Kind", "User-mode minidump (MDMP)".to_string()),
            ("Version", format!("0x{:08X}", rd32(b, 4, true))),
            ("Streams", streams.to_string()),
            ("Stream directory RVA", format!("0x{dir_rva:X}")),
            ("Checksum", format!("0x{checksum:08X}")),
            ("Timestamp", format!("0x{ts:08X}")),
            ("Flags", format!("0x{flags:X}")),
            ("Size", format!("{} bytes", b.len())),
        ];
    }
    if starts(b, b"PAGEDU64") || starts(b, b"PAGEDUMP") {
        return vec![
            ("Kind", "Kernel crash dump".to_string()),
            ("Signature", String::from_utf8_lossy(&b[..8]).trim_end_matches('\0').to_string()),
            ("Size", format!("{} bytes", b.len())),
        ];
    }
    vec![("Kind", "Unrecognised dump".to_string()), ("First bytes", head_hex(b, 16))]
}

fn lnk_rows(b: &[u8]) -> Vec<(&'static str, String)> {
    if b.len() < 0x4C {
        return vec![("Status", "Truncated shortcut header".to_string())];
    }
    let size = rd32(b, 0, true);
    if size != 0x4C {
        return vec![("Status", format!("Not a shell link (header size 0x{size:X})"))];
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
        ("Flags", if f.is_empty() { "none".to_string() } else { f.join(", ") }),
        ("Target size", format!("{} bytes", rd32(b, 52, true))),
        (
            "Window state",
            match rd32(b, 60, true) {
                1 => "Normal".to_string(),
                3 => "Maximized".to_string(),
                7 => "Minimized".to_string(),
                n => n.to_string(),
            },
        ),
        ("Created (FILETIME)", format!("0x{:016X}", rd64(b, 28, true))),
        ("Modified (FILETIME)", format!("0x{:016X}", rd64(b, 36, true))),
    ];
    for (i, p) in strings.iter().take(5).enumerate() {
        rows.push((if i == 0 { "Target path" } else { "Path or argument" }, p.clone()));
    }
    if strings.is_empty() {
        rows.push(("Target path", "Not stored as plain text".to_string()));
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
    let mut rows = vec![("Size", format!("{} bytes", b.len()))];
    if ext == "winmd" && starts(b, b"MZ") {
        let pe = rd32(b, 0x3C, true) as usize;
        if b.get(pe..pe + 4) == Some(b"PE\0\0") {
            let machine = rd16(b, pe + 4, true);
            let sections = rd16(b, pe + 6, true);
            rows.push(("PE signature", "PE".to_string()));
            rows.push((
                "Machine",
                match machine {
                    0x14C => "x86".to_string(),
                    0x8664 => "x86-64".to_string(),
                    0xAA64 => "ARM64".to_string(),
                    m => format!("0x{m:04X}"),
                },
            ));
            rows.push(("Sections", sections.to_string()));
        }
        rows.push(("Kind", "Windows Runtime metadata (.winmd)".to_string()));
    } else if ext == "resources" {
        let magic = rd32(b, 0, true);
        rows.push(("Magic", if magic == 0xBEEF_CACE { "Managed resources (BEEFCACE)".to_string() } else { format!("0x{magic:08X}") }));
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
        rows.push(("Readable fragments", ascii.into_iter().take(8).collect::<Vec<_>>().join(", ")));
    } else {
        rows.push(("First line", String::from_utf8_lossy(&b[..b.len().min(120)]).lines().next().unwrap_or("").to_string()));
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
        let file = crate::documents::file_access::open(path).map_err(|e| format!("This file can't be read: {e}"))?;
        let len = file.metadata().map_err(|e| e.to_string())?.len() as usize;
        let bytes = if len == 0 { super::FileBytes::Owned(Box::new([])) } else { crate::documents::map_file(file.file(), ctx).map_err(|e| e.to_string())? };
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
