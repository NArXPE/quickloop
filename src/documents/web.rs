//! Web pages and web-like files rendered natively: HTML, MHTML archives, CHM help files
//! (uncompressed text when present) and `.url` Internet shortcuts. The HTML goes through the
//! same small, script-free renderer as email bodies ([`super::mail::html`]): paragraphs,
//! headings, lists, tables, links and inline pictures from the file itself; no CSS layout, no
//! scripts, no network access. WebView2 was rejected for this fork: an isolated WebView2
//! process does not fit the zero-capability AppContainer the previews run in, adds 100+ MB and
//! a large remote-code surface (see `docs/dev/adr-001-web-engine.md`).

use std::{io::Read, path::Path};

use super::flow::{FlowDocument, Flowed, PictureSource};
use super::{Document, Format, OpenContext};
use crate::i18n;

pub const EXTENSIONS: &[&str] = &["html", "htm", "mhtml", "mht", "chm", "url"];

pub const FORMAT: Format = Format { name: "web", extensions: EXTENSIONS, folders: false, open };

/// Larger files show only their first [`MAX_BYTES`] bytes, with a note.
pub const MAX_BYTES: u64 = 16 << 20;

/// Translation key shown at the start of a web file cut off at [`MAX_BYTES`].
const TRUNCATED_NOTE: &str = "web.truncated";

struct DataPictures(Vec<Vec<u8>>);

impl PictureSource for DataPictures {
    fn load(&mut self, key: &str) -> Option<Vec<u8>> {
        let i: usize = key.strip_prefix("data:")?.parse().ok()?;
        self.0.get(i).cloned()
    }
}

fn open(path: &Path, ctx: &OpenContext) -> Result<Box<dyn Document>, String> {
    let meta = crate::documents::file_access::metadata(path).map_err(|e| i18n::tf("file.read_failed", &[&e.to_string()]))?;
    let truncated = meta.len() > MAX_BYTES;
    let file = crate::documents::file_access::open(path).map_err(|e| i18n::tf("file.read_failed", &[&e.to_string()]))?;
    let mut bytes = Vec::with_capacity(meta.len().min(MAX_BYTES) as usize);
    file.take(MAX_BYTES).read_to_end(&mut bytes).map_err(|e| i18n::tf("file.read_failed", &[&e.to_string()]))?;
    let ext = super::extension(path);
    let mut html = match ext.as_str() {
        "mhtml" | "mht" => mhtml_html(&bytes).unwrap_or_else(|| format!("<p>{}</p>", escape(&String::from_utf8_lossy(&bytes)))),
        "chm" => chm_html(&bytes, path, meta.len()),
        "url" => url_html(&bytes, path),
        _ => decode_text(&bytes),
    };
    if truncated {
        html.insert_str(0, &format!("<p>{}</p>", i18n::t(TRUNCATED_NOTE)));
    }
    let parsed = super::mail::html::blocks(&html, &mut |_| None);
    let flowed = Flowed { blocks: parsed.blocks, capped: false, offer: None, headings: Vec::new() };
    Ok(FlowDocument::boxed("web", flowed, DataPictures(parsed.data_pictures), ctx.host))
}

fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    String::from_utf8_lossy(bytes).into_owned()
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// An Internet shortcut (`.url`): its `URL=` line, shown as a page with the link.
fn url_html(bytes: &[u8], path: &Path) -> String {
    let text = decode_text(bytes);
    let url = text.lines().find_map(|l| l.trim().strip_prefix("URL=").or_else(|| l.trim().strip_prefix("url="))).unwrap_or("").trim().to_string();
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if url.is_empty() {
        i18n::tf("web.url_no_url", &[&escape(&name)])
    } else {
        format!("<h1>{}</h1><p><a href=\"{}\">{}</a></p>", escape(&name), escape(&url), escape(&url))
    }
}

