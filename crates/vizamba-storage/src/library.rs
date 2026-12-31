//! The library mirror: artists, albums, songs, playlists and favourites copied from the
//! server, with explicit index tables.
//!
//! The mirror can always be rebuilt from the server, so a sync is written in one large,
//! non-durable transaction (fast); only measured loudness, which cannot be rebuilt, is kept
//! apart and written durably.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use redb::{Database, Durability, ReadableDatabase, ReadableTable, ReadableTableMetadata};

use crate::db::*;
use crate::error::Result;
use crate::local::is_local;
use crate::model::*;
use crate::snapshot::LibrarySnapshot;
use crate::stage::SyncStage;
use crate::stored::*;

pub const VOCAL_TRACKS_MAX: usize = 1000;

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Everything one sync brings back from the server.
#[derive(Default)]
pub struct SyncData {
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub songs: Vec<Song>,
    pub playlists: Vec<PlaylistContents>,
    pub favourites: Vec<String>,
    /// Album id -> when the server added it, in seconds since the Unix epoch; only those the server dated.
    pub album_created: HashMap<String, i64>,
}

/// The tables a mirror is written into, open for one transaction.
struct MirrorSink<'a> {
    artists: redb::Table<'a, &'static str, &'static [u8]>,
    albums: redb::Table<'a, &'static str, &'static [u8]>,
    by_artist: redb::MultimapTable<'a, &'static str, &'static str>,
    songs: redb::Table<'a, &'static str, &'static [u8]>,
    by_album: redb::Table<'a, (&'static str, u32, &'static str), ()>,
    by_genre: redb::MultimapTable<'a, &'static str, &'static str>,
    created: redb::Table<'a, &'static str, i64>,
}

impl MirrorSink<'_> {
    fn add_artists(&mut self, artists: &[Artist]) -> Result<()> {
        for a in artists {
            self.artists.insert(a.id.as_str(), encode(&StoredArtist::from(a))?.as_slice())?;
        }
        Ok(())
    }

    fn add_albums(&mut self, albums: &[Album], created: &HashMap<String, i64>) -> Result<()> {
        for a in albums {
            self.albums.insert(a.id.as_str(), encode(&StoredAlbum::from(a))?.as_slice())?;
            if let Some(ar) = &a.artist_id {
                self.by_artist.insert(ar.as_str(), a.id.as_str())?;
            }
        }
        for (id, at) in created {
            self.created.insert(id.as_str(), at)?;
        }
        Ok(())
    }

    fn add_songs(&mut self, songs: &[Song]) -> Result<()> {
        for s in songs {
            self.songs.insert(s.id.as_str(), encode(&StoredSong::from(s))?.as_slice())?;
            self.by_album.insert((album_key(s), s.order_key(), s.id.as_str()), ())?;
            self.by_genre.insert(s.genre_key(), album_key(s))?;
        }
        Ok(())
    }
}

pub struct LibraryRepo {
    pub(crate) db: Arc<Database>,
}

impl Storage {
    pub fn library(&self) -> LibraryRepo {
        LibraryRepo { db: self.db.clone() }
    }
}

/// The key under which a song is filed in the album index.
fn album_key(s: &Song) -> &str {
    s.album_id.as_deref().unwrap_or("")
}

impl LibraryRepo {
    // ---- whole-library writes ----

    /// Replace the mirror with what a sync fetched, indexes included, in one transaction.
    ///
    /// Durable: it is one big transaction (a single fsync), and a fast "non-durable" commit
    /// would be lost if the app is killed before some later durable write.
    pub fn replace_all(&self, data: &SyncData, now_secs: i64) -> Result<()> {
        self.write_mirror(&data.playlists, &data.favourites, now_secs, |sink| {
            sink.add_artists(&data.artists)?;
            sink.add_albums(&data.albums, &data.album_created)?;
            sink.add_songs(&data.songs)
        })
    }

    /// The same, from a stopped-and-finished sync's stage: the artists, albums and songs are read from it page by page
    /// into the one transaction, so a library of half a million songs is never held in memory a second time.
    pub fn replace_from_stage(&self, stage: &SyncStage, playlists: &[PlaylistContents], favourites: &[String], now_secs: i64) -> Result<()> {
        self.write_mirror(playlists, favourites, now_secs, |sink| {
            sink.add_artists(&stage.artists()?)?;
            stage.for_each_albums(|albums, created| {
                sink.add_albums(&albums, &created)?;
                Ok(())
            })?;
            stage.for_each_songs(|songs| sink.add_songs(&songs))
        })
    }

