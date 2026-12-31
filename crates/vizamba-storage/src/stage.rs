//! Where a library sync keeps what it has read so far, so a sync that is stopped (the window closed, the network gone)
//! can go on from the page it had reached instead of starting again.
//!
//! It is a database file of its own beside the library's (`vizamba.redb.sync`): the library the user sees is not touched
//! until the very end, a half-read sync cannot show a half library, and the file is deleted once the sync is stored, so
//! it never makes the library's own file grow. Pages are stored as they come, keyed by where they start, so the next
//! page to ask for is always known.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use redb::{Database, ReadableDatabase, TableDefinition};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::model::{Album, Artist, Song};
use crate::stored::{decode, encode, StoredAlbum, StoredArtist, StoredSong};

const PAGES: TableDefinition<&str, &[u8]> = TableDefinition::new("pages");
const KEY_META: &str = "meta";
const KEY_ARTISTS: &str = "artists";
const KEY_ALBUMS_DONE: &str = "done:albums";
const KEY_SONGS_DONE: &str = "done:songs";

/// How long a half-read sync stays worth going on with. Later, the library has probably moved on under it, so the
/// next sync starts again.
pub const RESUME_MAX_AGE_SECS: i64 = 6 * 60 * 60;

#[derive(Serialize, Deserialize)]
struct Meta {
    server: String,
    started: i64,
}

/// What an earlier, stopped sync already has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resume {
    pub artists_done: bool,
    /// Where the next page of albums starts, and whether the list ended.
    pub albums_next: u32,
    pub albums_done: bool,
    pub songs_next: u32,
    pub songs_done: bool,
}

impl Resume {
    /// True when anything of an earlier sync is kept.
    pub fn is_partial(&self) -> bool {
        self.artists_done || self.albums_next > 0 || self.songs_next > 0
    }
}

#[derive(Serialize, Deserialize)]
struct AlbumPage {
    albums: Vec<StoredAlbum>,
    created: Vec<(String, i64)>,
}

/// Every this many pages the write is made durable (flushed to the disk). The writes between are only kept in memory until
/// then: a program that is killed (not closed) loses at most this many pages, which the next sync asks for again.
const DURABLE_EVERY: u32 = 16;

pub struct SyncStage {
    db: Database,
    path: Option<PathBuf>,
    puts: AtomicU32,
}

fn page_key(kind: char, offset: u32) -> String {
    format!("{kind}:{offset:010}")
}

impl SyncStage {
    /// The stage file at `path` (made when missing).
    pub fn open(path: &Path) -> Result<SyncStage> {
        let db = Database::create(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        let stage = SyncStage { db, path: Some(path.to_path_buf()), puts: AtomicU32::new(0) };
        let write = stage.db.begin_write()?;
        write.open_table(PAGES)?;
        write.commit()?;
        Ok(stage)
    }

    /// A stage that lives only in memory (tests, and a fall-back when the file cannot be made).
    pub fn in_memory() -> Result<SyncStage> {
        let db = Database::builder().create_with_backend(redb::backends::InMemoryBackend::new())?;
        let stage = SyncStage { db, path: None, puts: AtomicU32::new(0) };
        let write = stage.db.begin_write()?;
        write.open_table(PAGES)?;
        write.commit()?;
        Ok(stage)
    }

    /// Start a sync from `server` at time `now` (seconds): what an earlier sync of the same server left, no older than
    /// `RESUME_MAX_AGE_SECS`, is kept and described; anything else is thrown away.
    pub fn begin(&self, server: &str, now: i64) -> Result<Resume> {
        let keep = {
            let read = self.db.begin_read()?;
            let table = read.open_table(PAGES)?;
            match table.get(KEY_META)? {
                Some(v) => decode::<Meta>(v.value()).is_ok_and(|m| m.server == server && (0..=RESUME_MAX_AGE_SECS).contains(&(now - m.started))),
                None => false,
            }
        };
        if !keep {
            self.reset(server, now)?;
            return Ok(Resume::default());
        }
        match self.resume() {
            // A page that cannot be read (written by another version, or damaged) would fail every sync until it aged out.
            Err(Error::Codec(_)) => {
                self.reset(server, now)?;
                Ok(Resume::default())
            }
            other => other,
        }
    }

    /// Where the kept pages end.
    fn resume(&self) -> Result<Resume> {
        let read = self.db.begin_read()?;
        let table = read.open_table(PAGES)?;
        let mut resume = Resume { artists_done: table.get(KEY_ARTISTS)?.is_some(), albums_done: table.get(KEY_ALBUMS_DONE)?.is_some(), songs_done: table.get(KEY_SONGS_DONE)?.is_some(), ..Resume::default() };
        // The next offset is where the last page begins plus its length.
        if let Some(row) = table.range("b:".."c:")?.next_back() {
            let (k, v) = row?;
            let start = k.value()[2..].parse::<u32>().unwrap_or(0);
            resume.albums_next = start + decode::<AlbumPage>(v.value())?.albums.len() as u32;
        }
        if let Some(row) = table.range("s:".."t:")?.next_back() {
            let (k, v) = row?;
            let start = k.value()[2..].parse::<u32>().unwrap_or(0);
            resume.songs_next = start + decode::<Vec<StoredSong>>(v.value())?.len() as u32;
        }
        Ok(resume)
    }

    /// Forget everything and mark a new sync of `server`.
    fn reset(&self, server: &str, now: i64) -> Result<()> {
        let write = self.db.begin_write()?;
        write.delete_table(PAGES)?;
        {
            let mut t = write.open_table(PAGES)?;
            t.insert(KEY_META, encode(&Meta { server: server.to_string(), started: now })?.as_slice())?;
        }
        write.commit()?;
        Ok(())
    }

    pub fn put_artists(&self, artists: &[Artist]) -> Result<()> {
        let rows: Vec<StoredArtist> = artists.iter().map(StoredArtist::from).collect();
        self.put(KEY_ARTISTS, &encode(&rows)?, true)
    }

    pub fn put_albums(&self, offset: u32, albums: &[Album], created: &HashMap<String, i64>) -> Result<()> {
        let page = AlbumPage { albums: albums.iter().map(StoredAlbum::from).collect(), created: created.iter().map(|(k, v)| (k.clone(), *v)).collect() };
        self.put(&page_key('b', offset), &encode(&page)?, self.nth_is_durable())
    }

    pub fn put_songs(&self, offset: u32, songs: &[Song]) -> Result<()> {
        let rows: Vec<StoredSong> = songs.iter().map(StoredSong::from).collect();
        self.put(&page_key('s', offset), &encode(&rows)?, self.nth_is_durable())
    }

    /// The albums, or the songs, have all been read (flushed at once, with everything before it).
    pub fn mark_albums_done(&self) -> Result<()> {
        self.put(KEY_ALBUMS_DONE, &[], true)
    }
    pub fn mark_songs_done(&self) -> Result<()> {
        self.put(KEY_SONGS_DONE, &[], true)
    }

    fn nth_is_durable(&self) -> bool {
        (self.puts.fetch_add(1, Ordering::Relaxed) + 1).is_multiple_of(DURABLE_EVERY)
    }

    /// A stage is only a way to save time: a write that is not flushed costs, at worst, the pages since the last flush, so a
    /// fsync for each of a thousand pages is not paid.
    fn put(&self, key: &str, bytes: &[u8], durable: bool) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(if durable { redb::Durability::Immediate } else { redb::Durability::None })?;
        write.open_table(PAGES)?.insert(key, bytes)?;
        write.commit()?;
        Ok(())
    }

