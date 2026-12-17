//! Interface language: Italian or English, switchable at run time.
//!
//! Texts are written in place with both languages, `t("Salva", "Save")`, and formatted
//! ones with [`trf!`](crate::trf), so a string and its translation never drift apart.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Lang {
    #[serde(rename = "it")]
    Italian,
    #[serde(rename = "en")]
    English,
}

impl Lang {
    /// The system language when it is Italian, English otherwise.
    pub fn system() -> Lang {
        match sys_locale::get_locale() {
            Some(l) if l.to_ascii_lowercase().starts_with("it") => Lang::Italian,
            _ => Lang::English,
        }
    }
}

pub fn set(lang: Lang) {
    ENGLISH.store(lang == Lang::English, Ordering::Relaxed);
}

pub fn current() -> Lang {
    if is_en() {
        Lang::English
    } else {
        Lang::Italian
    }
}

pub fn is_en() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// The text in the current language.
pub fn t(it: &'static str, en: &'static str) -> &'static str {
    if is_en() {
        en
    } else {
        it
    }
}

/// `format!` in the current language: `trf!("Aperta {}", "Opened {}", name)`.
#[macro_export]
macro_rules! trf {
    ($it:literal, $en:literal $(,)?) => {
        if $crate::i18n::is_en() { format!($en) } else { format!($it) }
    };
    ($it:literal, $en:literal, $($arg:tt)*) => {
        if $crate::i18n::is_en() { format!($en, $($arg)*) } else { format!($it, $($arg)*) }
    };
}

/// Lowercase without accents, for search.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            '–' | '—' => '-',
            c => c,
        })
        .collect()
}
