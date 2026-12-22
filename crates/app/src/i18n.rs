use reelbox_core::Language;
use std::cell::Cell;

thread_local! {
    static CURRENT_LANG: Cell<ResolvedLang> = Cell::new(detect_system_lang());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedLang {
    En,
    Ru,
}

pub fn detect_system_lang() -> ResolvedLang {
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(val) = std::env::var(var) {
            let lower = val.to_ascii_lowercase();
            if lower.starts_with("ru") {
                return ResolvedLang::Ru;
            }
            if !lower.is_empty() {
                break;
            }
        }
    }
    ResolvedLang::En
}

pub fn set_language(lang: Language) {
    let resolved = match lang {
        Language::Auto => detect_system_lang(),
        Language::En => ResolvedLang::En,
        Language::Ru => ResolvedLang::Ru,
    };
    CURRENT_LANG.with(|c| c.set(resolved));
}

pub fn is_ru() -> bool {
    CURRENT_LANG.with(|c| c.get() == ResolvedLang::Ru)
}

pub fn tr<'a>(en: &'a str, ru: &'a str) -> &'a str {
    if is_ru() {
        ru
    } else {
        en
    }
}
