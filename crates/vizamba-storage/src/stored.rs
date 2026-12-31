//! How records are written to disk.
//!
//! Every stored value is a postcard-encoded *enum* whose variant is its version
//! (`V1(...)`). The V1 structs are frozen copies of the model types: when a model type
//! changes, a `V2` variant is added next to them and old data keeps decoding (a migration
//! can then upgrade it). Never edit a `...V1` struct once released.

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::local::LocalFile;
use crate::model::*;

pub(crate) fn encode<T: Serialize>(v: &T) -> Result<Vec<u8>> {
    Ok(postcard::to_stdvec(v)?)
}

pub(crate) fn decode<T: for<'a> Deserialize<'a>>(bytes: &[u8]) -> Result<T> {
    Ok(postcard::from_bytes(bytes)?)
}

/// Define a frozen V1 struct, its versioned enum and conversions to and from a model
/// type with exactly the same fields.
macro_rules! frozen {
    ($frozen:ident, $versioned:ident, $model:ident, { $($f:ident : $t:ty),* $(,)? }) => {
        #[derive(Serialize, Deserialize)]
        pub(crate) struct $frozen { $(pub $f: $t),* }

        #[derive(Serialize, Deserialize)]
        pub(crate) enum $versioned {
            V1($frozen),
        }

        impl From<&$model> for $versioned {
            fn from(m: &$model) -> Self {
                $versioned::V1($frozen { $($f: m.$f.clone()),* })
            }
        }

        impl From<$versioned> for $model {
            fn from(s: $versioned) -> Self {
                match s {
                    $versioned::V1(v) => $model { $($f: v.$f),* },
                }
            }
        }
    };
}

frozen!(LocalFileV1, StoredLocalFile, LocalFile, {
    key: String, title: String, artist: Option<String>, album: Option<String>, album_artist: Option<String>,
    genre: Option<String>, cover: Option<String>, track: Option<u32>, disc: Option<u32>, year: Option<u32>,
    secs: u32, modified: i64,
});

frozen!(ArtistV1, StoredArtist, Artist, {
    id: String, name: String, album_count: Option<u32>, cover_art: Option<String>,
});

