//! One-time import of what older versions kept in plain files.
//!
//! Before the database, Vizamba wrote kept albums to `offline.json`, unsent plays to
//! `pending_scrobbles.json` and pins into `settings.json`. On the first start with the
//! database these are copied in and the old files renamed to `*.bak` (never deleted). This
//! whole module can be removed once nobody is upgrading from those versions.

use std::path::Path;

use serde::Deserialize;
use vizamba_storage::model::{OfflineAlbum, PendingScrobble, Pin, PinKind};
use vizamba_storage::Storage;

use crate::settings::LegacyPin;

#[derive(Deserialize)]
struct OldOffline {
    id: String,
    name: String,
    songs: Vec<(String, Option<String>)>,
}

/// What was imported (for a note in the log and for tests).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub kept_albums: usize,
    pub unsent_plays: usize,
    pub pins: usize,
}

fn rename_to_bak(path: &Path) {
    let mut bak = path.as_os_str().to_owned();
    bak.push(".bak");
    let _ = std::fs::rename(path, bak);
}

fn kind_from(name: &str) -> Option<PinKind> {
    match name {
        "Artist" => Some(PinKind::Artist),
        "Album" => Some(PinKind::Album),
        "Playlist" => Some(PinKind::Playlist),
        _ => None,
    }
}

/// Import the old files in `dir` (and the pins read from the old `settings.json`), once.
pub fn import(storage: &Storage, dir: &Path, old_pins: &[LegacyPin]) -> Report {
    let mut report = Report::default();
    if storage.legacy_imported().unwrap_or(true) {
        return report;
    }

    let offline = dir.join("offline.json");
    if let Some(albums) = std::fs::read_to_string(&offline).ok().and_then(|t| serde_json::from_str::<Vec<OldOffline>>(&t).ok()) {
        for a in albums {
            let album = OfflineAlbum { id: a.id, name: a.name, songs: a.songs };
            if storage.cache().put_offline_album(&album).is_ok() {
                report.kept_albums += 1;
            }
        }
    }
    if offline.exists() {
        rename_to_bak(&offline);
    }

    let pending = dir.join("pending_scrobbles.json");
    if let Some(plays) = std::fs::read_to_string(&pending).ok().and_then(|t| serde_json::from_str::<Vec<(String, i64)>>(&t).ok()) {
        for (song_id, at) in plays {
            if storage.state().add_scrobble(&PendingScrobble { song_id, started_ms: at.max(0) as u64 }).is_ok() {
                report.unsent_plays += 1;
            }
        }
    }
    if pending.exists() {
        rename_to_bak(&pending);
    }

    for p in old_pins {
        if let Some(kind) = kind_from(&p.kind) {
            let pin = Pin { kind, id: p.id.clone(), name: p.name.clone() };
            if storage.state().toggle_pin(&pin).unwrap_or(false) {
                report.pins += 1;
            }
        }
    }

    // The old SQLite file is handled by the storage crate's importer (when built in).
    #[cfg(feature = "sqlite-import")]
    {
        let old = dir.join("library.db");
        if old.exists() {
            if let Err(e) = vizamba_storage::import_sqlite::import_old_library(storage, &old) {
                eprintln!("could not import the old library database: {e}");
            }
        }
    }

    let _ = storage.mark_legacy_imported();
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sg-legacy-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn storage(dir: &Path) -> Storage {
        Storage::open(&dir.join("test.redb")).unwrap()
    }

    #[test]
    fn old_files_are_imported_once_and_kept_as_backups() {
        let dir = temp("import");
        std::fs::write(dir.join("offline.json"), r#"[{"id":"al1","name":"Neon Hours","songs":[["s1","flac"],["s2",null]]}]"#).unwrap();
        std::fs::write(dir.join("pending_scrobbles.json"), r#"[["s9", 1700000000000]]"#).unwrap();
        let s = storage(&dir);
        let pins = vec![
            LegacyPin { kind: "Album".into(), id: "al1".into(), name: "Neon Hours".into() },
            LegacyPin { kind: "Nonsense".into(), id: "x".into(), name: "x".into() },
        ];
        let report = import(&s, &dir, &pins);
        assert_eq!(report, Report { kept_albums: 1, unsent_plays: 1, pins: 1 });
        assert_eq!(s.cache().offline_albums().unwrap()[0].songs.len(), 2);
        assert_eq!(s.state().pending_scrobbles().unwrap()[0].song_id, "s9");
        assert_eq!(s.state().pins().unwrap()[0].name, "Neon Hours");
        assert!(!dir.join("offline.json").exists() && dir.join("offline.json.bak").exists());
        assert!(dir.join("pending_scrobbles.json.bak").exists());
        // A second start imports nothing, even if the files are put back.
        std::fs::write(dir.join("offline.json"), r#"[{"id":"x","name":"X","songs":[]}]"#).unwrap();
        assert_eq!(import(&s, &dir, &pins), Report::default());
        assert_eq!(s.cache().offline_albums().unwrap().len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn damaged_old_files_do_not_stop_the_import() {
        let dir = temp("damaged");
        std::fs::write(dir.join("offline.json"), "garbage").unwrap();
        let s = storage(&dir);
        assert_eq!(import(&s, &dir, &[]), Report::default());
        assert!(dir.join("offline.json.bak").exists()); // kept, not deleted
        assert!(s.legacy_imported().unwrap());
        std::fs::remove_dir_all(&dir).ok();
    }
}
