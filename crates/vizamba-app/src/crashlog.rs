//! Why the program stopped, written into the log file (Settings > Advanced > Save the log). A built copy aborts on a panic,
//! its log lines end there, and on Windows it has no terminal. It is written without the logger, which starts late and may
//! be what stopped.

use std::io::Write;
use std::path::{Path, PathBuf};

/// One entry for the log file: when (seconds since 1970, UTC), which version on which system, and what happened.
pub fn entry(at: u64, version: &str, system: &str, what: &str) -> String {
    let (day, secs) = (crate::civil_date(at / 86_400), at % 86_400);
    let what = vizamba_core::redact::redact(what);
    format!("[{day}T{:02}:{:02}:{:02}Z CRASH vizamba] Vizamba {version} on {system}: {what}\n", secs / 3600, secs / 60 % 60, secs % 60)
}

/// What a panic says: the thread, the place in the source and its message.
pub fn panicked(thread: &str, place: Option<(&str, u32)>, message: &str) -> String {
    let place = place.map(|(file, line)| format!(" at {file}:{line}")).unwrap_or_default();
    format!("thread \"{thread}\" panicked{place}: {message}")
}

/// Add `text` at the end of the file at `path`, making its folder if needed. It never fails loudly: it runs while the
/// program is already stopping.
pub fn append(path: &Path, text: &str) {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// Write down that the program is stopping, and why.
pub fn record(path: &Path, version: &str, what: &str) {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    append(path, &entry(at, version, std::env::consts::OS, what));
}

/// From now on every panic, on any thread, is written down before the usual message in the terminal.
pub fn install(path: PathBuf, version: &'static str) {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info.payload().downcast_ref::<&str>().copied().or_else(|| info.payload().downcast_ref::<String>().map(String::as_str)).unwrap_or("no message");
        let thread = std::thread::current();
        record(&path, version, &panicked(thread.name().unwrap_or("unnamed"), info.location().map(|l| (l.file(), l.line())), message));
        usual(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_says_when_which_version_where_and_what() {
        let e = entry(1_795_788_191, "1.2.3f.4", "linux", "it broke");
        assert_eq!(e, "[2026-11-27T14:03:11Z CRASH vizamba] Vizamba 1.2.3f.4 on linux: it broke\n");
    }

    #[test]
    fn an_entry_keeps_addresses_and_secrets_out() {
        let e = entry(0, "1", "linux", "GET https://music.example.com/rest?t=abc123 failed, password: hunter2");
        for secret in ["music.example.com", "abc123", "hunter2"] {
            assert!(!e.contains(secret), "{secret} is in {e}");
        }
        assert!(e.contains("failed"));
    }

    #[test]
    fn a_panic_names_its_thread_place_and_message() {
        assert_eq!(panicked("vizamba-db", Some(("src/main.rs", 42)), "index out of bounds"), "thread \"vizamba-db\" panicked at src/main.rs:42: index out of bounds");
        assert_eq!(panicked("main", None, "boom"), "thread \"main\" panicked: boom");
    }

    #[test]
    fn appending_makes_the_folder_and_keeps_what_was_there() {
        let dir = std::env::temp_dir().join(format!("vizamba-crashlog-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("deeper").join("vizamba.log");
        append(&path, "first\n");
        append(&path, "second\n");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(text, "first\nsecond\n");
    }
}
