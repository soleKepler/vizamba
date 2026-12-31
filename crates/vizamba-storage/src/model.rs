//! The records the rest of the app works with. They are plain data; how they are laid out
//! on disk (see `stored`) is a separate, versioned matter, so these can change freely.
//!
//! The library types also deserialize the OpenSubsonic JSON (hence the camelCase names and
//! the defaults): the client in `vizamba-core` re-exports them.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub album_count: Option<u32>,
    #[serde(default)]
    pub cover_art: Option<String>,
}

/// One credited artist of a song or album (OpenSubsonic `artists`). The id is missing when the
/// server has no artist of that name.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRef {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    /// Albums are called `name` in lists and `title` elsewhere; both are accepted.
    #[serde(alias = "title")]
    pub name: String,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub song_count: Option<u32>,
    /// Seconds.
    #[serde(default)]
    pub duration: Option<u32>,
    #[serde(default)]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub artists: Vec<ArtistRef>,
}

/// OpenSubsonic extension: loudness values the server read from the file's tags.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayGain {
    pub track_gain: Option<f32>,
    pub album_gain: Option<f32>,
    pub track_peak: Option<f32>,
    pub album_peak: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub album_id: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub track: Option<u32>,
    #[serde(default)]
    pub disc_number: Option<u32>,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub genre: Option<String>,
    /// Seconds.
    #[serde(default)]
    pub duration: Option<u32>,
    #[serde(default)]
    pub cover_art: Option<String>,
    /// File extension on the server ("flac", "mp3", ...).
    #[serde(default)]
    pub suffix: Option<String>,
    /// kbit/s.
    #[serde(default)]
    pub bit_rate: Option<u32>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub replay_gain: Option<ReplayGain>,
    #[serde(default)]
    pub artists: Vec<ArtistRef>,
    /// The user's rating, 1 to 5 stars (OpenSubsonic `userRating`); none = not rated.
    #[serde(default)]
    pub user_rating: Option<u8>,
}

impl Song {
    /// Key for ordering the songs of an album: disc, then track.
    pub fn order_key(&self) -> u32 {
        (self.disc_number.unwrap_or(0).min(0xFFFF) << 16) | self.track.unwrap_or(0).min(0xFFFF)
    }

    /// The genre as filed in the genre index ("" = none).
    pub fn genre_key(&self) -> &str {
        self.genre.as_deref().map(str::trim).unwrap_or("")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub song_count: Option<u32>,
    /// Seconds.
    #[serde(default)]
    pub duration: Option<u32>,
    #[serde(default)]
    pub owner: Option<String>,
    /// The server's picture of the playlist (a chosen one, or the one it makes of the albums).
    #[serde(default)]
    pub cover_art: Option<String>,
    /// The server's comment on it; Vizamba's own mixes are marked here.
    #[serde(default)]
    pub comment: Option<String>,
}

/// A playlist as mirrored: its details and its songs in order (by id).
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistContents {
    pub playlist: Playlist,
    pub song_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genre {
    /// "" = songs without a genre.
    pub name: String,
    pub song_count: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub artists: u32,
    pub albums: u32,
    pub songs: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlbumDetail {
    pub album: Album,
    pub songs: Vec<Song>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchResult {
    pub artists: Vec<Artist>,
    pub albums: Vec<Album>,
    pub songs: Vec<Song>,
}

// ---- queue ----

/// What the app knows about a queue entry beyond its file (songs from a server).
#[derive(Debug, Clone, PartialEq)]
pub struct QueueMeta {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub song_id: Option<String>,
    pub suffix: Option<String>,
    pub cover_art: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QueueEntry {
    /// Unique and never reused within a queue.
    pub id: u64,
    pub path: String,
    pub meta: Option<QueueMeta>,
}

/// The whole play queue, as saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QueueSnapshot {
    /// In display order.
    pub entries: Vec<QueueEntry>,
    pub current: Option<u64>,
    pub position_ms: u64,
    pub shuffle: bool,
    /// Play order (entry ids) while shuffle is on.
    pub shuffled: Vec<u64>,
    /// 0 off, 1 all, 2 one.
    pub repeat: u8,
    pub next_id: u64,
}

// ---- cache ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheKind {
    Song,
    Cover,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheEntry {
    /// "song:<id>" or "cover:<id>".
    pub key: String,
    pub path: String,
    pub size: u64,
    /// Milliseconds since the Unix epoch.
    pub last_access_ms: u64,
    pub kind: CacheKind,
}

/// An album kept for offline listening: its songs are never evicted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineAlbum {
    pub id: String,
    pub name: String,
    /// Server id and file suffix of each song.
    pub songs: Vec<(String, Option<String>)>,
}

// ---- pins and scrobbles ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinKind {
    Artist,
    Album,
    Playlist,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub kind: PinKind,
    pub id: String,
    pub name: String,
}

/// How often a song was played on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayStat {
    pub song_id: String,
    pub count: u32,
    /// Milliseconds since the Unix epoch.
    pub last_ms: u64,
}

/// A play that has not reached the server yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingScrobble {
    pub song_id: String,
    /// Milliseconds since the Unix epoch.
    pub started_ms: u64,
}