#[derive(Serialize, Deserialize)]
pub(crate) struct AlbumV1 {
    pub id: String,
    pub name: String,
    pub artist: Option<String>,
    pub artist_id: Option<String>,
    pub year: Option<u32>,
    pub song_count: Option<u32>,
    pub duration: Option<u32>,
    pub cover_art: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct AlbumV2 {
    pub album: AlbumV1,
    pub artists: Vec<(Option<String>, String)>,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredAlbum {
    V1(AlbumV1),
    V2(AlbumV2),
}

fn credits_out(artists: &[ArtistRef]) -> Vec<(Option<String>, String)> {
    artists.iter().map(|a| (a.id.clone(), a.name.clone())).collect()
}

fn credits_in(artists: Vec<(Option<String>, String)>) -> Vec<ArtistRef> {
    artists.into_iter().map(|(id, name)| ArtistRef { id, name }).collect()
}

fn album_from(v: AlbumV1, artists: Vec<ArtistRef>) -> Album {
    Album { id: v.id, name: v.name, artist: v.artist, artist_id: v.artist_id, year: v.year, song_count: v.song_count, duration: v.duration, cover_art: v.cover_art, artists }
}

impl From<&Album> for StoredAlbum {
    fn from(m: &Album) -> Self {
        StoredAlbum::V2(AlbumV2 {
            album: AlbumV1 { id: m.id.clone(), name: m.name.clone(), artist: m.artist.clone(), artist_id: m.artist_id.clone(), year: m.year, song_count: m.song_count, duration: m.duration, cover_art: m.cover_art.clone() },
            artists: credits_out(&m.artists),
        })
    }
}

impl From<StoredAlbum> for Album {
    fn from(s: StoredAlbum) -> Self {
        match s {
            StoredAlbum::V1(v) => album_from(v, Vec::new()),
            StoredAlbum::V2(v) => album_from(v.album, credits_in(v.artists)),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ReplayGainV1 {
    pub track_gain: Option<f32>,
    pub album_gain: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_peak: Option<f32>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SongV1 {
    pub id: String,
    pub title: String,
    pub album: Option<String>,
    pub album_id: Option<String>,
    pub artist: Option<String>,
    pub artist_id: Option<String>,
    pub track: Option<u32>,
    pub disc_number: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub duration: Option<u32>,
    pub cover_art: Option<String>,
    pub suffix: Option<String>,
    pub bit_rate: Option<u32>,
    pub size: Option<u64>,
    pub replay_gain: Option<ReplayGainV1>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SongV2 {
    pub song: SongV1,
    pub artists: Vec<(Option<String>, String)>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct SongV3 {
    pub song: SongV1,
    pub artists: Vec<(Option<String>, String)>,
    pub user_rating: Option<u8>,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredSong {
    V1(SongV1),
    V2(SongV2),
    V3(SongV3),
}

impl From<&Song> for StoredSong {
    fn from(s: &Song) -> Self {
        StoredSong::V3(SongV3 { artists: credits_out(&s.artists), user_rating: s.user_rating, song: SongV1 {
            id: s.id.clone(),
            title: s.title.clone(),
            album: s.album.clone(),
            album_id: s.album_id.clone(),
            artist: s.artist.clone(),
            artist_id: s.artist_id.clone(),
            track: s.track,
            disc_number: s.disc_number,
            year: s.year,
            genre: s.genre.clone(),
            duration: s.duration,
            cover_art: s.cover_art.clone(),
            suffix: s.suffix.clone(),
            bit_rate: s.bit_rate,
            size: s.size,
            replay_gain: s.replay_gain.map(|r| ReplayGainV1 {
                track_gain: r.track_gain,
                album_gain: r.album_gain,
                track_peak: r.track_peak,
                album_peak: r.album_peak,
            }),
        } })
    }
}

impl From<StoredSong> for Song {
    fn from(s: StoredSong) -> Self {
        match s {
            StoredSong::V1(v) => song_from(v, Vec::new(), None),
            StoredSong::V2(v) => song_from(v.song, credits_in(v.artists), None),
            StoredSong::V3(v) => song_from(v.song, credits_in(v.artists), v.user_rating),
        }
    }
}

fn song_from(v: SongV1, artists: Vec<ArtistRef>, user_rating: Option<u8>) -> Song {
    Song {
        id: v.id,
        title: v.title,
        album: v.album,
        album_id: v.album_id,
        artist: v.artist,
        artist_id: v.artist_id,
        track: v.track,
        disc_number: v.disc_number,
        year: v.year,
        genre: v.genre,
        duration: v.duration,
        cover_art: v.cover_art,
        suffix: v.suffix,
        bit_rate: v.bit_rate,
        size: v.size,
        replay_gain: v.replay_gain.map(|r| ReplayGain { track_gain: r.track_gain, album_gain: r.album_gain, track_peak: r.track_peak, album_peak: r.album_peak }),
        artists,
        user_rating,
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PlaylistV1 {
    pub id: String,
    pub name: String,
    pub song_count: Option<u32>,
    pub duration: Option<u32>,
    pub owner: Option<String>,
    pub song_ids: Vec<String>,
}

/// As [`PlaylistV1`], with the server's picture.
#[derive(Serialize, Deserialize)]
pub(crate) struct PlaylistV2 {
    pub id: String,
    pub name: String,
    pub song_count: Option<u32>,
    pub duration: Option<u32>,
    pub owner: Option<String>,
    pub song_ids: Vec<String>,
    pub cover_art: Option<String>,
}

/// As [`PlaylistV2`], with the server's comment.
#[derive(Serialize, Deserialize)]
pub(crate) struct PlaylistV3 {
    pub id: String,
    pub name: String,
    pub song_count: Option<u32>,
    pub duration: Option<u32>,
    pub owner: Option<String>,
    pub song_ids: Vec<String>,
    pub cover_art: Option<String>,
    pub comment: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredPlaylist {
    V1(PlaylistV1),
    V2(PlaylistV2),
    V3(PlaylistV3),
}

impl From<&PlaylistContents> for StoredPlaylist {
    fn from(p: &PlaylistContents) -> Self {
        StoredPlaylist::V3(PlaylistV3 {
            id: p.playlist.id.clone(),
            name: p.playlist.name.clone(),
            song_count: p.playlist.song_count,
            duration: p.playlist.duration,
            owner: p.playlist.owner.clone(),
            song_ids: p.song_ids.clone(),
            cover_art: p.playlist.cover_art.clone(),
            comment: p.playlist.comment.clone(),
        })
    }
}

impl From<StoredPlaylist> for PlaylistContents {
    fn from(s: StoredPlaylist) -> Self {
        match s {
            StoredPlaylist::V1(v) => PlaylistContents {
                playlist: Playlist { id: v.id, name: v.name, song_count: v.song_count, duration: v.duration, owner: v.owner, cover_art: None, comment: None },
                song_ids: v.song_ids,
            },
            StoredPlaylist::V2(v) => PlaylistContents {
                playlist: Playlist { id: v.id, name: v.name, song_count: v.song_count, duration: v.duration, owner: v.owner, cover_art: v.cover_art, comment: None },
                song_ids: v.song_ids,
            },
            StoredPlaylist::V3(v) => PlaylistContents {
                playlist: Playlist { id: v.id, name: v.name, song_count: v.song_count, duration: v.duration, owner: v.owner, cover_art: v.cover_art, comment: v.comment },
                song_ids: v.song_ids,
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct LoudnessV1 {
    pub lufs: f32,
    pub peak: f32,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredLoudness {
    V1(LoudnessV1),
}

#[derive(Serialize, Deserialize)]
pub(crate) struct VocalsV1 {
    pub algorithm: u8,
    pub spans: Vec<(u32, u32)>,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredVocals {
    V1(VocalsV1),
}

// ---- queue ----

#[derive(Serialize, Deserialize)]
pub(crate) struct QueueMetaV1 {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub song_id: Option<String>,
    pub suffix: Option<String>,
    pub cover_art: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct QueueEntryV1 {
    pub id: u64,
    pub path: String,
    pub meta: Option<QueueMetaV1>,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredQueueEntry {
    V1(QueueEntryV1),
}

impl From<&QueueEntry> for StoredQueueEntry {
    fn from(e: &QueueEntry) -> Self {
        StoredQueueEntry::V1(QueueEntryV1 {
            id: e.id,
            path: e.path.clone(),
            meta: e.meta.as_ref().map(|m| QueueMetaV1 {
                title: m.title.clone(),
                artist: m.artist.clone(),
                album: m.album.clone(),
                song_id: m.song_id.clone(),
                suffix: m.suffix.clone(),
                cover_art: m.cover_art.clone(),
            }),
        })
    }
}

impl From<StoredQueueEntry> for QueueEntry {
    fn from(s: StoredQueueEntry) -> Self {
        match s {
            StoredQueueEntry::V1(v) => QueueEntry {
                id: v.id,
                path: v.path,
                meta: v.meta.map(|m| QueueMeta {
                    title: m.title,
                    artist: m.artist,
                    album: m.album,
                    song_id: m.song_id,
                    suffix: m.suffix,
                    cover_art: m.cover_art,
                }),
            },
        }
    }
}

/// The queue's one-row state: the order of the entries and where playback was.
#[derive(Serialize, Deserialize)]
pub(crate) struct QueueStateV1 {
    pub order: Vec<u64>,
    pub current: Option<u64>,
    pub position_ms: u64,
    pub shuffle: bool,
    pub shuffled: Vec<u64>,
    pub repeat: u8,
    pub next_id: u64,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredQueueState {
    V1(QueueStateV1),
}

// ---- cache ----

#[derive(Serialize, Deserialize)]
pub(crate) struct CacheEntryV1 {
    pub key: String,
    pub path: String,
    pub size: u64,
    pub last_access_ms: u64,
    /// 0 song, 1 cover.
    pub kind: u8,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredCacheEntry {
    V1(CacheEntryV1),
}

impl From<&CacheEntry> for StoredCacheEntry {
    fn from(e: &CacheEntry) -> Self {
        StoredCacheEntry::V1(CacheEntryV1 {
            key: e.key.clone(),
            path: e.path.clone(),
            size: e.size,
            last_access_ms: e.last_access_ms,
            kind: match e.kind {
                CacheKind::Song => 0,
                CacheKind::Cover => 1,
            },
        })
    }
}

impl From<StoredCacheEntry> for CacheEntry {
    fn from(s: StoredCacheEntry) -> Self {
        match s {
            StoredCacheEntry::V1(v) => CacheEntry {
                key: v.key,
                path: v.path,
                size: v.size,
                last_access_ms: v.last_access_ms,
                kind: if v.kind == 1 { CacheKind::Cover } else { CacheKind::Song },
            },
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct OfflineAlbumV1 {
    pub id: String,
    pub name: String,
    pub songs: Vec<(String, Option<String>)>,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredOfflineAlbum {
    V1(OfflineAlbumV1),
}

impl From<&OfflineAlbum> for StoredOfflineAlbum {
    fn from(a: &OfflineAlbum) -> Self {
        StoredOfflineAlbum::V1(OfflineAlbumV1 { id: a.id.clone(), name: a.name.clone(), songs: a.songs.clone() })
    }
}

impl From<StoredOfflineAlbum> for OfflineAlbum {
    fn from(s: StoredOfflineAlbum) -> Self {
        match s {
            StoredOfflineAlbum::V1(v) => OfflineAlbum { id: v.id, name: v.name, songs: v.songs },
        }
    }
}

// ---- pins ----

#[derive(Serialize, Deserialize)]
pub(crate) struct PinV1 {
    pub name: String,
    /// Position in the sidebar (pins keep the order they were made in).
    pub order: u64,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PlayV1 {
    pub count: u32,
    pub last_ms: u64,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredPlay {
    V1(PlayV1),
}

#[derive(Serialize, Deserialize)]
pub(crate) enum StoredPin {
    V1(PinV1),
}

pub(crate) fn pin_kind_code(k: PinKind) -> u8 {
    match k {
        PinKind::Artist => 0,
        PinKind::Album => 1,
        PinKind::Playlist => 2,
    }
}

pub(crate) fn pin_kind_from(code: u8) -> Option<PinKind> {
    match code {
        0 => Some(PinKind::Artist),
        1 => Some(PinKind::Album),
        2 => Some(PinKind::Playlist),
        _ => None,
    }
}

#[cfg(test)]
mod credit_tests {
    use super::*;
    use crate::snapshot::tests::{album, song};

    #[test]
    fn songs_and_albums_keep_their_credited_artists_and_old_records_still_read() {
        let mut s = song("s1", "Duet", "Album", "al1", "Artist A & Artist B", 1);
        s.artists = vec![ArtistRef { id: Some("a".into()), name: "Artist A".into() }, ArtistRef { id: None, name: "Artist B".into() }];
        s.user_rating = Some(4);
        let back: Song = decode::<StoredSong>(&encode(&StoredSong::from(&s)).unwrap()).unwrap().into();
        assert_eq!(back, s);

        let mut al = album("al1", "Album", "Artist A & Artist B", "a", 2020);
        al.artists = s.artists.clone();
        let back: Album = decode::<StoredAlbum>(&encode(&StoredAlbum::from(&al)).unwrap()).unwrap().into();
        assert_eq!(back, al);

        let old = StoredSong::V1(SongV1 {
            id: "o".into(), title: "Old".into(), album: None, album_id: None, artist: Some("X".into()), artist_id: Some("x".into()), track: None, disc_number: None, year: None, genre: None,
            duration: None, cover_art: None, suffix: None, bit_rate: None, size: None, replay_gain: None,
        });
        let read: Song = decode::<StoredSong>(&encode(&old).unwrap()).unwrap().into();
        assert!(read.artists.is_empty() && read.artist_id.as_deref() == Some("x") && read.user_rating.is_none());
        let old_album = StoredAlbum::V1(AlbumV1 { id: "al".into(), name: "A".into(), artist: None, artist_id: None, year: None, song_count: None, duration: None, cover_art: None });
        let read: Album = decode::<StoredAlbum>(&encode(&old_album).unwrap()).unwrap().into();
        assert!(read.artists.is_empty());
    }

    #[test]
    fn playlists_keep_the_servers_picture_and_old_records_still_read() {
        let list = PlaylistContents { playlist: Playlist { id: "p".into(), name: "Mix".into(), song_count: Some(1), duration: None, owner: None, cover_art: Some("pl-p_ab".into()), comment: None }, song_ids: vec!["s".into()] };
        let back: PlaylistContents = decode::<StoredPlaylist>(&encode(&StoredPlaylist::from(&list)).unwrap()).unwrap().into();
        assert_eq!(back, list);
        let old = StoredPlaylist::V1(PlaylistV1 { id: "p".into(), name: "Mix".into(), song_count: Some(1), duration: None, owner: None, song_ids: vec!["s".into()] });
        let read: PlaylistContents = decode::<StoredPlaylist>(&encode(&old).unwrap()).unwrap().into();
        assert!(read.playlist.cover_art.is_none() && read.song_ids == ["s"]);
    }

    #[test]
    fn a_playlist_keeps_its_comment_and_old_records_still_read() {
        let list = PlaylistContents { playlist: Playlist { id: "p".into(), name: "Today".into(), song_count: Some(1), duration: None, owner: Some("alice".into()), cover_art: None, comment: Some("vizamba:mix:today".into()) }, song_ids: vec!["s".into()] };
        let back: PlaylistContents = decode::<StoredPlaylist>(&encode(&StoredPlaylist::from(&list)).unwrap()).unwrap().into();
        assert_eq!(back, list);
        let old = StoredPlaylist::V2(PlaylistV2 { id: "p".into(), name: "Mix".into(), song_count: Some(1), duration: None, owner: None, song_ids: vec!["s".into()], cover_art: Some("c".into()) });
        let read: PlaylistContents = decode::<StoredPlaylist>(&encode(&old).unwrap()).unwrap().into();
        assert!(read.playlist.comment.is_none() && read.playlist.cover_art.as_deref() == Some("c"));
    }
}
