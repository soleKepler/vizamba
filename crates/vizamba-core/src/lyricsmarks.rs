//! The lyrics a user took away from a song (a wrong match): lyrics of that kind are neither shown nor asked for until the user
//! brings them back. One empty file per song and kind, next to wherever the app keeps its lyrics. The server's own lyrics are
//! only hidden on this device; nothing on the server changes.

use std::path::{Path, PathBuf};

use crate::download::safe_file_stem;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// What the music server holds.
    Server,
    /// What was looked up on the internet.
    Online,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Removed {
    pub server: bool,
    pub online: bool,
}

impl Removed {
    pub fn any(self) -> bool {
        self.server || self.online
    }
}

fn path(dir: &Path, key: &str, kind: Kind) -> PathBuf {
    let end = match kind {
        Kind::Server => "no-server",
        Kind::Online => "no-online",
    };
    dir.join(format!("{}.{end}", safe_file_stem(key)))
}

pub fn removed(dir: &Path, key: &str) -> Removed {
    Removed { server: path(dir, key, Kind::Server).exists(), online: path(dir, key, Kind::Online).exists() }
}

pub fn remove(dir: &Path, key: &str, kind: Kind) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(path(dir, key, kind), b"")
}

pub fn bring_back(dir: &Path, key: &str) -> std::io::Result<()> {
    for kind in [Kind::Server, Kind::Online] {
        match std::fs::remove_file(path(dir, key, kind)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_taken_away_stays_away_until_it_is_brought_back() {
        let dir = std::env::temp_dir().join(format!("sg-lyricsmarks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(removed(&dir, "song/1"), Removed::default());
        bring_back(&dir, "song/1").unwrap();
        remove(&dir, "song/1", Kind::Online).unwrap();
        assert_eq!(removed(&dir, "song/1"), Removed { server: false, online: true });
        remove(&dir, "song/1", Kind::Server).unwrap();
        assert!(removed(&dir, "song/1").server && !removed(&dir, "song/2").any());
        bring_back(&dir, "song/1").unwrap();
        assert!(!removed(&dir, "song/1").any());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
