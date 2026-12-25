//! The language of the program. Every text stands in both languages where it is used, by `tr!`;
//! the texts of `ui/index.html` are Hungarian there and English in `ui/english.json`.

use std::{
    borrow::Cow,
    sync::atomic::{AtomicBool, Ordering},
};

use serde::{Deserialize, Serialize};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Follows Windows.
    #[default]
    Auto,
    Hungarian,
    English,
}

/// One for the whole program: menus and messages come from many places.
static ENGLISH: AtomicBool = AtomicBool::new(true);

/// `tr!("magyar {name}", "English {name}")`, with the arguments of `format!`.
macro_rules! tr {
    ($hungarian:literal, $english:literal $(, $argument:expr)* $(,)?) => {
        if crate::language::is_english() {
            format!($english $(, $argument)*)
        } else {
            format!($hungarian $(, $argument)*)
        }
    };
}
pub(crate) use tr;

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn set(language: Language) {
    let english = match language {
        Language::Auto => !is_windows_hungarian(),
        Language::Hungarian => false,
        Language::English => true,
    };
    ENGLISH.store(english, Ordering::Relaxed);
}

/// `MORAY_LANGUAGE=hu` or `en` stands in for the language of Windows, for tests.
fn is_windows_hungarian() -> bool {
    const HUNGARIAN: u16 = 0x0e;
    match std::env::var("MORAY_LANGUAGE") {
        Ok(language) => language == "hu",
        // The low ten bits are the language, the others the country.
        // SAFETY: no preconditions.
        Err(_) => (unsafe { GetUserDefaultUILanguage() }) & 0x3ff == HUNGARIAN,
    }
}

/// The page of the interface, in the language of the moment.
pub fn page() -> Cow<'static, str> {
    let page = include_str!("../ui/index.html");
    if !is_english() {
        return page.into();
    }
    let texts = concat!("const english = ", include_str!("../ui/english.json"));
    page.replacen("<html lang=\"hu\">", "<html lang=\"en\">", 1)
        .replacen("const english = {}", texts, 1)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_speaks_the_chosen_language() {
        set(Language::Hungarian);
        assert_eq!(tr!("{} lap", "{} tabs", 2), "2 lap");
        assert!(page().contains("lang=\"hu\"") && page().contains("const english = {}"));
        set(Language::English);
        assert_eq!(tr!("{} lap", "{} tabs", 2), "2 tabs");
        assert!(page().contains("lang=\"en\"") && page().contains("\"Beállítások\": \"Settings\""));
    }
}