    /// One transaction that empties the mirror and fills it with what `feed` adds and the playlists and favourites given.
    fn write_mirror(&self, playlists: &[PlaylistContents], favourites: &[String], now_secs: i64, feed: impl FnOnce(&mut MirrorSink<'_>) -> Result<()>) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            for def in [ARTISTS, ALBUMS, SONGS, PLAYLISTS] {
                write.delete_table(def)?;
            }
            write.delete_table(FAVOURITES)?;
            write.delete_table(SONGS_BY_ALBUM)?;
            write.delete_multimap_table(ALBUMS_BY_ARTIST)?;
            write.delete_multimap_table(ALBUMS_BY_GENRE)?;
            write.delete_table(ALBUM_CREATED)?;

            let mut sink = MirrorSink {
                artists: write.open_table(ARTISTS)?,
                albums: write.open_table(ALBUMS)?,
                by_artist: write.open_multimap_table(ALBUMS_BY_ARTIST)?,
                songs: write.open_table(SONGS)?,
                by_album: write.open_table(SONGS_BY_ALBUM)?,
                by_genre: write.open_multimap_table(ALBUMS_BY_GENRE)?,
                created: write.open_table(ALBUM_CREATED)?,
            };
            feed(&mut sink)?;
            drop(sink);
            let mut table = write.open_table(PLAYLISTS)?;
            for p in playlists {
                table.insert(p.playlist.id.as_str(), encode(&StoredPlaylist::from(p))?.as_slice())?;
            }
            let mut table = write.open_table(FAVOURITES)?;
            for id in favourites {
                table.insert(id.as_str(), ())?;
            }
            write.open_table(META)?.insert(KEY_LAST_SYNC, now_secs.to_le_bytes().as_slice())?;
        }
        write.commit()?;
        Ok(())
    }

    /// Forget the whole mirror (the server changed). Measured loudness stays.
    pub fn clear(&self) -> Result<()> {
        self.replace_all(&SyncData::default(), 0)?;
        let write = self.db.begin_write()?;
        write.open_table(META)?.remove(KEY_LAST_SYNC)?;
        write.commit()?;
        Ok(())
    }

    // ---- single-record writes (the indexes follow in the same transaction) ----

    pub fn upsert_song(&self, song: &Song) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?;
        {
            let old = read_song(&write.open_table(SONGS)?, &song.id)?;
            if let Some(old) = old {
                unindex_song(&write, &old)?;
            }
            write.open_table(SONGS)?.insert(song.id.as_str(), encode(&StoredSong::from(song))?.as_slice())?;
            write.open_table(SONGS_BY_ALBUM)?.insert((album_key(song), song.order_key(), song.id.as_str()), ())?;
            write.open_multimap_table(ALBUMS_BY_GENRE)?.insert(song.genre_key(), album_key(song))?;
        }
        write.commit()?;
        Ok(())
    }

    pub fn remove_song(&self, id: &str) -> Result<bool> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?;
        let existed = {
            let old = read_song(&write.open_table(SONGS)?, id)?;
            match old {
                Some(old) => {
                    write.open_table(SONGS)?.remove(id)?;
                    unindex_song(&write, &old)?;
                    true
                }
                None => false,
            }
        };
        write.commit()?;
        Ok(existed)
    }

    pub fn upsert_album(&self, album: &Album) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?;
        {
            let mut albums = write.open_table(ALBUMS)?;
            let old = albums.get(album.id.as_str())?.map(|v| v.value().to_vec());
            let mut by_artist = write.open_multimap_table(ALBUMS_BY_ARTIST)?;
            if let Some(bytes) = old {
                let old: Album = decode::<StoredAlbum>(&bytes)?.into();
                if let Some(ar) = &old.artist_id {
                    by_artist.remove(ar.as_str(), old.id.as_str())?;
                }
            }
            albums.insert(album.id.as_str(), encode(&StoredAlbum::from(album))?.as_slice())?;
            if let Some(ar) = &album.artist_id {
                by_artist.insert(ar.as_str(), album.id.as_str())?;
            }
        }
        write.commit()?;
        Ok(())
    }

    pub fn set_song_rating(&self, song_id: &str, rating: Option<u8>) -> Result<bool> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?;
        let found = {
            let mut songs = write.open_table(SONGS)?;
            let old = songs.get(song_id)?.map(|v| v.value().to_vec());
            match old {
                Some(bytes) => {
                    let mut song: Song = decode::<StoredSong>(&bytes)?.into();
                    song.user_rating = rating.filter(|r| (1..=5).contains(r));
                    songs.insert(song_id, encode(&StoredSong::from(&song))?.as_slice())?;
                    true
                }
                None => false,
            }
        };
        write.commit()?;
        Ok(found)
    }

    /// Remove an album from the mirror and from every index (its songs are not touched).
    pub fn remove_album(&self, id: &str) -> Result<bool> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?;
        let existed = {
            let old = write.open_table(ALBUMS)?.remove(id)?.map(|v| v.value().to_vec());
            match old {
                Some(bytes) => {
                    let old: Album = decode::<StoredAlbum>(&bytes)?.into();
                    if let Some(ar) = &old.artist_id {
                        write.open_multimap_table(ALBUMS_BY_ARTIST)?.remove(ar.as_str(), id)?;
                    }
                    // Its songs may still carry genres: drop this album from those index rows.
                    let genres: HashSet<String> = {
                        let songs = write.open_table(SONGS)?;
                        let by_album = write.open_table(SONGS_BY_ALBUM)?;
                        let mut g = HashSet::new();
                        for row in by_album.range((id, 0u32, "")..=(id, u32::MAX, "\u{10ffff}"))? {
                            let (k, _) = row?;
                            let (_, _, sid) = k.value();
                            if let Some(s) = read_song(&songs, sid)? {
                                g.insert(s.genre_key().to_string());
                            }
                        }
                        g
                    };
                    let mut by_genre = write.open_multimap_table(ALBUMS_BY_GENRE)?;
                    for g in genres {
                        by_genre.remove(g.as_str(), id)?;
                    }
                    true
                }
                None => false,
            }
        };
        write.commit()?;
        Ok(existed)
    }

    // ---- favourites, playlists, loudness, meta ----

    /// A local song's favourite is kept on this device only, and is written at once: no sync can
    /// bring it back.
    pub fn set_favourite(&self, song_id: &str, on: bool) -> Result<()> {
        let local = is_local(song_id);
        let mut write = self.db.begin_write()?;
        write.set_durability(if local { Durability::Immediate } else { Durability::None })?;
        {
            let mut t = write.open_table(if local { LOCAL_FAVOURITES } else { FAVOURITES })?;
            if on {
                t.insert(song_id, ())?;
            } else {
                t.remove(song_id)?;
            }
        }
        write.commit()?;
        Ok(())
    }

    pub fn set_playlists(&self, playlists: &[PlaylistContents]) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            write.delete_table(PLAYLISTS)?;
            let mut t = write.open_table(PLAYLISTS)?;
            for p in playlists {
                t.insert(p.playlist.id.as_str(), encode(&StoredPlaylist::from(p))?.as_slice())?;
            }
        }
        write.commit()?;
        Ok(())
    }

    /// Add one playlist of the server, or replace it; the others stay.
    pub fn upsert_playlist(&self, list: &PlaylistContents) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        write.open_table(PLAYLISTS)?.insert(list.playlist.id.as_str(), encode(&StoredPlaylist::from(list))?.as_slice())?;
        write.commit()?;
        Ok(())
    }

    /// Take one playlist of the server out of this copy; the others stay.
    pub fn remove_playlist(&self, id: &str) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        write.open_table(PLAYLISTS)?.remove(id)?;
        write.commit()?;
        Ok(())
    }

    /// Remember how loud a song is (measured by the player). Durable: it cannot be rebuilt
    /// from the server, and survives syncs.
    pub fn set_loudness(&self, song_id: &str, lufs: f32, peak: f32) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            let bytes = encode(&StoredLoudness::V1(LoudnessV1 { lufs, peak }))?;
            write.open_table(LOUDNESS)?.insert(song_id, bytes.as_slice())?;
        }
        write.commit()?;
        Ok(())
    }

    /// Many loudness values in one durable transaction (the importer).
    pub fn set_loudness_many(&self, rows: &[(String, f32, f32)]) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            let mut t = write.open_table(LOUDNESS)?;
            for (id, lufs, peak) in rows {
                t.insert(id.as_str(), encode(&StoredLoudness::V1(LoudnessV1 { lufs: *lufs, peak: *peak }))?.as_slice())?;
            }
        }
        write.commit()?;
        Ok(())
    }

    pub fn loudness(&self, song_id: &str) -> Result<Option<(f32, f32)>> {
        let read = self.db.begin_read()?;
        let t = read.open_table(LOUDNESS)?;
        let Some(v) = t.get(song_id)? else { return Ok(None) };
        let StoredLoudness::V1(l) = decode(v.value())?;
        Ok(Some((l.lufs, l.peak)))
    }

    /// Keep smart fade's measure of a song (it can be measured again, so it is not forced to disk).
    pub fn set_edges(&self, song_id: &str, version: u8, edges: [u32; 4]) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?;
        {
            let mut bytes = vec![version];
            edges.iter().for_each(|v| bytes.extend_from_slice(&v.to_le_bytes()));
            write.open_table(EDGES)?.insert(song_id, bytes.as_slice())?;
        }
        write.commit()?;
        Ok(())
    }

    /// The measure of a song, when it was made by this `version` of it.
    pub fn edges(&self, song_id: &str, version: u8) -> Result<Option<[u32; 4]>> {
        let read = self.db.begin_read()?;
        let t = read.open_table(EDGES)?;
        let Some(v) = t.get(song_id)? else { return Ok(None) };
        let bytes = v.value();
        if bytes.len() != 17 || bytes[0] != version {
            return Ok(None);
        }
        let mut out = [0u32; 4];
        for (o, c) in out.iter_mut().zip(bytes[1..].as_chunks::<4>().0) {
            *o = u32::from_le_bytes(*c);
        }
        Ok(Some(out))
    }

    pub fn set_vocals(&self, song_id: &str, algorithm: u8, spans: &[(u32, u32)]) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?;
        {
            let bytes = encode(&StoredVocals::V1(VocalsV1 { algorithm, spans: spans.to_vec() }))?;
            write.open_table(VOCALS)?.insert(song_id, bytes.as_slice())?;
        }
        write.commit()?;
        Ok(())
    }

    pub fn set_vocal_track(&self, song_id: &str, bytes: &[u8]) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?;
        {
            let mut t = write.open_table(VOCAL_TRACKS)?;
            let mut value = Vec::with_capacity(bytes.len() + 8);
            value.extend_from_slice(&now_ms().to_le_bytes());
            value.extend_from_slice(bytes);
            t.insert(song_id, value.as_slice())?;
            if t.len()? > VOCAL_TRACKS_MAX as u64 {
                let mut by_age: Vec<(u64, String)> = Vec::new();
                for entry in t.iter()? {
                    let (k, v) = entry?;
                    let stamp = v.value().get(..8).and_then(|b| b.try_into().ok()).map_or(0, u64::from_le_bytes);
                    by_age.push((stamp, k.value().to_string()));
                }
                by_age.sort();
                let drop = by_age.len().saturating_sub(VOCAL_TRACKS_MAX * 9 / 10);
                for (_, key) in by_age.into_iter().take(drop) {
                    t.remove(key.as_str())?;
                }
            }
        }
        write.commit()?;
        Ok(())
    }

    pub fn vocal_track(&self, song_id: &str) -> Result<Option<Vec<u8>>> {
        let read = self.db.begin_read()?;
        let t = read.open_table(VOCAL_TRACKS)?;
        Ok(t.get(song_id)?.and_then(|v| v.value().get(8..).map(|b| b.to_vec())))
    }

    pub fn touch_vocal_track(&self, song_id: &str) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::None)?;
        {
            let mut t = write.open_table(VOCAL_TRACKS)?;
            let current = t.get(song_id)?.map(|v| v.value().to_vec());
            if let Some(mut value) = current {
                if value.len() >= 8 {
                    value[..8].copy_from_slice(&now_ms().to_le_bytes());
                    t.insert(song_id, value.as_slice())?;
                }
            }
        }
        write.commit()?;
        Ok(())
    }

    pub fn vocals(&self, song_id: &str, algorithm: u8) -> Result<Option<Vec<(u32, u32)>>> {
        let read = self.db.begin_read()?;
        let t = read.open_table(VOCALS)?;
        let Some(v) = t.get(song_id)? else { return Ok(None) };
        let StoredVocals::V1(stored) = decode(v.value())?;
        Ok((stored.algorithm == algorithm).then_some(stored.spans))
    }

    /// When the last sync finished (seconds since the Unix epoch).
    pub fn last_sync(&self) -> Result<Option<i64>> {
        Ok(self.meta(KEY_LAST_SYNC)?.and_then(|b| <[u8; 8]>::try_from(b.as_slice()).ok()).map(i64::from_le_bytes))
    }

    /// The server address the mirror belongs to.
    pub fn library_url(&self) -> Result<Option<String>> {
        Ok(self.meta(KEY_LIBRARY_URL)?.and_then(|b| String::from_utf8(b).ok()))
    }

    pub fn set_library_url(&self, url: &str) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            write.open_table(META)?.insert(KEY_LIBRARY_URL, url.as_bytes())?;
        }
        write.commit()?;
        Ok(())
    }

    fn meta(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let read = self.db.begin_read()?;
        let t = read.open_table(META)?;
        let value = t.get(key)?.map(|v| v.value().to_vec());
        Ok(value)
    }

    // ---- reads ----

    /// Read the server's mirror into memory (see `LibrarySnapshot`). Nothing of this device's own
    /// is in it; `snapshot_with` adds that.
    pub fn snapshot(&self) -> Result<LibrarySnapshot> {
        Ok(assemble(self.mirror()?, self.last_sync()?))
    }

    /// Everything the last sync brought.
    pub(crate) fn mirror(&self) -> Result<SyncData> {
        let read = self.db.begin_read()?;
        let mut data = SyncData::default();
        for row in read.open_table(ARTISTS)?.iter()? {
            let (_, v) = row?;
            data.artists.push(decode::<StoredArtist>(v.value())?.into());
        }
        for row in read.open_table(ALBUMS)?.iter()? {
            let (_, v) = row?;
            data.albums.push(decode::<StoredAlbum>(v.value())?.into());
        }
        for row in read.open_table(SONGS)?.iter()? {
            let (_, v) = row?;
            data.songs.push(decode::<StoredSong>(v.value())?.into());
        }
        for row in read.open_table(PLAYLISTS)?.iter()? {
            let (_, v) = row?;
            data.playlists.push(decode::<StoredPlaylist>(v.value())?.into());
        }
        for row in read.open_table(FAVOURITES)?.iter()? {
            let (k, _) = row?;
            data.favourites.push(k.value().to_string());
        }
        Ok(data)
    }

    /// An album with its songs in track order, found through the album index.
    pub fn album_detail(&self, id: &str) -> Result<Option<AlbumDetail>> {
        let read = self.db.begin_read()?;
        let Some(v) = read.open_table(ALBUMS)?.get(id)?.map(|v| v.value().to_vec()) else { return Ok(None) };
        let album: Album = decode::<StoredAlbum>(&v)?.into();
        let songs_table = read.open_table(SONGS)?;
        let by_album = read.open_table(SONGS_BY_ALBUM)?;
        let mut songs = Vec::new();
        for row in by_album.range((id, 0u32, "")..=(id, u32::MAX, "\u{10ffff}"))? {
            let (k, _) = row?;
            let (_, _, sid) = k.value();
            if let Some(s) = read_song(&songs_table, sid)? {
                songs.push(s);
            }
        }
        Ok(Some(AlbumDetail { album, songs }))
    }

    pub fn albums_of_artist(&self, artist_id: &str) -> Result<Vec<Album>> {
        let read = self.db.begin_read()?;
        let by_artist = read.open_multimap_table(ALBUMS_BY_ARTIST)?;
        let albums = read.open_table(ALBUMS)?;
        let mut out = Vec::new();
        for v in by_artist.get(artist_id)? {
            let id = v?;
            if let Some(a) = albums.get(id.value())? {
                out.push(decode::<StoredAlbum>(a.value())?.into());
            }
        }
        out.sort_by_key(|a: &Album| (std::cmp::Reverse(a.year), a.name.to_lowercase()));
        Ok(out)
    }

    /// Albums with at least one song of this genre ("" = without a genre), through the genre index.
    pub fn albums_in_genre(&self, genre: &str) -> Result<Vec<Album>> {
        let read = self.db.begin_read()?;
        let by_genre = read.open_multimap_table(ALBUMS_BY_GENRE)?;
        let albums = read.open_table(ALBUMS)?;
        let mut out = Vec::new();
        for v in by_genre.get(genre)? {
            let id = v?;
            if let Some(a) = albums.get(id.value())? {
                out.push(decode::<StoredAlbum>(a.value())?.into());
            }
        }
        out.sort_by_key(|a: &Album| (a.artist.clone().unwrap_or_default().to_lowercase(), a.year, a.name.to_lowercase()));
        Ok(out)
    }
}

