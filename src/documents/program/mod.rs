//! Programs, libraries and installers (.exe, .dll, .sys, .ocx, .cpl, .scr, .efi, .msi, .msp):
//! a card with what the file says it is (description, product, version, company, copyright),
//! what it runs on, when it was built, and who signed it.
//!
//! The file is only ever read as bytes. It is never run, never loaded as a library, never
//! installed. Whether Windows trusts its signature is asked of Windows
//! ([`platform::check_signature`](super::platform::Platform::check_signature)) on a background
//! thread, offline: the card shows "Checking" until the answer comes, and nothing is fetched
//! from the network (no revocation lists).
//!
//! The file's SHA-256 is worked out after the card has painted, on another background thread
//! ([`hash`]), with links to copy it and to look it up on VirusTotal in the browser.

pub mod hash;
pub mod msi;
pub mod pe;

use std::path::{Path, PathBuf};

use super::{
    cards::Cards,
    cert::x509::{self, Cert},
    file_card::{civil, date_text_civil},
    flow::{FlowDocument, Flowed, PictureSource},
    later::{Answer, Later},
    theme::{self, Palette},
    Document, Format, Frame, Host, Item, Measure, OpenContext, Rect, Viewport,
};
use crate::i18n;
use hash::{Check, Hash, Wait};

pub const EXTENSIONS: &[&str] = &["exe", "dll", "sys", "ocx", "cpl", "scr", "efi", "msi", "msp"];

/// Bigger files are not checked: Windows hashes the whole file, which would keep a core busy
/// for seconds on a shared host.
pub const MAX_CHECK: u64 = 256 * 1024 * 1024;

pub const FORMAT: Format = Format { name: "program", extensions: EXTENSIONS, folders: false, open };

/// What Windows says about a file's signature (the platform's signature check answers it).
pub use super::platform::Trust;

impl Trust {
    pub fn text(&self) -> String {
        match self {
            Trust::Valid => i18n::t("program.trust_valid").to_string(),
            Trust::Catalog => i18n::t("program.trust_catalog").to_string(),
            Trust::NotSigned => i18n::t("program.not_signed").to_string(),
            Trust::Bad(why) => i18n::tf("program.not_valid", &[why]),
            Trust::Unchecked(why) => i18n::tf("program.not_checked", &[why]),
        }
    }
}

#[derive(Clone, Debug)]
enum Info {
    Pe(pe::Pe),
    Msi(msi::Msi),
}

/// Everything the card is made from.
#[derive(Clone, Debug)]
pub struct Program {
    file_name: String,
    info: Info,
    signer: Option<Cert>,
    has_signature: bool,
    /// `None` while Windows is still checking.
    trust: Option<Trust>,
    hash: Hash,
    /// Offer "Look up on VirusTotal" next to the hash (`[program] virustotal`).
    virustotal: bool,
    /// The hash was copied with the card's link (it then says "Copied").
    copied: bool,
}

impl PictureSource for Program {
    fn load(&mut self, _key: &str) -> Option<Vec<u8>> {
        None
    }
}

/// The card, which is made again once the signature check or the hash answers.
struct ProgramDocument {
    program: Program,
    inner: Box<dyn Document>,
    /// The signature check, until it answers.
    pending: Option<Later<Trust>>,
    /// The hash, until it answers. Dropped with the document, which stops it.
    hashing: Option<Later<Hash>>,
    bg: Host,
    path: PathBuf,
    /// The links in the last frame, where they were drawn.
    links: Vec<(Rect, Link)>,
    /// The hash starts once the card has been laid out for its first paint, so the preview
    /// appears as fast as it would without it.
    hash_after_paint: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Link {
    Copy,
    LookUp,
    Start,
}

fn flow(p: Program, bg: Host) -> Box<dyn Document> {
    let pal = theme::palette();
    let flowed = p.cards(&pal);
    FlowDocument::plain_boxed("program", flowed, pal, p, |p, pal| Some(p.cards(pal)), bg)
}

impl ProgramDocument {
    /// Starts working out the hash on a background thread. The card says "Calculating…"
    /// while it runs.
    fn start_hash(&mut self) {
        let path = self.path.clone();
        // Set to Working first: a job run there and then (tests) answers before `start` returns.
        self.program.hash = Hash::Working;
        match self.bg.start("sha256", move |stop| hash::work_out(&path, stop)) {
            Ok(later) => self.hashing = Some(later),
            Err(e) => self.program.hash = Hash::Failed(i18n::tf("program.hash_start_failed", &[&e.to_string()])),
        }
    }

