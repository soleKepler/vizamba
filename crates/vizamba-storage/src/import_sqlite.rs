//! One-time importer for the old SQLite database (`library.db`).
//!
//! Only the measured loudness is worth carrying over: it is the one thing in there that
//! cannot be rebuilt from the server. The library mirror is *not* imported; the app runs a
//! full sync instead. The old file is renamed to `library.sqlite.bak`, never deleted.
//!
//! Built only with the `sqlite-import` feature, so a release without it has no SQLite at all.
//! Delete this file (and the feature) once nobody is upgrading from the SQLite versions.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use crate::db::Storage;
use crate::error::{Error, Result};

/// What was brought over.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub loudness: usize,
}

fn import_err(e: rusqlite::Error) -> Error {
    Error::Import(e.to_string())
}

/// Copy the loudness table of the old database into `storage`, then rename the old file.
pub fn import_old_library(storage: &Storage, old: &Path) -> Result<ImportReport> {
    let mut report = ImportReport::default();
    {
        let conn = Connection::open_with_flags(old, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(import_err)?;
        let has_table: bool = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'loudness'", [], |r| r.get::<_, i64>(0))
            .map_err(import_err)?
            > 0;
        if has_table {
            let mut st = conn.prepare("SELECT song_id, lufs, peak FROM loudness").map_err(import_err)?;
            let rows = st
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f32>(1)?, r.get::<_, f32>(2)?)))
                .map_err(import_err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(import_err)?;
            report.loudness = rows.len();
            storage.library().set_loudness_many(&rows)?;
        }
    } // the connection is closed before the file is renamed
    std::fs::rename(old, old.with_extension("sqlite.bak"))?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An old database as the SQLite versions of Vizamba wrote it.
    fn old_database(path: &Path) {
        let c = Connection::open(path).unwrap();
        c.execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE artists (id TEXT PRIMARY KEY, name TEXT NOT NULL, album_count INTEGER, cover_art TEXT);
             CREATE TABLE albums (id TEXT PRIMARY KEY, name TEXT NOT NULL, artist TEXT, artist_id TEXT, year INTEGER,
                                  song_count INTEGER, duration INTEGER, cover_art TEXT);
             CREATE TABLE songs (id TEXT PRIMARY KEY, title TEXT NOT NULL);
             CREATE TABLE loudness (song_id TEXT PRIMARY KEY, lufs REAL NOT NULL, peak REAL NOT NULL);
             INSERT INTO artists VALUES ('ar1', 'Aurora Lane', 3, NULL);
             INSERT INTO songs VALUES ('s1', 'Night Drive');
             INSERT INTO loudness VALUES ('s1', -9.5, 0.98), ('s2', -12.0, 0.7);
             INSERT INTO meta VALUES ('last_sync', '1700000000');",
        )
        .unwrap();
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sg-import-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn loudness_comes_over_the_mirror_does_not_and_the_old_file_is_kept() {
        let dir = temp("ok");
        let old = dir.join("library.db");
        old_database(&old);
        let s = Storage::open(&dir.join("new.redb")).unwrap();
        let report = import_old_library(&s, &old).unwrap();
        assert_eq!(report, ImportReport { loudness: 2 });
        assert_eq!(s.library().loudness("s1").unwrap(), Some((-9.5, 0.98)));
        assert_eq!(s.library().loudness("s2").unwrap(), Some((-12.0, 0.7)));
        // Not imported: the app resyncs from the server.
        let snap = s.library().snapshot().unwrap();
        assert!(snap.is_empty() && snap.last_sync.is_none());
        assert!(!old.exists() && dir.join("library.sqlite.bak").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_database_without_loudness_or_a_broken_file_is_handled() {
        let dir = temp("odd");
        let s = Storage::open(&dir.join("new.redb")).unwrap();
        let bare = dir.join("bare.db");
        Connection::open(&bare).unwrap().execute_batch("CREATE TABLE songs (id TEXT);").unwrap();
        assert_eq!(import_old_library(&s, &bare).unwrap(), ImportReport { loudness: 0 });
        let broken = dir.join("broken.db");
        std::fs::write(&broken, "this is not a database").unwrap();
        assert!(import_old_library(&s, &broken).is_err());
        assert!(broken.exists()); // a failed import leaves the file where it was
        std::fs::remove_dir_all(&dir).ok();
    }
}
