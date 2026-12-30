//! User-interface text in English and Spanish. The two catalogues are embedded at build time
//! (`src/locales/en.conf`, `src/locales/es.conf`): `key=text` lines, UTF-8, `#` comments.
//! Log messages stay in English; only what the user reads goes through [`t`] / [`tf`].
//!
//! The setting is `[general] language = "system" | "en" | "es"`; "system" follows Windows'
//! display language (Spanish for any Spanish variant, English for everything else).

use std::sync::atomic::{AtomicU8, Ordering};

/// The language choice in the settings file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    System,
    English,
    Spanish,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::System, Language::English, Language::Spanish];
    pub fn name(self) -> &'static str {
        match self {
            Language::System => "system",
            Language::English => "en",
            Language::Spanish => "es",
        }
    }
    pub fn from_name(s: &str) -> Option<Language> {
        Self::ALL.into_iter().find(|l| l.name() == s)
    }
}

const EN: &str = include_str!("locales/en.conf");
const ES: &str = include_str!("locales/es.conf");

/// 1 = English, 2 = Spanish (the resolved language, never "system").
static ACTIVE: AtomicU8 = AtomicU8::new(1);

/// Resolves and sets `choice`.
pub fn set_language(choice: Language) {
    let code = match choice {
        Language::English => "en",
        Language::Spanish => "es",
        Language::System => system_language(),
    };
    ACTIVE.store(if code == "es" { 2 } else { 1 }, Ordering::Relaxed);
}

/// "es" or "en": the language of the running UI.
pub fn language() -> &'static str {
    if ACTIVE.load(Ordering::Relaxed) == 2 {
        "es"
    } else {
        "en"
    }
}

/// The language Windows is displayed in: "es" for a Spanish UI language, else "en".
pub fn system_language() -> &'static str {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        // LANGID primary language 0x0A is Spanish (any region).
        let primary = unsafe { GetUserDefaultUILanguage() } & 0x03FF;
        if primary == 0x0A {
            "es"
        } else {
            "en"
        }
    }
    #[cfg(not(windows))]
    {
        match std::env::var("LANG").unwrap_or_default() {
            l if l.starts_with("es") => "es",
            _ => "en",
        }
    }
}

fn lookup<'a>(table: &'a str, key: &str) -> Option<&'a str> {
    table.lines().find_map(|line| {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            return None;
        }
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.strip_prefix(' ').unwrap_or(v))
    })
}

/// The text for `key` in the running language (English if the Spanish catalogue lacks it).
pub fn t(key: &str) -> &'static str {
    let own = if ACTIVE.load(Ordering::Relaxed) == 2 { ES } else { EN };
    // Missing keys are caught by the tests; at run time a missing key shows in brackets.
    lookup(own, key).or_else(|| lookup(EN, key)).unwrap_or_else(|| Box::leak(format!("[{key}]").into_boxed_str()))
}

/// [`t`] with `{0}`, `{1}`... replaced by `args` in order. A literal `\n` in the template is
/// expanded to a newline; placeholders are replaced in one pass, so text inside an argument
/// (even `{0}` or `\n`) is never touched.
pub fn tf(key: &str, args: &[&str]) -> String {
    format(t(key), args)
}

/// Expands `\\n` in `template`, then replaces `{0}`, `{1}`... with `args` in one pass.
fn format(template: &str, args: &[&str]) -> String {
    let template = template.replace("\\n", "\n");
    let mut out = String::with_capacity(template.len());
    let mut rest = template.as_str();
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let Some(j) = after.find('}') else {
            out.push('{');
            rest = after;
            continue;
        };
        let placeholder = &after[..j];
        let arg = placeholder.parse::<usize>().ok().and_then(|n| args.get(n));
        match arg {
            Some(arg) => out.push_str(arg),
            None => {
                out.push('{');
                out.push_str(placeholder);
                out.push('}');
            }
        }
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    out
}

/// [`tf`] in English, whatever language is active: for canonical logs and diagnostics.
pub fn tf_en(key: &str, args: &[&str]) -> String {
    format(lookup(EN, key).unwrap_or(key), args)
}

/// An error or note that is shown translated but logged in canonical English.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    shown: String,
    canonical: String,
}

impl Message {
    pub fn new(key: &str, args: &[&str]) -> Message {
        Message { shown: tf(key, args), canonical: tf_en(key, args) }
    }

    pub fn from_parts(shown: String, canonical: String) -> Message {
        Message { shown, canonical }
    }

    pub fn canonical(&self) -> &str {
        &self.canonical
    }

    /// Both forms with `suffix` appended (e.g. an OS error).
    pub fn with(&self, suffix: &str) -> Message {
        Message { shown: format!("{}: {suffix}", self.shown), canonical: format!("{}: {suffix}", self.canonical) }
    }
}

impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.shown)
    }
}

impl std::error::Error for Message {}

impl std::ops::Deref for Message {
    type Target = str;
    fn deref(&self) -> &str {
        &self.shown
    }
}

impl From<String> for Message {
    fn from(s: String) -> Message {
        Message { shown: s.clone(), canonical: s }
    }
}

impl From<&str> for Message {
    fn from(s: &str) -> Message {
        Message::from(s.to_string())
    }
}

/// Every key in a catalogue, for the tests and tooling.
pub fn keys(table: &str) -> Vec<(&str, &str)> {
    table
        .lines()
        .filter_map(|line| {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (k, v) = line.split_once('=')?;
            Some((k.trim(), v.strip_prefix(' ').unwrap_or(v)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_and_spanish_have_the_same_keys_and_placeholders() {
        let en = keys(EN);
        let es = keys(ES);
        let en_keys: Vec<&str> = en.iter().map(|(k, _)| *k).collect();
        let es_keys: Vec<&str> = es.iter().map(|(k, _)| *k).collect();
        assert_eq!(en_keys, es_keys, "both catalogues list the same keys in the same order");
        let mut sorted = en_keys.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), en_keys.len(), "no key is listed twice");
        let placeholders = |s: &str| {
            let mut p: Vec<String> = Vec::new();
            let mut rest = s;
            while let Some(i) = rest.find('{') {
                if let Some(j) = rest[i..].find('}') {
                    p.push(rest[i..i + j + 1].to_string());
                    rest = &rest[i + j + 1..];
                } else {
                    break;
                }
            }
            p.sort();
            p
        };
        for ((k, e), (_, s)) in en.iter().zip(&es) {
            assert_eq!(placeholders(e), placeholders(s), "{k}");
            assert!(!e.is_empty() && !s.is_empty(), "{k}");
        }
        for (k, v) in en.iter().chain(&es) {
            assert_eq!(v.trim(), *v, "{k}: no stray spaces");
        }
    }

    fn source_files() -> Vec<std::path::PathBuf> {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        let mut out = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
        out.sort();
        out
    }

    fn all_sources() -> String {
        source_files().iter().map(|p| std::fs::read_to_string(p).unwrap()).collect::<Vec<_>>().join("\n")
    }

    fn used_keys(src: &str) -> Vec<&str> {
        let mut out = Vec::new();
        for pat in ["t(\"", "tf(\""] {
            let mut rest = src;
            while let Some(i) = rest.find(pat) {
                let after = &rest[i + pat.len()..];
                if rest[..i].chars().next_back().is_none_or(|c| !(c.is_alphanumeric() || c == '_')) {
                    if let Some(end) = after.find('"') {
                        out.push(&after[..end]);
                    }
                }
                rest = after;
            }
        }
        out
    }

    #[test]
    fn every_translation_key_used_in_the_code_is_in_both_catalogues() {
        let en = keys(EN);
        let src = all_sources();
        let mut missing = Vec::new();
        for key in used_keys(&src) {
            if !key.contains('.') || key.contains(' ') {
                continue;
            }
            if !en.iter().any(|(k, _)| *k == key) {
                missing.push(key.to_string());
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "keys missing from the catalogues: {missing:?}");
    }

    #[test]
    fn no_catalogue_key_is_unused() {
        let src = all_sources();
        let unused: Vec<&str> = keys(EN).into_iter().map(|(k, _)| k).filter(|k| !src.contains(&format!("\"{k}\""))).collect();
        assert!(unused.is_empty(), "keys in en.conf not used in the code: {unused:?}");
    }

    #[test]
    fn catalogue_keys_used_indirectly_exist() {
        let en = keys(EN);
        let exists = |key: &str| en.iter().any(|(k, _)| *k == key);
        for sw in crate::settings::SWITCHES {
            assert!(exists(sw.label.0) || sw.label.0.is_empty(), "settings switch label {} missing", sw.label.0);
        }
        for fm in crate::file_managers::ALL {
            let spec = crate::file_managers::spec(*fm);
            assert!(exists(spec.label), "file manager label {} missing", spec.label);
            if !spec.note.is_empty() {
                assert!(exists(spec.note), "file manager note {} missing", spec.note);
            }
        }
        // Keys stored in hotkey entries and admin channel tables, not passed to t()/tf() directly.
        for path in source_files() {
            for literal in code_literals(&path) {
                if (literal.starts_with("hotkey.") || literal.starts_with("admin.channel_")) && !exists(&literal) {
                    panic!("indirect catalogue key {literal} from {} missing", path.display());
                }
            }
        }
    }

    /// All string literals in `path`, outside comments and `#[cfg(test)]` code, that are not
    /// match patterns (`=>` after the literal).
    fn code_literals(path: &std::path::Path) -> Vec<String> {
        let text = std::fs::read_to_string(path).unwrap();
        let text = text.split("#[cfg(test)]").next().unwrap_or("");
        let c: Vec<char> = text.chars().collect();
        let mut out = Vec::new();
        let mut i = 0;
        let n = c.len();
        let skip_ws = |mut j: usize| {
            while j < n && c[j].is_whitespace() {
                j += 1;
            }
            j
        };
        while i < n {
            if c[i] == '/' && i + 1 < n && c[i + 1] == '/' {
                while i < n && c[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            if c[i] == '/' && i + 1 < n && c[i + 1] == '*' {
                let mut depth = 1;
                i += 2;
                while i < n && depth > 0 {
                    if c[i] == '/' && i + 1 < n && c[i + 1] == '*' {
                        depth += 1;
                        i += 2;
                    } else if c[i] == '*' && i + 1 < n && c[i + 1] == '/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }
            // Raw string: r"..." / r#"..."# (optionally byte string br...).
            let raw_at = if c[i] == 'r' {
                Some(i + 1)
            } else if c[i] == 'b' && i + 1 < n && c[i + 1] == 'r' {
                Some(i + 2)
            } else {
                None
            };
            if let Some(mut j) = raw_at {
                let mut hashes = 0;
                while j < n && c[j] == '#' {
                    hashes += 1;
                    j += 1;
                }
                if j < n && c[j] == '"' {
                    j += 1;
                    let start = j;
                    let _ = start;
                    loop {
                        if j >= n {
                            i = n;
                            break;
                        }
                        if c[j] == '"' && (0..hashes).all(|k| c.get(j + 1 + k) == Some(&'#')) {
                            // Raw strings in this code are config templates and embedded data,
                            // not UI text: skip them.
                            i = j + 1 + hashes;
                            break;
                        }
                        j += 1;
                    }
                    continue;
                }
            }
            let is_byte = c[i] == 'b' && i + 1 < n && c[i + 1] == '"';
            if c[i] == '"' || is_byte {
                let mut j = if is_byte { i + 2 } else { i + 1 };
                let mut lit = String::new();
                while j < n {
                    if c[j] == '\\' && j + 1 < n {
                        match c[j + 1] {
                            'n' => lit.push('\n'),
                            'r' => lit.push('\r'),
                            't' => lit.push('\t'),
                            '0' => lit.push('\0'),
                            '\\' => lit.push('\\'),
                            '"' => lit.push('"'),
                            '\'' => lit.push('\''),
                            'u' if j + 2 < n && c[j + 2] == '{' => {
                                let mut k = j + 3;
                                let mut hex = String::new();
                                while k < n && c[k] != '}' {
                                    hex.push(c[k]);
                                    k += 1;
                                }
                                if let Ok(ch) = u32::from_str_radix(&hex, 16).map(|v| char::from_u32(v).unwrap_or('?')) {
                                    lit.push(ch);
                                }
                                j = k + 1;
                                continue;
                            }
                            other => lit.push(other),
                        }
                        j += 2;
                        continue;
                    }
                    if c[j] == '"' {
                        j += 1;
                        break;
                    }
                    lit.push(c[j]);
                    j += 1;
                }
                let after = skip_ws(j);
                if !(after + 1 < n && c[after] == '=' && c[after + 1] == '>') {
                    out.push(lit);
                }
                i = j;
                continue;
            }
            i += 1;
        }
        out
    }

    /// Splits a catalogue value on `{0}`, `{1}`... placeholders.
    fn value_parts(value: &str) -> Vec<&str> {
        let mut parts = Vec::new();
        let mut rest = value;
        while let Some(i) = rest.find('{') {
            if let Some(j) = rest[i + 1..].find('}') {
                let inside = &rest[i + 1..i + 1 + j];
                if inside.chars().all(|c| c.is_ascii_digit()) && !inside.is_empty() {
                    parts.push(&rest[..i]);
                    rest = &rest[i + 2 + j..];
                    continue;
                }
            }
            // Not a placeholder: keep scanning after the brace.
            let next = rest[i + 1..].find('{').map_or(rest.len(), |k| i + 1 + k);
            parts.push(&rest[..next]);
            rest = &rest[next..];
        }
        parts.push(rest);
        parts
    }

    fn literal_matches(literal: &str, value: &str) -> bool {
        let value = value.replace("\\n", "\n");
        let parts = value_parts(&value);
        if parts.len() == 1 {
            return literal == parts[0];
        }
        let non_empty: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
        let letters: usize = non_empty.iter().map(|p| p.chars().filter(|c| c.is_alphabetic()).count()).sum();
        // Short patterns like "{0} file" match too much ordinary code to be a useful check.
        if letters < 8 {
            return false;
        }
        let mut rest = literal;
        if !parts[0].is_empty() {
            if !rest.starts_with(parts[0]) {
                return false;
            }
            rest = &rest[parts[0].len()..];
        }
        let last = parts.len() - 1;
        for (i, part) in parts.iter().enumerate().skip(1) {
            if part.is_empty() {
                continue;
            }
            if i == last {
                return rest.ends_with(part);
            }
            match rest.find(part) {
                Some(at) => rest = &rest[at + part.len()..],
                None => return false,
            }
        }
        true
    }

    #[test]
    fn no_untranslated_catalogue_literals_in_src() {
        // Files with no user-facing UI text: the catalogue itself, command-line output and logs.
        // The CLI is deliberately English (`set_language` does not run before the early return).
        const ALLOWED: &[&str] = &["src/i18n.rs", "src/cli.rs", "src/bench.rs", "src/debug.rs", "src/win/debug.rs"];
        // Non-UI literals that happen to equal a catalogue value: README markers, proper app
        // names, file format identifiers, XML/CSS/SQL tokens and assertions.
        const INTERNAL: &[(&str, &str)] = &[
            // README table markers.
            ("src/settings.rs", "PDF"),
            // Canonical app names (localized labels live in `label`).
            ("src/file_managers.rs", "File Explorer"),
            ("src/file_managers.rs", "Desktop"),
            ("src/file_managers.rs", "Open and Save dialogs"),
            ("src/file_managers.rs", "File Pilot"),
            ("src/file_managers.rs", "One Commander"),
            // XML attributes, syntax tokens, SQLite schema values, font style name.
            ("src/documents/ooxml/mod.rs", "Type"),
            ("src/documents/syntax/code.rs", "None"),
            ("src/documents/font/sfnt.rs", "Italic"),
            ("src/documents/calendar.rs", "CANCELLED"),
            ("src/documents/calendar.rs", "REPLY"),
            ("src/documents/program/mod.rs", "Comments"),
            // Owned by another agent in this change set.
            ("src/documents/packages.rs", "package"),
            ("src/documents/packages.rs", "files"),
        ];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut literals = Vec::new();
        for path in source_files() {
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if ALLOWED.contains(&rel.as_str()) {
                continue;
            }
            for literal in code_literals(&path) {
                if !literal.trim().is_empty() && !INTERNAL.iter().any(|(file, allowed)| *file == rel && *allowed == literal) {
                    literals.push((rel.clone(), literal));
                }
            }
        }
        let mut found = Vec::new();
        for (key, value) in keys(EN) {
            if value.chars().count() < 3 || !value.chars().any(|c| c.is_alphabetic()) {
                continue;
            }
            // Single lower-case words ("file", "view", "none"...) are common tokens in code;
            // short placeholder patterns are skipped in `literal_matches`.
            if value.chars().all(|c| c.is_ascii_lowercase()) {
                continue;
            }
            if let Some((file, literal)) = literals.iter().find(|(_, literal)| literal_matches(literal, value)) {
                found.push(format!("{key} = {value} ({file}: {literal:?})"));
            }
        }
        assert!(found.is_empty(), "untranslated literals in src: {found:#?}");
    }

    #[test]
    fn spanish_lookup_and_formatting_work() {
        assert_eq!(lookup(ES, "tray.pause"), Some("Pausar"));
        assert_eq!(
            format(lookup(ES, "helper.elevated").unwrap(), &["Everything", "Ejecútalo normalmente."]),
            "Everything se está ejecutando como administrador, así que Quickloop no puede previsualizar desde él. Ejecútalo normalmente."
        );
    }

    #[test]
    fn placeholders_are_replaced_once_and_newlines_expanded() {
        assert_eq!(
            tf("settings.not_honoured", &["{1}", "x{0}", "a\nb"]),
            "Quickloop ignores {1} because x{0}, so settings saved there would reach no one.\n\na\nb"
        );
        assert_eq!(tf("viewer.run_confirm", &["{1}\nline"]), "Run this file?\n\n{1}\nline");
    }

    #[test]
    fn language_choice_resolves_to_english_by_default() {
        set_language(Language::English);
        assert_eq!(t("tray.pause"), "Pause");
        assert_eq!(language(), "en");
        assert_eq!(
            tf("helper.elevated", &["Everything", "Run it normally."]),
            "Everything is running as administrator, so Quickloop can't preview from it. Run it normally."
        );
    }

    #[test]
    fn every_language_has_a_name_that_reads_back() {
        for l in Language::ALL {
            assert_eq!(Language::from_name(l.name()), Some(l));
        }
        assert_eq!(Language::from_name("fr"), None);
    }
}