    fn remake(&mut self) {
        self.inner = flow(self.program.clone(), self.bg);
    }
}

/// Takes `later`'s answer if it has come, leaving `None` once it has (or never will).
fn answered<T>(later: &mut Option<Later<T>>) -> Option<T> {
    match later.as_ref()?.take() {
        Answer::Ready(t) => {
            *later = None;
            Some(t)
        }
        Answer::Waiting => None,
        Answer::None => {
            *later = None;
            None
        }
    }
}

impl Document for ProgramDocument {
    fn kind(&self) -> &'static str {
        "program"
    }

    fn view(&mut self, vp: &Viewport, m: &dyn Measure) -> Frame {
        let mut changed = false;
        if let Some(t) = answered(&mut self.pending) {
            self.program.trust = Some(t);
            changed = true;
        }
        if let Some(h) = answered(&mut self.hashing) {
            self.program.hash = h;
            changed = true;
        }
        if changed {
            self.remake();
        }
        let mut frame = self.inner.view(vp, m);
        if std::mem::take(&mut self.hash_after_paint) {
            self.start_hash();
            // Failed to start, or answered already (a job run there and then).
            if let Some(h) = answered(&mut self.hashing) {
                self.program.hash = h;
            }
            if self.program.hash != Hash::Working {
                self.remake();
                frame = self.inner.view(vp, m);
            }
        }
        let waiting = matches!(self.program.hash, Hash::Waiting(_));
        let copy = i18n::t("program.copy");
        let copied = i18n::t("program.copied");
        // The card's only underlined text is its links (`Cards::row_with_links`).
        self.links = frame
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Text { rect, text, style } if style.underline => Some((
                    *rect,
                    match text.trim() {
                        _ if waiting => Link::Start,
                        t if t == copy || t == copied => Link::Copy,
                        _ => Link::LookUp,
                    },
                )),
                _ => None,
            })
            .collect();
        frame
    }

    fn click(&mut self, vp: &Viewport, _m: &dyn Measure, x: i32, y: i32) -> Option<Viewport> {
        let link = self.links.iter().find(|(r, _)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())?.1;
        match (link, &self.program.hash) {
            (Link::Copy, Hash::Done { hex, .. }) => {
                (self.bg.platform.copy_text)(hex);
                self.program.copied = true;
                self.remake();
            }
            (Link::LookUp, Hash::Done { hex, .. }) if self.program.virustotal => (self.bg.platform.look_up_hash)(hex),
            (Link::Start, Hash::Waiting(_)) => {
                self.start_hash();
                if let Some(h) = answered(&mut self.hashing) {
                    self.program.hash = h;
                }
                self.remake();
            }
            _ => return None,
        }
        Some(*vp)
    }

    fn busy(&self) -> bool {
        self.inner.busy()
    }

    fn capped(&self) -> bool {
        self.inner.capped()
    }

    fn show_all(&self) -> Option<crate::documents::show_all::AllCost> {
        self.inner.show_all()
    }
}

fn open(path: &Path, ctx: &OpenContext) -> Result<Box<dyn Document>, String> {
    let file = crate::documents::file_access::open(path).map_err(|e| i18n::tf("program.cant_read", &[&e.to_string()]))?;
    let map = super::map_file(file.file(), ctx).map_err(|e| i18n::tf("program.cant_read", &[&e.to_string()]))?;
    let program = Program::read(&map, path)?;
    drop(map);
    Ok(Box::new(check_in_background(program, path.to_path_buf(), ctx)))
}

