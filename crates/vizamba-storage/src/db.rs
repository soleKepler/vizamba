//! The database file: opening it, the schema version, and the table definitions.

use std::path::Path;
use std::sync::Arc;

use redb::{Database, MultimapTableDefinition, ReadableDatabase, TableDefinition};

use crate::error::{Error, Result};

/// The schema this build writes. Raise it when a stored format changes and add the
/// step to `migrate`.
pub const SCHEMA_VERSION: u32 = 1;


pub(crate) const META: TableDefinition<&str, &[u8]> = TableDefinition::new("meta");

// Library mirror.
pub(crate) const ARTISTS: TableDefinition<&str, &[u8]> = TableDefinition::new("artists");
pub(crate) const ALBUMS: TableDefinition<&str, &[u8]> = TableDefinition::new("albums");
pub(crate) const SONGS: TableDefinition<&str, &[u8]> = TableDefinition::new("songs");
pub(crate) const PLAYLISTS: TableDefinition<&str, &[u8]> = TableDefinition::new("playlists");
pub(crate) const FAVOURITES: TableDefinition<&str, ()> = TableDefinition::new("favourites");
/// Measured loudness is kept apart: it is not rebuilt by a sync.
pub(crate) const LOUDNESS: TableDefinition<&str, &[u8]> = TableDefinition::new("loudness");
pub(crate) const VOCALS: TableDefinition<&str, &[u8]> = TableDefinition::new("vocals");
/// Smart fade's measure of a song: its version, then four little-endian u32 (milliseconds).
pub(crate) const EDGES: TableDefinition<&str, &[u8]> = TableDefinition::new("edges");
/// The lyrics of the library's songs, for searching them (see `lyricsidx`).
pub(crate) const LYRICS_INDEX: TableDefinition<&str, &[u8]> = TableDefinition::new("lyrics_index");
pub(crate) const VOCAL_TRACKS: TableDefinition<&str, &[u8]> = TableDefinition::new("vocal_tracks");
// Indexes (written in the same transaction as the records they point at).
pub(crate) const ALBUMS_BY_ARTIST: MultimapTableDefinition<&str, &str> = MultimapTableDefinition::new("albums_by_artist");
/// (album id, disc and track, song id): a range over one album is in track order.
pub(crate) const SONGS_BY_ALBUM: TableDefinition<(&str, u32, &str), ()> = TableDefinition::new("songs_by_album");
pub(crate) const ALBUMS_BY_GENRE: MultimapTableDefinition<&str, &str> = MultimapTableDefinition::new("albums_by_genre");

// The user's own files and what is kept about them: a sync and a clear never touch these.
pub(crate) const LOCAL_FILES: TableDefinition<&str, &[u8]> = TableDefinition::new("local_files");
pub(crate) const LOCAL_FAVOURITES: TableDefinition<&str, ()> = TableDefinition::new("local_favourites");
pub(crate) const LOCAL_PLAYLISTS: TableDefinition<&str, &[u8]> = TableDefinition::new("local_playlists");
/// When the server added each album, in seconds since the Unix epoch.
pub(crate) const ALBUM_CREATED: TableDefinition<&str, i64> = TableDefinition::new("album_created");

// Queue.
pub(crate) const QUEUE_ENTRIES: TableDefinition<u64, &[u8]> = TableDefinition::new("queue_entries");
pub(crate) const QUEUE_STATE: TableDefinition<&str, &[u8]> = TableDefinition::new("queue_state");

// Cache index.
pub(crate) const CACHE_ENTRIES: TableDefinition<&str, &[u8]> = TableDefinition::new("cache_entries");
/// (last access in ms, key): iterating from the start gives the least recently used first.
pub(crate) const CACHE_BY_ACCESS: TableDefinition<(u64, &str), ()> = TableDefinition::new("cache_by_access");
pub(crate) const OFFLINE_ALBUMS: TableDefinition<&str, &[u8]> = TableDefinition::new("offline_albums");

// Pins and unsent plays.
pub(crate) const PINS: TableDefinition<(u8, &str), &[u8]> = TableDefinition::new("pins");
/// Local play counts: song id -> how often it was played, and when last.
pub(crate) const PLAYS: TableDefinition<&str, &[u8]> = TableDefinition::new("plays");
pub(crate) const PENDING_SCROBBLES: TableDefinition<(u64, &str), ()> = TableDefinition::new("pending_scrobbles");

