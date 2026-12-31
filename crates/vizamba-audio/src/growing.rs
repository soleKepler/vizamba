//! Playing a file that is still being downloaded.
//!
//! A downloader writes `song.flac.part` (plus `song.flac.len`, the full size, as soon
//! as it is known) and renames the `.part` file to `song.flac` when it is complete.
//! [`open_source`] hides this from the decoder: a finished file opens normally; a file
//! in progress is read as far as it has been written, and a read at the end of the
//! written part waits for more data. If the `.part` file disappears without the final
//! file showing up, the download failed and the read ends (an error for the decoder).

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;

/// How long a read may wait for data that has not arrived.
const STALL_TIMEOUT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(15);

/// Flags that end a wait for more data once any of them is set.
pub type Stops = Vec<Arc<AtomicBool>>;

/// `<path>.part` (the file while it is being downloaded).
pub fn part_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// `<path>.len` (holds the final size in bytes).
pub fn len_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".len");
    PathBuf::from(s)
}

/// Open `path` for decoding: the finished file, or the download in progress.
pub fn open_source(path: &Path) -> io::Result<Box<dyn MediaSource>> {
    open(path, Vec::new())
}

/// The same, for the player: once one of `stops` is set, a read that waits for a stalled download gives up at once
/// (instead of holding the player's shutdown, or a command, for up to `STALL_TIMEOUT`).
pub fn open_source_stoppable(path: &Path, stops: Stops) -> io::Result<Box<dyn MediaSource>> {
    open(path, stops)
}

fn open(path: &Path, stops: Stops) -> io::Result<Box<dyn MediaSource>> {
    // An internet radio station is not a file: its bytes arrive in a feed (see `live`).
    if crate::live::is_live(path) {
        return crate::live::source(path, stops).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "the live stream has ended"));
    }
    match File::open(path) {
        Ok(f) => Ok(Box::new(f)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let part = part_path(path);
            Ok(Box::new(GrowingFile { file: File::open(&part)?, path: path.to_path_buf(), part, pos: 0, complete: false, stops }))
        }
        Err(e) => Err(e),
    }
}

struct GrowingFile {
    file: File,
    path: PathBuf,
    part: PathBuf,
    pos: u64,
    /// The download has finished (we have seen the final file).
    complete: bool,
    /// For the player: see [`Stops`].
    stops: Stops,
}

impl GrowingFile {
    fn total(&self) -> Option<u64> {
        if let Ok(m) = std::fs::metadata(&self.path) {
            return Some(m.len());
        }
        std::fs::read_to_string(len_path(&self.path)).ok()?.trim().parse().ok()
    }
}

impl Read for GrowingFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let started = Instant::now();
        loop {
            let n = self.file.read(buf)?;
            if n > 0 || buf.is_empty() {
                self.pos += n as u64;
                return Ok(n);
            }
            // At the end of what has been written so far.
            if self.complete {
                return Ok(0);
            }
            if self.path.exists() {
                // Renamed while we had the file open: this handle now ends at the real end.
                self.complete = true;
                continue;
            }
            if !self.part.exists() {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "download failed"));
            }
            if self.stops.iter().any(|s| s.load(Ordering::Acquire)) {
                // Not `Interrupted`: readers try that again, for ever.
                return Err(io::Error::other("playback stopped"));
            }
            if started.elapsed() > STALL_TIMEOUT {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "download stalled"));
            }
            thread::sleep(POLL);
        }
    }
}

impl Seek for GrowingFile {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => p,
            SeekFrom::Current(d) => self.pos.saturating_add_signed(d),
            SeekFrom::End(d) => self
                .total()
                .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "size not known yet"))?
                .saturating_add_signed(d),
        };
        // Seeking past what has arrived is fine: the next read waits for it.
        self.pos = self.file.seek(SeekFrom::Start(target))?;
        Ok(self.pos)
    }
}

impl MediaSource for GrowingFile {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        std::fs::metadata(&self.path).ok().map(|m| m.len())
    }
}
