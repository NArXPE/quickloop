//! Certificate files: .cer, .crt, .der and .pem (one certificate or a chain), .p7b/.p7c
//! bundles, .p7s signatures, .pfx/.p12 key stores and .csr requests. Each certificate gets a
//! card: who it is for and who issued it, when it is valid, its key, what it may be used for,
//! its other names and its thumbprints.
//!
//! Everything is read here from the file's bytes. Nothing is imported into a Windows
//! certificate store, nothing is checked against the network, and private keys are never
//! shown: a key store that needs its password says so, and quickloop never asks for it.

pub mod der;
pub mod hash;
pub mod x509;

use std::path::Path;

use crate::i18n;

use self::{
    der::{children, read, Tlv},
    x509::{short_name, Cert},
};
use super::{
    cards::{Cards, Source},
    file_card::civil,
    locale::CivilTime,
    platform::Platform,
    theme::{self, Palette},
    Document, Format, OpenContext,
};

pub const EXTENSIONS: &[&str] = &["cer", "crt", "der", "pem", "p7b", "p7c", "p7s", "pfx", "p12", "csr"];

pub const FORMAT: Format = Format { name: "certificate", extensions: EXTENSIONS, folders: false, open };

fn open(path: &Path, ctx: &OpenContext) -> Result<Box<dyn Document>, String> {
    let src = Source::open(path, "cards.what_certificate", ctx)?;
    let cards = parse(src.bytes(), &theme::palette(), ctx.host.platform)?;
    Ok(cards.plain_document("certificate", src, parse, ctx.host))
}

fn damaged() -> &'static str {
    i18n::t("cert.damaged")
}

const DATA: &str = "1.2.840.113549.1.7.1";
const ENCRYPTED_DATA: &str = "1.2.840.113549.1.7.6";
const CERT_BAG: &str = "1.2.840.113549.1.12.10.1.3";
const KEY_BAG: &str = "1.2.840.113549.1.12.10.1.1";
const SHROUDED_KEY_BAG: &str = "1.2.840.113549.1.12.10.1.2";

fn now() -> CivilTime {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    civil(secs)
}

/// Builds the cards for a certificate file.
pub fn parse(src: &[u8], pal: &Palette, platform: &Platform) -> Result<Cards, String> {
    parse_at(src, pal, &now(), platform)
}

/// [`parse`], with `now` deciding which certificates have expired.
pub fn parse_at(src: &[u8], pal: &Palette, now: &CivilTime, platform: &Platform) -> Result<Cards, String> {
    let mut c = Cards::new(pal);
    let mut shown = 0usize;
    if memchr::memmem::find(&src[..src.len().min(64 * 1024)], b"-----BEGIN ").is_some() {
        for (label, der_bytes) in der::pem_blocks(src) {
            if shown >= x509::MAX_CERTS {
                c.footer(&i18n::tf("cert.only_first", &[&x509::MAX_CERTS.to_string()]));
                break;
            }
            match label.as_str() {
                "CERTIFICATE" | "X509 CERTIFICATE" | "TRUSTED CERTIFICATE" => shown += der_item(&mut c, &der_bytes, now, platform),
                "PKCS7" | "CMS" => shown += der_item(&mut c, &der_bytes, now, platform),
                "CERTIFICATE REQUEST" | "NEW CERTIFICATE REQUEST" => shown += der_item(&mut c, &der_bytes, now, platform),
                l if l.ends_with("PRIVATE KEY") => {
                    c.start(Some(i18n::t("cert.private_key")), i18n::t("cert.private_key_hidden"));
                    c.row(i18n::t("cert.kind"), l);
                    shown += 1;
                }
                "PUBLIC KEY" => {
                    if let Some((t, _)) = read(&der_bytes) {
                        c.start(Some(i18n::t("cert.public_key")), &x509::key_text(&t));
                        shown += 1;
                    }
                }
                other => {
                    c.start(Some(i18n::t("cert.other_pem")), other);
                    shown += 1;
                }
            }
        }
    } else {
        shown += der_item(&mut c, src, now, platform);
    }
    if shown == 0 {
        return Err(damaged().to_string());
    }
    Ok(c)
}