fn check_in_background(program: Program, path: PathBuf, ctx: &OpenContext) -> ProgramDocument {
    let (hash_on, virustotal, bg) = (ctx.program_hash, ctx.virustotal, ctx.host);
    let len = crate::documents::file_access::metadata(&path).map_or(0, |m| m.len());
    let big = len > MAX_CHECK;
    let pending = if big {
        None
    } else if program.has_signature || matches!(program.info, Info::Pe(_)) {
        let check = bg.platform.check_signature;
        let path = path.clone();
        bg.start("signature", move |_| Some(check(&path))).ok()
    } else {
        None
    };
    let mut p = program;
    if pending.is_none() {
        p.trust = Some(match (big, p.has_signature) {
            (true, true) => Trust::Unchecked(i18n::t("program.too_big").to_string()),
            _ => Trust::NotSigned,
        });
    }
    let wait = if !hash_on {
        None
    } else if len > hash::AUTO_MAX {
        Some(Wait::Big)
    } else if (bg.platform.on_network)(&path) {
        Some(Wait::Network)
    } else {
        None
    };
    let auto = hash_on && wait.is_none();
    p.hash = match wait {
        _ if !hash_on => Hash::Off,
        Some(w) => Hash::Waiting(w),
        None => Hash::Working,
    };
    p.virustotal = virustotal;
    ProgramDocument { inner: flow(p.clone(), bg), program: p, pending, hashing: None, bg, path, links: Vec::new(), hash_after_paint: auto }
}

