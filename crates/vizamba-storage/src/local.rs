//! Songs from the user's own files: their ids, and what is kept about them.
//!
//! They live in tables of their own, which a sync, a change of server and DISCONNECT never touch.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use redb::{Durability, ReadableDatabase, ReadableTable};

use crate::db::*;
use crate::error::Result;
use crate::library::{assemble, LibraryRepo};
use crate::model::{Album, Artist, PlaylistContents, Song};
use crate::snapshot::LibrarySnapshot;
use crate::stored::{decode, encode, StoredLocalFile, StoredPlaylist};
use crate::textmatch::fold;

/// One file of the user's own, as the last scan read it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LocalFile {
    /// Where it is: the path on the computer, the address on the phone.
    pub key: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    /// Its picture in the cover folder.
    pub cover: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<u32>,
    pub secs: u32,
    /// When the file was last changed, in seconds since the Unix epoch.
    pub modified: i64,
}

/// What a local id travels inside: a pin, a suggestion, an addition to a party's queue.
const CARRIERS: [&str; 5] = ["album:", "artist:", "playlist:", "add:", "drop:"];

/// Is this the id of something that exists only on this device? Such an id never goes to a server.
pub fn is_local(id: &str) -> bool {
    let mut id = id;
    while let Some(rest) = CARRIERS.iter().find_map(|c| id.strip_prefix(c)) {
        id = rest;
    }
    id.starts_with("local:") || id.starts_with("local-")
}

/// The song id of the file at `key`: the same file keeps it from one scan to the next.
pub fn local_song_id(key: &str) -> String {
    format!("local:s:{:x}", md5::compute(key))
}

/// The id of a playlist made on this device.
pub fn local_playlist_id(now_ms: u64) -> String {
    format!("local:p:{now_ms}")
}

/// A tag with something in it.
fn tag(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|v| !v.is_empty())
}

/// The artists of the library by folded name, growing by a local one when a name is new.
struct Names<'a> {
    artists: &'a mut Vec<Artist>,
    by_name: HashMap<String, usize>,
    /// May a new artist or album be made? Not for songs kept apart.
    add: bool,
}

impl Names<'_> {
    fn id_of(&mut self, name: &str) -> Option<String> {
        let key = fold(name);
        if key.is_empty() {
            return None;
        }
        if let Some(&i) = self.by_name.get(&key) {
            return Some(self.artists[i].id.clone());
        }
        if !self.add {
            return None;
        }
        let id = format!("local:a:{:x}", md5::compute(&key));
        self.by_name.insert(key, self.artists.len());
        self.artists.push(Artist { id: id.clone(), name: name.into(), album_count: Some(0), cover_art: None });
        Some(id)
    }

    fn count_album(&mut self, artist_id: &str) {
        if let Some(n) = self.artists.iter_mut().find(|a| a.id == artist_id).and_then(|a| a.album_count.as_mut()) {
            *n += 1;
        }
    }
}

/// The songs these files are, each filed under the artist and album of the same name (case and
/// accents aside). With `add`, a name the library lacks becomes a local artist or album and the
/// joined albums count the new songs; without it the library is left as it is. A file without a
/// tag gets no artist or album made up for it.
fn file_songs(artists: &mut Vec<Artist>, albums: &mut Vec<Album>, files: &[LocalFile], add: bool) -> Vec<Song> {
    let mut by_name = HashMap::new();
    for (i, a) in artists.iter().enumerate() {
        by_name.entry(fold(&a.name)).or_insert(i);
    }
    let mut by_album = HashMap::new();
    for (i, a) in albums.iter().enumerate() {
        by_album.entry((fold(a.artist.as_deref().unwrap_or("")), fold(&a.name))).or_insert(i);
    }
    let mut names = Names { artists, by_name, add };
    let mut songs = Vec::with_capacity(files.len());
    for f in files {
        let artist = tag(&f.artist);
        let artist_id = artist.and_then(|a| names.id_of(a));
        let album = tag(&f.album);
        let album_id = album.and_then(|name| {
            let owner = tag(&f.album_artist).or(artist);
            let key = (fold(owner.unwrap_or("")), fold(name));
            if let Some(&i) = by_album.get(&key) {
                let found = &mut albums[i];
                if add {
                    found.song_count = found.song_count.map(|n| n + 1);
                    found.duration = found.duration.map(|d| d + f.secs);
                    found.year = found.year.or(f.year);
                    found.cover_art = found.cover_art.take().or_else(|| f.cover.clone());
                }
                return Some(found.id.clone());
            }
            if !add {
                return None;
            }
            let artist_id = owner.and_then(|o| names.id_of(o));
            if let Some(id) = &artist_id {
                names.count_album(id);
            }
            let id = format!("local:b:{:x}", md5::compute(format!("{}\0{}", key.0, key.1)));
            by_album.insert(key, albums.len());
            albums.push(Album {
                id: id.clone(),
                name: name.into(),
                artist: owner.map(Into::into),
                artist_id,
                year: f.year,
                song_count: Some(1),
                duration: Some(f.secs),
                cover_art: f.cover.clone(),
                artists: Vec::new(),
            });
            Some(id)
        });
        songs.push(Song {
            id: local_song_id(&f.key),
            title: f.title.clone(),
            album: album.map(Into::into),
            album_id,
            artist: artist.map(Into::into),
            artist_id,
            track: f.track,
            disc_number: f.disc,
            year: f.year,
            genre: f.genre.clone(),
            duration: Some(f.secs).filter(|&s| s > 0),
            cover_art: f.cover.clone(),
            suffix: Path::new(&f.key).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase),
            bit_rate: None,
            size: None,
            replay_gain: None,
            artists: Vec::new(),
            user_rating: None,
        });
    }
    songs
}