pub(crate) const KEY_SCHEMA: &str = "schema_version";
pub(crate) const KEY_LAST_SYNC: &str = "last_sync";
pub(crate) const KEY_LIBRARY_URL: &str = "library_url";
pub(crate) const KEY_LEGACY_IMPORTED: &str = "legacy_imported";

/// Is the database at `path` held by a running program? No table is made or changed.
pub fn in_use(path: &Path) -> bool {
    matches!(Database::open(path).map_err(Error::from), Err(Error::AlreadyOpen))
}

/// The one database of the process. Cheap to clone; every repo shares the same handle.
#[derive(Clone)]
pub struct Storage {
    pub(crate) db: Arc<Database>,
    /// The database file (none for one in memory).
    path: Option<std::path::PathBuf>,
}

impl Storage {
    /// Open (creating if needed) the database at `path`, and bring it to the current schema.
    /// Fails with [`Error::AlreadyOpen`] when another Vizamba has it open.
    pub fn open(path: &Path) -> Result<Storage> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let db = Database::create(path)?;
        let storage = Storage { db: Arc::new(db), path: Some(path.to_path_buf()) };
        storage.create_tables()?;
        storage.migrate()?;
        Ok(storage)
    }

    /// Where a library sync keeps what it has read so far (a file beside the database; in memory for a database that
    /// lives there).
    pub fn sync_stage(&self) -> Result<crate::stage::SyncStage> {
        match &self.path {
            Some(p) => {
                let mut name = p.as_os_str().to_owned();
                name.push(".sync");
                let path = std::path::Path::new(&name);
                match crate::stage::SyncStage::open(path) {
                    // It holds only what the server sent, to go on from: a damaged one is thrown away and started again.
                    Err(e) if !matches!(e, Error::AlreadyOpen) => {
                        std::fs::remove_file(path).map_err(|_| e)?;
                        crate::stage::SyncStage::open(path)
                    }
                    opened => opened,
                }
            }
            None => crate::stage::SyncStage::in_memory(),
        }
    }

    /// Delete what a stopped sync left (the library was thrown away or its server changed, so it is of no use and holds the
    /// old library's names).
    pub fn discard_sync_stage(&self) {
        if let Some(p) = &self.path {
            let mut name = p.as_os_str().to_owned();
            name.push(".sync");
            let _ = std::fs::remove_file(std::path::Path::new(&name));
        }
    }

    /// A database that lives only in memory (tests).
    #[cfg(test)]
    pub(crate) fn in_memory() -> Result<Storage> {
        let backend = redb::backends::InMemoryBackend::new();
        let db = Database::builder().create_with_backend(backend)?;
        let storage = Storage { db: Arc::new(db), path: None };
        storage.create_tables()?;
        storage.migrate()?;
        Ok(storage)
    }

    /// Make sure every table exists, so reads never have to cope with a missing one.
    fn create_tables(&self) -> Result<()> {
        let write = self.db.begin_write()?;
        write.open_table(META)?;
        write.open_table(ARTISTS)?;
        write.open_table(ALBUMS)?;
        write.open_table(SONGS)?;
        write.open_table(PLAYLISTS)?;
        write.open_table(FAVOURITES)?;
        write.open_table(LOUDNESS)?;
        write.open_table(VOCALS)?;
        write.open_table(EDGES)?;
        write.open_table(VOCAL_TRACKS)?;
        write.open_table(LYRICS_INDEX)?;
        write.open_multimap_table(ALBUMS_BY_ARTIST)?;
        write.open_table(SONGS_BY_ALBUM)?;
        write.open_multimap_table(ALBUMS_BY_GENRE)?;
        write.open_table(QUEUE_ENTRIES)?;
        write.open_table(QUEUE_STATE)?;
        write.open_table(CACHE_ENTRIES)?;
        write.open_table(CACHE_BY_ACCESS)?;
        write.open_table(OFFLINE_ALBUMS)?;
        write.open_table(PINS)?;
        write.open_table(PENDING_SCROBBLES)?;
        write.open_table(PLAYS)?;
        write.open_table(LOCAL_FILES)?;
        write.open_table(LOCAL_FAVOURITES)?;
        write.open_table(LOCAL_PLAYLISTS)?;
        write.open_table(ALBUM_CREATED)?;
        write.commit()?;
        Ok(())
    }

    pub fn schema_version(&self) -> Result<u32> {
        let read = self.db.begin_read()?;
        let table = match read.open_table(META) {
            Ok(t) => t,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(0),
            Err(e) => return Err(e.into()),
        };
        Ok(table
            .get(KEY_SCHEMA)?
            .and_then(|v| <[u8; 4]>::try_from(v.value()).ok())
            .map(u32::from_le_bytes)
            .unwrap_or(0))
    }

    /// Upgrade older data to `SCHEMA_VERSION`, one version at a time. A database from a
    /// *newer* build is refused rather than risk damaging it.
    fn migrate(&self) -> Result<()> {
        let found = self.schema_version()?;
        if found > SCHEMA_VERSION {
            return Err(Error::NewerSchema { found, known: SCHEMA_VERSION });
        }
        // No upgrade steps exist yet: a database with no version stamp (0) has the same layout as
        // version 1. When a stored format changes, convert the old records here, one
        // `if version == N { ... }` step per version, so any older database reaches the current one.
        for _version in found..SCHEMA_VERSION {}
        if found != SCHEMA_VERSION {
            let write = self.db.begin_write()?;
            {
                let mut meta = write.open_table(META)?;
                meta.insert(KEY_SCHEMA, SCHEMA_VERSION.to_le_bytes().as_slice())?;
            }
            write.commit()?;
        }
        Ok(())
    }

    pub(crate) fn meta_get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let read = self.db.begin_read()?;
        let table = match read.open_table(META) {
            Ok(t) => t,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        Ok(table.get(key)?.map(|v| v.value().to_vec()))
    }

    pub(crate) fn meta_set(&self, key: &str, value: &[u8]) -> Result<()> {
        let write = self.db.begin_write()?;
        {
            let mut meta = write.open_table(META)?;
            meta.insert(key, value)?;
        }
        write.commit()?;
        Ok(())
    }

    /// Has the one-time import of the old files already run?
    pub fn legacy_imported(&self) -> Result<bool> {
        Ok(self.meta_get(KEY_LEGACY_IMPORTED)?.is_some())
    }

    pub fn mark_legacy_imported(&self) -> Result<()> {
        self.meta_set(KEY_LEGACY_IMPORTED, &[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sg-db-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("db.redb")
    }

    fn set_version(s: &Storage, v: u32) {
        let w = s.db.begin_write().unwrap();
        w.open_table(META).unwrap().insert(KEY_SCHEMA, v.to_le_bytes().as_slice()).unwrap();
        w.commit().unwrap();
    }

    #[test]
    fn a_new_database_gets_the_current_schema_version() {
        let s = Storage::in_memory().unwrap();
        assert_eq!(s.schema_version().unwrap(), SCHEMA_VERSION);
    }

    #[test]
    fn an_older_database_is_brought_up_to_date_on_open() {
        let path = temp("older");
        {
            let s = Storage::open(&path).unwrap();
            set_version(&s, 0); // as if written before versions existed
        }
        assert_eq!(Storage::open(&path).unwrap().schema_version().unwrap(), SCHEMA_VERSION);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_database_from_a_newer_build_is_refused_untouched() {
        let path = temp("newer");
        {
            let s = Storage::open(&path).unwrap();
            set_version(&s, SCHEMA_VERSION + 1);
        }
        match Storage::open(&path) {
            Err(Error::NewerSchema { found, known }) => assert_eq!((found, known), (SCHEMA_VERSION + 1, SCHEMA_VERSION)),
            other => panic!("expected NewerSchema, got {:?}", other.err()),
        }
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_second_open_of_the_same_file_reports_already_open() {
        let path = temp("lock");
        let first = Storage::open(&path).unwrap();
        assert!(matches!(Storage::open(&path), Err(Error::AlreadyOpen)));
        drop(first);
        assert!(Storage::open(&path).is_ok()); // free again once the first is closed
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn the_legacy_import_flag_is_remembered() {
        let s = Storage::in_memory().unwrap();
        assert!(!s.legacy_imported().unwrap());
        s.mark_legacy_imported().unwrap();
        assert!(s.legacy_imported().unwrap());
    }

    #[test]
    fn a_damaged_sync_file_is_started_again() {
        let dir = std::env::temp_dir().join(format!("sg-db-{}-damaged-stage", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let storage = Storage::open(&dir.join("db")).unwrap();
        std::fs::write(dir.join("db.sync"), b"not a database, and longer than any header it could be taken for").unwrap();
        assert!(storage.sync_stage().is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
