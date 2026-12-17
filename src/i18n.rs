//! Interface language: Ukrainian when it comes first among the languages set in macOS (System
//! Settings, General, Language & Region, or the app's own language there), English otherwise.

use std::sync::OnceLock;

static UKRAINIAN: OnceLock<bool> = OnceLock::new();

pub fn ukrainian() -> bool {
    *UKRAINIAN.get_or_init(|| {
        // Tests read the Ukrainian texts whatever the machine's language.
        if cfg!(test) {
            return true;
        }
        // For demo screenshots in either language.
        if let Ok(language) = std::env::var("YTMUSIC_LANG") {
            return is_ukrainian(&language);
        }
        preferred_language().is_some_and(|language| is_ukrainian(&language))
    })
}

/// The Ukrainian text or the English one, as the interface language says.
pub fn t(uk: &'static str, en: &'static str) -> &'static str {
    if ukrainian() { uk } else { en }
}

/// `format!` with the Ukrainian or the English pattern.
macro_rules! trf {
    ($uk:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::ukrainian() { format!($uk $(, $arg)*) } else { format!($en $(, $arg)*) }
    };
}
pub(crate) use trf;

fn preferred_language() -> Option<String> {
    let languages = objc2_foundation::NSLocale::preferredLanguages();
    languages.firstObject().map(|language| language.to_string())
}

fn is_ukrainian(language: &str) -> bool {
    let language = language.to_ascii_lowercase();
    language == "uk" || language.starts_with("uk-") || language.starts_with("uk_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ukrainian_counts_as_ukrainian() {
        for language in ["uk", "uk-UA", "uk_UA", "UK-ua"] {
            assert!(is_ukrainian(language), "{language}");
        }
        for language in ["en-US", "ru-UA", "pl", "ukr", ""] {
            assert!(!is_ukrainian(language), "{language}");
        }
    }
}
