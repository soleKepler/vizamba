//! Downloading songs into the cache while they play.
//!
//! The file protocol is the one `vizamba_audio::growing` reads: data goes to
//! `<dest>.part`, the full size to `<dest>.len`, and the `.part` file is renamed to
//! `<dest>` when everything has arrived. On failure the `.part` file is removed, which
//! tells a reader (the player) that the download is dead.

use std::io::Write;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, RwLock};
use std::path::{Path, PathBuf};

use vizamba_audio::growing::{len_path, part_path};

use crate::subsonic::{Client, Error, Result};

pub use vizamba_storage::safe_file_stem;

/// Formats the engine has no decoder for: such a song is asked from the server as MP3 (the server converts it as it sends it).
const CONVERTED: [&str; 11] = ["wma", "wv", "ape", "dsf", "dff", "tta", "mpc", "ac3", "dts", "shn", "tak"];
/// The end of the cache name of a converted song, which tells [`download`] to ask for the conversion.
const CONVERTED_END: &str = ".converted.mp3";
/// The bit rate a converted song is asked for (kbit/s).
const CONVERTED_BITRATE: u32 = 320;

/// The bit rates offered for transcoding (kbit/s), best first; the user may also type one between the ends.
pub const BITRATES: [u32; 7] = [320, 256, 192, 160, 128, 96, 64];
pub const BITRATE_LEAST: u32 = 32;
pub const BITRATE_MOST: u32 = 320;

/// What the user asked for, set by the program whenever a setting (or, on the phone, the network) changes: the most kbit/s
/// for playing and for kept songs (0: the original file), and whether the server converts to MP3 rather than Opus.
static STREAM_KBPS: AtomicU32 = AtomicU32::new(0);
static KEPT_KBPS: AtomicU32 = AtomicU32::new(0);
static AS_MP3: AtomicBool = AtomicBool::new(false);
/// The songs kept offline: whatever quality of them is there plays.
static KEPT: RwLock<Option<HashSet<String>>> = RwLock::new(None);

pub fn set_quality(stream_kbps: u32, kept_kbps: u32, mp3: bool) {
    STREAM_KBPS.store(stream_kbps, Ordering::Relaxed);
    KEPT_KBPS.store(kept_kbps, Ordering::Relaxed);
    AS_MP3.store(mp3, Ordering::Relaxed);
}

pub fn set_kept(ids: impl IntoIterator<Item = String>) {
    if let Ok(mut kept) = KEPT.write() {
        *kept = Some(ids.into_iter().collect());
    }
}

/// One more song is kept (cheaper than telling the whole list again).
pub fn keep_one(id: &str) {
    if let Ok(mut kept) = KEPT.write() {
        let set = kept.get_or_insert_with(HashSet::new);
        if !set.contains(id) {
            set.insert(id.to_string());
        }
    }
}

/// The file a song is when it is fetched as asked for: the original (`<id>.<suffix>`; one the engine cannot decode is
/// `<id>.converted.mp3`), or with a bit rate limit `<id>.q<kbit/s>.<opus|mp3>`. Ids are used as file names, so anything
/// but letters, digits, `-` and `_` is replaced.
fn named(dir: &Path, song_id: &str, suffix: Option<&str>, kbps: u32, mp3: bool) -> PathBuf {
    let stem = safe_file_stem(song_id);
    if kbps > 0 {
        return dir.join(format!("{stem}.q{kbps}.{}", if mp3 { "mp3" } else { "opus" }));
    }
    let suffix = suffix.unwrap_or("audio");
    if CONVERTED.iter().any(|c| c.eq_ignore_ascii_case(suffix)) {
        return dir.join(format!("{stem}{CONVERTED_END}"));
    }
    dir.join(format!("{stem}.{}", safe_file_stem(suffix)))
}