    pub fn artists(&self) -> Result<Vec<Artist>> {
        let read = self.db.begin_read()?;
        let table = read.open_table(PAGES)?;
        Ok(match table.get(KEY_ARTISTS)? {
            Some(v) => decode::<Vec<StoredArtist>>(v.value())?.into_iter().map(Artist::from).collect(),
            None => Vec::new(),
        })
    }

    /// Every page of albums, in order, with the dates the server gave them.
    pub fn for_each_albums(&self, mut each: impl FnMut(Vec<Album>, HashMap<String, i64>) -> Result<()>) -> Result<()> {
        let read = self.db.begin_read()?;
        let table = read.open_table(PAGES)?;
        for row in table.range("b:".."c:")? {
            let (_, v) = row?;
            let page: AlbumPage = decode(v.value())?;
            each(page.albums.into_iter().map(Album::from).collect(), page.created.into_iter().collect())?;
        }
        Ok(())
    }

    /// Every page of songs, in order.
    pub fn for_each_songs(&self, mut each: impl FnMut(Vec<Song>) -> Result<()>) -> Result<()> {
        let read = self.db.begin_read()?;
        let table = read.open_table(PAGES)?;
        for row in table.range("s:".."t:")? {
            let (_, v) = row?;
            each(decode::<Vec<StoredSong>>(v.value())?.into_iter().map(Song::from).collect())?;
        }
        Ok(())
    }