impl Program {
    /// Reads what the card shows from a program's or package's bytes.
    pub fn read(bytes: &[u8], path: &Path) -> Result<Program, String> {
        let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (info, sig) = if pe::is_pe(bytes) {
            let pe = pe::parse(bytes).ok_or_else(|| i18n::t("program.headers_damaged").to_string())?;
            let sig = pe.signature.clone().and_then(|r| bytes.get(r)).map(<[u8]>::to_vec);
            (Info::Pe(pe), sig)
        } else if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            let m = msi::parse(bytes).ok_or_else(|| i18n::t("program.msi_damaged").to_string())?;
            let sig = m.signature.clone();
            (Info::Msi(m), sig)
        } else if bytes.starts_with(b"MZ") {
            return Err(i18n::t("program.dos").to_string());
        } else {
            return Err(i18n::t("program.not_windows").to_string());
        };
        let signer = sig.as_deref().and_then(pe::signer);
        Ok(Program { file_name, info, signer, has_signature: sig.is_some(), trust: None, hash: Hash::Off, virustotal: false, copied: false })
    }

    /// Takes Windows' answer about the signature (tests, and the background check).
    pub fn with_trust(mut self, t: Trust) -> Program {
        self.trust = Some(t);
        self
    }

    /// Takes the hash's state, and whether to offer the VirusTotal link (tests).
    pub fn with_hash(mut self, h: Hash, virustotal: bool) -> Program {
        self.hash = h;
        self.virustotal = virustotal;
        self
    }

    /// The card in `pal`'s colours.
    pub fn cards(&self, pal: &Palette) -> Flowed {
        let mut c = Cards::new(pal);
        match &self.info {
            Info::Pe(pe) => self.pe_card(&mut c, pe),
            Info::Msi(m) => self.msi_card(&mut c, m),
        }
        self.signature_rows(&mut c);
        self.hash_rows(&mut c);
        c.into_flowed()
    }

    fn pe_card(&self, c: &mut Cards, pe: &pe::Pe) {
        let kind = if pe.dotnet && pe.dll {
            i18n::t("program.net_library").to_string()
        } else if pe.dotnet {
            format!(".NET {}", pe.kind)
        } else {
            pe.kind.clone()
        };
        let description = pe.string("FileDescription");
        let product = pe.string("ProductName");
        let title = [description, product, self.file_name.as_str()].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
        c.start(Some(&format!("{kind} \u{2022} {}", pe.machine)), title);
        c.subtitle(pe.string("CompanyName"));
        if product != title {
            c.row(i18n::t("program.product"), product);
        }
        let file_version = match pe.string("FileVersion") {
            "" => pe.file_version.clone(),
            v => v.to_string(),
        };
        c.row(i18n::t("program.version"), &file_version);
        let product_version = match pe.string("ProductVersion") {
            "" => pe.product_version.clone(),
            v => v.to_string(),
        };
        if product_version != file_version {
            c.row(i18n::t("program.product_version"), &product_version);
        }
        c.row(i18n::t("program.copyright"), pe.string("LegalCopyright"));
        c.row(i18n::t("program.trademarks"), pe.string("LegalTrademarks"));
        let original = pe.string("OriginalFilename");
        if !original.eq_ignore_ascii_case(&self.file_name) {
            c.row(i18n::t("program.original_name"), original);
        }
        c.row(i18n::t("program.comments"), pe.string("Comments"));
        if let Some(t) = pe.built {
            c.row(i18n::t("program.built"), &date_text_civil(civil(t)));
        }
    }

    fn msi_card(&self, c: &mut Cards, m: &msi::Msi) {
        let kicker =
            if m.patch || self.file_name.to_ascii_lowercase().ends_with(".msp") { i18n::t("program.msi_patch") } else { i18n::t("program.msi_package") };
        let title = [m.property("ProductName"), m.subject.as_str(), m.title.as_str(), self.file_name.as_str()]
            .into_iter()
            .find(|s| !s.trim().is_empty())
            .unwrap_or_default();
        c.start(Some(kicker), title);
        let maker = match m.property("Manufacturer") {
            "" => m.author.as_str(),
            v => v,
        };
        c.subtitle(maker);
        c.row(i18n::t("program.version"), m.property("ProductVersion"));
        let (platform, langs) = m.template.split_once(';').unwrap_or((m.template.as_str(), ""));
        let platform = match platform.trim() {
            "Intel" | "" => i18n::t("program.x86").to_string(),
            "x64" | "AMD64" => i18n::t("program.x64").to_string(),
            "Arm64" => i18n::t("program.arm64").to_string(),
            "Intel64" => i18n::t("program.itanium").to_string(),
            p => p.to_string(),
        };
        if !m.template.is_empty() {
            c.row(i18n::t("program.runs_on"), &platform);
        }
        c.row(i18n::t("program.languages"), langs);
        c.row(
            i18n::t("program.installs_for"),
            match m.property("ALLUSERS") {
                "1" => i18n::t("program.all_users"),
                "2" => i18n::t("program.all_users_or_you"),
                _ => "",
            },
        );
        c.row(i18n::t("program.product_code"), m.property("ProductCode"));
        c.row(i18n::t("program.upgrade_code"), m.property("UpgradeCode"));
        c.row(i18n::t("program.comments"), &m.comments);
        c.row(i18n::t("program.help"), m.property("ARPHELPLINK"));
    }

    fn signature_rows(&self, c: &mut Cards) {
        let verdict = match &self.trust {
            None => i18n::t("program.checking").to_string(),
            Some(Trust::NotSigned) if self.has_signature => i18n::t("program.sig_unreadable").to_string(),
            Some(t) => t.text(),
        };
        c.row(i18n::t("program.signature"), &verdict);
        if let Some(s) = &self.signer {
            let org = s.subject.iter().rev().find(|a| a.0 == "O").map(|a| a.1.as_str()).unwrap_or_default();
            let who = x509::short_name(&s.subject);
            c.row(i18n::t("program.signed_by"), &if org.is_empty() || org == who { who } else { format!("{who} ({org})") });
            c.row(i18n::t("program.cert_from"), &x509::short_name(&s.issuer));
            if let Some(t) = &s.not_after {
                c.row(i18n::t("program.cert_until"), &format!("{:04}-{:02}-{:02}", t.year, t.month, t.day));
            }
            c.row(i18n::t("program.cert_thumbprint"), &s.sha1);
        }
    }

    fn hash_rows(&self, c: &mut Cards) {
        match &self.hash {
            Hash::Off => {}
            Hash::Working => c.row("SHA-256", i18n::t("program.calculating")),
            Hash::Waiting(Wait::Big) => {
                c.row_with_links("SHA-256", &i18n::tf("program.not_worked_big", &[&(hash::AUTO_MAX >> 20).to_string()]), &[i18n::t("program.work_out")])
            }
            Hash::Waiting(Wait::Network) => c.row_with_links("SHA-256", i18n::t("program.not_worked_network"), &[i18n::t("program.work_out")]),
            Hash::Failed(why) => c.row("SHA-256", &i18n::tf("program.not_worked", &[why])),
            Hash::Done { hex, check } => {
                let copy = if self.copied { i18n::t("program.copied") } else { i18n::t("program.copy") };
                let links = [copy, i18n::t("program.look_up")];
                c.row_with_links("SHA-256", hex, &links[..if self.virustotal { 2 } else { 1 }]);
                match check {
                    Some(Check::Matches(file)) => c.row(i18n::t("program.checksum"), &i18n::tf("program.matches", &[file])),
                    Some(Check::Differs(file)) => {
                        // Named files like setup.exe are common, so a list beside it may be for
                        // another program: say what differs, not that this one is bad.
                        c.row(i18n::t("program.checksum"), &i18n::tf("program.differs", &[file]))
                    }
                    None => {}
                }
            }
        }
    }
}