/// A song's file that is there (or arriving) and good enough: the original, else the best converted one of at least
/// `least` kbit/s. When none is, the file it will be at `kbps`.
fn locate(dir: &Path, song_id: &str, suffix: Option<&str>, kbps: u32, mp3: bool, least: Option<u32>) -> PathBuf {
    let there = |p: &Path| p.exists() || part_path(p).exists();
    let original = named(dir, song_id, suffix, 0, mp3);
    if there(&original) {
        return original;
    }
    if let Some(least) = least {
        let kept = KEPT_KBPS.load(Ordering::Relaxed);
        let mut rates: Vec<u32> = BITRATES.iter().copied().chain([kbps, least, kept]).filter(|r| *r > 0 && *r >= least).collect();
        rates.sort_unstable_by(|a, b| b.cmp(a));
        rates.dedup();
        for r in rates {
            for format in [mp3, !mp3] {
                let p = named(dir, song_id, suffix, r, format);
                if there(&p) {
                    return p;
                }
            }
        }
    }
    named(dir, song_id, suffix, kbps, mp3)
}

/// The broken files thrown away since the program started: each once, so a song that is broken on the server itself is
/// not fetched over and over.
static DISCARDED: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// Throws away a cached song that is broken or incomplete, so that it is fetched again. Only a finished file directly in
/// the song cache `dir` (never one of the user's own), and each one once per run.
pub fn discard(dir: &Path, path: &Path) -> bool {
    if path.parent() != Some(dir) || !path.exists() {
        return false;
    }
    let Ok(mut done) = DISCARDED.lock() else { return false };
    let done = done.get_or_insert_with(HashSet::new);
    !done.contains(path) && std::fs::remove_file(path).is_ok() && done.insert(path.to_path_buf())
}

/// A lossless original in the cache that is smaller than the library says the song is: a download that stopped early. Only
/// for FLAC and WAV files that really are what their name says, because a server that converts as it sends gives smaller
/// files that are whole.
pub fn is_short(path: &Path, size: Option<u64>) -> bool {
    use std::io::Read;
    let magic: &[u8] = match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("flac") => b"fLaC",
        Some("wav") => b"RIFF",
        _ => return false,
    };
    let Some(size) = size else { return false };
    let mut head = [0u8; 4];
    std::fs::metadata(path).is_ok_and(|m| m.len() < size) && std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && head == magic
}

/// A copy exactly as large as the library says the song is: the server's file as it is, so that one which will not play is
/// broken on the server, and fetching it again would change nothing.
pub fn is_whole(path: &Path, size: Option<u64>) -> bool {
    size.is_some_and(|size| std::fs::metadata(path).is_ok_and(|m| m.len() == size))
}

/// Where a song to be played lives (or will arrive) in the cache. A file at the asked quality or better is used; a kept
/// song's file is used whatever its quality.
pub fn cache_path(dir: &Path, song_id: &str, suffix: Option<&str>) -> PathBuf {
    let (stream, mp3) = (STREAM_KBPS.load(Ordering::Relaxed), AS_MP3.load(Ordering::Relaxed));
    let kept = KEPT.read().ok().is_some_and(|k| k.as_ref().is_some_and(|k| k.contains(song_id)));
    // `None`: only the original will do.
    let least = if kept { Some(1) } else { (stream > 0).then_some(stream) };
    locate(dir, song_id, suffix, stream, mp3, least)
}

/// The file a kept song should be, at the quality chosen for kept songs: it is fetched until this one is there.
pub fn kept_path(dir: &Path, song_id: &str, suffix: Option<&str>) -> PathBuf {
    named(dir, song_id, suffix, KEPT_KBPS.load(Ordering::Relaxed), AS_MP3.load(Ordering::Relaxed))
}

/// The bit rate and format a file name asks for (`<id>.q<kbit/s>.<format>`).
fn asked(dest: &Path) -> Option<(u32, String)> {
    let name = dest.file_name()?.to_str()?;
    let mut parts = name.rsplitn(3, '.');
    let (format, quality) = (parts.next()?, parts.next()?);
    parts.next()?;
    let kbps: u32 = quality.strip_prefix('q')?.parse().ok()?;
    matches!(format, "opus" | "mp3").then(|| (kbps, format.to_string()))
}