/// A CHM help file: shows its name and any uncompressed HTML found in it. CHM pages are
/// usually LZX-compressed; decoding those needs a full ITSF/LZX reader, which this fork does
/// not ship, so the header card and any readable HTML are shown instead.
fn chm_html(bytes: &[u8], path: &Path, size: u64) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = i18n::tf("web.chm", &[&escape(&name), &(size / 1024).to_string()]);
    if let Some(html) = find_html(bytes) {
        out.push_str(&html);
    }
    out
}

/// HTML inside a binary container: an ASCII `<html`/`<!doctype html` run, or its UTF-16LE form.
fn find_html(bytes: &[u8]) -> Option<String> {
    let lower: Vec<u8> = bytes.iter().map(|b| b.to_ascii_lowercase()).collect();
    for start_pat in [&b"<html"[..], &b"<!doctype html"[..]] {
        if let Some(at) = memchr::memmem::find(&lower, start_pat) {
            let end = memchr::memmem::find(&lower[at..], b"</html>").map_or((at + 512 * 1024).min(bytes.len()), |e| at + e + 7);
            return Some(String::from_utf8_lossy(&bytes[at..end]).into_owned());
        }
    }
    // UTF-16LE: '<' 0 'h' 0 't' 0 'm' 0 'l' 0
    let pat: Vec<u8> = "<html".bytes().flat_map(|b| [b, 0]).collect();
    if let Some(at) = memchr::memmem::find(bytes, &pat) {
        let units: Vec<u16> = bytes[at..(at + 512 * 1024).min(bytes.len())].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&units));
    }
    None
}

/// The first HTML part of an MHTML (MIME multipart) file.
fn mhtml_html(bytes: &[u8]) -> Option<String> {
    let text = decode_text(bytes);
    let boundary = text.lines().find_map(|line| {
        let l = line.trim();
        let lower = l.to_ascii_lowercase();
        if !lower.starts_with("content-type:") {
            return None;
        }
        let i = lower.find("boundary=")?;
        let rest = l[i + 9..].trim().trim_matches('"');
        Some(rest.split(';').next().unwrap_or(rest).trim().trim_matches('"').to_string()).filter(|b| !b.is_empty())
    });
    let Some(boundary) = boundary else {
        return text.to_ascii_lowercase().contains("<html").then_some(text);
    };
    let marker = format!("--{boundary}");
    for part in text.split(&marker).skip(1) {
        if part.starts_with("--") {
            break;
        }
        let part = part.trim_start_matches(['\r', '\n']);
        let Some((head, body)) = part.split_once("\r\n\r\n").or_else(|| part.split_once("\n\n")) else {
            continue;
        };
        let head_l = head.to_ascii_lowercase();
        if !head_l.contains("text/html") {
            continue;
        }
        return Some(if head_l.contains("base64") {
            String::from_utf8_lossy(&base64_decode(body)).into_owned()
        } else if head_l.contains("quoted-printable") {
            quoted_printable(body)
        } else {
            body.to_string()
        });
    }
    None
}

fn base64_decode(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0u32;
    for b in s.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

fn quoted_printable(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            if bytes.get(i + 1) == Some(&b'\r') && bytes.get(i + 2) == Some(&b'\n') {
                i += 3;
                continue;
            }
            if bytes.get(i + 1) == Some(&b'\n') {
                i += 2;
                continue;
            }
            if let (Some(a), Some(b)) = (bytes.get(i + 1), bytes.get(i + 2)) {
                let hex = |c: u8| (c as char).to_digit(16);
                if let (Some(h), Some(l)) = (hex(*a), hex(*b)) {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Unpacks a gzip-compressed drawing (`.svgz`) into its SVG bytes.
pub(crate) fn gunzip(bytes: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes).take(limit as u64).read_to_end(&mut out).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chm_card_reports_the_real_file_size() {
        let html = chm_html(b"ITSF", Path::new("guide.chm"), 40 << 20);
        assert!(html.contains("(40960 KB)"), "{html}");
    }
}