    /// Throw everything away (the sync was stored), and delete the file.
    pub fn finish(self) {
        let path = self.path.clone();
        drop(self);
        if let Some(p) = path {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::tests::{album, artist, song as full_song};

    fn song(id: &str) -> Song {
        full_song(id, id, "An album", "al1", "An artist", 1)
    }

    #[test]
    fn a_stopped_sync_goes_on_where_it_stopped() {
        let stage = SyncStage::in_memory().unwrap();
        assert_eq!(stage.begin("https://m", 100).unwrap(), Resume::default());
        stage.put_artists(&[artist("ar1", "A")]).unwrap();
        stage.put_albums(0, &[album("al1", "One", "A", "ar1", 2000), album("al2", "Two", "A", "ar1", 2001)], &[("al1".to_string(), 5)].into()).unwrap();
        stage.put_songs(0, &[song("s1"), song("s2"), song("s3")]).unwrap();
        stage.put_songs(3, &[song("s4"), song("s5")]).unwrap();

        // The program is closed and opened again: the same server, soon after.
        let resume = stage.begin("https://m", 200).unwrap();
        assert!(resume.artists_done && resume.is_partial());
        assert_eq!((resume.albums_next, resume.albums_done), (2, false));
        assert_eq!((resume.songs_next, resume.songs_done), (5, false));

        let mut songs = Vec::new();
        stage.for_each_songs(|page| {
            songs.extend(page.into_iter().map(|s| s.id));
            Ok(())
        }).unwrap();
        assert_eq!(songs, ["s1", "s2", "s3", "s4", "s5"]);
        let mut created = HashMap::new();
        stage.for_each_albums(|_, c| {
            created.extend(c);
            Ok(())
        }).unwrap();
        assert_eq!(created, HashMap::from([("al1".to_string(), 5)]));
        assert_eq!(stage.artists().unwrap().len(), 1);
    }

    #[test]
    fn another_server_or_an_old_stage_starts_again() {
        let stage = SyncStage::in_memory().unwrap();
        stage.begin("https://m", 100).unwrap();
        stage.put_songs(0, &[song("s1")]).unwrap();
        assert_eq!(stage.begin("https://other", 150).unwrap(), Resume::default());
        stage.put_songs(0, &[song("s1")]).unwrap();
        assert_eq!(stage.begin("https://other", 150 + RESUME_MAX_AGE_SECS + 1).unwrap(), Resume::default());
        let mut n = 0;
        stage.for_each_songs(|p| {
            n += p.len();
            Ok(())
        }).unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn pages_come_back_in_order_past_nine_and_ten() {
        let stage = SyncStage::in_memory().unwrap();
        stage.begin("s", 0).unwrap();
        // 9 000 then 10 000 as offsets: a text order without padding would put 10 000 first.
        stage.put_songs(10_000, &[song("b")]).unwrap();
        stage.put_songs(9_000, &[song("a")]).unwrap();
        let mut ids = Vec::new();
        stage.for_each_songs(|p| {
            ids.extend(p.into_iter().map(|s| s.id));
            Ok(())
        }).unwrap();
        assert_eq!(ids, ["a", "b"]);
    }

    /// A sync that is killed (not closed: no drop, no flush on the way out) goes on from the last page that was flushed.
    #[test]
    fn a_killed_program_keeps_what_was_flushed() {
        const CHILD: &str = "VIZAMBA_STAGE_KILL_TEST";
        if let Ok(path) = std::env::var(CHILD) {
            // The child: stage 40 pages and die at once, like a process that is killed.
            let stage = SyncStage::open(Path::new(&path)).unwrap();
            stage.begin("srv", 100).unwrap();
            for n in 0..40u32 {
                stage.put_songs(n * 2, &[song(&format!("a{n}")), song(&format!("b{n}"))]).unwrap();
            }
            std::process::abort();
        }
        let dir = std::env::temp_dir().join(format!("vizamba-stage-kill-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("k.sync");
        let me = std::env::current_exe().unwrap();
        let status = std::process::Command::new(me)
            .args(["--exact", "stage::tests::a_killed_program_keeps_what_was_flushed", "--nocapture"])
            .env(CHILD, &path)
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(!status.success(), "the child was killed");
        let stage = SyncStage::open(&path).unwrap();
        let resume = stage.begin("srv", 200).unwrap();
        // 40 pages of 2 songs were written; every 16th was flushed, so at least 32 pages (64 songs) survive, never a torn one.
        assert!(resume.songs_next >= 2 * 2 * DURABLE_EVERY && resume.songs_next <= 80, "{resume:?}");
        let mut n = 0;
        stage
            .for_each_songs(|p| {
                n += p.len() as u32;
                Ok(())
            })
            .unwrap();
        assert_eq!(n, resume.songs_next);
        drop(stage);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finishing_removes_the_file() {
        let dir = std::env::temp_dir().join(format!("vizamba-stage-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.sync");
        let stage = SyncStage::open(&path).unwrap();
        stage.begin("s", 0).unwrap();
        assert!(path.exists());
        stage.finish();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod speed {
    use super::*;

    /// Not a check, a measure: what staging 100 000 songs in pages of 500 costs on its own (run with `--nocapture`).
    #[test]
    #[ignore = "a measure, not a test"]
    fn what_staging_costs() {
        let dir = std::env::temp_dir().join(format!("vizamba-stage-speed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let stage = SyncStage::open(&dir.join("s.sync")).unwrap();
        stage.begin("s", 0).unwrap();
        let songs: Vec<Song> = (0..500).map(|i| crate::snapshot::tests::song(&format!("s{i}"), "A title of a song", "An album", "al1", "An artist", 1)).collect();
        let t = std::time::Instant::now();
        for n in 0..200u32 {
            stage.put_songs(n * 500, &songs).unwrap();
        }
        println!("200 pages of 500 songs staged in {:?}", t.elapsed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_page_starts_the_sync_afresh() {
        let stage = SyncStage::in_memory().unwrap();
        stage.begin("https://music.example.com", 100).unwrap();
        stage.put(&page_key('s', 0), &[0xff; 9], true).unwrap();
        assert_eq!(stage.begin("https://music.example.com", 101).unwrap().songs_next, 0);
        let mut songs = 0;
        stage.for_each_songs(|page| {
            songs += page.len();
            Ok(())
        })
        .unwrap();
        assert_eq!(songs, 0);
    }
}