impl LibraryRepo {
    /// The library as it is shown: the server's mirror with this device's favourites and
    /// playlists, and its songs among the server's (`include_local`) or found by id only.
    pub fn snapshot_with(&self, include_local: bool) -> Result<LibrarySnapshot> {
        let mut data = self.mirror()?;
        let files = self.local_files()?;
        let local = file_songs(&mut data.artists, &mut data.albums, &files, include_local);
        let keys = files.iter().map(|f| (local_song_id(&f.key), f.key.clone())).collect();
        let times = files.iter().map(|f| (local_song_id(&f.key), f.modified)).collect();
        data.favourites.extend(self.local_favourites()?);
        data.playlists.extend(self.local_playlists()?);
        let aside = if include_local {
            data.songs.extend(local);
            Vec::new()
        } else {
            local
        };
        Ok(assemble(data, self.last_sync()?).with_local(keys, aside).with_added(self.album_created()?, &times))
    }

    /// Replace the list of local files with what a scan found. Favourites, playlists and
    /// play counts of files that are gone are kept, for when they come back.
    pub fn set_local_files(&self, files: &[LocalFile]) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            write.delete_table(LOCAL_FILES)?;
            let mut t = write.open_table(LOCAL_FILES)?;
            for f in files {
                t.insert(f.key.as_str(), encode(&StoredLocalFile::from(f))?.as_slice())?;
            }
        }
        write.commit()?;
        Ok(())
    }

    /// When the server added each album, as the last sync told it.
    fn album_created(&self) -> Result<HashMap<String, i64>> {
        let read = self.db.begin_read()?;
        let mut dates = HashMap::new();
        for row in read.open_table(ALBUM_CREATED)?.iter()? {
            let (k, v) = row?;
            dates.insert(k.value().to_string(), v.value());
        }
        Ok(dates)
    }

    pub fn local_files(&self) -> Result<Vec<LocalFile>> {
        let read = self.db.begin_read()?;
        let mut files = Vec::new();
        for row in read.open_table(LOCAL_FILES)?.iter()? {
            let (_, v) = row?;
            files.push(decode::<StoredLocalFile>(v.value())?.into());
        }
        Ok(files)
    }

    /// Ids of the favourite local songs.
    pub fn local_favourites(&self) -> Result<HashSet<String>> {
        let read = self.db.begin_read()?;
        let mut ids = HashSet::new();
        for row in read.open_table(LOCAL_FAVOURITES)?.iter()? {
            let (k, _) = row?;
            ids.insert(k.value().to_string());
        }
        Ok(ids)
    }

    /// The playlists kept on this device, A to Z.
    pub fn local_playlists(&self) -> Result<Vec<PlaylistContents>> {
        let read = self.db.begin_read()?;
        let mut playlists: Vec<PlaylistContents> = Vec::new();
        for row in read.open_table(LOCAL_PLAYLISTS)?.iter()? {
            let (_, v) = row?;
            playlists.push(decode::<StoredPlaylist>(v.value())?.into());
        }
        playlists.sort_by_key(|p| p.playlist.name.to_lowercase());
        Ok(playlists)
    }

    /// Add a playlist kept on this device, or replace the one with its id.
    pub fn save_local_playlist(&self, playlist: &PlaylistContents) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            let bytes = encode(&StoredPlaylist::from(playlist))?;
            write.open_table(LOCAL_PLAYLISTS)?.insert(playlist.playlist.id.as_str(), bytes.as_slice())?;
        }
        write.commit()?;
        Ok(())
    }

    pub fn delete_local_playlist(&self, id: &str) -> Result<bool> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        let existed = write.open_table(LOCAL_PLAYLISTS)?.remove(id)?.is_some();
        write.commit()?;
        Ok(existed)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn file(key: &str, title: &str) -> LocalFile {
        LocalFile {
            key: key.into(),
            title: title.into(),
            artist: Some("Halden".into()),
            album: Some("Dry Ice".into()),
            album_artist: None,
            genre: Some("Folk".into()),
            cover: Some("local-9f3a".into()),
            track: Some(3),
            disc: Some(1),
            year: Some(2019),
            secs: 201,
            modified: 1_700_000_000,
        }
    }

    #[test]
    fn local_files_alone_make_a_library() {
        let dir = std::env::temp_dir().join(format!("vizamba-local-alone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let storage = crate::Storage::open(&dir.join("db.redb")).unwrap();
        storage.library().set_local_files(&[file("/m/a.flac", "A"), file("/m/b.flac", "B")]).unwrap();
        let lib = storage.library().snapshot_with(true).unwrap();
        assert_eq!((lib.counts.artists, lib.counts.albums, lib.counts.songs), (1, 1, 2));
        assert_eq!(lib.last_sync, None);
        drop(storage);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn local_ids_are_told_apart() {
        let local = [
            "local:s:abc", "local:a:abc", "local:b:abc", "local:p:17", "local-9f3a",
            "album:local:b:abc", "artist:local:a:abc", "playlist:local:p:17", "add:local:s:abc", "drop:local:s:abc", "add:album:local:b:abc",
        ];
        for id in local {
            assert!(is_local(id), "{id}");
        }
        for id in ["s1", "album:al1", "add:s1", "playlist:p1", "localised", "al:local:1", ""] {
            assert!(!is_local(id), "{id}");
        }
        let a = local_song_id("/music/a.flac");
        assert!(a.starts_with("local:s:") && is_local(&a));
        assert_eq!(a, local_song_id("/music/a.flac"));
        assert_ne!(a, local_song_id("/music/b.flac"));
        assert_eq!(local_playlist_id(17), "local:p:17");
    }
}