/// Cards for one DER object: a certificate, a PKCS#7 bundle or signature, a PKCS#12 store or a
/// certificate request. Returns how many cards it added.
fn der_item(c: &mut Cards, b: &[u8], now: &CivilTime, platform: &Platform) -> usize {
    let Some((t, _)) = read(b) else { return 0 };
    if t.tag != der::SEQUENCE {
        return 0;
    }
    if let Some(cert) = x509::parse(&t) {
        cert_card(c, &cert, None, now);
        return 1;
    }
    if t.at(0).and_then(|o| o.oid()).as_deref() == Some(x509::SIGNED_DATA) {
        return signed(c, &t, now);
    }
    if t.at(0).and_then(|v| v.uint()) == Some(3) && t.at(1).and_then(|ci| ci.at(0)).and_then(|o| o.oid()).as_deref() == Some(DATA) {
        return pfx(c, &t, now, platform);
    }
    if let Some(n) = request(c, &t) {
        return n;
    }
    0
}

fn cert_card(c: &mut Cards, cert: &Cert, position: Option<(usize, usize)>, now: &CivilTime) {
    let kicker = match position {
        Some((i, n)) if n > 1 => i18n::tf("cert.kind_position", &[cert.kind(), &(i + 1).to_string(), &n.to_string()]),
        _ => cert.kind().to_string(),
    };
    c.start(Some(&kicker), &short_name(&cert.subject));
    cert.rows(c, now);
}

/// A .p7b bundle or a .p7s signature: who signed (if anyone), then each certificate.
fn signed(c: &mut Cards, t: &Tlv, now: &CivilTime) -> usize {
    let Some(sd) = x509::signed_data(t) else { return 0 };
    let certs: Vec<Cert> = sd.certs.iter().filter_map(x509::parse).collect();
    let mut n = 0;
    if sd.signer.is_some() {
        let who = sd.signer_cert().map(|s| short_name(&s.subject)).unwrap_or_else(|| i18n::t("cert.unknown_signer").to_string());
        c.start(Some(i18n::t("cert.signature")), &i18n::tf("cert.signed_by", &[&who]));
        c.row(i18n::t("cert.certificates"), &certs.len().to_string());
        n += 1;
    }
    for (i, cert) in certs.iter().enumerate() {
        cert_card(c, cert, Some((i, certs.len())), now);
        n += 1;
    }
    if n == 0 {
        c.start(Some(i18n::t("cert.bundle")), i18n::t("cert.no_certs_inside"));
        n = 1;
    }
    n
}

