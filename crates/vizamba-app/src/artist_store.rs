//! What is kept about artists (`vizamba_core::artiststore`), and opening the web addresses that came with it.

pub use vizamba_core::artiststore::*;

pub fn openable(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && !url.chars().any(|c| c.is_control() || " \"&|^<>`".contains(c))
}

/// The most characters of an address the link warning shows; a longer one loses its middle (`shorten_address`).
pub const ADDRESS_SHOWN: usize = 200;

/// `url` as the link warning shows it: all of it when it has at most `most` characters, else its beginning and its end
/// with "…" between them. It counts and cuts characters, never bytes, so no letter is cut in two, and the host at the
/// beginning and the end of the path both stay readable.
pub fn shorten_address(url: &str, most: usize) -> String {
    let all: Vec<char> = url.chars().collect();
    if all.len() <= most || most < 3 {
        return url.to_string();
    }
    let keep = most - 1;
    let (head, tail) = (keep - keep / 2, keep / 2);
    all[..head].iter().chain(std::iter::once(&'…')).chain(all[all.len() - tail..].iter()).collect()
}

/// The one place that opens an address in the browser. Every link goes through the warning first (`Message::OpenUrl`
/// asks, `Message::OpenUrlNow` calls this).
pub fn open_url(url: &str) {
    if !openable(url) {
        return;
    }
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(windows)]
    // Not through `cmd`, which would read "%C3%A9" in an address as a variable to put in.
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_web_addresses_are_opened() {
        assert!(openable("https://en.wikipedia.org/wiki/Motive_(band)"));
        assert!(openable("https://en.wikipedia.org/wiki/Beyonc%C3%A9"));
        for bad in ["https://x.example/?a=1&calc", "https://x.example/a b", "file:///etc/passwd", "https://x.example/\"", "https://x.example/\n"] {
            assert!(!openable(bad), "{bad}");
        }
    }

    #[test]
    fn a_long_address_loses_only_its_middle() {
        let short = "https://example.com/a";
        assert_eq!(shorten_address(short, ADDRESS_SHOWN), short);
        assert_eq!(shorten_address("abcdef", 6), "abcdef");
        let long = format!("https://example.com/{}/end", "é日".repeat(300));
        let shown = shorten_address(&long, 40);
        assert_eq!(shown.chars().count(), 40);
        assert!(shown.starts_with("https://example.com/"), "{shown}");
        assert!(shown.ends_with("日/end") || shown.ends_with("é日/end"), "{shown}");
        assert_eq!(shown.chars().filter(|c| *c == '…').count(), 1);
        // The odd and even cases keep the room they were given.
        assert_eq!(shorten_address("0123456789", 7).chars().count(), 7);
        assert_eq!(shorten_address("0123456789", 6).chars().count(), 6);
    }

    #[test]
    fn only_web_addresses_are_opened() {
        open_url("file:///etc/passwd");
        open_url("javascript:alert(1)");
    }
}
