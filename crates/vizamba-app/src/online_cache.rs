//! Lyrics kept as files (`vizamba_core::lyricscache`), and the languages the user reads.

pub use vizamba_core::lyricscache::*;

pub fn user_languages() -> Vec<String> {
    let variables = ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"].into_iter().filter_map(|v| std::env::var(v).ok());
    languages_from(system_locale().into_iter().chain(variables))
}

/// The language Windows itself is set to. It comes before what the variables say.
#[cfg(windows)]
fn system_locale() -> Option<String> {
    let mut buffer = [0u16; 85];
    let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    (n > 1).then(|| String::from_utf16_lossy(&buffer[..(n - 1) as usize]))
}

#[cfg(not(windows))]
fn system_locale() -> Option<String> {
    None
}

/// The language codes in `values` (locale names, or lists of them joined by ':'), in order and each once.
fn languages_from<S: AsRef<str>>(values: impl IntoIterator<Item = S>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        for tag in value.as_ref().split(':') {
            let code: String = tag.split(['_', '-', '.', '@']).next().unwrap_or("").to_ascii_lowercase();
            if (2..=3).contains(&code.len()) && code.chars().all(|c| c.is_ascii_lowercase()) && code != "c" && code != "posix" && !out.contains(&code) {
                out.push(code);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_keep_their_order_once_each_without_the_c_locale() {
        assert_eq!(languages_from(["tr_TR.UTF-8", "de:fr"]), ["tr", "de", "fr"]);
        assert_eq!(languages_from(["en-US", "tr_TR.UTF-8", "en_GB"]), ["en", "tr"]);
        assert!(languages_from(["C", "C.UTF-8", "POSIX", ""]).is_empty());
    }
}
