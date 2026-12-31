//! The sources on the internet Vizamba may ask, and the fetching (`vizamba_core::artistfetch`).

pub use vizamba_core::artistfetch::*;

use crate::i18n;

/// Where a biography came from, in the language shown, without the colon a link takes after it. The shared
/// `source_line` stays English: the phone looks its words up by it.
pub fn source_words(source: &str) -> String {
    match source {
        "server" => i18n::tr("From your server").to_string(),
        s => match s.strip_prefix("wikipedia:") {
            Some(lang) if !lang.is_empty() && lang != "en" => i18n::trf("From Wikipedia ({}), CC BY-SA", &[lang.to_string()]),
            _ => i18n::tr("From Wikipedia, CC BY-SA").to_string(),
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    ServerBio,
    Wikipedia,
    AudioDb,
    Lrclib,
}

#[cfg(test)]
mod source_tests {
    use crate::i18n::{self, Language};

    #[test]
    fn where_a_biography_came_from_is_said_in_the_language_shown() {
        let _one_at_a_time = i18n::tests::LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set(Language::Spanish);
        assert_eq!(super::source_words("server"), "De tu servidor");
        assert_eq!(super::source_words("wikipedia:de"), "De Wikipedia (de), CC BY-SA");
        assert_eq!(super::source_words("wikipedia:en"), "De Wikipedia, CC BY-SA");
        i18n::set(Language::Turkish);
        assert_eq!(super::source_words("server"), "Sunucundan");
        assert_eq!(i18n::trf("Info: {}", &["x".to_string()]), "Bilgi: x");
        i18n::set(Language::English);
        assert_eq!(super::source_words("server"), "From your server");
        assert_eq!(super::source_words(""), "From Wikipedia, CC BY-SA");
    }
}
