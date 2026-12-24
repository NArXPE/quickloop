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

/// [`t`] with `{0}`, `{1}`... replaced by `args` in order.
pub fn tf(key: &str, args: &[&str]) -> String {
    let mut s = t(key).to_string();
    for (i, arg) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), arg);
    }
    s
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

    #[test]
    fn every_translation_key_used_in_the_code_is_in_both_catalogues() {
        let en = keys(EN);
        let src = [
            include_str!("helper/mod.rs"),
            include_str!("win/tray.rs"),
            include_str!("win/viewer.rs"),
            include_str!("win/settings_window.rs"),
            include_str!("documents/title_bar.rs"),
        ]
        .join("\n");
        let mut missing = Vec::new();
        for part in src.split("t(\"").skip(1).chain(src.split("tf(\"").skip(1)) {
            if let Some(end) = part.find('"') {
                let key = &part[..end];
                if !key.contains('.') || key.contains(' ') {
                    continue;
                }
                if !en.iter().any(|(k, _)| *k == key) {
                    missing.push(key.to_string());
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "keys missing from the catalogues: {missing:?}");
    }

    #[test]
    fn language_choice_resolves_and_formats_arguments() {
        set_language(Language::English);
        assert_eq!(t("tray.pause"), "Pause");
        assert_eq!(
            tf("helper.elevated", &["Everything", "Run it normally."]),
            "Everything is running as administrator, so Quickloop can't preview from it. Run it normally."
        );
        set_language(Language::Spanish);
        assert_eq!(t("tray.pause"), "Pausar");
        assert_eq!(language(), "es");
        set_language(Language::English);
    }

    #[test]
    fn every_language_has_a_name_that_reads_back() {
        for l in Language::ALL {
            assert_eq!(Language::from_name(l.name()), Some(l));
        }
        assert_eq!(Language::from_name("fr"), None);
    }
}
