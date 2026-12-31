//! Playing something that has no end and no files: an internet radio station.
//!
//! The engine plays paths. A station is given one that is not on any disk: `vizamba-live:<n>`. Whoever fetches the stream (the
//! program's networking, not the engine's) makes a [`Feed`] with [`open`], writes the stream's audio bytes into it as they
//! arrive, and plays the feed's [`Feed::path`] like a file. The decoder reads it through [`source`] (see
//! `growing::open_source`): it blocks while nothing has arrived, cannot be sought, and ends when the feed is finished or
//! given up. Nothing is written to a disk, so nothing of a station can end up in the cache.
//!
//! A feed holds at most [`MAX_BUFFERED`] bytes. When nothing reads (playback paused, or the output is stopped), the oldest
//! bytes are dropped, so resuming jumps to the live edge instead of replaying what was missed. That is what live means.

use std::collections::{HashMap, VecDeque};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;

/// What every path of a feed starts with.
pub const SCHEME: &str = "vizamba-live:";

/// The most a feed keeps for a reader that does not read (about two minutes of a 128 kbit/s station).
pub const MAX_BUFFERED: usize = 2 * 1024 * 1024;

/// How long a read waits for a station that sends nothing before it gives up (the engine then moves on).
const SILENCE_TIMEOUT: Duration = Duration::from_secs(30);
/// How often a waiting read looks at the stop flags.
const POLL: Duration = Duration::from_millis(50);

#[derive(Default)]
struct State {
    bytes: VecDeque<u8>,
    /// The station will send no more.
    done: bool,
}

struct Shared {
    state: Mutex<State>,
    more: Condvar,
}

fn registry() -> &'static Mutex<HashMap<u64, Arc<Shared>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, Arc<Shared>>>> = OnceLock::new();
    REGISTRY.get_or_init(Default::default)
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The writing end of a live stream, held by whoever fetches it. Dropping it finishes the stream and forgets it.
pub struct Feed {
    n: u64,
    shared: Arc<Shared>,
}

/// Start a feed. Its [`Feed::path`] can be played at once: the decoder waits for the first bytes.
pub fn open() -> Feed {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let shared = Arc::new(Shared { state: Mutex::new(State::default()), more: Condvar::new() });
    lock(registry()).insert(n, shared.clone());
    Feed { n, shared }
}

impl Feed {
    /// The path to give the player.
    pub fn path(&self) -> PathBuf {
        PathBuf::from(format!("{SCHEME}{}", self.n))
    }

    /// Add what arrived. The oldest bytes go when the feed is full (nobody is listening closely).
    pub fn push(&self, data: &[u8]) {
        let mut st = lock(&self.shared.state);
        st.bytes.extend(data);
        let over = st.bytes.len().saturating_sub(MAX_BUFFERED);
        if over > 0 {
            st.bytes.drain(..over);
        }
        self.shared.more.notify_all();
    }

    /// How many bytes wait to be read.
    pub fn buffered(&self) -> usize {
        lock(&self.shared.state).bytes.len()
    }

    /// The station will send no more: a reader ends once it has read what is left.
    pub fn finish(&self) {
        lock(&self.shared.state).done = true;
        self.shared.more.notify_all();
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.finish();
        lock(registry()).remove(&self.n);
    }
}

/// Is this the path of a feed?
pub fn is_live(path: &Path) -> bool {
    path.to_str().is_some_and(|p| p.starts_with(SCHEME))
}

/// The reading end for `path`, for the decoder; none when no such feed (any more). `stops` end a wait for bytes at once.
pub fn source(path: &Path, stops: Vec<Arc<AtomicBool>>) -> Option<Box<dyn MediaSource>> {
    let n: u64 = path.to_str()?.strip_prefix(SCHEME)?.parse().ok()?;
    let shared = lock(registry()).get(&n)?.clone();
    Some(Box::new(Reader { shared, stops, pos: 0 }))
}