/// A PKCS#12 key store: what can be read without its password, and what can't.
fn pfx(c: &mut Cards, t: &Tlv, now: &CivilTime, platform: &Platform) -> usize {
    let auth = t.at(1).and_then(|ci| ci.tagged(0)).and_then(|w| w.inner()).filter(|o| o.tag == der::OCTET_STRING).and_then(|o| read(o.body)).map(|x| x.0);
    let Some(auth) = auth else {
        c.start(Some(i18n::t("cert.pfx")), i18n::t("cert.pfx_unreadable"));
        return 1;
    };
    let (mut locked, mut keys, mut names) = (0usize, 0usize, Vec::new());
    let mut certs = Vec::new();
    for ci in children(auth.body).take(64) {
        match ci.at(0).and_then(|o| o.oid()).as_deref() {
            Some(ENCRYPTED_DATA) => locked += 1,
            Some(DATA) => {
                let Some(contents) = ci.tagged(0).and_then(|w| w.inner()).and_then(|o| read(o.body)).map(|x| x.0) else { continue };
                for bag in children(contents.body).take(x509::MAX_CERTS) {
                    let value = bag.tagged(0).and_then(|w| w.inner());
                    if let Some(friendly) = bag_name(&bag).filter(|n| !names.contains(n)) {
                        names.push(friendly);
                    }
                    match bag.at(0).and_then(|o| o.oid()).as_deref() {
                        Some(CERT_BAG) => {
                            let der_cert = value.and_then(|v| v.tagged(0)).and_then(|w| w.inner()).filter(|o| o.tag == der::OCTET_STRING);
                            if let Some(cert) = der_cert.and_then(|o| read(o.body)).and_then(|(x, _)| x509::parse(&x)) {
                                certs.push(cert);
                            }
                        }
                        Some(KEY_BAG | SHROUDED_KEY_BAG) => keys += 1,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    // Many stores are "protected" by an empty password: Windows opens those, certificates only.
    let mut open_blank = false;
    if locked > 0 {
        if let Some(ders) = blank_password_certificates(t.raw, platform) {
            certs = ders.iter().filter_map(|d| read(d)).filter_map(|(x, _)| x509::parse(&x)).take(x509::MAX_CERTS).collect();
            (locked, open_blank) = (0, true);
        }
    }
    let title = match (locked > 0, open_blank) {
        (true, _) => i18n::t("cert.password_protected"),
        (false, true) => i18n::t("cert.empty_password"),
        _ => i18n::t("cert.key_store"),
    };
    c.start(Some(i18n::t("cert.personal_exchange")), title);
    c.row(
        i18n::t("cert.certificates"),
        &match (certs.len(), locked) {
            (0, 0) => i18n::t("cert.none").to_string(),
            (n, 0) => n.to_string(),
            (0, _) => i18n::t("cert.locked_pw").to_string(),
            (n, _) => i18n::tf("cert.readable_more", &[&n.to_string()]),
        },
    );
    c.row(
        i18n::t("cert.private_keys"),
        &match keys {
            0 if locked > 0 => i18n::t("cert.locked_private").to_string(),
            0 => i18n::t("cert.none").to_string(),
            n => i18n::tf("cert.never_shown", &[&n.to_string()]),
        },
    );
    c.row(i18n::t("cert.names"), &names.join("\n"));
    if let Some(mac) = t.at(2) {
        let alg = mac.at(0).and_then(|d| d.at(0)).and_then(|a| a.at(0)).and_then(|o| o.oid()).unwrap_or_default();
        let alg = match alg.as_str() {
            "1.3.14.3.2.26" => "SHA-1",
            "2.16.840.1.101.3.4.2.1" => "SHA-256",
            "2.16.840.1.101.3.4.2.2" => "SHA-384",
            "2.16.840.1.101.3.4.2.3" => "SHA-512",
            o => o,
        };
        let rounds = mac.at(2).and_then(|i| i.uint()).unwrap_or(1);
        c.row(i18n::t("cert.integrity_check"), &i18n::tf("cert.rounds", &[alg, &rounds.to_string()]));
    }
    let n = certs.len();
    for (i, cert) in certs.iter().enumerate() {
        cert_card(c, cert, Some((i, n)), now);
    }
    1 + n
}

/// The certificates Windows opens from a store with an empty password, remembered for the
/// last few stores asked about: a theme change parses the file again on the UI thread, and
/// the import (password stretching included) needn't run twice for the same bytes.
fn blank_password_certificates(pfx: &[u8], platform: &Platform) -> Option<Vec<Vec<u8>>> {
    use std::hash::{Hash, Hasher};
    type Remembered = Vec<((u64, usize), Option<Vec<Vec<u8>>>)>;
    static LAST: std::sync::Mutex<Remembered> = std::sync::Mutex::new(Vec::new());
    const KEEP: usize = 4;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    pfx.hash(&mut h);
    let key = (h.finish(), pfx.len());
    if let Some((_, ders)) = LAST.lock().ok().and_then(|last| last.iter().find(|(k, _)| *k == key).cloned()) {
        return ders;
    }
    let ders = (platform.pfx_certificates)(pfx);
    if let Ok(mut last) = LAST.lock() {
        if last.len() == KEEP {
            last.remove(0);
        }
        last.push((key, ders.clone()));
    }
    ders
}

/// A safe bag's friendly name attribute.
fn bag_name(bag: &Tlv) -> Option<String> {
    let attrs = children(bag.body).find(|x| x.tag == der::SET)?;
    children(attrs.body).find(|a| a.at(0).and_then(|o| o.oid()).as_deref() == Some("1.2.840.113549.1.9.20"))?.at(1)?.at(0)?.text()
}

/// A PKCS#10 certificate request: who it asks a certificate for, and the key.
fn request(c: &mut Cards, t: &Tlv) -> Option<usize> {
    let info = t.at(0).filter(|x| x.tag == der::SEQUENCE)?;
    if info.at(0)?.uint()? != 0 {
        return None;
    }
    let subject = x509::name(&info.at(1).filter(|x| x.tag == der::SEQUENCE)?);
    let spki = info.at(2).filter(|x| x.tag == der::SEQUENCE)?;
    c.start(Some(i18n::t("cert.request")), &short_name(&subject));
    c.row(i18n::t("cert.for"), &x509::name_text(&subject).replace(", ", "\n"));
    c.row(i18n::t("cert.key"), &x509::key_text(&spki));
    Some(1)
}
