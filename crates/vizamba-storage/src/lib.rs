//! Vizamba's persistence: one redb database behind a few small repositories.
//!
//! The rest of the app talks only to the types in `model` and to the repos
//! (`LibraryRepo`, `QueueRepo`, `CacheRepo`, `StateRepo`); redb itself never leaks out.

pub mod auto_offline;
mod cache;
mod db;
mod error;
#[cfg(feature = "sqlite-import")]
pub mod import_sqlite;
mod library;
mod local;
mod lyricsidx;
pub mod model;
mod queue;
mod snapshot;
pub mod stage;
mod state;
mod stored;
pub mod textmatch;

pub use db::{in_use, Storage, SCHEMA_VERSION};
pub use error::{Error, Result};
pub use cache::{cover_key, safe_file_stem, song_key, CacheRepo};
pub use library::{LibraryRepo, SyncData};
pub use local::{is_local, local_playlist_id, local_song_id, LocalFile};
pub use lyricsidx::{IndexedLyrics, LyricsHit, LyricsIndex, LyricsIndexRepo};
pub use queue::QueueRepo;
pub use snapshot::{mix_recent, LibrarySnapshot};
pub use state::StateRepo;
