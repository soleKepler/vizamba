//! Vizamba core: everything that is not UI or audio.
//!
//! * [`subsonic`]: client for OpenSubsonic servers (Navidrome and friends); the same client speaks to Jellyfin through [`jellyfin`].
//! * [`download`]: fetching songs into the cache while they play.
//! * [`scrobble`]: when a play counts and what the server is told, the same on the computer and the phone.
//! * [`update`]: finding a newer version of the program and fetching it, checked against a signature.
//! * [`discover`]: similar songs (radio), the "Made for you" playlists and share links.
//! * [`smartplaylist`]: the rules of a Navidrome smart playlist, and the calls that read and change them.
//! * [`mixes`]: the playlists Vizamba makes for the user (today's songs).
//! * [`sync`]: fetching the whole library from the server (storing it is `vizamba-storage`'s job).

pub mod redact;
pub mod accent;
pub mod activity;
pub mod animcover;
pub mod artistfetch;
pub mod artiststore;
pub mod artistinfo;
pub mod discover;
pub mod download;
pub mod filling;
pub mod lrclib;
pub mod lyricscache;
pub mod lyricsmarks;
pub mod mixes;
pub mod pictures;
pub mod safefile;
pub mod net;
pub mod pairing;
pub mod radio;
pub mod reach;
pub mod partysync;
pub mod scrobble;
pub mod smartplaylist;
pub mod jellyfin;
pub mod subsonic;
pub mod update;
pub mod sync;