/// A song has one file: once `dest` is complete, its other qualities go.
fn drop_other_files(dest: &Path) {
    let (Some(dir), Some(stem)) = (dest.parent(), dest.file_name().and_then(|n| n.to_str()).and_then(|n| n.split_once('.')).map(|(s, _)| format!("{s}."))) else { return };
    let Ok(files) = std::fs::read_dir(dir) else { return };
    for f in files.flatten() {
        let path = f.path();
        let other = path != dest && f.file_name().to_str().is_some_and(|n| n.starts_with(&stem) && !n.ends_with(".part") && !n.ends_with(".len"));
        if other {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Removes what downloads that were cut off left behind. Only for a start, when nothing is downloading: a `.part` file nobody
/// writes any more makes its song look like it is still arriving.
pub fn clean_parts(dir: &Path) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if f.path().extension().is_some_and(|x| x == "part" || x == "len") {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

/// Move finished song files from one cache folder to another; with `only` (file name beginnings), just those, and the rest
/// are removed. Nothing is removed until every song to be moved has arrived.
pub fn move_songs(from: &std::path::Path, to: &std::path::Path, only: Option<&HashSet<String>>) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    if std::fs::canonicalize(from).ok() == std::fs::canonicalize(to).ok() {
        return Ok(());
    }
    let mut old = Vec::new();
    for f in std::fs::read_dir(from).into_iter().flatten().flatten() {
        let (path, name) = (f.path(), f.file_name().to_string_lossy().into_owned());
        if !path.is_file() || name.ends_with(".part") || name.ends_with(".len") {
            continue;
        }
        if only.is_some_and(|kept| !kept.iter().any(|k| name.starts_with(k))) {
            old.push(path);
            continue;
        }
        let dest = to.join(&name);
        if std::fs::rename(&path, &dest).is_err() {
            // Copied under another name first: a full disk must not leave half a song that looks whole.
            let part = part_path(&dest);
            if let Err(e) = std::fs::copy(&path, &part).and_then(|_| std::fs::rename(&part, &dest)) {
                let _ = std::fs::remove_file(&part);
                return Err(e);
            }
            old.push(path);
        }
    }
    for path in old {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// Create the `.part` file so a player can open the song before the first byte arrives.
/// Call this before handing the path to the player, then start [`download`].
pub fn prepare(dest: &Path) -> std::io::Result<()> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::File::create(part_path(dest)).map(|_| ())
}

/// The biggest song file that is downloaded when the server says how big it is (room for hours of hi-res audio).
pub const MAX_SONG_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// How much a download may write when the server does not say how big it is.
pub const UNANNOUNCED_SONG_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// How many bytes a download may write: what the server announced (refused at once above `max`), or
/// `unannounced` when it announced nothing.
fn most_bytes(announced: Option<u64>, max: u64, unannounced: u64) -> Result<u64> {
    match announced {
        Some(n) if n > max => Err(Error::BadResponse(format!("the song is larger than {} GB, so it is not downloaded", max >> 30))),
        Some(n) => Ok(n),
        None => Ok(unannounced),
    }
}

/// Download `song_id` to `dest` (which `prepare` has been called for).
pub async fn download(client: &Client, song_id: &str, dest: &Path) -> Result<()> {
    let result = run(client, song_id, dest).await;
    if result.is_err() {
        let _ = std::fs::remove_file(part_path(dest));
        let _ = std::fs::remove_file(len_path(dest));
    }
    result
}

async fn run(client: &Client, song_id: &str, dest: &Path) -> Result<()> {
    let io = |e: std::io::Error| Error::BadResponse(format!("cache: {e}"));
    let converted = asked(dest).or_else(|| dest.to_string_lossy().ends_with(CONVERTED_END).then(|| (CONVERTED_BITRATE, "mp3".to_string())));
    let convert = converted.is_some();
    let mut resp = match &converted {
        Some((kbps, format)) => client.open_converted(song_id, format, *kbps).await?,
        None => client.open_stream(song_id).await?,
    };
    // A server converting as it sends may announce a size it only guesses, so none is relied on then.
    let expected = if convert { None } else { resp.content_length() };
    // A server that announces more than a song can be, or sends without end, is stopped (it would fill the disk).
    let cap = most_bytes(expected, MAX_SONG_BYTES, UNANNOUNCED_SONG_BYTES)?;
    if let Some(n) = expected {
        std::fs::write(len_path(dest), n.to_string()).map_err(io)?;
    }
    let mut file = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(part_path(dest)).map_err(io)?;
    let mut written: u64 = 0;
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.without_url())? {
        written += chunk.len() as u64;
        if written > cap {
            return Err(Error::BadResponse(if expected.is_some() { "the server sent more than the size it gave".to_string() } else { format!("the song is larger than {} GB, so it is not downloaded", cap >> 30) }));
        }
        file.write_all(&chunk).map_err(io)?;
    }
    // A stream that ends early is not a finished song: it must not be cached as one.
    if written == 0 {
        return Err(Error::BadResponse("cache: the server sent nothing".to_string()));
    }
    if let Some(n) = expected {
        if written != n {
            return Err(Error::BadResponse(format!("cache: the download stopped after {written} of {n} bytes")));
        }
    }
    file.flush().map_err(io)?;
    drop(file);
    // Someone else writing the same file (a second download of this song) would leave it other than what arrived.
    if std::fs::metadata(part_path(dest)).map_err(io)?.len() != written {
        return Err(Error::BadResponse("cache: the file changed while it arrived".to_string()));
    }
    std::fs::rename(part_path(dest), dest).map_err(io)?;
    let _ = std::fs::remove_file(len_path(dest));
    drop_other_files(dest);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cached_file_plays_when_it_is_good_enough() {
        let dir = std::env::temp_dir().join(format!("se-quality-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let at = |kbps, least| locate(&dir, "s1", Some("flac"), kbps, false, least);
        // Nothing there: the file it will be.
        assert_eq!(at(0, None), dir.join("s1.flac"));
        assert_eq!(at(192, Some(192)), dir.join("s1.q192.opus"));
        std::fs::write(dir.join("s1.q192.opus"), b"x").unwrap();
        assert_eq!(at(192, Some(192)), dir.join("s1.q192.opus"));
        assert_eq!(at(128, Some(128)), dir.join("s1.q192.opus"), "a better one plays");
        assert_eq!(at(320, Some(320)), dir.join("s1.q320.opus"), "a worse one does not");
        assert_eq!(at(0, None), dir.join("s1.flac"), "nor when the original is asked for");
        assert_eq!(at(0, Some(1)), dir.join("s1.q192.opus"), "a kept song plays whatever its quality");
        std::fs::write(dir.join("s1.flac"), b"x").unwrap();
        assert_eq!(at(96, Some(96)), dir.join("s1.flac"), "the original is the best there is");
        assert_eq!(asked(&dir.join("s1.q192.opus")), Some((192, "opus".to_string())));
        assert_eq!(asked(&dir.join("s1.flac")), None);
        drop_other_files(&dir.join("s1.flac"));
        assert!(!dir.join("s1.q192.opus").exists() && dir.join("s1.flac").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_download_can_never_grow_past_its_limit() {
        assert_eq!(most_bytes(Some(10), 100, 50).unwrap(), 10, "no more than was announced");
        assert_eq!(most_bytes(Some(80), 100, 50).unwrap(), 80, "an announced size may be above the unannounced ceiling");
        assert_eq!(most_bytes(None, 100, 50).unwrap(), 50, "nothing announced: the smaller ceiling");
        assert!(most_bytes(Some(101), 100, 50).is_err(), "an announcement above the ceiling is refused");
        assert_eq!((MAX_SONG_BYTES >> 30, UNANNOUNCED_SONG_BYTES >> 30), (8, 2));
    }

    #[test]
    fn names_windows_keeps_for_devices_become_plain_files() {
        for name in ["CON", "nul", "Aux", "PRN", "COM1", "lpt9"] {
            assert_eq!(safe_file_stem(name), format!("_{name}"), "{name}");
        }
        for name in ["CONSOLE", "COMMA", "LPT10", "song-1", "NUL_2"] {
            assert_eq!(safe_file_stem(name), name, "{name}");
        }
        assert_eq!(safe_file_stem(""), "_");
        assert_eq!(safe_file_stem("../../.bashrc"), "_______bashrc");
        assert_eq!(safe_file_stem("C:\\Windows"), "C__Windows");
        assert_eq!(cache_path(Path::new("/c"), "NUL", Some("flac")), Path::new("/c/_NUL.flac"));
    }

    #[test]
    fn cache_paths_are_safe_file_names() {
        let p = cache_path(Path::new("/c"), "1nAP46f5Q8HbMpUvpqTI1d", Some("flac"));
        assert_eq!(p, Path::new("/c/1nAP46f5Q8HbMpUvpqTI1d.flac"));
        let evil = cache_path(Path::new("/c"), "../../etc/passwd", Some("f/l"));
        assert_eq!(evil.parent(), Some(Path::new("/c"))); // cannot escape the cache directory
        assert!(cache_path(Path::new("/c"), "x", None).to_string_lossy().ends_with("x.audio"));
    }

    #[test]
    fn a_short_or_broken_copy_is_thrown_away_once_and_nothing_else_is() {
        let dir = std::env::temp_dir().join(format!("se-short-{}", std::process::id()));
        let other = dir.join("music");
        std::fs::create_dir_all(&other).unwrap();
        let (flac, opus, own) = (dir.join("a.flac"), dir.join("b.flac"), other.join("c.flac"));
        for (path, bytes) in [(&flac, &b"fLaC1234"[..]), (&opus, b"OggS1234"), (&own, b"fLaC1234")] {
            std::fs::write(path, bytes).unwrap();
        }
        assert!(is_short(&flac, Some(100)));
        assert!(!is_short(&flac, Some(8)) && !is_short(&flac, None), "whole, or nothing to compare with");
        assert!(!is_short(&opus, Some(100)), "converted by the server: smaller and whole");
        assert!(!discard(&dir, &own), "never a file outside the cache");
        assert!(own.exists());
        assert!(discard(&dir, &flac) && !flac.exists());
        std::fs::write(&flac, b"fLaC1234").unwrap();
        assert!(!discard(&dir, &flac) && flac.exists(), "once per run");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn prepare_creates_the_part_file() {
        let dir = std::env::temp_dir().join(format!("sg-dl-{}", std::process::id()));
        let dest = dir.join("a.flac");
        prepare(&dest).unwrap();
        assert!(part_path(&dest).exists());
        assert!(!dest.exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}

#[cfg(test)]
mod converted_tests {
    use super::*;

    #[test]
    fn a_format_the_engine_cannot_decode_is_cached_as_a_converted_mp3() {
        let dir = Path::new("/c");
        assert_eq!(cache_path(dir, "s1", Some("WMA")), Path::new("/c/s1.converted.mp3"));
        assert_eq!(cache_path(dir, "s1", Some("wv")), Path::new("/c/s1.converted.mp3"));
        for plays in ["flac", "mp3", "opus", "m4a", "ogg", "wav"] {
            assert_eq!(cache_path(dir, "s1", Some(plays)), PathBuf::from(format!("/c/s1.{plays}")));
        }
    }
}