/// A snapshot of `data`, its playlists A to Z.
pub(crate) fn assemble(mut data: SyncData, last_sync: Option<i64>) -> LibrarySnapshot {
    data.playlists.sort_by_key(|p| p.playlist.name.to_lowercase());
    let favourites = data.favourites.into_iter().collect();
    LibrarySnapshot::build(data.artists, data.albums, data.songs, data.playlists, favourites, last_sync)
}

fn read_song<T: ReadableTable<&'static str, &'static [u8]>>(table: &T, id: &str) -> Result<Option<Song>> {
    Ok(match table.get(id)? {
        Some(v) => Some(decode::<StoredSong>(v.value())?.into()),
        None => None,
    })
}

/// Take a song out of the album and genre indexes (the song row itself is handled by the caller).
fn unindex_song(write: &redb::WriteTransaction, old: &Song) -> Result<()> {
    let album = album_key(old);
    write.open_table(SONGS_BY_ALBUM)?.remove((album, old.order_key(), old.id.as_str()))?;
    // The (genre, album) pair stays if another song of the album still has that genre.
    let still_used = {
        let songs = write.open_table(SONGS)?;
        let by_album = write.open_table(SONGS_BY_ALBUM)?;
        let mut used = false;
        for row in by_album.range((album, 0u32, "")..=(album, u32::MAX, "\u{10ffff}"))? {
            let (k, _) = row?;
            let (_, _, sid) = k.value();
            if sid != old.id {
                if let Some(s) = read_song(&songs, sid)? {
                    if s.genre_key() == old.genre_key() {
                        used = true;
                        break;
                    }
                }
            }
        }
        used
    };
    if !still_used {
        write.open_multimap_table(ALBUMS_BY_GENRE)?.remove(old.genre_key(), album)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::tests::file;
    use crate::local::{is_local, local_playlist_id, local_song_id, LocalFile};
    use crate::snapshot::tests::{album, artist, song};

    fn data() -> SyncData {
        let mut s1 = song("s1", "Night Drive", "Neon Hours", "al1", "Aurora Lane", 1);
        s1.genre = Some("Synthwave".into());
        let mut s2 = song("s2", "Forty Floors", "Neon Hours", "al1", "Aurora Lane", 2);
        s2.genre = Some("Synthwave".into());
        s2.replay_gain = Some(ReplayGain { track_gain: Some(-6.5), ..Default::default() });
        SyncData {
            artists: vec![artist("ar1", "Aurora Lane"), artist("ar3", "Halden")],
            albums: vec![
                album("al1", "Neon Hours", "Aurora Lane", "ar1", 2021),
                album("al2", "Afterglow", "Aurora Lane", "ar1", 2023),
                album("al3", "Dry Ice", "Halden", "ar3", 2019),
            ],
            songs: vec![s2, s1, song("s3", "Static Bloom", "Dry Ice", "al3", "Halden", 1)],
            playlists: vec![PlaylistContents {
                playlist: Playlist { id: "p1".into(), name: "Road trip".into(), song_count: Some(2), duration: None, owner: None, cover_art: None, comment: None },
                song_ids: vec!["s2".into(), "s1".into()],
            }],
            favourites: vec!["s1".into()],
            ..Default::default()
        }
    }

    #[test]
    fn a_full_sync_survives_reopening_the_file() {
        let dir = std::env::temp_dir().join(format!("sg-sync-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let path = dir.join("t.redb");
        {
            let s = Storage::open(&path).unwrap();
            s.library().replace_all(&data(), 1_700_000_000).unwrap();
        }
        let s = Storage::open(&path).unwrap();
        let snap = s.library().snapshot().unwrap();
        assert_eq!(snap.songs.len(), 3);
        assert_eq!(snap.last_sync, Some(1_700_000_000));
        drop(s);
        std::fs::remove_dir_all(&dir).ok();
    }

    fn synced() -> Storage {
        let s = Storage::in_memory().unwrap();
        s.library().replace_all(&data(), 1_700_000_000).unwrap();
        s
    }

    #[test]
    fn every_record_type_round_trips() {
        let s = synced();
        let snap = s.library().snapshot().unwrap();
        assert_eq!(snap.counts, Counts { artists: 2, albums: 3, songs: 3 });
        assert_eq!(snap.last_sync, Some(1_700_000_000));
        let d = data();
        let find = |id: &str| snap.songs.iter().find(|x| x.id == id).cloned().unwrap();
        assert_eq!(find("s2"), d.songs[0]); // including the ReplayGain tags
        assert_eq!(snap.albums.iter().find(|a| a.id == "al2").unwrap(), &d.albums[1]);
        assert_eq!(snap.artists.iter().find(|a| a.id == "ar3").unwrap(), &d.artists[1]);
        assert_eq!(snap.playlists, d.playlists);
        assert!(snap.favourites.contains("s1") && !snap.favourites.contains("s2"));
    }

    #[test]
    fn the_indexes_find_albums_songs_and_genres() {
        let s = synced();
        let lib = s.library();
        let d = lib.album_detail("al1").unwrap().unwrap();
        assert_eq!(d.songs.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["s1", "s2"]); // track order
        assert!(lib.album_detail("none").unwrap().is_none());
        assert_eq!(lib.albums_of_artist("ar1").unwrap().iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["al2", "al1"]); // newest first
        assert_eq!(lib.albums_in_genre("Synthwave").unwrap().len(), 1);
        assert_eq!(lib.albums_in_genre("").unwrap().len(), 1); // al3's untagged song
        assert!(lib.albums_in_genre("Opera").unwrap().is_empty());
    }

    #[test]
    fn indexes_stay_consistent_when_songs_are_added_changed_and_removed() {
        let s = synced();
        let lib = s.library();
        // Insert: a new song in album al2 with a new genre.
        let mut new = song("s4", "Afterglow", "Afterglow", "al2", "Aurora Lane", 1);
        new.genre = Some("Pop".into());
        lib.upsert_song(&new).unwrap();
        assert_eq!(lib.album_detail("al2").unwrap().unwrap().songs.len(), 1);
        assert_eq!(lib.albums_in_genre("Pop").unwrap()[0].id, "al2");
        // Update: it moves to another album and genre; the old index rows must go.
        let mut moved = new.clone();
        moved.album_id = Some("al3".into());
        moved.genre = Some("Rock".into());
        moved.track = Some(9);
        lib.upsert_song(&moved).unwrap();
        assert!(lib.album_detail("al2").unwrap().unwrap().songs.is_empty());
        assert!(lib.albums_in_genre("Pop").unwrap().is_empty());
        assert_eq!(lib.albums_in_genre("Rock").unwrap()[0].id, "al3");
        assert_eq!(lib.album_detail("al3").unwrap().unwrap().songs.last().unwrap().id, "s4"); // track 9 after track 1
        // Remove: the genre row goes only when no other song of the album shares the genre.
        assert!(lib.remove_song("s1").unwrap());
        assert_eq!(lib.albums_in_genre("Synthwave").unwrap().len(), 1); // s2 still has it
        assert!(lib.remove_song("s2").unwrap());
        assert!(lib.albums_in_genre("Synthwave").unwrap().is_empty());
        assert!(!lib.remove_song("s2").unwrap());
        assert_eq!(lib.snapshot().unwrap().counts.songs, 2);
    }

    #[test]
    fn album_and_artist_indexes_follow_albums() {
        let s = synced();
        let lib = s.library();
        // An album changes artist.
        let mut al = album("al2", "Afterglow", "Halden", "ar3", 2023);
        al.song_count = Some(1);
        lib.upsert_album(&al).unwrap();
        assert_eq!(lib.albums_of_artist("ar1").unwrap().len(), 1);
        assert_eq!(lib.albums_of_artist("ar3").unwrap().len(), 2);
        // Removing an album clears it from the artist and genre indexes.
        assert!(lib.remove_album("al1").unwrap());
        assert!(lib.albums_of_artist("ar1").unwrap().is_empty());
        assert!(lib.albums_in_genre("Synthwave").unwrap().is_empty());
        assert!(!lib.remove_album("al1").unwrap());
    }

    #[test]
    fn vocal_spans_are_kept_per_song_and_only_for_the_same_algorithm() {
        let s = synced();
        let lib = s.library();
        assert_eq!(lib.vocals("s1", 1).unwrap(), None);
        lib.set_vocals("s1", 1, &[(1000, 2500), (4000, 9000)]).unwrap();
        assert_eq!(lib.vocals("s1", 1).unwrap(), Some(vec![(1000, 2500), (4000, 9000)]));
        assert_eq!(lib.vocals("s1", 2).unwrap(), None);
        lib.replace_all(&SyncData::default(), 5).unwrap();
        assert_eq!(lib.vocals("s1", 1).unwrap(), Some(vec![(1000, 2500), (4000, 9000)]));
        lib.set_vocals("s1", 1, &[]).unwrap();
        assert_eq!(lib.vocals("s1", 1).unwrap(), Some(Vec::new()));
    }

    #[test]
    fn a_rating_is_kept_on_the_song_and_a_rating_outside_one_to_five_clears_it() {
        let s = synced();
        let lib = s.library();
        assert!(lib.set_song_rating("s1", Some(4)).unwrap());
        assert_eq!(lib.snapshot().unwrap().song("s1").unwrap().user_rating, Some(4));
        assert!(lib.set_song_rating("s1", Some(9)).unwrap());
        assert_eq!(lib.snapshot().unwrap().song("s1").unwrap().user_rating, None);
        assert!(!lib.set_song_rating("nope", Some(3)).unwrap());
    }

    #[test]
    fn a_vocal_track_is_kept_per_song_and_survives_a_sync() {
        let s = synced();
        let lib = s.library();
        assert_eq!(lib.vocal_track("s1").unwrap(), None);
        lib.set_vocal_track("s1", &[3, 1, 2]).unwrap();
        lib.replace_all(&SyncData::default(), 5).unwrap();
        assert_eq!(lib.vocal_track("s1").unwrap(), Some(vec![3, 1, 2]));
        lib.set_vocal_track("s1", &[9]).unwrap();
        assert_eq!(lib.vocal_track("s1").unwrap(), Some(vec![9]));
    }

    #[test]
    fn the_vocal_track_cache_drops_the_least_recently_used_when_it_is_full() {
        let s = synced();
        let lib = s.library();
        for i in 0..VOCAL_TRACKS_MAX {
            lib.set_vocal_track(&format!("song{i:05}"), &[1]).unwrap();
            std::thread::sleep(std::time::Duration::from_micros(300));
        }
        lib.touch_vocal_track("song00000").unwrap();
        lib.set_vocal_track("one-more", &[2]).unwrap();
        assert_eq!(lib.vocal_track("one-more").unwrap(), Some(vec![2]));
        assert_eq!(lib.vocal_track("song00000").unwrap(), Some(vec![1]), "a track that was used lately stays");
        assert_eq!(lib.vocal_track("song00001").unwrap(), None, "the oldest goes");
        let kept = (0..VOCAL_TRACKS_MAX).filter(|i| lib.vocal_track(&format!("song{i:05}")).unwrap().is_some()).count();
        assert!((VOCAL_TRACKS_MAX * 9 / 10 - 2..VOCAL_TRACKS_MAX).contains(&kept), "{kept}");
    }

    #[test]
    fn a_new_sync_replaces_everything_but_keeps_measured_loudness() {
        let s = synced();
        let lib = s.library();
        lib.set_loudness("s1", -9.5, 0.98).unwrap();
        lib.replace_all(&SyncData { artists: vec![artist("ar9", "New")], ..Default::default() }, 5).unwrap();
        let snap = lib.snapshot().unwrap();
        assert_eq!((snap.counts, snap.last_sync), (Counts { artists: 1, albums: 0, songs: 0 }, Some(5)));
        assert!(lib.album_detail("al1").unwrap().is_none() && lib.albums_in_genre("Synthwave").unwrap().is_empty());
        assert_eq!(lib.loudness("s1").unwrap(), Some((-9.5, 0.98)));
        lib.clear().unwrap();
        assert_eq!(lib.last_sync().unwrap(), None);
        assert_eq!(lib.loudness("s1").unwrap(), Some((-9.5, 0.98)));
    }

    #[test]
    fn favourites_playlists_and_the_library_url_are_stored() {
        let s = synced();
        let lib = s.library();
        lib.set_favourite("s2", true).unwrap();
        lib.set_favourite("s1", false).unwrap();
        let fav = lib.snapshot().unwrap().favourites;
        assert_eq!(fav, ["s2".to_string()].into());
        lib.set_playlists(&[]).unwrap();
        assert!(lib.snapshot().unwrap().playlists.is_empty());
        assert_eq!(lib.library_url().unwrap(), None);
        lib.set_library_url("https://music.example.com").unwrap();
        assert_eq!(lib.library_url().unwrap().as_deref(), Some("https://music.example.com"));
    }

    fn with_local_data() -> (Storage, LocalFile, PlaylistContents) {
        let s = synced();
        let lib = s.library();
        let own = file("/music/own.flac", "Own Song");
        lib.set_local_files(std::slice::from_ref(&own)).unwrap();
        let id = local_song_id(&own.key);
        lib.set_favourite(&id, true).unwrap();
        let mine = PlaylistContents {
            playlist: Playlist { id: local_playlist_id(5), name: "Mine".into(), song_count: Some(2), duration: None, owner: None, cover_art: None, comment: None },
            song_ids: vec![id, "s1".into()],
        };
        lib.save_local_playlist(&mine).unwrap();
        (s, own, mine)
    }

    #[test]
    fn a_sync_and_a_clear_leave_local_data() {
        let (s, own, mine) = with_local_data();
        let lib = s.library();
        let id = local_song_id(&own.key);
        let kept = || {
            assert_eq!(lib.local_files().unwrap(), vec![own.clone()]);
            assert_eq!(lib.local_favourites().unwrap(), [id.clone()].into());
            assert_eq!(lib.local_playlists().unwrap(), vec![mine.clone()]);
        };
        kept();
        lib.replace_all(&data(), 1).unwrap();
        kept();
        lib.clear().unwrap();
        kept();
        // What the user takes away goes, and only that.
        lib.set_favourite(&id, false).unwrap();
        assert!(lib.local_favourites().unwrap().is_empty());
        assert!(lib.delete_local_playlist(&mine.playlist.id).unwrap());
        assert!(!lib.delete_local_playlist(&mine.playlist.id).unwrap());
        lib.set_local_files(&[]).unwrap();
        assert!(lib.local_files().unwrap().is_empty() && lib.local_playlists().unwrap().is_empty());
    }

    #[test]
    fn an_old_database_gains_the_local_tables() {
        let dir = std::env::temp_dir().join(format!("sg-nolocal-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let path = dir.join("t.redb");
        {
            let s = Storage::open(&path).unwrap();
            s.library().replace_all(&data(), 1_700_000_000).unwrap();
            // As a released build left it: none of the local tables exist.
            let write = s.db.begin_write().unwrap();
            write.delete_table(LOCAL_FILES).unwrap();
            write.delete_table(LOCAL_FAVOURITES).unwrap();
            write.delete_table(LOCAL_PLAYLISTS).unwrap();
            write.delete_table(ALBUM_CREATED).unwrap();
            write.commit().unwrap();
        }
        let s = Storage::open(&path).unwrap();
        let lib = s.library();
        assert_eq!(lib.snapshot().unwrap().songs.len(), 3);
        assert!(lib.local_files().unwrap().is_empty());
        assert!(lib.local_favourites().unwrap().is_empty() && lib.local_playlists().unwrap().is_empty());
        drop(s);
        std::fs::remove_dir_all(&dir).ok();
    }

    fn tagged(key: &str, title: &str, artist: Option<&str>, album: Option<&str>) -> LocalFile {
        LocalFile { key: key.into(), title: title.into(), artist: artist.map(Into::into), album: album.map(Into::into), secs: 100, ..Default::default() }
    }

    fn with_files(files: &[LocalFile]) -> Storage {
        let s = synced();
        s.library().set_local_files(files).unwrap();
        s
    }

    #[test]
    fn album_dates_come_from_the_server_and_the_files() {
        let mut new = tagged("/m/forty.mp3", "Forty Floors", Some("Aurora Lane"), Some("Neon Hours"));
        new.modified = 500;
        let mut own = tagged("/m/1.flac", "One", Some("Nobody"), Some("Attic"));
        own.modified = 200;
        let s = with_files(&[new.clone(), own.clone()]);
        let mut server = data();
        server.album_created = [("al1".to_string(), 100), ("al2".to_string(), 300)].into();
        s.library().replace_all(&server, 1_700_000_000).unwrap();
        s.library().set_favourite(&local_song_id(&own.key), true).unwrap();
        let dated = |snap: &LibrarySnapshot| snap.recently_added().into_iter().map(|(a, at, here)| (a.name.clone(), at, here)).collect::<Vec<_>>();
        let snap = s.library().snapshot_with(true).unwrap();
        assert_eq!(dated(&snap), [("Neon Hours".to_string(), 500, true), ("Afterglow".to_string(), 300, false), ("Attic".to_string(), 200, true)]);
        // Kept apart: the local songs date nothing, are not listed, and are still found by id.
        let snap = s.library().snapshot_with(false).unwrap();
        assert_eq!(dated(&snap), [("Afterglow".to_string(), 300, false), ("Neon Hours".to_string(), 100, false)]);
        let id = local_song_id(&own.key);
        assert!(snap.listed(&id).is_none() && snap.song(&id).is_some() && snap.listed("s1").is_some());
        let liked: Vec<&str> = snap.favourite_songs(&[id.clone(), "s1".to_string(), "local:s:gone".to_string()].into()).into_iter().map(|s| s.title.as_str()).collect();
        assert_eq!(liked, ["Night Drive", "One"], "a favourite kept apart is still a favourite; one whose file left is not shown");
        // The next sync replaces the server's dates.
        s.library().replace_all(&data(), 1_700_000_100).unwrap();
        assert_eq!(dated(&s.library().snapshot_with(false).unwrap()), []);
    }

    #[test]
    fn local_songs_join_the_servers_artist_and_album() {
        let own = tagged("/m/forty.mp3", "Forty Floors", Some("AURORA LANE"), Some("néon hours"));
        let s = with_files(std::slice::from_ref(&own));
        let snap = s.library().snapshot_with(true).unwrap();
        assert_eq!(snap.counts, Counts { artists: 2, albums: 3, songs: 4 });
        let id = local_song_id(&own.key);
        let song = snap.song(&id).unwrap();
        assert_eq!((song.artist_id.as_deref(), song.album_id.as_deref()), (Some("ar1"), Some("al1")));
        assert_eq!((song.suffix.as_deref(), song.duration), (Some("mp3"), Some(100)));
        let album = snap.album_detail("al1").unwrap();
        assert_eq!(album.songs.len(), 3);
        assert_eq!(album.songs.iter().filter(|x| x.title == "Forty Floors").count(), 2);
        assert_eq!((album.album.name.as_str(), album.album.song_count, album.album.duration), ("Neon Hours", Some(3), Some(500)));
        assert!(!snap.local_only_album("al1") && !snap.local_only_artist("ar1"));
        assert_eq!(snap.local_key(&id), Some("/m/forty.mp3"));
        assert_eq!(snap.local_key("s1"), None);
        assert!(snap.search("forty", 9).songs.iter().any(|x| x.id == id));
    }

    #[test]
    fn an_unknown_album_becomes_a_local_one() {
        let mut a = tagged("/m/1.flac", "One", Some("Nobody"), Some("Attic"));
        a.cover = Some("local-9f3a".into());
        a.year = Some(1999);
        a.genre = Some("Dub".into());
        let b = tagged("/m/2.flac", "Two", Some("nobody"), Some("ATTIC"));
        let s = with_files(&[a.clone(), b]);
        let snap = s.library().snapshot_with(true).unwrap();
        assert_eq!(snap.counts, Counts { artists: 3, albums: 4, songs: 5 });
        let song = snap.song(&local_song_id(&a.key)).unwrap();
        let album = snap.album(song.album_id.as_deref().unwrap()).unwrap();
        assert!(snap.local_only_album(&album.id) && snap.local_only_artist(album.artist_id.as_deref().unwrap()));
        assert_eq!((album.song_count, album.duration, album.year, album.cover_art.as_deref()), (Some(2), Some(200), Some(1999), Some("local-9f3a")));
        let artist = snap.artists.iter().find(|x| Some(&x.id) == album.artist_id.as_ref()).unwrap();
        assert_eq!((artist.name.as_str(), artist.album_count), ("Nobody", Some(1)));
        assert_eq!(snap.albums_in_genre("Dub")[0].id, album.id);
    }

    #[test]
    fn an_album_is_filed_under_its_album_artist() {
        let mut a = tagged("/m/a.flac", "A", Some("Ayla"), Some("Summer"));
        a.album_artist = Some("Various".into());
        let mut b = tagged("/m/b.flac", "B", Some("Deniz"), Some("Summer"));
        b.album_artist = Some("Various".into());
        let s = with_files(&[a.clone(), b.clone()]);
        let snap = s.library().snapshot_with(true).unwrap();
        assert_eq!(snap.counts, Counts { artists: 5, albums: 4, songs: 5 });
        let (x, y) = (snap.song(&local_song_id(&a.key)).unwrap(), snap.song(&local_song_id(&b.key)).unwrap());
        assert_eq!(x.album_id, y.album_id);
        assert_ne!(x.artist_id, y.artist_id);
        assert_eq!(snap.album(x.album_id.as_deref().unwrap()).unwrap().artist.as_deref(), Some("Various"));
    }

    #[test]
    fn songs_without_tags_make_no_artist() {
        let own = tagged("/m/memo", "memo", None, None);
        let s = with_files(std::slice::from_ref(&own));
        let snap = s.library().snapshot_with(true).unwrap();
        assert_eq!(snap.counts, Counts { artists: 2, albums: 3, songs: 4 });
        let song = snap.song(&local_song_id(&own.key)).unwrap();
        assert_eq!((&song.artist, &song.artist_id, &song.album, &song.album_id, &song.suffix), (&None, &None, &None, &None, &None));
    }

    #[test]
    fn a_file_that_leaves_and_returns_keeps_its_favourite_place_and_count() {
        let (s, own, mine) = with_local_data();
        let lib = s.library();
        let id = local_song_id(&own.key);
        s.state().record_play(&id, 10).unwrap();
        lib.set_local_files(&[]).unwrap();
        assert!(lib.snapshot_with(true).unwrap().song(&id).is_none());
        lib.set_local_files(std::slice::from_ref(&own)).unwrap();
        let snap = lib.snapshot_with(true).unwrap();
        assert!(snap.song(&id).is_some() && snap.favourites.contains(&id) && snap.favourites.contains("s1"));
        assert_eq!(snap.playlists.iter().map(|p| p.playlist.name.as_str()).collect::<Vec<_>>(), ["Mine", "Road trip"]);
        assert_eq!(snap.playlists[0], mine);
        assert_eq!(s.state().play_stats().unwrap().iter().find(|p| p.song_id == id).unwrap().count, 1);
    }

    #[test]
    fn kept_apart_they_are_only_found_by_id() {
        let (s, own, mine) = with_local_data();
        let lib = s.library();
        let id = local_song_id(&own.key);
        let joined = tagged("/m/j.flac", "Joined", Some("Halden"), Some("Dry Ice"));
        lib.set_local_files(&[own.clone(), joined.clone(), tagged("/m/n.flac", "New", Some("Nobody"), Some("Attic"))]).unwrap();
        let snap = lib.snapshot_with(false).unwrap();
        assert_eq!(snap.counts, Counts { artists: 2, albums: 3, songs: 3 });
        assert!(snap.songs.iter().all(|x| !is_local(&x.id)) && snap.genres.iter().all(|g| g.name != "Folk"));
        assert_eq!(snap.song(&id).unwrap().title, "Own Song");
        assert_eq!(snap.local_key(&id), Some("/music/own.flac"));
        assert!(snap.favourites.contains(&id) && snap.playlists.contains(&mine));
        // It still knows the server's album it belongs to, and leads nowhere that is not shown.
        assert_eq!(snap.song(&local_song_id(&joined.key)).unwrap().album_id.as_deref(), Some("al3"));
        assert_eq!(snap.album_detail("al3").unwrap().songs.len(), 1);
        let new = snap.song(&local_song_id("/m/n.flac")).unwrap();
        assert_eq!((&new.artist_id, &new.album_id, new.artist.as_deref()), (&None, &None, Some("Nobody")));
        // The plain mirror knows nothing of this device.
        let mirror = lib.snapshot().unwrap();
        assert!(mirror.song(&id).is_none() && !mirror.favourites.contains(&id) && mirror.playlists.len() == 1);
    }

    #[test]
    fn one_playlist_is_stored_without_touching_the_others() {
        let s = Storage::in_memory().unwrap();
        let lib = s.library();
        let list = |id: &str, name: &str| PlaylistContents { playlist: Playlist { id: id.into(), name: name.into(), song_count: Some(1), duration: None, owner: None, cover_art: None, comment: None }, song_ids: vec!["s1".into()] };
        let held = || {
            let mut all = lib.mirror().unwrap().playlists;
            all.sort_by(|a, b| a.playlist.id.cmp(&b.playlist.id));
            all
        };
        lib.set_playlists(&[list("a", "One"), list("b", "Two")]).unwrap();
        lib.upsert_playlist(&list("a", "One again")).unwrap();
        assert_eq!(held(), [list("a", "One again"), list("b", "Two")]);
        lib.upsert_playlist(&list("c", "Three")).unwrap();
        assert_eq!(held(), [list("a", "One again"), list("b", "Two"), list("c", "Three")]);
        lib.remove_playlist("a").unwrap();
        lib.remove_playlist("gone").unwrap();
        assert_eq!(held(), [list("b", "Two"), list("c", "Three")]);
    }
}