struct Reader {
    shared: Arc<Shared>,
    stops: Vec<Arc<AtomicBool>>,
    pos: u64,
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let started = Instant::now();
        let mut st = lock(&self.shared.state);
        loop {
            if !st.bytes.is_empty() {
                let n = buf.len().min(st.bytes.len());
                for (slot, byte) in buf.iter_mut().zip(st.bytes.drain(..n)) {
                    *slot = byte;
                }
                self.pos += n as u64;
                return Ok(n);
            }
            if st.done {
                return Ok(0);
            }
            if self.stops.iter().any(|s| s.load(Ordering::Acquire)) {
                // Not `Interrupted`: readers try that again, for ever.
                return Err(io::Error::other("playback stopped"));
            }
            if started.elapsed() > SILENCE_TIMEOUT {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "the station went quiet"));
            }
            st = self.shared.more.wait_timeout(st, POLL).unwrap_or_else(|p| p.into_inner()).0;
        }
    }
}

impl Seek for Reader {
    /// A live stream cannot be sought: only asking where it is works.
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        match to {
            SeekFrom::Current(0) => Ok(self.pos),
            _ => Err(io::Error::new(io::ErrorKind::Unsupported, "a live stream cannot be sought")),
        }
    }
}

impl MediaSource for Reader {
    fn is_seekable(&self) -> bool {
        false
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_pushed_is_read_in_order() {
        let feed = open();
        assert!(is_live(&feed.path()));
        let mut r = source(&feed.path(), Vec::new()).unwrap();
        feed.push(b"hello ");
        feed.push(b"world");
        let mut buf = [0u8; 32];
        let n = r.read(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"hello world");
        assert!(!r.is_seekable());
        assert_eq!(r.byte_len(), None);
        assert!(r.seek(SeekFrom::Start(0)).is_err());
        assert_eq!(r.stream_position().unwrap(), 11);
    }

    #[test]
    fn a_finished_feed_ends_after_what_is_left() {
        let feed = open();
        let mut r = source(&feed.path(), Vec::new()).unwrap();
        feed.push(b"abc");
        feed.finish();
        let mut buf = [0u8; 8];
        assert_eq!(r.read(&mut buf).unwrap(), 3);
        assert_eq!(r.read(&mut buf).unwrap(), 0);
    }

    #[test]
    fn a_reader_waits_for_bytes_and_a_stop_ends_the_wait() {
        let feed = open();
        let stop = Arc::new(AtomicBool::new(false));
        let mut r = source(&feed.path(), vec![stop.clone()]).unwrap();
        let waiting = std::thread::spawn(move || {
            let mut buf = [0u8; 4];
            r.read(&mut buf).map(|n| (n, buf))
        });
        std::thread::sleep(Duration::from_millis(120));
        feed.push(b"late");
        let (n, buf) = waiting.join().unwrap().unwrap();
        assert_eq!(&buf[..n], b"late");

        let mut r = source(&feed.path(), vec![stop.clone()]).unwrap();
        stop.store(true, Ordering::Release);
        assert!(r.read(&mut [0u8; 4]).is_err(), "a stop ends the wait");
    }

    #[test]
    fn a_feed_nobody_reads_keeps_only_the_newest_bytes() {
        let feed = open();
        feed.push(&vec![1u8; MAX_BUFFERED]);
        feed.push(&[2u8; 10]);
        assert_eq!(feed.buffered(), MAX_BUFFERED);
        let mut r = source(&feed.path(), Vec::new()).unwrap();
        let mut all = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        while all.len() < MAX_BUFFERED {
            let n = r.read(&mut buf).unwrap();
            all.extend_from_slice(&buf[..n]);
        }
        assert_eq!(&all[all.len() - 10..], &[2u8; 10], "the newest bytes are the ones kept");
    }

    #[test]
    fn a_dropped_feed_is_forgotten() {
        let feed = open();
        let path = feed.path();
        drop(feed);
        assert!(source(&path, Vec::new()).is_none());
        assert!(source(Path::new("/music/song.flac"), Vec::new()).is_none());
        assert!(!is_live(Path::new("/music/song.flac")));
    }
}
