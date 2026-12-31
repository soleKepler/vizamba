//! Vizamba audio engine.
//!
//! Pipeline: Symphonia decode -> rubato resample (to device rate) -> lock-free
//! ring buffer -> CPAL output callback.
//!
//! Gapless works because the output side never stops: the decoder thread
//! writes track after track into one continuous ring buffer. Each track is
//! trimmed to its exact length (resampler delay removed at the start, tail
//! flushed and cut at the end), so the join is sample-exact.
//!
//! Threads: the decoder thread (owns the files, resamplers and ring producer),
//! the realtime output callback (owns the ring consumer, never locks), and the
//! controller (`Player`). Positions are tracked as an ever-growing frame
//! counter ("absolute frames"); track boundaries are recorded against it.

pub mod eq;
pub mod align;
pub mod growing;
pub mod live;
pub mod smart;
pub mod syllables;
pub mod track;
pub mod visualizer;
pub mod vocals;

pub fn lower_priority() {
    #[cfg(unix)]
    unsafe {
        libc::nice(19);
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use audioadapter_buffers::direct::InterleavedSlice;
use cpal::traits::{DeviceTrait, StreamTrait};
use rtrb::RingBuffer;
use rubato::{Fft, FixedSync, Indexing, Resampler};
use symphonia::core::codecs::audio::well_known::CODEC_ID_MP3;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;

const RING_SECONDS: usize = 2;
const CHUNK_FRAMES: usize = 1024;
/// Gain ramp used for pause/resume/seek so cutting audio never clicks.
const RAMP_SECONDS: f32 = 0.010;

/// A playable item. `id` is chosen by the caller (the app's queue entry id).
#[derive(Clone, Debug)]
pub struct Track {
    pub id: u64,
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
struct TrackInfo {
    track: Track,
    /// Absolute frame at which this track's frame 0 plays.
    start_abs: u64,
    duration_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A track became audible (also fires for the first track).
    TrackChanged { id: u64 },
    /// Everything queued has been played out.
    Finished,
    /// A track could not be opened (missing, broken, unsupported): it was skipped by the engine, and
    /// whatever should follow it has to be queued again.
    OpenFailed { id: u64, reason: String },
    /// A track stopped well before its end (a damaged or incomplete file, a download that died). The engine has moved on
    /// to what was queued after it; `path` is the file it was played from.
    CutShort { id: u64, path: PathBuf, reason: String },
}

struct Cmd {
    track: Track,
    start_ms: u64,
    /// Force a reload even when `track` is already the active one.
    fresh: bool,
    /// A seek: where the track being heard began in the output (absolute frames).
    heard: Option<u64>,
}

/// The loudest the output volume can be set: 1.0 is full, the rest is the boost.
pub const MAX_VOLUME: f32 = 2.0;

/// Keeps everything below 0.8 as it is and bends what is above it smoothly toward 1.0.
fn soft_clip(x: f32) -> f32 {
    const KNEE: f32 = 0.8;
    let m = x.abs();
    if m <= KNEE {
        x
    } else {
        x.signum() * (KNEE + (1.0 - KNEE) * ((m - KNEE) / (1.0 - KNEE)).tanh())
    }
}

/// Gain for the fade-out/in transitions. `x` runs from 0 (silent) to 1 (full
/// volume). The shape is roughly linear in decibels, because loudness is
/// perceived logarithmically: a plain amplitude ramp stays loud for too long and
/// then drops off a cliff, while this one sinks evenly and reaches true silence
/// smoothly at the very end.
fn fade_gain(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let s = 1.0 - x * x * (3.0 - 2.0 * x); // eased 0 (full) .. 1 (silent)
    10f32.powf(-2.0 * s) * (1.0 - s)
}

/// ReplayGain: even out loudness between tracks using the gain values stored in
/// the files' tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayGainMode {
    Off,
    /// Each track on its own (best for shuffle and mixed playlists).
    Track,
    /// Keep the loudness differences inside an album.
    Album,
}

/// The ReplayGain tags of one file.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct RgTags {
    track_gain_db: Option<f32>,
    track_peak: Option<f32>,
    album_gain_db: Option<f32>,
    album_peak: Option<f32>,
}

/// "-6.50 dB" -> -6.5 (the unit is optional, case-insensitive). Not a number, or nothing sensible, is no gain.
fn parse_db(text: &str) -> Option<f32> {
    let t = text.trim();
    let t = t.strip_suffix("dB").or_else(|| t.strip_suffix("DB")).or_else(|| t.strip_suffix("db")).unwrap_or(t);
    t.trim().parse().ok().filter(|db: &f32| db.abs() <= 128.0)
}

/// How much louder ReplayGain 2.0's reference (-18 LUFS) is than the one Opus uses (-23 LUFS, EBU R 128).
const R128_TO_REPLAY_GAIN_DB: f32 = 5.0;

/// An Opus `R128_TRACK_GAIN` or `R128_ALBUM_GAIN` ("-512": a whole number of 1/256 dB, RFC 7845 section 5.2) as the
/// ReplayGain value the player works with. Opus aims at -23 LUFS, ReplayGain at -18, so the gain that reaches the
/// first is 5 dB short of the one that reaches the second. Not a number, or nothing sensible, is no gain.
fn r128_to_replay_gain_db(text: &str) -> Option<f32> {
    let q8 = text.trim().parse::<i32>().ok().filter(|v| v.unsigned_abs() <= 32_768 * 4)?;
    Some(q8 as f32 / 256.0 + R128_TO_REPLAY_GAIN_DB)
}

/// The output gain in an Opus file's first header packet ("OpusHead": 8 bytes of name, version, channel count, pre-skip,
/// input rate, then the gain as a signed 1/256 dB number), in dB. RFC 7845 says a player applies it to everything,
/// whatever it does about loudness; 0 dB (nearly every file) and anything that is not an Opus header give none.
fn opus_header_gain_db(extra_data: &[u8]) -> Option<f32> {
    let head = extra_data.strip_prefix(b"OpusHead")?;
    let gain = i16::from_le_bytes([*head.get(8)?, *head.get(9)?]);
    (gain != 0).then(|| (f32::from(gain) / 256.0).clamp(-OPUS_HEADER_GAIN_MAX_DB, OPUS_HEADER_GAIN_MAX_DB))
}

/// What an Opus file's header gain multiplies the level by. It always applies, except where levelling already works from a
/// measurement of the file: that measures the decoded sound without the header gain and aims it at the reference, so adding the
/// header gain on top would miss the reference by exactly that gain.
fn header_factor(header_gain: f32, mode: ReplayGainMode, from_measurement: bool) -> f32 {
    if from_measurement && mode != ReplayGainMode::Off {
        1.0
    } else {
        header_gain
    }
}

/// More than this either way is a damaged header, not a wish.
const OPUS_HEADER_GAIN_MAX_DB: f32 = 24.0;

impl RgTags {
    /// Linear gain to apply, or 1.0 when the file has no usable tag. A missing
    /// kind falls back to the other one. Never lets the known peak clip.
    fn linear_gain(&self, mode: ReplayGainMode, preamp_db: f32) -> f32 {
        let (gain, peak) = match mode {
            ReplayGainMode::Off => return 1.0,
            ReplayGainMode::Track => match self.track_gain_db {
                Some(g) => (g, self.track_peak),
                None => (self.album_gain_db.unwrap_or(f32::NAN), self.album_peak),
            },
            ReplayGainMode::Album => match self.album_gain_db {
                Some(g) => (g, self.album_peak),
                None => (self.track_gain_db.unwrap_or(f32::NAN), self.track_peak),
            },
        };
        if gain.is_nan() {
            return 1.0;
        }
        let lin = 10f32.powf((gain + preamp_db) / 20.0);
        match peak {
            Some(p) if p > 0.0 && lin * p > 1.0 => 1.0 / p,
            _ => lin,
        }
    }

    fn from_tags(tags: &[symphonia::core::meta::Tag]) -> Self {
        use symphonia::core::meta::{RawValue, StandardTag as S};
        let mut rg = RgTags::default();
        // Opus keeps its loudness in `R128_*_GAIN` (see `r128_to_replay_gain_db`); a file that also has the ReplayGain
        // tags keeps those.
        let (mut r128_track, mut r128_album) = (None, None);
        for t in tags {
            let text = match &t.raw.value {
                RawValue::String(s) => s.to_string(),
                RawValue::Float(f) => f.to_string(),
                _ => String::new(),
            };
            let key = t.raw.key.to_ascii_lowercase();
            match (&t.std, key.as_str()) {
                (Some(S::ReplayGainTrackGain(v)), _) => rg.track_gain_db = parse_db(v),
                (Some(S::ReplayGainTrackPeak(v)), _) => rg.track_peak = v.trim().parse().ok(),
                (Some(S::ReplayGainAlbumGain(v)), _) => rg.album_gain_db = parse_db(v),
                (Some(S::ReplayGainAlbumPeak(v)), _) => rg.album_peak = v.trim().parse().ok(),
                (_, "replaygain_track_gain") => rg.track_gain_db = parse_db(&text),
                (_, "replaygain_track_peak") => rg.track_peak = text.trim().parse().ok(),
                (_, "replaygain_album_gain") => rg.album_gain_db = parse_db(&text),
                (_, "replaygain_album_peak") => rg.album_peak = text.trim().parse().ok(),
                (_, "r128_track_gain") => r128_track = r128_to_replay_gain_db(&text),
                (_, "r128_album_gain") => r128_album = r128_to_replay_gain_db(&text),
                _ => {}
            }
        }
        rg.track_gain_db = rg.track_gain_db.or(r128_track);
        rg.album_gain_db = rg.album_gain_db.or(r128_album);
        rg
    }
}

/// Multiply `buf` by a gain that moves linearly from `from` to `to` across it.
fn apply_gain(buf: &mut [f32], ch: usize, from: f32, to: f32) {
    if from == 1.0 && to == 1.0 {
        return;
    }
    let frames = (buf.len() / ch).max(1) as f32;
    for (i, frame) in buf.chunks_mut(ch).enumerate() {
        let g = from + (to - from) * (i as f32 + 0.5) / frames;
        for s in frame {
            *s *= g;
            if g > 1.0 {
                *s = s.clamp(-1.0, 1.0);
            }
        }
    }
}

/// What happens between two tracks when a transition length is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossfadeMode {
    /// The old track fades out while the new one fades in, overlapping.
    Overlap,
    /// No overlap: the old track fades out over its last seconds, then the new one
    /// fades in over its first seconds.
    FadeOutIn,
}

/// State shared between the controller, decoder thread and output callback.
struct Shared {
    decode_done: AtomicBool,
    finished: AtomicBool,
    stop: AtomicBool,
    paused: AtomicBool,
    /// The output stream is stopped because there is nothing to play.
    resting: AtomicBool,
    /// Something was ever sent to be played.
    given: AtomicBool,
    /// Output is being faded out ahead of a seek/load.
    muted: AtomicBool,
    /// Output volume 0..=1 as `f32` bits.
    volume: AtomicU32,
    /// Fast-forward: the callback consumes two frames per output frame (2x, pitch rises).
    fast: AtomicBool,
    /// Smart fade's own joins, by the track they end: (overlap, dropped end) in milliseconds. They stand in for the overlap.
    blends: Mutex<std::collections::HashMap<u64, smart::Blend>>,
    /// Crossfade length in milliseconds (0 = off, plain gapless).
    xfade_ms: AtomicU32,
    /// 0 = overlap the tracks, 1 = fade the old one out, then the new one in.
    xfade_mode: AtomicU8,
    /// The silent wait between a track that ended on its own and the next one, in milliseconds (0 = none: plain gapless).
    gap_ms: AtomicU32,
    /// The wait that was written last: the absolute frames it starts and ends at (equal = none). The decoder may bring the end
    /// forward (the wait was skipped or is no longer wanted) before it writes what follows.
    gap_start: AtomicU64,
    gap_end: AtomicU64,
    /// The user asked to skip the wait: the callback drops its silence, the decoder writes no more of it.
    gap_skip: AtomicBool,
    /// ReplayGain mode (0 off, 1 track, 2 album) and pre-amp in dB (`f32` bits).
    rg_mode: AtomicU8,
    rg_preamp: AtomicU32,
    /// Gain in dB for tracks nothing is known about yet (no tags, not measured).
    rg_unknown_db: AtomicU32,
    /// Gains measured by `analyze` for files without tags: track id -> (gain dB, peak).
    measured: Mutex<std::collections::HashMap<u64, (f32, f32)>>,
    scope: Box<[AtomicU32]>,
    scope_pos: AtomicUsize,
    eq_on: AtomicBool,
    eq_gains: Box<[AtomicU32]>,
    eq_version: AtomicU32,
    /// Absolute frames delivered to the device.
    played_abs: AtomicU64,
    /// Decoder asks the callback to drop everything in the ring.
    flush_pending: AtomicBool,
    /// Absolute position the callback should report after a flush.
    flush_to_abs: AtomicU64,
    cmd_pending: AtomicBool,
    cmd: Mutex<Option<Cmd>>,
    /// The single preloaded "next" track.
    next: Mutex<Option<Track>>,
    /// Boundaries the controller has not yet seen play.
    tracks: Mutex<VecDeque<TrackInfo>>,
    /// Tracks the decoder could not open, for the controller to report.
    failed: Mutex<Vec<(u64, String)>>,
    /// Tracks that stopped before their end: (id, file, why).
    cut: Mutex<Vec<(u64, PathBuf, String)>>,
    /// Set while a command waits to be taken: a read waiting for a download gives up, so the command is not held by it.
    give_up: Arc<AtomicBool>,
    /// The output device went away (or its stream must be rebuilt): this player cannot play any more.
    device_lost: AtomicBool,
    /// The last seek (or part-way start) could not be done: the song is still arriving in a form that cannot be entered yet.
    seek_refused: AtomicBool,
    /// `next` was set by the controller after the decoder last took it (a queue change near a track's end).
    next_set: AtomicBool,
    /// Set when the player stops: a read waiting for a stalled download gives up (see `growing`).
    read_stop: Arc<AtomicBool>,
}

/// How long a player has had nothing to do before its output is stopped.
const REST_AFTER: Duration = Duration::from_secs(4);

/// How often the decoder looks around while the output is stopped.
const REST_NAP: Duration = Duration::from_millis(100);

/// Nothing to hear (paused, the queue is over, or nothing was ever given) and nothing on its way through the output.
fn may_rest(sh: &Shared, since_woken: Duration) -> bool {
    since_woken >= REST_AFTER
        && (sh.paused.load(Ordering::Relaxed) || sh.finished.load(Ordering::Acquire) || !sh.given.load(Ordering::Relaxed))
        && !sh.cmd_pending.load(Ordering::Acquire)
        && !sh.flush_pending.load(Ordering::Acquire)
        && !sh.gap_skip.load(Ordering::Acquire)
}

/// The decoder's short wait for room, long while the output is stopped: nothing takes from the buffer then.
fn nap(sh: &Shared, millis: u64) {
    thread::sleep(if sh.resting.load(Ordering::Relaxed) { REST_NAP } else { Duration::from_millis(millis) });
}

impl Shared {
    /// What makes a read that waits for a download give up.
    fn stops(&self) -> growing::Stops {
        vec![self.read_stop.clone(), self.give_up.clone()]
    }

    fn new() -> Self {
        Self {
            decode_done: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            resting: AtomicBool::new(false),
            given: AtomicBool::new(false),
            muted: AtomicBool::new(false),
            volume: AtomicU32::new(1.0f32.to_bits()),
            fast: AtomicBool::new(false),
            blends: Mutex::new(Default::default()),
            xfade_ms: AtomicU32::new(0),
            xfade_mode: AtomicU8::new(0),
            gap_ms: AtomicU32::new(0),
            gap_start: AtomicU64::new(0),
            gap_end: AtomicU64::new(0),
            gap_skip: AtomicBool::new(false),
            rg_mode: AtomicU8::new(0),
            rg_preamp: AtomicU32::new(0.0f32.to_bits()),
            rg_unknown_db: AtomicU32::new(0.0f32.to_bits()),
            measured: Mutex::new(std::collections::HashMap::new()),
            scope: (0..SCOPE_LEN).map(|_| AtomicU32::new(0)).collect(),
            scope_pos: AtomicUsize::new(0),
            eq_on: AtomicBool::new(false),
            eq_gains: (0..eq::BANDS).map(|_| AtomicU32::new(0)).collect(),
            eq_version: AtomicU32::new(0),
            played_abs: AtomicU64::new(0),
            flush_pending: AtomicBool::new(false),
            flush_to_abs: AtomicU64::new(0),
            cmd_pending: AtomicBool::new(false),
            cmd: Mutex::new(None),
            next: Mutex::new(None),
            tracks: Mutex::new(VecDeque::new()),
            failed: Mutex::new(Vec::new()),
            cut: Mutex::new(Vec::new()),
            give_up: Arc::new(AtomicBool::new(false)),
            device_lost: AtomicBool::new(false),
            seek_refused: AtomicBool::new(false),
            next_set: AtomicBool::new(false),
            read_stop: Arc::new(AtomicBool::new(false)),
        }
    }
}

pub const SCOPE_LEN: usize = 4096;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct Ctrl {
    current: Option<TrackInfo>,
    events: Vec<Event>,
    finished_reported: bool,
}

pub struct Player {
    shared: Arc<Shared>,
    ctrl: Mutex<Ctrl>,
    stream: cpal::Stream,
    /// When the output was last asked for.
    woken: Mutex<std::time::Instant>,
    decoder: Option<JoinHandle<Result<()>>>,
    pub device_rate: u32,
    pub device_channels: u16,
}

impl Player {
    /// Open the default output device. Nothing plays until [`Player::play`].
    pub fn new() -> Result<Self> {
        Self::new_on(None)
    }

    /// Open the output `output` names (an id from [`outputs`] on the computer, `aaudio:<number>` on the phone), or the
    /// system's default when it is `None`. An output that cannot be found or opened is an error: the caller decides what to
    /// do (Vizamba goes back to the system's choice).
    pub fn new_on(output: Option<&str>) -> Result<Self> {
        let device = outputs::open(output)?;
        let mut cfg = device.default_output_config()?;
        if !matches!(cfg.sample_format(), cpal::SampleFormat::F32 | cpal::SampleFormat::I16 | cpal::SampleFormat::I32) {
            // A sound server (PulseAudio) takes any format and converts: ask for the one this engine writes.
            cfg = cpal::SupportedStreamConfig::new(cfg.channels(), cfg.sample_rate(), *cfg.buffer_size(), cpal::SampleFormat::F32);
        }
        let device_rate = cfg.sample_rate();
        let device_channels = cfg.channels();
        log::info!("output: {} Hz, {} ch, {:?}", device_rate, device_channels, cfg.sample_format());

        let capacity = device_rate as usize * device_channels as usize * RING_SECONDS;
        let (producer, mut consumer) = RingBuffer::<f32>::new(capacity);
        let shared = Arc::new(Shared::new());

        let sh = shared.clone();
        let ch = device_channels as usize;
        let step = 1.0 / (RAMP_SECONDS * device_rate as f32);
        let mut gain = 0.0f32; // start silent and fade in
        let mut vol = 1.0f32; // smoothed volume (no zipper noise)
        let vol_step = 1.0 / (0.02 * device_rate as f32);
        // The very last audio of the queue is faded out over this many frames, so a
        // track that ends mid-sound does not stop with a click.
        let tail_frames = (0.02 * device_rate as f32).max(1.0);
        let mut acc = vec![0.0f32; ch];
        let mut acc2 = vec![0.0f32; ch];
        let mut scope_at = 0usize;
        let mut equalizer = eq::Equalizer::new(ch, device_rate);
        let mut eq_seen = u32::MAX;
        let stream_cfg: cpal::StreamConfig = cfg.into();
        let lost = shared.clone();
        let err_fn = move |e: cpal::Error| {
            log::warn!("stream error: {e}");
            if stream_is_gone(e.kind()) {
                lost.device_lost.store(true, Ordering::Release);
            }
        };
        macro_rules! build {
            ($t:ty) => {
                device.build_output_stream(
                    stream_cfg,
                    move |data: &mut [$t], _| {
                        if sh.flush_pending.load(Ordering::Acquire) {
                            while consumer.pop().is_ok() {}
                            sh.played_abs.store(sh.flush_to_abs.load(Ordering::Relaxed), Ordering::Relaxed);
                            gain = 0.0;
                            sh.muted.store(false, Ordering::Relaxed);
                            sh.flush_pending.store(false, Ordering::Release);
                        }
                        if sh.gap_skip.load(Ordering::Acquire) {
                            drop_wait(&mut consumer, &sh, ch);
                        }
                        let eq_version = sh.eq_version.load(Ordering::Acquire);
                        if eq_version != eq_seen {
                            eq_seen = eq_version;
                            let mut gains = [0.0f32; eq::BANDS];
                            for (g, a) in gains.iter_mut().zip(sh.eq_gains.iter()) {
                                *g = f32::from_bits(a.load(Ordering::Relaxed));
                            }
                            equalizer.configure(sh.eq_on.load(Ordering::Relaxed), &gains);
                        }
                        let target =
                            if sh.paused.load(Ordering::Relaxed) || sh.muted.load(Ordering::Relaxed) {
                                0.0
                            } else {
                                1.0
                            };
                        let vol_target = f32::from_bits(sh.volume.load(Ordering::Relaxed)).clamp(0.0, MAX_VOLUME);
                        let fast = sh.fast.load(Ordering::Relaxed);
                        let last = sh.decode_done.load(Ordering::Acquire);
                        let mut frames = 0u64;
                        for frame in data.chunks_mut(ch) {
                            if gain < target {
                                gain = (gain + step).min(target);
                            } else if gain > target {
                                gain = (gain - step).max(target);
                            }
                            if vol < vol_target {
                                vol = (vol + vol_step).min(vol_target);
                            } else if vol > vol_target {
                                vol = (vol - vol_step).max(vol_target);
                            }
                            // Fully faded out and not wanted: hold the ring untouched.
                            let consume = !(target == 0.0 && gain == 0.0);
                            let mut got = consume;
                            let mut used = 0u64;
                            for a in acc.iter_mut() {
                                if got {
                                    match consumer.pop() {
                                        Ok(v) => *a = v,
                                        Err(_) => {
                                            got = false;
                                            *a = 0.0;
                                        }
                                    }
                                } else {
                                    *a = 0.0;
                                }
                            }
                            if got {
                                used = 1;
                                // Fast-forward: average in the next whole frame, if there is one.
                                if fast && consumer.slots() >= ch {
                                    for a2 in acc2.iter_mut() {
                                        *a2 = consumer.pop().unwrap_or(0.0);
                                    }
                                    for (a, a2) in acc.iter_mut().zip(&acc2) {
                                        *a = (*a + *a2) * 0.5;
                                    }
                                    used = 2;
                                }
                            }
                            equalizer.process(&mut acc);
                            let mono = (acc[0] + if ch > 1 { acc[1] } else { acc[0] }) * 0.5 * gain;
                            sh.scope[scope_at & (SCOPE_LEN - 1)].store(mono.to_bits(), Ordering::Relaxed);
                            scope_at = scope_at.wrapping_add(1);
                            let end = if last { ((consumer.slots() / ch) as f32 / tail_frames).min(1.0) } else { 1.0 };
                            for (s, a) in frame.iter_mut().zip(&acc) {
                                // Above 1.0 (the boost) the signal can pass full scale: it is squeezed softly
                                // into range instead of being cut off. Normal volumes are left alone.
                                let x = *a * gain * vol * end;
                                let x = if vol > 1.0 { soft_clip(x) } else { x.clamp(-1.0, 1.0) };
                                *s = <$t as cpal::FromSample<f32>>::from_sample_(x);
                            }
                            if got {
                                frames += used;
                            } else if consume && sh.decode_done.load(Ordering::Acquire) {
                                sh.finished.store(true, Ordering::Release);
                            }
                        }
                        sh.scope_pos.store(scope_at, Ordering::Release);
                        sh.played_abs.fetch_add(frames, Ordering::Relaxed);
                    },
                    err_fn,
                    None,
                )?
            };
        }
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => build!(f32),
            cpal::SampleFormat::I16 => build!(i16),
            cpal::SampleFormat::I32 => build!(i32),
            other => return Err(anyhow!("unsupported device sample format {other}")),
        };

        let sh = shared.clone();
        let decoder = thread::Builder::new().name("sg-decoder".into()).spawn(move || {
            let r = decode_thread(producer, device_rate, device_channels as usize, &sh);
            if let Err(e) = &r {
                log::error!("decoder: {e:#}");
                sh.decode_done.store(true, Ordering::Release);
            }
            r
        })?;

        stream.play()?;
        Ok(Self {
            shared,
            ctrl: Mutex::new(Ctrl { current: None, events: Vec::new(), finished_reported: false }),
            stream,
            woken: Mutex::new(std::time::Instant::now()),
            decoder: Some(decoder),
            device_rate,
            device_channels,
        })
    }

    pub fn set_equalizer(&self, on: bool, gains_db: &[f32; eq::BANDS]) {
        for (a, g) in self.shared.eq_gains.iter().zip(gains_db) {
            a.store(g.to_bits(), Ordering::Relaxed);
        }
        self.shared.eq_on.store(on, Ordering::Relaxed);
        self.shared.eq_version.fetch_add(1, Ordering::Release);
    }

    pub fn scope(&self, out: &mut [f32]) {
        let n = out.len().min(SCOPE_LEN);
        let end = self.shared.scope_pos.load(Ordering::Acquire);
        let start = end.wrapping_sub(n);
        for (i, o) in out[..n].iter_mut().enumerate() {
            *o = f32::from_bits(self.shared.scope[start.wrapping_add(i) & (SCOPE_LEN - 1)].load(Ordering::Relaxed));
        }
    }

    /// Replace whatever is playing and start `track` (a fresh, fade-protected cut).
    pub fn play(&self, track: Track) {
        self.send(Cmd { track, start_ms: 0, fresh: true, heard: None });
    }

    /// Like [`Player::play`], starting `start` into the track (used to resume where a
    /// previous session stopped). Combine with `set_paused(true)` to resume silently.
    pub fn play_from(&self, track: Track, start: Duration) {
        self.send(Cmd { track, start_ms: start.as_millis() as u64, fresh: true, heard: None });
    }

    /// Set (or clear) the single preloaded next track. It starts gaplessly
    /// when the current one ends.
    pub fn queue_next(&self, track: Option<Track>) {
        if track.is_some() {
            self.wake();
        }
        let mut next = lock(&self.shared.next);
        *next = track;
        self.shared.next_set.store(true, Ordering::Release);
    }

    /// Output volume, 0.0 to `MAX_VOLUME` (smoothed, so no clicks). Above 1.0 is a boost.
    pub fn set_volume(&self, v: f32) {
        self.shared.volume.store(v.clamp(0.0, MAX_VOLUME).to_bits(), Ordering::Relaxed);
    }

    /// Hold-to-fast-forward: plays at 2x speed while on. The pitch rises an octave
    /// (it is a simple varispeed, like fast-forwarding a tape).
    pub fn set_fast(&self, on: bool) {
        self.shared.fast.store(on, Ordering::Relaxed);
    }

    /// Transition between consecutive tracks: `len` long, of the given kind.
    /// A zero length (the default) keeps playback plain gapless. Overlap needs the
    /// file to report its length; fade-in works for any file.
    pub fn set_crossfade(&self, len: Duration, mode: CrossfadeMode) {
        self.shared.xfade_ms.store(len.as_millis().min(30_000) as u32, Ordering::Relaxed);
        self.shared.xfade_mode.store((mode == CrossfadeMode::FadeOutIn) as u8, Ordering::Relaxed);
    }

    /// A silent wait between a track that ends on its own and the one that follows (zero, the default: none). While it is above
    /// zero tracks never overlap (fading out and in still happens, around the wait). Starting a track yourself is never delayed.
    pub fn set_gap(&self, gap: Duration) {
        self.shared.gap_ms.store(gap.min(MAX_GAP).as_millis() as u32, Ordering::Relaxed);
    }

    /// While the wait between two tracks is running: how much of it is left. The position stays at the end of the track that
    /// ended, and pausing holds the countdown.
    pub fn waiting(&self) -> Option<Duration> {
        self.sync();
        let (start, end) = (self.shared.gap_start.load(Ordering::Acquire), self.shared.gap_end.load(Ordering::Acquire));
        let played = self.shared.played_abs.load(Ordering::Relaxed);
        let ended = lock(&self.ctrl).current.as_ref().is_some_and(|t| t.start_abs < start);
        (ended && end > start && played >= start && played < end).then(|| Duration::from_secs_f64((end - played) as f64 / self.device_rate as f64))
    }

    /// Start what follows now instead of waiting out the rest of the wait (does nothing when no wait runs).
    pub fn skip_wait(&self) {
        if self.waiting().is_some() {
            self.wake();
            self.shared.gap_skip.store(true, Ordering::Release);
        }
    }

    /// Loudness matching from the files' ReplayGain tags. `preamp_db` is added to the
    /// tagged gain (files without tags are left alone).
    pub fn set_replay_gain(&self, mode: ReplayGainMode, preamp_db: f32) {
        let m = match mode {
            ReplayGainMode::Off => 0,
            ReplayGainMode::Track => 1,
            ReplayGainMode::Album => 2,
        };
        self.shared.rg_mode.store(m, Ordering::Relaxed);
        self.shared.rg_preamp.store(preamp_db.to_bits(), Ordering::Relaxed);
    }

    /// Gain used while a track is not yet measured (and has no tags), so that
    /// loud masters do not blast at full level until the measurement arrives.
    pub fn set_replay_gain_unknown(&self, db: f32) {
        self.shared.rg_unknown_db.store(db.to_bits(), Ordering::Relaxed);
    }

    /// Smart fade for the end of track `id` (`None`: the overlap setting applies).
    pub fn set_blend(&self, id: u64, blend: Option<smart::Blend>) {
        let mut blends = lock(&self.shared.blends);
        match blend {
            Some(b) => {
                blends.insert(id, b);
            }
            None => {
                blends.remove(&id);
            }
        }
    }

    /// Tell the engine how loud a track is (from [`analyze`]) so ReplayGain also
    /// works for files without tags. Tags in the file win over this.
    pub fn set_measured_loudness(&self, track_id: u64, lufs: f32, peak: f32) {
        lock(&self.shared.measured).insert(track_id, (REFERENCE_LUFS - lufs, peak));
    }

    pub fn set_paused(&self, p: bool) {
        let was = self.shared.paused.swap(p, Ordering::Relaxed);
        if !p {
            self.wake();
        } else if !was {
            // The wait before resting starts at the pause, so the fade-out is heard and a quick resume costs nothing.
            *lock(&self.woken) = std::time::Instant::now();
        }
    }

    /// Whether the output stream is stopped (see [`Player::rest`]).
    pub fn is_resting(&self) -> bool {
        self.shared.resting.load(Ordering::Relaxed)
    }

    /// Stop the output stream if there has been nothing to play for a moment, so a paused player costs no processor time
    /// (a phone ends an app that keeps a silent stream running in the background). Call it as often as you like: anything
    /// that makes sound wakes the output again.
    pub fn rest(&self) {
        if self.shared.resting.load(Ordering::Relaxed) || !may_rest(&self.shared, lock(&self.woken).elapsed()) {
            return;
        }
        match self.stream.pause() {
            Ok(()) => self.shared.resting.store(true, Ordering::Relaxed),
            // This output cannot be stopped: leave it running and do not ask again for a while.
            Err(e) => {
                log::warn!("the output could not be stopped: {e}");
                *lock(&self.woken) = std::time::Instant::now();
            }
        }
    }

    fn wake(&self) {
        *lock(&self.woken) = std::time::Instant::now();
        if self.shared.resting.swap(false, Ordering::Relaxed) {
            if let Err(e) = self.stream.play() {
                log::warn!("the output could not be started again: {e}");
                // The app opens a new one, at the same place.
                self.shared.device_lost.store(true, Ordering::Release);
            }
        }
    }

    pub fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::Relaxed)
    }

    /// Seek within the current track. Fades out briefly first so it never clicks.
    pub fn seek(&self, to: Duration) {
        self.sync();
        // During the pause after a song there is nothing further in it: seeking forward moves on to what follows.
        if self.waiting().is_some() && to >= self.position() {
            self.skip_wait();
            return;
        }
        let Some(cur) = lock(&self.ctrl).current.clone() else { return };
        let mut ms = to.as_millis() as u64;
        if cur.duration_ms > 0 {
            ms = ms.min(cur.duration_ms.saturating_sub(50));
        }
        self.send(Cmd { track: cur.track, start_ms: ms, fresh: false, heard: Some(cur.start_abs) });
    }

    pub fn seek_relative(&self, delta_secs: f64) {
        let now = self.position().as_secs_f64();
        self.seek(Duration::from_secs_f64((now + delta_secs).max(0.0)));
    }

    fn send(&self, cmd: Cmd) {
        self.shared.given.store(true, Ordering::Relaxed);
        self.wake();
        self.shared.muted.store(true, Ordering::Relaxed);
        // Let the callback finish the fade-out before the buffer is dropped.
        thread::sleep(Duration::from_millis((RAMP_SECONDS * 1000.0) as u64 + 5));
        let mut g = lock(&self.shared.cmd);
        *g = Some(cmd);
        // Both under the lock the decoder takes the command with, so it cannot clear them in between.
        self.shared.cmd_pending.store(true, Ordering::Release);
        self.shared.give_up.store(true, Ordering::Release);
        drop(g);
        lock(&self.ctrl).finished_reported = false;
    }

    /// Fold newly played track boundaries into controller state.
    fn sync(&self) {
        let played = self.shared.played_abs.load(Ordering::Relaxed);
        let mut ctrl = lock(&self.ctrl);
        let mut tracks = lock(&self.shared.tracks);
        while tracks.front().is_some_and(|t| t.start_abs <= played) {
            let t = tracks.pop_front().unwrap();
            ctrl.events.push(Event::TrackChanged { id: t.track.id });
            ctrl.current = Some(t);
        }
        for (id, reason) in std::mem::take(&mut *lock(&self.shared.failed)) {
            ctrl.events.push(Event::OpenFailed { id, reason });
        }
        for (id, path, reason) in std::mem::take(&mut *lock(&self.shared.cut)) {
            ctrl.events.push(Event::CutShort { id, path, reason });
        }
        if self.shared.finished.load(Ordering::Acquire) && !ctrl.finished_reported {
            ctrl.finished_reported = true;
            ctrl.events.push(Event::Finished);
        }
    }

    /// Drain pending events (track changes, finished).
    pub fn poll_events(&self) -> Vec<Event> {
        self.sync();
        std::mem::take(&mut lock(&self.ctrl).events)
    }

    /// Position within the current track.
    pub fn position(&self) -> Duration {
        self.sync();
        let mut played = self.shared.played_abs.load(Ordering::Relaxed);
        let start = lock(&self.ctrl).current.as_ref().map_or(0, |t| t.start_abs);
        // During the wait after a track, its position stays at its end.
        let (wait, wait_end) = (self.shared.gap_start.load(Ordering::Acquire), self.shared.gap_end.load(Ordering::Acquire));
        if wait_end > wait && start < wait && played > wait && played <= wait_end {
            played = wait;
        }
        Duration::from_secs_f64(played.saturating_sub(start) as f64 / self.device_rate as f64)
    }

    pub fn current_id(&self) -> Option<u64> {
        self.sync();
        lock(&self.ctrl).current.as_ref().map(|t| t.track.id)
    }

    pub fn duration(&self) -> Option<Duration> {
        self.sync();
        match lock(&self.ctrl).current.as_ref().map_or(0, |t| t.duration_ms) {
            0 => None,
            ms => Some(Duration::from_millis(ms)),
        }
    }

    /// True once everything queued has been played out.
    /// The output device went away: this player is dead, and a new one has to be made (on the device that is the
    /// default now) to play on.
    /// Can the song be entered part-way now? False after a seek that could not be done, until one succeeds (a song still
    /// arriving in a form that cannot be sought yet).
    pub fn can_seek(&self) -> bool {
        !self.shared.seek_refused.load(Ordering::Acquire)
    }

    pub fn device_lost(&self) -> bool {
        self.shared.device_lost.load(Ordering::Acquire)
    }

    pub fn is_finished(&self) -> bool {
        self.shared.finished.load(Ordering::Acquire)
    }
}

/// A track opened ahead (`stash_id`) may only start if the controller did not choose another one since
/// (`changed`: `next` was set after the decoder took it). Choosing the same track again keeps it (and empties `next`).
fn stash_still_wanted(next: &mut Option<Track>, changed: bool, stash_id: u64) -> bool {
    if !changed {
        return true;
    }
    match next {
        Some(t) if t.id == stash_id => {
            *next = None;
            true
        }
        _ => false,
    }
}

/// The longest wait between songs.
pub const MAX_GAP: Duration = Duration::from_secs(300);

/// The wait is skipped: throw away its silence (and only its silence) from the ring, moving the position to its end.
fn drop_wait(consumer: &mut rtrb::Consumer<f32>, sh: &Shared, ch: usize) {
    let start = sh.gap_start.load(Ordering::Acquire);
    let played = sh.played_abs.load(Ordering::Relaxed);
    if played < start {
        return;
    }
    // What is in the ring is read first, the end of the wait second: whatever follows the wait is written only after its end was
    // (if need be) brought forward, so nothing but silence is ever dropped.
    let ready = (consumer.slots() / ch) as u64;
    let end = sh.gap_end.load(Ordering::Acquire);
    let drop = end.saturating_sub(played).min(ready);
    for _ in 0..drop * ch as u64 {
        let _ = consumer.pop();
    }
    sh.played_abs.fetch_add(drop, Ordering::Relaxed);
    if played + drop >= end {
        sh.gap_skip.store(false, Ordering::Release);
    }
}

/// Wait until the callback has dropped the stale audio. A stream whose device went away never answers: then the
/// wait ends, so the decoder does not hang (and later commands are not lost).
fn wait_for_flush(sh: &Shared) {
    while sh.flush_pending.load(Ordering::Acquire) && !sh.stop.load(Ordering::Relaxed) && !sh.device_lost.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(2));
    }
}

/// Does this stream error mean the stream is gone for good (the device was unplugged, the audio server went
/// away, or the stream must be built again)? Busy devices, reroutes and scheduling warnings do not.
pub fn stream_is_gone(kind: cpal::ErrorKind) -> bool {
    matches!(kind, cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::HostUnavailable | cpal::ErrorKind::StreamInvalidated)
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        // A read waiting for a stalled download would hold the decoder (and so this drop) for up to 30 s.
        self.shared.read_stop.store(true, Ordering::Release);
        if let Some(h) = self.decoder.take() {
            let _ = h.join();
        }
    }
}

/// Map interleaved `src_ch` frames onto `dst_ch` channels.
fn remap(src: &[f32], src_ch: usize, dst_ch: usize, out: &mut Vec<f32>) {
    out.clear();
    if src_ch == dst_ch {
        out.extend_from_slice(src);
        return;
    }
    for frame in src.chunks_exact(src_ch) {
        for c in 0..dst_ch {
            out.push(match (src_ch, c) {
                (1, _) => frame[0],
                (_, c) if c < src_ch => frame[c],
                _ => 0.0,
            });
        }
    }
}

/// One open track on the decoder side.
struct Active {
    track: Track,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    in_rate: u32,
    in_ch: usize,
    resampler: Option<Fft<f32>>,
    fresh_delay: usize,
    delay_left: usize,
    pending: Vec<f32>,
    in_frames: u64,
    out_frames: u64,
    skip_src: u64,
    eof: bool,
    /// Packets in a row that could not be read.
    bad: u32,
    /// A read was given up half way for a command: the file is opened again before it is used.
    broken: bool,
    /// Absolute frame where this track's frame 0 plays.
    start_abs: u64,
    /// Absolute frame matching `in_frames == 0` / `out_frames == 0` of the
    /// resampler stream (differs from `start_abs` after a seek).
    stream_abs0: u64,
    /// The resampler (and its counters) were handed over from the previous
    /// track, so `start_abs` is already set and must not be overwritten.
    carried: bool,
    out_rate: u32,
    out_ch: usize,
    duration_ms: u64,
    /// Exact length of the whole track in output frames, if the file says.
    total_out: Option<u64>,
    /// A length the reader only guessed, in milliseconds: it refuses a seek past it.
    guess_ms: Option<u64>,
    rg: RgTags,
    /// An Opus file's own output gain (linear; 1.0 for every other file), applied whatever the loudness mode is.
    header_gain: f32,
    /// Gain applied to the previous packet, so changes are smoothed.
    rg_applied: Option<f32>,
}

/// Packets in a row that may be damaged before a track is given up.
const BAD_MOST: u32 = 500;

/// Whether an MP3 has no Xing, Info or VBRI tag in its first frame, so that its length can only be guessed.
fn mp3_guesses_length(path: &std::path::Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let mut head = [0u8; 10];
    if file.read_exact(&mut head).is_err() {
        return false;
    }
    // Past an ID3v2 tag: its size is in four 7-bit bytes.
    let start = if &head[..3] == b"ID3" {
        10 + head[6..10].iter().fold(0u64, |n, b| (n << 7) | (*b & 0x7F) as u64) + if head[5] & 0x10 != 0 { 10 } else { 0 }
    } else {
        0
    };
    let mut buf = Vec::new();
    if file.seek(SeekFrom::Start(start)).is_err() || file.take(8192).read_to_end(&mut buf).is_err() {
        return false;
    }
    // The first MPEG layer III frame; other formats start with their own names and never match.
    let Some(at) = buf.windows(2).position(|w| w[0] == 0xFF && w[1] & 0xE0 == 0xE0 && w[1] & 0x06 == 0x02) else { return false };
    if start == 0 && at != 0 {
        return false;
    }
    let frame = &buf[at..buf.len().min(at + 200)];
    !frame.windows(4).any(|w| w == b"Xing" || w == b"Info" || w == b"VBRI")
}

/// The largest MP3 whose frames are counted.
const MP3_COUNT_MOST: u64 = 64 * 1024 * 1024;

/// The samples in an MP3 file, from the headers of all its frames (layer III). `None` when none are found.
fn mp3_samples(path: &std::path::Path) -> Option<u64> {
    use std::io::{Read, Seek, SeekFrom};
    let file = std::fs::File::open(path).ok()?;
    // It is read while a song may be playing: a very long file keeps its guessed length instead of holding that up.
    if file.metadata().ok()?.len() > MP3_COUNT_MOST {
        return None;
    }
    let mut data = std::io::BufReader::new(file);
    let mut id3 = [0u8; 10];
    let at = if data.read_exact(&mut id3).is_ok() && &id3[..3] == b"ID3" {
        10 + id3[6..10].iter().fold(0u64, |n, b| (n << 7) | (*b & 0x7F) as u64) + if id3[5] & 0x10 != 0 { 10 } else { 0 }
    } else {
        0
    };
    data.seek(SeekFrom::Start(at)).ok()?;
    let mut samples = 0u64;
    let mut h = [0u8; 4];
    while data.read_exact(&mut h).is_ok() {
        let (version, rate) = ((h[1] >> 3) & 3, ((h[2] >> 2) & 3) as usize);
        let kbps = (h[2] >> 4) as usize;
        if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 || h[1] & 0x06 != 0x02 || version == 1 || rate == 3 || kbps == 0 || kbps == 15 {
            // Not a frame: padding or a tag. Look on from the next byte.
            if data.seek_relative(-3).is_err() {
                break;
            }
            continue;
        }
        let first = version == 3; // MPEG-1; else 2 or 2.5, with half the samples in a frame
        let bit_rate: usize = if first { [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][kbps] } else { [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][kbps] };
        let sample_rate = [44100, 48000, 32000][rate] >> match version { 3 => 0, 2 => 1, _ => 2 };
        let per_frame = if first { 1152 } else { 576 };
        samples += per_frame as u64;
        let length = per_frame / 8 * bit_rate * 1000 / sample_rate + ((h[2] >> 1) & 1) as usize;
        if data.seek_relative(length as i64 - 4).is_err() {
            break;
        }
    }
    (samples > 0).then_some(samples)
}

/// The sample rates a file may say it has. A header can hold any number, and the resampler's buffers grow with it: a few
/// hundred megahertz in a file of a few kilobytes asks for more memory than there is, which ends the whole program.
const RATES: std::ops::RangeInclusive<u32> = 1_000..=1_536_000;

fn usable_rate(rate: Option<u32>) -> Result<u32> {
    let rate = rate.context("unknown sample rate")?;
    RATES.contains(&rate).then_some(rate).ok_or_else(|| anyhow!("the file says it has {rate} samples a second"))
}

/// The largest sample that is passed on (+36 dB; what a file of whole numbers holds is never over 1).
const SAMPLE_MOST: f32 = 64.0;

/// Files of floating-point samples can hold what is no number, or an enormous one. One of them would stay in the equalizer's
/// memory and silence everything played after it.
fn tame(samples: &mut [f32]) {
    for s in samples {
        *s = if s.is_finite() { s.clamp(-SAMPLE_MOST, SAMPLE_MOST) } else { 0.0 };
    }
}

/// The decoders: Symphonia's own and libopus for Opus (which Symphonia cannot decode itself).
fn codecs() -> &'static symphonia::core::codecs::registry::CodecRegistry {
    static CODECS: std::sync::OnceLock<symphonia::core::codecs::registry::CodecRegistry> = std::sync::OnceLock::new();
    CODECS.get_or_init(|| {
        let mut registry = symphonia::core::codecs::registry::CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut registry);
        registry.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
        registry
    })
}

impl Active {
    #[cfg(test)]
    fn open(track: &Track, out_rate: u32, out_ch: usize) -> Result<Self> {
        Self::open_stoppable(track, out_rate, out_ch, None)
    }

    /// Open `track`; while `stop` is not set, a read of a download in progress waits for more data.
    fn open_stoppable(track: &Track, out_rate: u32, out_ch: usize, stop: Option<growing::Stops>) -> Result<Self> {
        let path = &track.path;
        let file = match stop {
            Some(stop) => growing::open_source_stoppable(path, stop),
            None => growing::open_source(path),
        }.with_context(|| format!("open {}", path.display()))?;
        let mss = MediaSourceStream::new(file, Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let mut format = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())?;
        let rg = format.metadata().skip_to_latest().map(|rev| RgTags::from_tags(&rev.media.tags)).unwrap_or_default();
        let t = format.default_track(TrackType::Audio).context("no audio track")?;
        let track_id = t.id;
        let num_frames = t.num_frames;
        let params = t
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .context("missing audio codec params")?;
        let header_gain = params.extra_data.as_deref().and_then(opus_header_gain_db).map_or(1.0, |db| 10f32.powf(db / 20.0));
        let in_rate = usable_rate(params.sample_rate)?;
        let in_ch = params.channels.as_ref().context("unknown channel layout")?.count();
        // An MP3 that does not say how long it is gets a guess from its first frames. Trimming to that guess would cut off
        // the rest of a variable bit rate file, so such a file is played to its real end and its length is not relied on.
        let guessed = num_frames.is_some() && params.codec == CODEC_ID_MP3 && mp3_guesses_length(path);
        // The length to show is then counted, frame by frame.
        let counted = if guessed { mp3_samples(path) } else { None };
        let options = AudioDecoderOptions::default().gapless(!guessed);
        let decoder = codecs().make_audio_decoder(params, &options)?;
        log::info!("open {}: {in_rate} Hz, {in_ch} ch -> {out_rate} Hz, {out_ch} ch", path.display());

        let resampler = if in_rate != out_rate {
            Some(Fft::<f32>::new(in_rate as usize, out_rate as usize, CHUNK_FRAMES, out_ch, FixedSync::Both)?)
        } else {
            None
        };
        let fresh_delay = resampler.as_ref().map_or(0, |r| r.output_delay());
        Ok(Self {
            track: track.clone(),
            format,
            decoder,
            track_id,
            in_rate,
            in_ch,
            resampler,
            fresh_delay,
            delay_left: fresh_delay,
            pending: Vec::new(),
            in_frames: 0,
            out_frames: 0,
            skip_src: 0,
            eof: false,
            bad: 0,
            broken: false,
            start_abs: 0,
            stream_abs0: 0,
            carried: false,
            out_rate,
            out_ch,
            duration_ms: counted.or(num_frames).map_or(0, |n| n * 1000 / in_rate as u64),
            total_out: num_frames.filter(|_| !guessed).map(|n| (n as f64 * out_rate as f64 / in_rate as f64).round() as u64),
            guess_ms: num_frames.filter(|_| guessed).map(|n| n * 1000 / in_rate as u64),
            rg,
            header_gain,
            rg_applied: None,
        })
    }

    /// Seek (sample-accurate) and reset all per-position state. False when the file cannot be sought now (an Ogg file whose
    /// download has not finished), and nothing is changed.
    fn seek(&mut self, ms: u64) -> bool {
        // Past a guessed length the reader is asked for as far as it goes, and the rest is decoded and dropped.
        let to = self.guess_ms.map_or(ms, |most| ms.min(most));
        match self.format.seek(
            SeekMode::Accurate,
            SeekTo::Time { time: Time::from_millis(to as i64), track_id: Some(self.track_id) },
        ) {
            // Timebase is 1/sample_rate for the formats we care about.
            Ok(s) => self.skip_src = (s.required_ts.get() - s.actual_ts.get()).max(0) as u64 + (ms - to) * self.in_rate as u64 / 1000,
            Err(e) => {
                log::warn!("seek failed: {e}");
                return false;
            }
        }
        self.decoder.reset();
        if self.resampler.is_none() && self.in_rate != self.out_rate {
            // The resampler may have been handed to the next track.
            self.resampler = Fft::<f32>::new(
                self.in_rate as usize,
                self.out_rate as usize,
                CHUNK_FRAMES,
                self.out_ch,
                FixedSync::Both,
            )
            .ok();
        }
        if let Some(r) = self.resampler.as_mut() {
            r.reset();
        }
        self.carried = false;
        self.delay_left = self.fresh_delay;
        self.pending.clear();
        self.in_frames = 0;
        self.out_frames = 0;
        self.eof = false;
        true
    }
}

/// Resample one chunk; drops the initial resampler delay from the output.
fn run_chunk(
    r: &mut Fft<f32>,
    input: &[f32],
    frames_in: usize,
    ch: usize,
    out: &mut Vec<f32>,
    delay_left: &mut usize,
) -> Result<()> {
    let in_ad = InterleavedSlice::new(input, ch, frames_in)?;
    let max_out = r.output_frames_max();
    out.clear();
    out.resize(max_out * ch, 0.0);
    let mut out_ad = InterleavedSlice::new_mut(&mut out[..], ch, max_out)?;
    let (_, produced) = r.process_into_buffer(&in_ad, &mut out_ad, None::<&Indexing>)?;
    out.truncate(produced * ch);
    if *delay_left > 0 {
        let skip = (*delay_left).min(produced);
        out.drain(..skip * ch);
        *delay_left -= skip;
    }
    Ok(())
}

struct Dec<'a> {
    prod: rtrb::Producer<f32>,
    out_rate: u32,
    out_ch: usize,
    sh: &'a Shared,
    active: Option<Active>,
    /// Next track, already opened (possibly with the resampler handed over).
    stash: Option<Active>,
    /// Absolute frames pushed into the ring (including the flush base).
    abs_pushed: u64,
    /// Samples of an unfinished frame already written (see `push`).
    partial: usize,
    scratch: Vec<f32>,
    mapped: Vec<f32>,
    out_buf: Vec<f32>,
    // ---- crossfade ----
    /// Last part of the finishing track, held back (not yet in the ring) so the
    /// next track can be mixed over it.
    tail: Vec<f32>,
    holding: bool,
    /// While a tail is held: where the track ends (frames of it); what comes later is dropped.
    hold_end: i64,
    /// The next track has started and is being mixed with `tail`.
    mixing: bool,
    tail_len: usize,
    tail_done: usize,
    mixbuf: Vec<f32>,
    /// Fade-in of the track that just started: frames in total / done so far.
    fadein_total: usize,
    fadein_pos: usize,
    /// The wait after the track that ended has been (or is being) written.
    waited: bool,
}

impl Dec<'_> {
    fn gap_frames(&self) -> u64 {
        self.sh.gap_ms.load(Ordering::Relaxed) as u64 * self.out_rate as u64 / 1000
    }

    /// After a track that ended on its own, when something follows and a wait is set: write the wait as silence, then hold the
    /// next track back until the wait has almost been played, so a change of what follows still counts. It ends early when it is
    /// skipped, switched off, or nothing follows any more. Returns true when a command or a stop interrupted it.
    fn wait_before_next(&mut self) -> bool {
        let gap = self.gap_frames();
        if gap == 0 || self.waited || !self.active.as_ref().is_some_and(|a| a.eof) {
            return false;
        }
        // What follows is opened now, so that nothing has to be opened when the wait is over.
        if self.stash.is_none() {
            let next = {
                let mut g = lock(&self.sh.next);
                self.sh.next_set.store(false, Ordering::Release);
                g.take()
            };
            let Some(t) = next else { return false };
            match Active::open_stoppable(&t, self.out_rate, self.out_ch, Some(self.sh.stops())) {
                Ok(b) => self.stash = Some(b),
                Err(e) => {
                    log::error!("cannot open {}: {e:#}", t.path.display());
                    lock(&self.sh.failed).push((t.id, format!("{e:#}")));
                    return false;
                }
            }
        }
        self.waited = true;
        self.release_tail();
        let start = self.abs_pushed;
        let end = start + gap;
        self.sh.gap_skip.store(false, Ordering::Release);
        // Emptied first, so a reader never sees the new start with the old end.
        self.sh.gap_end.store(0, Ordering::Release);
        self.sh.gap_start.store(start, Ordering::Release);
        self.sh.gap_end.store(end, Ordering::Release);
        self.sh.decode_done.store(false, Ordering::Release);
        self.sh.finished.store(false, Ordering::Release);
        let chunk = (self.out_rate as u64 / 50).max(1);
        let silence = vec![0.0f32; chunk as usize * self.out_ch];
        // The next track is written this long before the wait ends.
        let lead = self.out_rate as u64 / 4;
        loop {
            if self.sh.stop.load(Ordering::Relaxed) || self.sh.cmd_pending.load(Ordering::Acquire) {
                return true;
            }
            let emptied = self.sh.next_set.load(Ordering::Acquire) && lock(&self.sh.next).is_none();
            if self.sh.gap_skip.load(Ordering::Acquire) || self.gap_frames() == 0 || emptied || self.sh.device_lost.load(Ordering::Acquire) {
                // Ended early: what has been written is the whole of the wait.
                self.sh.gap_end.store(self.abs_pushed, Ordering::Release);
                if !self.sh.gap_skip.load(Ordering::Acquire) {
                    // Switched off or nothing follows: what is already written is dropped too.
                    self.sh.gap_skip.store(true, Ordering::Release);
                }
                return false;
            }
            if self.abs_pushed < end {
                let frames = chunk.min(end - self.abs_pushed) as usize;
                if self.prod.slots() >= frames * self.out_ch {
                    self.push(&silence[..frames * self.out_ch]);
                    continue;
                }
            } else if self.sh.played_abs.load(Ordering::Relaxed) + lead >= end {
                return false;
            }
            nap(self.sh, 5);
        }
    }

    fn fade_in_mode(&self) -> bool {
        self.sh.xfade_mode.load(Ordering::Relaxed) == 1 && self.sh.xfade_ms.load(Ordering::Relaxed) > 0
    }

    /// Where finished audio of `a` goes: straight into the ring, held back as
    /// crossfade tail, or mixed over a held tail.
    fn emit(&mut self, a: &Active, data: &[f32]) -> bool {
        let ch = self.out_ch;
        if self.fade_in_mode() && (self.fadein_pos < self.fadein_total || a.total_out.is_some()) {
            // Fade-out over the last seconds of the track and fade-in over the first
            // seconds of the next one: smooth ramps, no overlap.
            let n = data.len() / ch;
            let len = (self.sh.xfade_ms.load(Ordering::Relaxed) as u64 * self.out_rate as u64 / 1000) as f32;
            let total = a.total_out.unwrap_or(u64::MAX / 2) as f32;
            let len_out = len.min(total / 2.0).max(1.0);
            let chunk_start = a.stream_abs0 as i64 + a.out_frames as i64 - a.start_abs as i64 - n as i64;
            self.mixbuf.clear();
            for j in 0..n {
                let g_in = if self.fadein_pos + j < self.fadein_total {
                    fade_gain(((self.fadein_pos + j) as f32 + 0.5) / self.fadein_total as f32)
                } else {
                    1.0
                };
                let pos = (chunk_start + j as i64) as f32;
                let g_out = fade_gain((total - pos - 0.5) / len_out);
                self.mixbuf.extend(data[j * ch..(j + 1) * ch].iter().map(|x| x * g_in * g_out));
            }
            self.fadein_pos = (self.fadein_pos + n).min(self.fadein_total.max(self.fadein_pos));
            let buf = std::mem::take(&mut self.mixbuf);
            let ok = self.push(&buf);
            self.mixbuf = buf;
            return ok;
        }
        if self.mixing {
            return self.emit_mixing(data);
        }
        let n = (data.len() / ch) as i64;
        // Position of this chunk within the track (a.out_frames already counts it).
        let chunk_start = a.stream_abs0 as i64 + a.out_frames as i64 - a.start_abs as i64 - n;
        if self.holding {
            let keep = (self.hold_end - chunk_start).clamp(0, n) as usize;
            self.tail.extend_from_slice(&data[..keep * ch]);
            return true;
        }
        let Some(total) = a.total_out else { return self.push(data) };
        if self.gap_frames() > 0 || self.fade_in_mode() || lock(&self.sh.next).is_none() {
            return self.push(data);
        }
        let frames = |ms: u32| ms as u64 * self.out_rate as u64 / 1000;
        // Smart fade's join for this track, when there is one: part of its end is dropped, then the two overlap.
        let (end, xf) = match lock(&self.sh.blends).get(&a.track.id).copied() {
            Some(b) => {
                let end = total - frames(b.cut_ms).min(total / 4);
                (end, frames(b.fade_ms).min(end / 2) as i64)
            }
            None => (total, frames(self.sh.xfade_ms.load(Ordering::Relaxed)).min(total / 2) as i64),
        };
        if xf == 0 {
            return self.push(data);
        }
        let push_n = ((end as i64 - xf) - chunk_start).clamp(0, n) as usize;
        if push_n == n as usize {
            return self.push(data);
        }
        let keep = (end as i64 - chunk_start).clamp(push_n as i64, n) as usize;
        self.holding = true;
        self.hold_end = end as i64;
        let ok = self.push(&data[..push_n * ch]);
        self.tail.extend_from_slice(&data[push_n * ch..keep * ch]);
        ok
    }

    /// Equal-power mix of the held tail (fading out) and the new track (fading in).
    fn emit_mixing(&mut self, data: &[f32]) -> bool {
        let ch = self.out_ch;
        let n = data.len() / ch;
        self.mixbuf.clear();
        for j in 0..n {
            let idx = self.tail_done + j;
            for c in 0..ch {
                let b = data[j * ch + c];
                self.mixbuf.push(if idx < self.tail_len {
                    let t = (idx as f32 + 0.5) / self.tail_len as f32;
                    let (fade_in, fade_out) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
                    self.tail[idx * ch + c] * fade_out + b * fade_in
                } else {
                    b
                });
            }
        }
        self.tail_done += n;
        if self.tail_done >= self.tail_len {
            self.mixing = false;
            self.tail.clear();
            self.tail_done = 0;
        }
        let buf = std::mem::take(&mut self.mixbuf);
        let ok = self.push(&buf);
        self.mixbuf = buf;
        ok
    }

    /// Nothing is going to be mixed over the held tail after all: play it as it is.
    fn release_tail(&mut self) {
        if self.holding || self.mixing {
            let rest = std::mem::take(&mut self.tail);
            let from = (self.tail_done * self.out_ch).min(rest.len());
            self.push(&rest[from..]);
        }
        self.holding = false;
        self.mixing = false;
        self.tail_done = 0;
    }

    fn drop_tail(&mut self) {
        self.tail.clear();
        self.holding = false;
        self.mixing = false;
        self.tail_done = 0;
    }

    /// Push samples into the ring, waiting for space. Returns false if
    /// interrupted by a stop or pending command (the rest is dropped).
    fn push(&mut self, mut data: &[f32]) -> bool {
        while !data.is_empty() {
            if self.sh.stop.load(Ordering::Relaxed) || self.sh.cmd_pending.load(Ordering::Acquire) {
                return false;
            }
            let n = self.prod.slots().min(data.len());
            if n == 0 {
                nap(self.sh, 5);
                continue;
            }
            if let Ok(chunk) = self.prod.write_chunk_uninit(n) {
                chunk.fill_from_iter(data[..n].iter().copied());
                // The free space can be an odd number of samples, so a chunk may end in the
                // middle of a frame. Count whole frames only, carrying the remainder over:
                // by the end of this call everything pushed is a whole number of frames.
                self.partial += n;
                self.abs_pushed += (self.partial / self.out_ch) as u64;
                self.partial %= self.out_ch;
                data = &data[n..];
            }
        }
        true
    }

    /// Start an opened track as the active one. Normally it begins at the
    /// current write position; a carried one already knows its start.
    fn start(&mut self, mut a: Active) {
        // A track that follows one that just ended on its own fades in (in that mode);
        // a track started by the user does not.
        self.fadein_pos = 0;
        self.fadein_total = if self.fade_in_mode() && self.active.as_ref().is_some_and(|p| p.eof) {
            (self.sh.xfade_ms.load(Ordering::Relaxed) as u64 * self.out_rate as u64 / 1000) as usize
        } else {
            0
        };
        if self.holding {
            self.holding = false;
            self.tail_len = self.tail.len() / self.out_ch;
            self.tail_done = 0;
            self.mixing = self.tail_len > 0;
        }
        if !a.carried {
            a.start_abs = self.abs_pushed;
            a.stream_abs0 = self.abs_pushed;
        }
        lock(&self.sh.tracks).push_back(TrackInfo {
            track: a.track.clone(),
            start_abs: a.start_abs,
            duration_ms: a.duration_ms,
        });
        self.active = Some(a);
        self.waited = false;
        self.sh.decode_done.store(false, Ordering::Release);
        self.sh.finished.store(false, Ordering::Release);
    }

    /// Open `t` and start it at the current write position.
    fn open_next(&mut self, t: Track) {
        match Active::open_stoppable(&t, self.out_rate, self.out_ch, Some(self.sh.stops())) {
            Ok(a) => self.start(a),
            // Given up for a command that waits: the track goes back, the command decides what plays.
            Err(_) if self.sh.cmd_pending.load(Ordering::Acquire) => self.hand_back(t),
            Err(e) => {
                log::error!("cannot open {}: {e:#}", t.path.display());
                lock(&self.sh.failed).push((t.id, format!("{e:#}")));
                self.sh.decode_done.store(true, Ordering::Release);
            }
        }
    }

    /// Puts a track the decoder had taken from the `next` slot back into it, unless the controller has written the slot since.
    fn hand_back(&self, track: Track) {
        let mut next = lock(&self.sh.next);
        if !self.sh.next_set.load(Ordering::Acquire) {
            *next = Some(track);
        }
    }

    fn handle_cmd(&mut self, cmd: Cmd) {
        // A command of the user's ends any wait: what they asked for starts at once.
        self.waited = false;
        self.sh.gap_skip.store(false, Ordering::Release);
        self.sh.gap_end.store(0, Ordering::Release);
        self.sh.gap_start.store(0, Ordering::Release);
        self.drop_tail();
        self.fadein_total = 0;
        self.fadein_pos = 0;
        // A prefetched next track goes back to the slot; it is re-opened later. Not when the controller has set what follows
        // since it was taken (a queue change during a long pause): that choice is the newer one.
        if let Some(b) = self.stash.take() {
            self.hand_back(b.track);
        }
        // The decoder may be ahead of what is heard: on the next song, or on the next copy of a repeating one. A seek
        // then goes back into the heard one, which keeps its start in the stream.
        let mut heard = cmd.heard.filter(|at| self.active.as_ref().is_some_and(|a| a.start_abs != *at));
        let same = !cmd.fresh && heard.is_none() && self.active.as_ref().is_some_and(|a| a.track.id == cmd.track.id);
        if !same {
            // What was opened ahead is queued again.
            if !cmd.fresh {
                if let Some(a) = self.active.take() {
                    self.hand_back(a.track);
                }
            }
            self.active = None;
            match Active::open_stoppable(&cmd.track, self.out_rate, self.out_ch, Some(self.sh.stops())) {
                Ok(a) => self.active = Some(a),
                Err(_) if self.sh.cmd_pending.load(Ordering::Acquire) => return,
                Err(e) => {
                    log::error!("cannot open {}: {e:#}", cmd.track.path.display());
                    lock(&self.sh.failed).push((cmd.track.id, format!("{e:#}")));
                    self.sh.muted.store(false, Ordering::Relaxed);
                    self.sh.decode_done.store(true, Ordering::Release);
                    return;
                }
            }
        }
        let mut a = self.active.take().unwrap();
        let mut same = same;
        let reopened = a.broken;
        if reopened {
            // A read was given up half way, so the file is opened again, in the same place of the stream.
            match Active::open_stoppable(&cmd.track, self.out_rate, self.out_ch, Some(self.sh.stops())) {
                Ok(mut again) => {
                    again.start_abs = a.start_abs;
                    a = again;
                }
                Err(_) if self.sh.cmd_pending.load(Ordering::Acquire) => {
                    self.active = Some(a);
                    return;
                }
                Err(e) => {
                    log::error!("cannot open {}: {e:#}", cmd.track.path.display());
                    lock(&self.sh.failed).push((cmd.track.id, format!("{e:#}")));
                    self.sh.muted.store(false, Ordering::Relaxed);
                    self.sh.decode_done.store(true, Ordering::Release);
                    return;
                }
            }
        }
        let mut start_ms = cmd.start_ms;
        let mut sought = !(start_ms > 0 || same) || a.seek(start_ms);
        if !sought && cmd.track.path.exists() {
            // Opened while it was downloading, and the whole file is here now: opened again, it can be sought.
            if let Ok(mut whole) = Active::open_stoppable(&cmd.track, self.out_rate, self.out_ch, Some(self.sh.stops())) {
                if whole.seek(start_ms) {
                    whole.start_abs = a.start_abs;
                    (a, sought) = (whole, true);
                }
            }
        }
        if start_ms > 0 || same {
            self.sh.seek_refused.store(!sought, Ordering::Release);
        }
        if !sought {
            // Opened again and not able to be sought: it can only start from its beginning.
            if reopened {
                same = false;
            }
            if same {
                // The song goes on where it is: the clock must not claim a place the sound never went to.
                self.active = Some(a);
                self.sh.muted.store(false, Ordering::Relaxed);
                return;
            }
            // A new song that cannot be entered part-way yet starts at its beginning, and the clock says so.
            start_ms = 0;
            heard = None;
        }
        let mut tracks = lock(&self.sh.tracks);
        tracks.clear();
        if let Some(at) = heard {
            a.start_abs = at;
        } else if !same {
            a.start_abs = self.abs_pushed;
            tracks.push_back(TrackInfo {
                track: a.track.clone(),
                start_abs: a.start_abs,
                duration_ms: a.duration_ms,
            });
        }
        drop(tracks);
        let flush_to = a.start_abs + start_ms * self.out_rate as u64 / 1000;
        a.stream_abs0 = flush_to;
        self.abs_pushed = flush_to;
        self.active = Some(a);

        self.sh.decode_done.store(false, Ordering::Release);
        self.sh.finished.store(false, Ordering::Release);
        // Ask the callback to drop stale audio and wait for it, so new audio
        // can't be dropped along with the old.
        self.sh.flush_to_abs.store(flush_to, Ordering::Relaxed);
        self.sh.flush_pending.store(true, Ordering::Release);
        wait_for_flush(self.sh);
    }

    /// Decode and push one packet of the active track.
    fn step(&mut self) -> Result<()> {
        let out_ch = self.out_ch;
        let out_rate = self.out_rate;
        let mut a = self.active.take().unwrap();
        let r = self.step_inner(&mut a, out_ch, out_rate);
        self.active = Some(a);
        r
    }

    fn step_inner(&mut self, a: &mut Active, out_ch: usize, out_rate: u32) -> Result<()> {
        let packet = match a.format.next_packet() {
            Ok(Some(p)) => p,
            Err(SymError::DecodeError(e)) if a.bad < BAD_MOST => {
                log::warn!("damaged data (reading on): {e}");
                a.bad += 1;
                return Ok(());
            }
            // A chained stream: the next part has its own header.
            Err(SymError::ResetRequired) => {
                let t = a.format.default_track(TrackType::Audio).context("no audio track")?;
                let (track_id, params) = (t.id, t.codec_params.as_ref().and_then(|p| p.audio()).context("missing audio codec params")?);
                if params.sample_rate != Some(a.in_rate) || params.channels.as_ref().map(|c| c.count()) != Some(a.in_ch) {
                    return Err(anyhow!("the file changes its format half way"));
                }
                a.decoder = codecs().make_audio_decoder(params, &AudioDecoderOptions::default())?;
                a.track_id = track_id;
                return Ok(());
            }
            Ok(None) => {
                let reached = (a.stream_abs0 + a.out_frames).saturating_sub(a.start_abs);
                if let Some(total) = a.total_out {
                    if total > reached + (total / 50).max(3 * out_rate as u64) && !self.sh.cmd_pending.load(Ordering::Acquire) {
                        let reason = format!("the file ends after {} of {} seconds", reached / out_rate as u64, total / out_rate as u64);
                        log::error!("decoding stopped: {reason}");
                        lock(&self.sh.cut).push((a.track.id, a.track.path.clone(), reason));
                    }
                }
                // Gapless join with a track of the same source format: hand the
                // running resampler over so the join has no filter edge at all.
                if a.resampler.is_some() && self.stash.is_none() {
                    let next = {
                        let mut g = lock(&self.sh.next);
                        self.sh.next_set.store(false, Ordering::Release);
                        g.take()
                    };
                    if let Some(t) = next {
                        match Active::open_stoppable(&t, out_rate, out_ch, Some(self.sh.stops())) {
                            Ok(b) => self.stash = Some(b),
                            Err(_) if self.sh.cmd_pending.load(Ordering::Acquire) => self.hand_back(t),
                            Err(e) => {
                                log::error!("cannot open {}: {e:#}", t.path.display());
                                lock(&self.sh.failed).push((t.id, format!("{e:#}")));
                            }
                        }
                    }
                }
                let mut carried = false;
                // No resampler hand-over when the new track must fade in or be mixed over a tail.
                let holding = self.holding || self.fade_in_mode() || self.gap_frames() > 0;
                if let (r, Some(b)) = (a.resampler.is_some(), self.stash.as_mut()) {
                    if r && !holding && b.resampler.is_some() && b.in_rate == a.in_rate && b.in_ch == a.in_ch {
                        let boundary = a.stream_abs0
                            + (a.in_frames as f64 * out_rate as f64 / a.in_rate as f64).round() as u64;
                        b.resampler = a.resampler.take();
                        b.delay_left = a.delay_left;
                        b.pending = std::mem::take(&mut a.pending);
                        b.in_frames = a.in_frames;
                        b.out_frames = a.out_frames;
                        b.stream_abs0 = a.stream_abs0;
                        b.start_abs = boundary;
                        b.carried = true;
                        carried = true;
                    }
                }
                // Otherwise flush the resampler tail and trim to the exact length
                // so the end of the track carries no extra silence.
                if !carried && a.resampler.is_some() {
                    let expected = (a.in_frames as f64 * out_rate as f64 / a.in_rate as f64).round() as u64;
                    while a.out_frames < expected {
                        let Some(resampler) = a.resampler.as_mut() else { break };
                        let need = resampler.input_frames_next();
                        a.pending.resize(need * out_ch, 0.0); // pad with silence
                        run_chunk(
                            resampler,
                            &a.pending[..],
                            need,
                            out_ch,
                            &mut self.out_buf,
                            &mut a.delay_left,
                        )?;
                        a.pending.clear();
                        let take = (self.out_buf.len() / out_ch).min((expected - a.out_frames) as usize);
                        a.out_frames += take as u64;
                        let buf = std::mem::take(&mut self.out_buf);
                        let ok = self.emit(a, &buf[..take * out_ch]);
                        self.out_buf = buf;
                        if !ok {
                            return Ok(());
                        }
                    }
                }
                if !self.sh.cmd_pending.load(Ordering::Acquire) {
                    log::info!(
                        "track {} done: decoded {} frames, delivered {} frames",
                        a.track.id,
                        a.in_frames,
                        a.out_frames
                    );
                    a.eof = true;
                }
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        if packet.track_id != a.track_id {
            return Ok(());
        }
        let decoded = match a.decoder.decode(&packet) {
            Ok(d) => d,
            // Both mean this packet is lost, not the track.
            Err(e @ (SymError::DecodeError(_) | SymError::IoError(_))) if a.bad < BAD_MOST => {
                log::warn!("decode error (skipping packet): {e}");
                a.bad += 1;
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        a.bad = 0;
        if decoded.frames() == 0 {
            return Ok(());
        }
        decoded.copy_to_vec_interleaved::<f32>(&mut self.scratch);
        tame(&mut self.scratch);
        remap(&self.scratch, a.in_ch, out_ch, &mut self.mapped);

        // Drop frames before the exact seek target.
        let mut frames = self.mapped.len() / out_ch;
        if a.skip_src > 0 {
            let drop = (a.skip_src as usize).min(frames);
            self.mapped.drain(..drop * out_ch);
            a.skip_src -= drop as u64;
            frames -= drop;
        }
        a.in_frames += frames as u64;

        // ReplayGain (changes of mode or pre-amp glide over one packet).
        let mode = match self.sh.rg_mode.load(Ordering::Relaxed) {
            1 => ReplayGainMode::Track,
            2 => ReplayGainMode::Album,
            _ => ReplayGainMode::Off,
        };
        let mut tags = a.rg;
        let mut from_measurement = false;
        if tags.track_gain_db.is_none() && tags.album_gain_db.is_none() {
            if let Some((gain, peak)) = lock(&self.sh.measured).get(&a.track.id) {
                tags = RgTags { track_gain_db: Some(*gain), track_peak: Some(*peak), album_gain_db: Some(*gain), album_peak: Some(*peak) };
                from_measurement = true;
            }
        }
        let known = tags.track_gain_db.is_some() || tags.album_gain_db.is_some();
        let target = if !known && mode != ReplayGainMode::Off {
            10f32.powf(f32::from_bits(self.sh.rg_unknown_db.load(Ordering::Relaxed)) / 20.0)
        } else {
            tags.linear_gain(mode, f32::from_bits(self.sh.rg_preamp.load(Ordering::Relaxed)))
        };
        // An Opus file's own output gain goes on top of whatever the mode asks (also with levelling off).
        let target = target * header_factor(a.header_gain, mode, from_measurement);
        // Move toward the target at no more than 24 dB per second, so a late
        // measurement or a mode switch glides instead of jumping.
        let from = a.rg_applied.unwrap_or(target);
        let max_db = 24.0 * frames as f32 / a.in_rate as f32;
        let (from_db, to_db) = (20.0 * from.max(1e-6).log10(), 20.0 * target.max(1e-6).log10());
        let end = if (to_db - from_db).abs() <= max_db { target } else { 10f32.powf((from_db + (to_db - from_db).signum() * max_db) / 20.0) };
        apply_gain(&mut self.mapped, out_ch, from, end);
        a.rg_applied = Some(end);

        if a.resampler.is_none() {
            a.out_frames += frames as u64;
            let buf = std::mem::take(&mut self.mapped);
            self.emit(a, &buf);
            self.mapped = buf;
        } else {
            a.pending.extend_from_slice(&self.mapped);
            while let Some(resampler) = a.resampler.as_mut() {
                let need = resampler.input_frames_next();
                if a.pending.len() < need * out_ch {
                    break;
                }
                run_chunk(
                    resampler,
                    &a.pending[..need * out_ch],
                    need,
                    out_ch,
                    &mut self.out_buf,
                    &mut a.delay_left,
                )?;
                a.pending.drain(..need * out_ch);
                a.out_frames += (self.out_buf.len() / out_ch) as u64;
                let buf = std::mem::take(&mut self.out_buf);
                let ok = self.emit(a, &buf);
                self.out_buf = buf;
                if !ok {
                    break;
                }
            }
        }
        Ok(())
    }
}

fn decode_thread(prod: rtrb::Producer<f32>, out_rate: u32, out_ch: usize, sh: &Shared) -> Result<()> {
    let mut d = Dec {
        prod,
        out_rate,
        out_ch,
        sh,
        active: None,
        stash: None,
        abs_pushed: 0,
        partial: 0,
        scratch: Vec::new(),
        mapped: Vec::new(),
        out_buf: Vec::new(),
        tail: Vec::new(),
        holding: false,
        hold_end: 0,
        mixing: false,
        tail_len: 0,
        tail_done: 0,
        mixbuf: Vec::new(),
        fadein_total: 0,
        fadein_pos: 0,
        waited: false,
    };
    loop {
        if sh.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        if sh.cmd_pending.load(Ordering::Acquire) {
            let cmd = {
                let mut g = lock(&sh.cmd);
                sh.cmd_pending.store(false, Ordering::Release);
                sh.give_up.store(false, Ordering::Release);
                g.take()
            };
            if let Some(cmd) = cmd {
                d.handle_cmd(cmd);
                continue;
            }
        }
        if d.active.as_ref().is_none_or(|a| a.eof) {
            if d.wait_before_next() {
                continue;
            }
            if let Some(b) = d.stash.take() {
                // The queue may have changed after the next track was opened ahead: start it only if it is
                // still what should follow (otherwise what `next` holds now is opened below).
                let wanted = {
                    let mut g = lock(&sh.next);
                    stash_still_wanted(&mut g, sh.next_set.swap(false, Ordering::AcqRel), b.track.id)
                };
                if wanted {
                    d.start(b);
                    continue;
                }
            }
            let next = {
                let mut g = lock(&sh.next);
                sh.next_set.store(false, Ordering::Release);
                g.take()
            };
            match next {
                Some(t) => d.open_next(t),
                None => {
                    d.release_tail();
                    if d.active.is_some() {
                        sh.decode_done.store(true, Ordering::Release);
                    }
                    nap(sh, 10);
                }
            }
            continue;
        }
        if let Err(e) = d.step() {
            if sh.cmd_pending.load(Ordering::Acquire) || sh.stop.load(Ordering::Relaxed) {
                // A wait for data was given up; this is no fault of the file.
                if let Some(a) = d.active.as_mut() {
                    a.broken = true;
                }
                continue;
            }
            log::error!("decoding stopped: {e:#}");
            if let Some(a) = d.active.as_ref() {
                lock(&sh.cut).push((a.track.id, a.track.path.clone(), format!("{e:#}")));
            }
            d.drop_tail();
            d.active = None;
            sh.decode_done.store(true, Ordering::Release);
        }
    }
}

/// Loudness levels per time window.
pub const LEVELS_PER_SEC: usize = 4;

/// Decode a whole file and return its loudness (RMS) in `LEVELS_PER_SEC`
/// windows per second, scaled so the loudest window is 1.0. Meant to run on a
/// background thread; it never touches the playback engine.
pub fn loudness(path: &std::path::Path) -> Result<Vec<f32>> {
    analyze(path).map(|a| a.levels)
}

/// What the file header says about the audio (nothing is decoded).
#[derive(Debug, Clone, PartialEq)]
pub struct StreamInfo {
    /// Short name of the codec ("flac", "mp3", ...), if known.
    pub codec: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<usize>,
    /// Bits per sample of the (decoded) audio, where the format says.
    pub bits_per_sample: Option<u32>,
    pub duration_secs: Option<f64>,
}

/// Read the audio parameters of a file from its header.
pub fn probe(path: &std::path::Path) -> Result<StreamInfo> {
    let file = growing::open_source(path).with_context(|| format!("open {}", path.display()))?;
    let mss = MediaSourceStream::new(file, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())?;
    let t = format.default_track(TrackType::Audio).context("no audio track")?;
    let params = t.codec_params.as_ref().and_then(|p| p.audio()).context("missing audio codec params")?;
    let rate = params.sample_rate;
    let codec = codecs().get_audio_decoder(params.codec).map(|d| d.codec.info.short_name.to_string());
    let duration_secs = match (t.num_frames, rate) {
        (Some(frames), Some(r)) if r > 0 => Some(frames as f64 / r as f64),
        _ => None,
    };
    Ok(StreamInfo {
        codec,
        sample_rate: rate,
        channels: params.channels.as_ref().map(|c| c.count()),
        bits_per_sample: params.bits_per_sample.or(params.bits_per_coded_sample),
        duration_secs,
    })
}

/// What a music file says about itself (its tags).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// Whose album it is, when that is not simply who plays the song.
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<u32>,
    pub duration_secs: Option<f64>,
    /// The picture built into the file (the front cover when it says which), as the file stores it.
    pub cover: Option<Vec<u8>>,
}

/// Read what a file says about itself, and its length, without decoding it.
pub fn read_tags(path: &std::path::Path) -> Result<FileTags> {
    use symphonia::core::meta::StandardTag as S;
    let file = growing::open_source(path).with_context(|| format!("open {}", path.display()))?;
    let mss = MediaSourceStream::new(file, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())?;
    let mut out = FileTags::default();
    if let Some(t) = format.default_track(TrackType::Audio) {
        if let (Some(frames), Some(rate)) = (t.num_frames, t.codec_params.as_ref().and_then(|p| p.audio()).and_then(|p| p.sample_rate)) {
            if rate > 0 {
                out.duration_secs = Some(frames as f64 / rate as f64);
            }
        }
    }
    if let Some(rev) = format.metadata().skip_to_latest() {
        // The year a thing was first released, for files that name no other.
        let mut first_released = None;
        let year_of = |s: &str| s.trim().get(..4).and_then(|y| y.parse::<u32>().ok()).filter(|&y| y > 0);
        for t in &rev.media.tags {
            let clean = |s: &str| Some(s.trim().to_string()).filter(|s| !s.is_empty());
            match &t.std {
                Some(S::TrackTitle(v)) => out.title = out.title.take().or_else(|| clean(v)),
                Some(S::Artist(v)) => out.artist = out.artist.take().or_else(|| clean(v)),
                Some(S::AlbumArtist(v)) => out.album_artist = out.album_artist.take().or_else(|| clean(v)),
                Some(S::Genre(v)) => out.genre = out.genre.take().or_else(|| clean(v)),
                Some(S::DiscNumber(n)) => out.disc = out.disc.or(u32::try_from(*n).ok()),
                Some(S::ReleaseDate(v) | S::RecordingDate(v)) => out.year = out.year.or_else(|| year_of(v)),
                Some(S::ReleaseYear(y) | S::RecordingYear(y)) => out.year = out.year.or(Some(u32::from(*y))),
                Some(S::OriginalReleaseDate(v)) => first_released = first_released.or_else(|| year_of(v)),
                Some(S::Album(v)) => out.album = out.album.take().or_else(|| clean(v)),
                Some(S::TrackNumber(n)) => out.track = out.track.or(u32::try_from(*n).ok()),
                _ => {}
            }
        }
        let front = rev.media.visuals.iter().find(|v| v.usage == Some(symphonia::core::meta::StandardVisualKey::FrontCover));
        out.cover = front.or_else(|| rev.media.visuals.first()).map(|v| v.data.to_vec()).filter(|d| !d.is_empty());
        out.year = out.year.or(first_released);
        // A file that names only whose album it is still says who plays.
        out.artist = out.artist.take().or_else(|| out.album_artist.clone());
    }
    Ok(out)
}

/// What one pass over a file tells us.
#[derive(Debug, Clone)]
pub struct Analysis {
    /// Loudness per window, loudest = 1.0 (see [`loudness`]).
    pub levels: Vec<f32>,
    /// Integrated loudness in LUFS (ITU-R BS.1770 with gating), if the file has
    /// enough audible content to measure.
    pub lufs: Option<f32>,
    /// Highest absolute sample value (0..=1 for normal files).
    pub peak: f32,
    pub vocals: Vec<(u32, u32)>,
    pub vocals_tuned: bool,
    pub complete: bool,
    pub track: track::VocalTrack,
}

/// ReplayGain 2.0 reference loudness.
pub const REFERENCE_LUFS: f32 = -18.0;

/// One biquad filter section (direct form I), used for K-weighting.
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    fn run(&mut self, x0: f64) -> f64 {
        let y0 = self.b[0] * x0 + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [x0, self.x[0]];
        self.y = [y0, self.y[0]];
        y0
    }
}

/// The two K-weighting stages of BS.1770 (head-related shelf, then high-pass) for `rate`.
fn k_weighting(rate: f64) -> [Biquad; 2] {
    let pi = std::f64::consts::PI;
    // Stage 1: high shelf, about +4 dB above 1.7 kHz.
    let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (pi * f0 / rate).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        x: [0.0; 2],
        y: [0.0; 2],
    };
    // Stage 2: high-pass at 38 Hz.
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (pi * f0 / rate).tan();
    let a0 = 1.0 + k / q + k * k;
    let high = Biquad {
        b: [1.0, -2.0, 1.0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
        x: [0.0; 2],
        y: [0.0; 2],
    };
    [shelf, high]
}

/// Decode a whole file once and measure it: per-window levels for the waveform
/// display, integrated loudness (LUFS) and peak. Meant for a background thread;
/// it never touches the playback engine.
pub fn analyze(path: &std::path::Path) -> Result<Analysis> {
    analyze_with(path, track::TrackParams::default())
}

pub fn analyze_with(path: &std::path::Path, track_params: track::TrackParams) -> Result<Analysis> {
    let file = growing::open_source(path).with_context(|| format!("open {}", path.display()))?;
    let mss = MediaSourceStream::new(file, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())?;
    let t = format.default_track(TrackType::Audio).context("no audio track")?;
    let track_id = t.id;
    let params = t.codec_params.as_ref().and_then(|p| p.audio()).context("missing audio codec params")?;
    let rate = usable_rate(params.sample_rate)? as usize;
    let ch = params.channels.as_ref().context("unknown channel layout")?.count().max(1);
    let mut decoder = codecs().make_audio_decoder(params, &AudioDecoderOptions::default())?;

    // Waveform levels.
    let window = (rate / LEVELS_PER_SEC).max(1);
    let (mut sum, mut n) = (0.0f64, 0usize);
    let mut levels = Vec::new();
    // Loudness: K-weighted energy per 100 ms sub-block and channel (first two channels
    // only: left and right count fully, other channels are ignored).
    let counted = ch.min(2);
    let mut filters = vec![k_weighting(rate as f64); counted];
    let sub_len = (rate / 10).max(1);
    let mut sub_energy = vec![0.0f64; counted];
    let (mut sub_n, mut subs): (usize, Vec<f64>) = (0, Vec::new());
    let mut peak = 0.0f32;
    let (vocal_params, vocals_tuned) = vocals::Params::from_env();
    let mut vocal = vocals::Detector::new(rate as u32);
    let mut builder = track::TrackBuilder::new(rate as u32, track_params);

    let mut scratch: Vec<f32> = Vec::new();
    let mut complete = false;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => {
                complete = true;
                break;
            }
            Err(_) => break,
        };
        if packet.track_id != track_id {
            continue;
        }
        let Ok(decoded) = decoder.decode(&packet) else { continue };
        decoded.copy_to_vec_interleaved::<f32>(&mut scratch);
        tame(&mut scratch);
        for frame in scratch.chunks_exact(ch) {
            let e: f32 = frame.iter().map(|x| x * x).sum::<f32>() / ch as f32;
            sum += e as f64;
            n += 1;
            if n == window {
                levels.push((sum / n as f64).sqrt() as f32);
                sum = 0.0;
                n = 0;
            }
            let (left, right) = if ch >= 3 { (frame[0] + 0.707 * frame[2], frame[1] + 0.707 * frame[2]) } else { (frame[0], frame[ch - 1]) };
            vocal.push(left, right);
            builder.push(left, right);
            for (c, x) in frame.iter().enumerate() {
                peak = peak.max(x.abs());
                if c < counted {
                    let y = filters[c].iter_mut().fold(*x as f64, |v, f| f.run(v));
                    sub_energy[c] += y * y;
                }
            }
            sub_n += 1;
            if sub_n == sub_len {
                subs.push(sub_energy.iter().sum::<f64>() / sub_len as f64);
                sub_energy.iter_mut().for_each(|e| *e = 0.0);
                sub_n = 0;
            }
        }
    }
    if n > 0 {
        levels.push((sum / n as f64).sqrt() as f32);
    }
    let top = levels.iter().cloned().fold(0.0f32, f32::max);
    if top > 0.0 {
        for l in &mut levels {
            *l /= top;
        }
    }

    // Gated integrated loudness: 400 ms blocks every 100 ms, absolute gate at
    // -70 LUFS, then a relative gate 10 LU below the mean of what passed.
    let lufs_of = |energy: f64| -0.691 + 10.0 * energy.log10();
    let blocks: Vec<f64> = subs.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).collect();
    let loud: Vec<f64> = blocks.iter().copied().filter(|e| *e > 0.0 && lufs_of(*e) > -70.0).collect();
    let lufs = if loud.is_empty() {
        None
    } else {
        let rel = lufs_of(loud.iter().sum::<f64>() / loud.len() as f64) - 10.0;
        let kept: Vec<f64> = loud.into_iter().filter(|e| lufs_of(*e) > rel).collect();
        (!kept.is_empty()).then(|| lufs_of(kept.iter().sum::<f64>() / kept.len() as f64) as f32)
    };
    Ok(Analysis { levels, lufs, peak, vocals: vocal.finish(vocal_params), vocals_tuned, complete, track: builder.finish() })
}

/// Run the decoder against a plain ring (no audio device) and collect
/// everything it produces, plus the recorded track boundaries.
/// Used by tests and the `render` example; not part of the stable API.
#[doc(hidden)]
pub fn render_offline(tracks: &[Track], out_rate: u32) -> (Vec<f32>, Vec<(u64, u64)>) {
    render_offline_xfade(tracks, out_rate, 0)
}

/// Like [`render_offline`] with a crossfade of `xfade_ms`.
#[doc(hidden)]
pub fn render_offline_xfade(tracks: &[Track], out_rate: u32, xfade_ms: u32) -> (Vec<f32>, Vec<(u64, u64)>) {
    render_offline_mode(tracks, out_rate, xfade_ms, CrossfadeMode::Overlap)
}

#[doc(hidden)]
pub fn render_offline_mode(
    tracks: &[Track],
    out_rate: u32,
    xfade_ms: u32,
    mode: CrossfadeMode,
) -> (Vec<f32>, Vec<(u64, u64)>) {
    render_offline_full(tracks, out_rate, xfade_ms, mode, ReplayGainMode::Off, 0.0)
}

#[doc(hidden)]
pub fn render_offline_full(
    tracks: &[Track],
    out_rate: u32,
    xfade_ms: u32,
    mode: CrossfadeMode,
    rg: ReplayGainMode,
    preamp_db: f32,
) -> (Vec<f32>, Vec<(u64, u64)>) {
    render_offline_all(tracks, out_rate, xfade_ms, mode, rg, preamp_db, 0, None, None)
}

/// Like [`render_offline`] with a wait of `gap_ms` between tracks; `skip_at` (a frame of the output stream) asks to skip a wait.
pub fn render_offline_gap(tracks: &[Track], out_rate: u32, gap_ms: u32, xfade_ms: u32, mode: CrossfadeMode, skip_at: Option<u64>) -> (Vec<f32>, Vec<(u64, u64)>) {
    render_offline_all(tracks, out_rate, xfade_ms, mode, ReplayGainMode::Off, 0.0, gap_ms, skip_at, None)
}

#[allow(clippy::too_many_arguments)]
fn render_offline_all(
    tracks: &[Track],
    out_rate: u32,
    xfade_ms: u32,
    mode: CrossfadeMode,
    rg: ReplayGainMode,
    preamp_db: f32,
    gap_ms: u32,
    mut skip_at: Option<u64>,
    blend: Option<(u64, smart::Blend)>,
) -> (Vec<f32>, Vec<(u64, u64)>) {
    let (prod, mut cons) = RingBuffer::<f32>::new(out_rate as usize * 4);
    let sh = Arc::new(Shared::new());
    sh.xfade_ms.store(xfade_ms, Ordering::Relaxed);
    sh.rg_mode.store(match rg { ReplayGainMode::Off => 0, ReplayGainMode::Track => 1, ReplayGainMode::Album => 2 }, Ordering::Relaxed);
    sh.rg_preamp.store(preamp_db.to_bits(), Ordering::Relaxed);
    sh.xfade_mode.store((mode == CrossfadeMode::FadeOutIn) as u8, Ordering::Relaxed);
    sh.gap_ms.store(gap_ms, Ordering::Relaxed);
    if let Some((id, b)) = blend {
        lock(&sh.blends).insert(id, b);
    }
    *lock(&sh.next) = Some(tracks[0].clone());
    let sh2 = sh.clone();
    let h = thread::spawn(move || decode_thread(prod, out_rate, 2, &sh2));
    let mut out = Vec::new();
    let mut queued = 1;
    let mut boundaries: Vec<(u64, u64)> = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        // Read at a bounded rate (still far faster than real time) so the
        // decoder blocks on a full ring like in playback, instead of racing
        // through a whole short track before the next one is queued.
        if skip_at.is_some_and(|at| sh.played_abs.load(Ordering::Relaxed) >= at) {
            skip_at = None;
            sh.gap_skip.store(true, Ordering::Release);
        }
        if sh.gap_skip.load(Ordering::Acquire) {
            drop_wait(&mut cons, &sh, 2);
        }
        let mut popped = 0u64;
        for _ in 0..4800 {
            match cons.pop() {
                Ok(s) => {
                    out.push(s);
                    popped += 1;
                }
                Err(_) => break,
            }
        }
        // The position moves as it would on a device (the wait is timed by it).
        sh.played_abs.fetch_add(popped / 2, Ordering::Relaxed);
        boundaries.extend(lock(&sh.tracks).drain(..).map(|t| (t.track.id, t.start_abs)));
        // Preload the following track as soon as the slot is free, like an app would.
        if queued < tracks.len() && lock(&sh.next).is_none() {
            *lock(&sh.next) = Some(tracks[queued].clone());
            queued += 1;
        }
        if sh.decode_done.load(Ordering::Acquire) && boundaries.len() == tracks.len() && cons.is_empty() {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "timeout");
        thread::sleep(Duration::from_millis(1));
    }
    while let Ok(s) = cons.pop() {
        out.push(s);
    }
    sh.stop.store(true, Ordering::Relaxed);
    h.join().unwrap().unwrap();
    (out, boundaries)
}


#[cfg(test)]
mod tests {
    /// A paused player may let go of the sound; one that plays, or still has something to do, may not.
    #[test]
    fn only_a_player_with_nothing_to_do_may_rest() {
        use super::{may_rest, Shared, REST_AFTER};
        use std::sync::atomic::Ordering;
        let sh = Shared::new();
        assert!(may_rest(&sh, REST_AFTER), "it was never given anything (a phone that came back with its queue not loaded)");
        sh.given.store(true, Ordering::Relaxed);
        assert!(!may_rest(&sh, REST_AFTER), "it is playing");
        sh.paused.store(true, Ordering::Relaxed);
        assert!(may_rest(&sh, REST_AFTER), "paused for a while");
        assert!(!may_rest(&sh, REST_AFTER / 2), "only just paused or woken");
        sh.cmd_pending.store(true, Ordering::Relaxed);
        assert!(!may_rest(&sh, REST_AFTER), "a seek or a new song is on its way");
        sh.cmd_pending.store(false, Ordering::Relaxed);
        sh.flush_pending.store(true, Ordering::Relaxed);
        assert!(!may_rest(&sh, REST_AFTER), "the sound has not taken the seek yet");
        sh.flush_pending.store(false, Ordering::Relaxed);
        sh.paused.store(false, Ordering::Relaxed);
        sh.finished.store(true, Ordering::Relaxed);
        assert!(may_rest(&sh, REST_AFTER), "the queue is over");
    }

    #[test]
    fn soft_clip_leaves_quiet_signals_and_never_exceeds_full_scale() {
        assert_eq!(super::soft_clip(0.5), 0.5);
        assert_eq!(super::soft_clip(-0.8), -0.8);
        for i in 0..=400 {
            let x = i as f32 / 100.0;
            assert!(super::soft_clip(x) <= 1.0 && super::soft_clip(-x) >= -1.0);
        }
        assert!(super::soft_clip(1.5) > super::soft_clip(1.0), "still rises");
    }

    use super::render_offline as render;
    use super::*;
    use std::io::Write;
    use std::path::Path;

    /// Write a 16-bit mono... stereo PCM WAV of `f(frame)` sampled at `rate`.
    fn write_wav(path: &Path, rate: u32, frames: usize, f: impl Fn(usize) -> f32) {
        let mut data = Vec::with_capacity(frames * 4);
        for i in 0..frames {
            let s = (f(i) * 20000.0) as i16;
            data.extend_from_slice(&s.to_le_bytes());
            data.extend_from_slice(&s.to_le_bytes());
        }
        let mut w = std::fs::File::create(path).unwrap();
        w.write_all(b"RIFF").unwrap();
        w.write_all(&(36 + data.len() as u32).to_le_bytes()).unwrap();
        w.write_all(b"WAVEfmt ").unwrap();
        w.write_all(&16u32.to_le_bytes()).unwrap();
        w.write_all(&1u16.to_le_bytes()).unwrap(); // PCM
        w.write_all(&2u16.to_le_bytes()).unwrap(); // channels
        w.write_all(&rate.to_le_bytes()).unwrap();
        w.write_all(&(rate * 4).to_le_bytes()).unwrap();
        w.write_all(&4u16.to_le_bytes()).unwrap();
        w.write_all(&16u16.to_le_bytes()).unwrap();
        w.write_all(b"data").unwrap();
        w.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        w.write_all(&data).unwrap();
    }

    /// A WAV whose header says anything at all: `format` 1 is whole numbers, 3 is floats.
    fn write_odd_wav(path: &Path, format: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) {
        let align = channels.wrapping_mul(bits / 8);
        let mut w = b"RIFF".to_vec();
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&format.to_le_bytes());
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&rate.to_le_bytes());
        w.extend_from_slice(&rate.wrapping_mul(u32::from(align)).to_le_bytes());
        w.extend_from_slice(&align.to_le_bytes());
        w.extend_from_slice(&bits.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(data);
        std::fs::write(path, w).unwrap();
    }

    #[test]
    fn a_file_with_an_impossible_sample_rate_is_refused_not_a_crash() {
        let dir = std::env::temp_dir().join(format!("sg-oddrate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for rate in [0u32, 1, 50_000_021, u32::MAX] {
            let path = dir.join(format!("{rate}.wav"));
            write_odd_wav(&path, 1, 2, rate, 16, &[1u8; 4000]);
            let opened = std::panic::catch_unwind(|| Active::open(&Track { id: 1, path: path.clone() }, 48_000, 2).is_err());
            assert_eq!(opened.ok(), Some(true), "{rate} Hz");
            assert!(analyze(&path).is_err(), "{rate} Hz");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn samples_that_are_no_numbers_do_not_reach_the_output() {
        let dir = std::env::temp_dir().join(format!("sg-nan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("nan.wav");
        let mut data = Vec::new();
        for i in 0..48_000 {
            let x = match i { 100 => f32::NAN, 200 => f32::INFINITY, 300 => f32::MAX, _ => 0.25 };
            data.extend_from_slice(&x.to_le_bytes());
            data.extend_from_slice(&x.to_le_bytes());
        }
        write_odd_wav(&path, 3, 2, 48_000, 32, &data);
        let (out, _) = render(&[Track { id: 1, path }], 48_000);
        assert_eq!(out.len(), 96_000);
        assert!(out.iter().all(|x| x.is_finite()));
        // One such sample would stay in the equalizer's memory and silence everything after it.
        let mut eq = eq::Equalizer::new(2, 48_000);
        eq.configure(true, &[6.0; eq::BANDS]);
        let mut frame = [0.0f32; 2];
        for f in out.as_chunks::<2>().0 {
            frame.copy_from_slice(f);
            eq.process(&mut frame);
        }
        assert!(frame.iter().all(|x| x.is_finite()), "{frame:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_loudness_tag_that_is_no_sensible_number_is_no_tag() {
        for text in ["inf", "-inf dB", "NaN", "1e30 dB", "-9999 dB"] {
            assert_eq!(parse_db(text), None, "{text}");
        }
        assert_eq!(parse_db("+64.82 dB"), Some(64.82));
        assert_eq!(parse_db("-6.50 dB"), Some(-6.5));
    }

    #[test]
    fn gapless_mixed_rates_exact_lengths() {
        let dir = std::env::temp_dir().join(format!("sg-gapless-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // (rate, seconds): 44.1k, 96k, 48k, 88.2k
        let spec = [(44100u32, 2.0f64), (96000, 1.5), (48000, 1.0), (88200, 2.5)];
        let mut tracks = Vec::new();
        for (i, (rate, secs)) in spec.iter().enumerate() {
            let p = dir.join(format!("t{i}.wav"));
            let n = (*rate as f64 * secs) as usize;
            write_wav(&p, *rate, n, |k| (k as f32 * 440.0 * std::f32::consts::TAU / *rate as f32).sin());
            tracks.push(Track { id: i as u64, path: p });
        }
        let (out, bounds) = render(&tracks, 48000);

        let expected: Vec<usize> = spec.iter().map(|(_, s)| (48000.0 * s) as usize).collect();
        let total: usize = expected.iter().sum();
        assert_eq!(out.len() / 2, total, "total frames must be the exact sum of track lengths");
        assert_eq!(bounds.len(), 4);
        let mut acc = 0;
        for (b, e) in bounds.iter().zip(&expected) {
            assert_eq!(b.1 as usize, acc, "track {} must start exactly where the previous ended", b.0);
            acc += e;
        }
        // No holes: nothing but the sine's own zero-crossings is exactly silent
        // for long stretches, so look for a run of 8+ identical zero frames.
        let mut run = 0;
        for f in out.chunks(2) {
            if f[0] == 0.0 {
                run += 1;
                assert!(run < 8, "silent gap inside the stream");
            } else {
                run = 0;
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A 1 kHz tone at -20 dBFS in both channels measures -20 LUFS (BS.1770 calibration).
    #[test]
    fn loudness_measurement_matches_the_standard() {
        let dir = std::env::temp_dir().join(format!("sg-lufs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 44100u32;
        let p = dir.join("tone.wav");
        // write_wav scales by 20000/32768; ask for an amplitude of 0.1 (-20 dBFS).
        let amp = 0.1 * 32768.0 / 20000.0;
        write_wav(&p, rate, 10 * rate as usize, |k| amp * (k as f32 * 1000.0 * std::f32::consts::TAU / rate as f32).sin());
        let a = analyze(&p).unwrap();
        let lufs = a.lufs.expect("measurable");
        assert!((lufs + 20.0).abs() < 0.2, "measured {lufs} LUFS");
        assert!((a.peak - 0.1).abs() < 0.002);
        // Silence has no loudness to measure.
        let q = dir.join("silence.wav");
        write_wav(&q, rate, 3 * rate as usize, |_| 0.0);
        assert!(analyze(&q).unwrap().lufs.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn replay_gain_tags_become_a_safe_linear_gain() {
        assert_eq!(parse_db("-6.50 dB"), Some(-6.5));
        assert_eq!(parse_db(" +3.2DB "), Some(3.2));
        assert_eq!(parse_db("nonsense"), None);
        let tags = RgTags { track_gain_db: Some(-6.0), album_gain_db: Some(-3.0), ..Default::default() };
        let db = |x: f32| 20.0 * x.log10();
        assert!((db(tags.linear_gain(ReplayGainMode::Track, 0.0)) + 6.0).abs() < 1e-4);
        assert!((db(tags.linear_gain(ReplayGainMode::Album, 0.0)) + 3.0).abs() < 1e-4);
        assert!((db(tags.linear_gain(ReplayGainMode::Track, 2.0)) + 4.0).abs() < 1e-4); // pre-amp
        assert_eq!(tags.linear_gain(ReplayGainMode::Off, 0.0), 1.0);
        // A missing kind falls back to the other; no tags at all means untouched.
        let only_album = RgTags { album_gain_db: Some(-3.0), ..Default::default() };
        assert!((db(only_album.linear_gain(ReplayGainMode::Track, 0.0)) + 3.0).abs() < 1e-4);
        assert_eq!(RgTags::default().linear_gain(ReplayGainMode::Track, 6.0), 1.0);
        // Boosting never pushes a known peak over full scale.
        let loud = RgTags { track_gain_db: Some(6.0), track_peak: Some(0.9), ..Default::default() };
        assert!((loud.linear_gain(ReplayGainMode::Track, 0.0) * 0.9 - 1.0).abs() < 1e-5);
    }

    #[test]
    fn opus_r128_tags_become_replay_gain() {
        // 1/256 dB, aimed at -23 LUFS: ReplayGain's -18 is 5 dB louder, so the gain to it is 5 dB higher.
        assert_eq!(r128_to_replay_gain_db("-2560"), Some(-5.0));
        assert_eq!(r128_to_replay_gain_db(" 0 "), Some(5.0));
        assert_eq!(r128_to_replay_gain_db("256"), Some(6.0));
        assert_eq!(r128_to_replay_gain_db("-1.5 dB"), None);
        assert_eq!(r128_to_replay_gain_db(""), None);
        assert_eq!(r128_to_replay_gain_db("99999999999"), None);
    }

    #[test]
    fn opus_header_gain_is_read_from_the_header_packet() {
        let head = |gain: i16| {
            let mut h = b"OpusHead".to_vec();
            h.extend([1, 2]); // version, channels
            h.extend(312u16.to_le_bytes()); // pre-skip
            h.extend(48_000u32.to_le_bytes()); // input rate
            h.extend(gain.to_le_bytes());
            h.push(0); // mapping family
            h
        };
        assert_eq!(opus_header_gain_db(&head(1536)), Some(6.0));
        assert_eq!(opus_header_gain_db(&head(-768)), Some(-3.0));
        assert_eq!(opus_header_gain_db(&head(0)), None);
        assert_eq!(opus_header_gain_db(&head(i16::MAX)), Some(OPUS_HEADER_GAIN_MAX_DB));
        assert_eq!(opus_header_gain_db(&head(1536)[..17]), None);
        assert_eq!(opus_header_gain_db(b"OggS........................"), None);
    }

    #[test]
    fn a_measured_level_is_not_given_the_header_gain_a_second_time() {
        // Tags (or no levelling) leave the header gain on; a measurement of the decoded sound already includes what the header
        // would add to the reference, so it goes without.
        assert_eq!(header_factor(2.0, ReplayGainMode::Track, false), 2.0);
        assert_eq!(header_factor(2.0, ReplayGainMode::Off, false), 2.0);
        assert_eq!(header_factor(2.0, ReplayGainMode::Off, true), 2.0);
        assert_eq!(header_factor(2.0, ReplayGainMode::Track, true), 1.0);
        assert_eq!(header_factor(2.0, ReplayGainMode::Album, true), 1.0);
    }

    /// An Ogg page's checksum (RFC 3533: CRC-32, polynomial 0x04C11DB7, no reflection, the checksum field zeroed).
    fn ogg_crc(page: &[u8]) -> u32 {
        let mut crc = 0u32;
        for &b in page {
            crc ^= u32::from(b) << 24;
            for _ in 0..8 {
                crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04C1_1DB7 } else { crc << 1 };
            }
        }
        crc
    }

    /// The level (RMS) of what the engine plays of an Opus file in `mode`, in dB.
    fn opus_level_db(path: &Path, mode: ReplayGainMode) -> f32 {
        let (out, _) = render_offline_full(&[Track { id: 0, path: path.to_path_buf() }], 48_000, 0, CrossfadeMode::Overlap, mode, 0.0);
        // Past the decoder's first few milliseconds (the encoder's own ramp).
        let body = &out[out.len() / 4..];
        let rms = (body.iter().map(|x| x * x).sum::<f32>() / body.len() as f32).sqrt();
        20.0 * rms.log10()
    }

    /// The Opus file in `src/fixtures` (a 440 Hz tone with `R128_TRACK_GAIN=-2560`, `R128_ALBUM_GAIN=-1280` and no
    /// header gain, made with ffmpeg) is levelled by those tags, and an output gain in its header is applied on top.
    #[test]
    fn an_opus_file_is_levelled_by_its_r128_tags_and_its_header_gain() {
        let dir = std::env::temp_dir().join(format!("sg-r128-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let original = dir.join("tone.opus");
        let bytes = include_bytes!("fixtures/tone-r128.opus");
        std::fs::write(&original, bytes).unwrap();

        let off = opus_level_db(&original, ReplayGainMode::Off);
        // Track: -2560/256 + 5 = -5 dB. Album: -1280/256 + 5 = 0 dB.
        assert!((opus_level_db(&original, ReplayGainMode::Track) - off + 5.0).abs() < 0.3, "track gain");
        assert!((opus_level_db(&original, ReplayGainMode::Album) - off).abs() < 0.3, "album gain");

        // The same file with +6 dB (1536) in its header: louder by that, with levelling off, and it still levels from the tags.
        let mut patched = bytes.to_vec();
        let head = 28 + 8; // the first page's header and segment table (28 bytes), then "OpusHead"
        assert_eq!(&patched[28..28 + 8], b"OpusHead");
        patched[head + 8..head + 10].copy_from_slice(&1536i16.to_le_bytes());
        let page_len = 28 + 19;
        patched[22..26].fill(0);
        let crc = ogg_crc(&patched[..page_len]);
        patched[22..26].copy_from_slice(&crc.to_le_bytes());
        let loud = dir.join("loud.opus");
        std::fs::write(&loud, &patched).unwrap();
        assert!((opus_level_db(&loud, ReplayGainMode::Off) - off - 6.0).abs() < 0.3, "header gain with levelling off");
        assert!((opus_level_db(&loud, ReplayGainMode::Track) - off - 1.0).abs() < 0.3, "header gain and track gain together");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file that is still being written (and renamed when complete) plays exactly
    /// like the finished file, even though the decoder gets ahead of the writer.
    #[test]
    fn plays_a_file_while_it_is_being_downloaded() {
        let dir = std::env::temp_dir().join(format!("sg-grow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 48000u32;
        let sig = |k: usize| 0.4 * (k as f32 * 523.0 * std::f32::consts::TAU / rate as f32).sin();
        let whole = dir.join("whole.wav");
        write_wav(&whole, rate, 5 * rate as usize, sig);
        let bytes = std::fs::read(&whole).unwrap();
        let (expected, _) = render(&[Track { id: 0, path: whole }], rate);

        let live = dir.join("live.wav");
        std::fs::write(growing::part_path(&live), b"").unwrap(); // the app creates it before playing
        let (live2, bytes2) = (live.clone(), bytes.clone());
        let writer = thread::spawn(move || {
            std::fs::write(growing::len_path(&live2), bytes2.len().to_string()).unwrap();
            let mut f = std::fs::OpenOptions::new().append(true).open(growing::part_path(&live2)).unwrap();
            for chunk in bytes2.chunks(40_000) {
                thread::sleep(Duration::from_millis(25));
                f.write_all(chunk).unwrap();
            }
            drop(f);
            std::fs::rename(growing::part_path(&live2), &live2).unwrap();
        });
        let (out, _) = render(&[Track { id: 0, path: live }], rate);
        writer.join().unwrap();
        assert_eq!(out.len(), expected.len());
        assert!(out.iter().zip(&expected).all(|(a, b)| a == b), "streamed audio differs from the finished file");

        // A download that fails (the .part file vanishes) ends the read instead of hanging.
        let dead = dir.join("dead.wav");
        std::fs::write(growing::part_path(&dead), &bytes[..1000]).unwrap();
        let src = growing::open_source(&dead).unwrap();
        let part = growing::part_path(&dead);
        let killer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            std::fs::remove_file(part).unwrap();
        });
        let mut src = src;
        let mut sink = Vec::new();
        assert!(std::io::Read::read_to_end(&mut src, &mut sink).is_err());
        killer.join().unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    /// An internet radio station is played from a live feed: no file, no seeking, and the audio is exactly what the same
    /// bytes give as a file. (WAV stands in for a stream's MP3 or AAC here; the engine does not care which.)
    #[test]
    fn plays_a_live_stream_exactly_like_the_file() {
        let dir = std::env::temp_dir().join(format!("sg-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 48000u32;
        let sig = |k: usize| 0.4 * (k as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
        let whole = dir.join("whole.wav");
        write_wav(&whole, rate, 3 * rate as usize, sig);
        let bytes = std::fs::read(&whole).unwrap();
        let (expected, _) = render(&[Track { id: 0, path: whole }], rate);

        let feed = live::open();
        let path = feed.path();
        assert!(live::is_live(&path));
        let writer = thread::spawn(move || {
            for chunk in bytes.chunks(30_000) {
                thread::sleep(Duration::from_millis(20));
                feed.push(chunk);
            }
            feed.finish(); // the station went off the air
            feed
        });
        let (out, _) = render(&[Track { id: 0, path }], rate);
        let _feed = writer.join().unwrap();
        assert_eq!(out.len(), expected.len());
        assert!(out.iter().zip(&expected).all(|(a, b)| a == b), "live audio differs from the finished file");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A feed that is not there (a station that was let go) is a track that cannot be opened, not a hang.
    #[test]
    fn a_live_path_with_no_feed_fails_to_open() {
        let feed = live::open();
        let path = feed.path();
        drop(feed);
        assert!(Active::open(&Track { id: 0, path }, 48000, 2).is_err());
    }

    /// With a crossfade the tracks overlap: B starts one overlap-length before A
    /// ends, A plays untouched until then, B untouched after, and the overlap is an
    /// equal-power mix.
    #[test]
    fn a_smart_join_drops_the_silent_end_and_overlaps() {
        let dir = std::env::temp_dir().join(format!("se-blend-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 8000u32;
        let tracks: Vec<Track> = (1..=2u64)
            .map(|id| {
                let path = dir.join(format!("{id}.wav"));
                write_wav(&path, rate, 4 * rate as usize, |_| 0.2);
                Track { id, path }
            })
            .collect();
        let (out, bounds) = render_offline_all(&tracks, rate, 0, CrossfadeMode::Overlap, ReplayGainMode::Off, 0.0, 0, None, Some((1, smart::Blend { fade_ms: 1000, cut_ms: 500 })));
        // 4 s + 4 s, less the dropped half second and the shared second.
        let seconds = out.len() as f64 / 2.0 / rate as f64;
        assert!((seconds - 6.5).abs() < 0.05, "{seconds}");
        let second = bounds.iter().find(|b| b.0 == 2).unwrap().1 as f64 / rate as f64;
        assert!((second - 2.5).abs() < 0.05, "{second}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn crossfade_overlaps_tracks() {
        let dir = std::env::temp_dir().join(format!("sg-xfade-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 48000u32;
        let secs = 6usize;
        let n = secs * rate as usize;
        let fa = |k: usize| 0.5 * (k as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
        let fb = |k: usize| 0.5 * (k as f32 * 660.0 * std::f32::consts::TAU / rate as f32).sin();
        let (pa, pb) = (dir.join("a.wav"), dir.join("b.wav"));
        write_wav(&pa, rate, n, fa);
        write_wav(&pb, rate, n, fb);
        let tracks = [Track { id: 0, path: pa }, Track { id: 1, path: pb }];
        let (plain, _) = render_offline_xfade(&tracks, rate, 0);
        let (out, bounds) = render_offline_xfade(&tracks, rate, 1000);
        let r = rate as usize;
        assert_eq!(out.len() / 2, 2 * n - r, "the overlap shortens the stream by its length");
        assert_eq!(bounds[1].1 as usize, n - r, "B starts where the overlap begins");
        let close = |x: f32, y: f32| (x - y).abs() < 1e-4;
        // Before the overlap: exactly A. After it: exactly B (taken from the plain render).
        assert!(out[..(n - r) * 2].iter().zip(&plain).all(|(x, y)| close(*x, *y)));
        assert!(out[n * 2..].iter().zip(&plain[(n + r) * 2..]).all(|(x, y)| close(*x, *y)));
        // Inside the overlap: the equal-power mix of A's tail and B's head.
        for j in (0..r).step_by(997) {
            let t = (j as f32 + 0.5) / r as f32;
            let (si, co) = (t * std::f32::consts::FRAC_PI_2).sin_cos();
            let want = plain[(n - r + j) * 2] * co + plain[(n + j) * 2] * si;
            assert!(close(out[(n - r + j) * 2], want), "mix wrong at {j}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Fade out/in mode: no overlap. The first track fades out over its last seconds
    /// and the second fades in over its first seconds.
    #[test]
    fn fade_out_then_in() {
        let dir = std::env::temp_dir().join(format!("sg-fadeoutin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 48000u32;
        let n = 8 * rate as usize;
        let f = |k: usize| 0.5 * (k as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
        let (pa, pb) = (dir.join("a.wav"), dir.join("b.wav"));
        write_wav(&pa, rate, n, f);
        write_wav(&pb, rate, n, f);
        let tracks = [Track { id: 0, path: pa }, Track { id: 1, path: pb }];
        let (plain, _) = render_offline_mode(&tracks, rate, 0, CrossfadeMode::FadeOutIn);
        let (out, bounds) = render_offline_mode(&tracks, rate, 3000, CrossfadeMode::FadeOutIn);
        let ramp = 3 * rate as usize;
        let smooth = fade_gain;
        assert_eq!(out.len(), plain.len(), "no overlap: the length does not change");
        assert_eq!(bounds[1].1 as usize, n);
        let close = |x: f32, y: f32| (x - y).abs() < 1e-4;
        // Untouched until the fade-out starts.
        assert!(out[..(n - ramp) * 2].iter().zip(&plain).all(|(x, y)| close(*x, *y)));
        // Fade-out over the last 3 s, ending in silence.
        for j in (0..ramp).step_by(1013) {
            let pos = n - ramp + j;
            let want = plain[pos * 2] * smooth(((n - pos) as f32 - 0.5) / ramp as f32);
            assert!(close(out[pos * 2], want), "fade-out wrong at {j}");
        }
        assert!(out[(n - 1) * 2].abs() < 1e-3, "must end in silence");
        // Fade-in over the first 3 s of the next track.
        for j in (0..ramp).step_by(1013) {
            let want = plain[(n + j) * 2] * smooth((j as f32 + 0.5) / ramp as f32);
            assert!(close(out[(n + j) * 2], want), "fade-in wrong at {j}");
        }
        // Its own ending fades out too.
        assert!(out[(2 * n - 1) * 2].abs() < 1e-3);
        assert!(out[(n + ramp) * 2..(2 * n - ramp) * 2].iter().zip(&plain[(n + ramp) * 2..]).all(|(x, y)| close(*x, *y)));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn stopping_the_player_ends_a_wait_for_a_stalled_download() {
        let dir = std::env::temp_dir().join(format!("sg-stall-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("s.flac");
        std::fs::write(growing::part_path(&song), b"").unwrap(); // a download that never sends anything
        let stop = Arc::new(AtomicBool::new(false));
        let mut src = growing::open_source_stoppable(&song, vec![stop.clone()]).unwrap();
        let reader = thread::spawn(move || {
            let mut buf = [0u8; 16];
            let started = std::time::Instant::now();
            let r = std::io::Read::read(&mut src, &mut buf);
            (r.map_err(|e| e.kind()), started.elapsed())
        });
        thread::sleep(Duration::from_millis(100));
        stop.store(true, Ordering::Release);
        let (r, waited) = reader.join().unwrap();
        assert_eq!(r, Err(std::io::ErrorKind::Other));
        assert!(waited < Duration::from_secs(5), "it gave up right away, not after the stall timeout");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_track_opened_ahead_is_dropped_when_the_queue_chose_another() {
        let t = |id| Track { id, path: std::path::PathBuf::new() };
        let mut next = None;
        assert!(stash_still_wanted(&mut next, false, 5), "nothing changed: it plays");
        let mut next = Some(t(5));
        assert!(stash_still_wanted(&mut next, true, 5) && next.is_none(), "the same song chosen again: it plays, once");
        let mut next = Some(t(9));
        assert!(!stash_still_wanted(&mut next, true, 5) && next.is_some(), "another song now follows: the new one is opened");
        let mut next = None;
        assert!(!stash_still_wanted(&mut next, true, 5), "nothing should follow any more");
    }

    #[test]
    fn only_a_stream_that_is_gone_is_rebuilt() {
        assert!(stream_is_gone(cpal::ErrorKind::DeviceNotAvailable));
        assert!(stream_is_gone(cpal::ErrorKind::StreamInvalidated));
        assert!(!stream_is_gone(cpal::ErrorKind::DeviceChanged), "a reroute keeps the stream");
        assert!(!stream_is_gone(cpal::ErrorKind::DeviceBusy));
    }

    #[test]
    fn a_lost_device_ends_the_wait_for_a_flush() {
        let sh = Arc::new(Shared::new());
        sh.flush_pending.store(true, Ordering::Release);
        sh.device_lost.store(true, Ordering::Release);
        let started = std::time::Instant::now();
        wait_for_flush(&sh);
        assert!(started.elapsed() < Duration::from_secs(1), "the decoder must not wait for a callback that never comes");
    }

    #[test]
    fn a_track_that_cannot_be_opened_ends_playback() {
        let missing = std::env::temp_dir().join(format!("sg-missing-{}.wav", std::process::id()));
        let _ = std::fs::remove_file(&missing);
        let (prod, _cons) = RingBuffer::<f32>::new(4096);
        let sh = Arc::new(Shared::new());
        *lock(&sh.next) = Some(Track { id: 7, path: missing });
        let sh2 = sh.clone();
        let h = thread::spawn(move || decode_thread(prod, 48000, 2, &sh2));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !sh.decode_done.load(Ordering::Acquire) {
            assert!(std::time::Instant::now() < deadline, "the decoder never said it was done");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(lock(&sh.failed).iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![7], "the controller is told which track could not be opened");
        assert!(lock(&sh.failed)[0].1.contains("open"), "and why");
        sh.stop.store(true, Ordering::Relaxed);
        h.join().unwrap().unwrap();
    }

    #[test]
    fn a_file_that_is_still_arriving_opens_at_once() {
        let dir = std::env::temp_dir().join(format!("sg-arriving-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 48000u32;
        let whole = dir.join("whole.wav");
        write_wav(&whole, rate, 4 * rate as usize, |k| (k as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin());
        let bytes = std::fs::read(&whole).unwrap();
        let live = dir.join("live.wav");
        std::fs::write(growing::len_path(&live), bytes.len().to_string()).unwrap();
        std::fs::write(growing::part_path(&live), &bytes[..bytes.len() * 6 / 10]).unwrap();
        let t0 = std::time::Instant::now();
        let opened = Active::open(&Track { id: 0, path: live }, rate, 2).map(|a| a.duration_ms);
        assert!(t0.elapsed() < Duration::from_secs(5), "opening waited {:?}", t0.elapsed());
        assert_eq!(opened.map_err(|e| e.to_string()), Ok(4000), "the length comes from the file's own header");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Silent MPEG-1 layer III frames (44.1 kHz): `loud` of them at 320 kbit/s, then `quiet` at 32 kbit/s, and no
    /// Xing tag, so a reader can only guess the length from the first ones.
    fn write_untagged_vbr_mp3(path: &Path, loud: usize, quiet: usize) {
        let mut data = Vec::new();
        for (count, header, len) in [(loud, [0xFF, 0xFB, 0xE0, 0x64], 1044), (quiet, [0xFF, 0xFB, 0x10, 0x64], 104)] {
            for _ in 0..count {
                let at = data.len();
                data.extend_from_slice(&header);
                data.resize(at + len, 0);
            }
        }
        std::fs::write(path, data).unwrap();
    }

    /// The reader only guesses the length of such a file (here far too short); a seek must reach the real end all the same.
    #[test]
    fn an_mp3_without_a_length_tag_seeks_near_its_real_end() {
        let dir = std::env::temp_dir().join(format!("sg-vbrseek-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vbr.mp3");
        write_untagged_vbr_mp3(&path, 40, 400);
        let (prod, mut cons) = RingBuffer::<f32>::new(44_100 * 30);
        let sh = Arc::new(Shared::new());
        let start_ms = 440 * 1152 * 1000 / 44_100 - 1_000;
        *lock(&sh.cmd) = Some(Cmd { track: Track { id: 0, path }, start_ms, fresh: true, heard: None });
        sh.cmd_pending.store(true, Ordering::Release);
        let sh2 = sh.clone();
        let h = thread::spawn(move || decode_thread(prod, 44_100, 2, &sh2));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !sh.decode_done.load(Ordering::Acquire) || sh.cmd_pending.load(Ordering::Acquire) {
            sh.flush_pending.store(false, Ordering::Release);
            assert!(std::time::Instant::now() < deadline, "timeout");
            thread::sleep(Duration::from_millis(2));
        }
        sh.stop.store(true, Ordering::Relaxed);
        h.join().unwrap().unwrap();
        let mut samples = 0;
        while cons.pop().is_ok() {
            samples += 1;
        }
        assert!(!sh.seek_refused.load(Ordering::Acquire), "the seek was refused");
        let frames = samples / 2;
        assert!((43_000..=46_000).contains(&frames), "{frames} frames after a seek to one second before the end");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_mp3_that_only_guesses_its_length_plays_to_its_end() {
        let dir = std::env::temp_dir().join(format!("sg-vbr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vbr.mp3");
        write_untagged_vbr_mp3(&path, 40, 400);
        let (out, _) = render(&[Track { id: 0, path }], 44100);
        let frames = out.len() / 2;
        assert!(frames >= 430 * 1152, "only {} of {} frames were heard", frames, 440 * 1152);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_mp3_without_a_length_tag_says_its_real_length() {
        let dir = std::env::temp_dir().join(format!("sg-vbrlen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vbr.mp3");
        write_untagged_vbr_mp3(&path, 40, 400);
        let opened = Active::open(&Track { id: 0, path }, 44100, 2).unwrap();
        let real = 440 * 1152 * 1000 / 44100;
        assert!(opened.duration_ms.abs_diff(real) < 100, "{} instead of {real} ms", opened.duration_ms);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_very_long_mp3_is_not_counted_frame_by_frame() {
        let dir = std::env::temp_dir().join(format!("sg-vbrlong-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vbr.mp3");
        write_untagged_vbr_mp3(&path, 40, 400);
        assert_eq!(mp3_samples(&path), Some(440 * 1152));
        std::fs::File::options().write(true).open(&path).unwrap().set_len(MP3_COUNT_MOST + 1).unwrap();
        assert_eq!(mp3_samples(&path), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_mp3_that_is_still_arriving_is_not_cut_at_its_guessed_length() {
        let dir = std::env::temp_dir().join(format!("sg-vbrpart-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("vbr.mp3");
        write_untagged_vbr_mp3(&path, 40, 400);
        let bytes = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::write(growing::len_path(&path), bytes.len().to_string()).unwrap();
        std::fs::write(growing::part_path(&path), &bytes).unwrap();
        // The download finishes a moment after playing started.
        let (part, done) = (growing::part_path(&path), path.clone());
        let finish = thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            std::fs::rename(part, done).unwrap();
        });
        let (out, _) = render(&[Track { id: 0, path }], 44100);
        finish.join().unwrap();
        assert!(out.len() / 2 >= 430 * 1152, "only {} frames were heard", out.len() / 2);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Starts `short` at `start_ms` with `next` queued; says whether `next` was reached, what was reported cut, and where
    /// `short` was entered (frames of the stream).
    fn start_past_the_cut(short: &Path, next: &Path, start_ms: u64) -> (bool, Vec<u64>) {
        let rate = 48000u32;
        let (prod, mut cons) = RingBuffer::<f32>::new(rate as usize * 4);
        let sh = Arc::new(Shared::new());
        *lock(&sh.cmd) = Some(Cmd { track: Track { id: 7, path: short.to_path_buf() }, start_ms, fresh: true, heard: None });
        sh.cmd_pending.store(true, Ordering::Release);
        *lock(&sh.next) = Some(Track { id: 8, path: next.to_path_buf() });
        let sh2 = sh.clone();
        let h = thread::spawn(move || decode_thread(prod, rate, 2, &sh2));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut reached = false;
        while !reached && std::time::Instant::now() < deadline {
            // What the sound output does: take what is there, and drop it when a new place is asked for.
            while cons.pop().is_ok() {}
            sh.flush_pending.store(false, Ordering::Release);
            reached = lock(&sh.tracks).iter().any(|t| t.track.id == 8);
            thread::sleep(Duration::from_millis(5));
        }
        sh.stop.store(true, Ordering::Relaxed);
        h.join().unwrap().unwrap();
        let cut = lock(&sh.cut).iter().map(|(id, _, _)| *id).collect();
        (reached, cut)
    }

    #[test]
    fn resuming_a_cut_file_past_its_end_says_so_and_goes_on() {
        let dir = std::env::temp_dir().join(format!("sg-cutseek-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 48000u32;
        let sig = |k: usize| (k as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
        let (short, good) = (dir.join("short.wav"), dir.join("good.wav"));
        write_wav(&short, rate, 20 * rate as usize, sig);
        let bytes = std::fs::read(&short).unwrap();
        std::fs::write(&short, &bytes[..bytes.len() * 6 / 10]).unwrap();
        write_wav(&good, rate, rate as usize / 2, sig);
        let (reached, cut) = start_past_the_cut(&short, &good, 15_000);
        assert!(reached, "the next track plays");
        assert_eq!(cut, vec![7], "and the cut one is told about");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_file_cut_short_is_reported_and_the_next_track_plays() {
        let dir = std::env::temp_dir().join(format!("sg-cut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 48000u32;
        let sig = |k: usize| (k as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
        let (short, good) = (dir.join("short.wav"), dir.join("good.wav"));
        write_wav(&short, rate, 20 * rate as usize, sig);
        let bytes = std::fs::read(&short).unwrap();
        std::fs::write(&short, &bytes[..bytes.len() * 6 / 10]).unwrap();
        write_wav(&good, rate, rate as usize / 2, sig);

        let (prod, mut cons) = RingBuffer::<f32>::new(rate as usize * 4);
        let sh = Arc::new(Shared::new());
        *lock(&sh.next) = Some(Track { id: 7, path: short.clone() });
        let sh2 = sh.clone();
        let h = thread::spawn(move || decode_thread(prod, rate, 2, &sh2));
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let mut queued = false;
        let mut started_good = false;
        while !started_good && std::time::Instant::now() < deadline {
            while cons.pop().is_ok() {}
            if !queued && lock(&sh.tracks).iter().any(|t| t.track.id == 7) {
                queued = true;
                *lock(&sh.next) = Some(Track { id: 8, path: good.clone() });
            }
            started_good = lock(&sh.tracks).iter().any(|t| t.track.id == 8);
            thread::sleep(Duration::from_millis(5));
        }
        sh.stop.store(true, Ordering::Relaxed);
        h.join().unwrap().unwrap();
        assert!(started_good, "the next track plays");
        let cut: Vec<(u64, PathBuf)> = lock(&sh.cut).iter().map(|(id, path, _)| (*id, path.clone())).collect();
        assert_eq!(cut, vec![(7, short)], "and the cut one is told about");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_download_that_dies_lets_the_next_track_play() {
        let dir = std::env::temp_dir().join(format!("sg-dead-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 48000u32;
        let sig = |k: usize| (k as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin();
        let whole = dir.join("whole.wav");
        write_wav(&whole, rate, 2 * rate as usize, sig);
        let bytes = std::fs::read(&whole).unwrap();
        let (dying, good) = (dir.join("dying.wav"), dir.join("good.wav"));
        std::fs::write(growing::len_path(&dying), bytes.len().to_string()).unwrap();
        std::fs::write(growing::part_path(&dying), &bytes[..bytes.len() * 6 / 10]).unwrap();
        write_wav(&good, rate, rate as usize / 2, sig);

        let (prod, mut cons) = RingBuffer::<f32>::new(rate as usize * 4);
        let sh = Arc::new(Shared::new());
        *lock(&sh.next) = Some(Track { id: 0, path: dying.clone() });
        let sh2 = sh.clone();
        let h = thread::spawn(move || decode_thread(prod, rate, 2, &sh2));
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let (mut got, mut killed, mut started_good) = (0usize, false, false);
        while !started_good && std::time::Instant::now() < deadline {
            while cons.pop().is_ok() {
                got += 1;
            }
            if !killed && got > 20_000 {
                killed = true;
                *lock(&sh.next) = Some(Track { id: 1, path: good.clone() });
                std::fs::remove_file(growing::part_path(&dying)).unwrap();
            }
            started_good = lock(&sh.tracks).iter().any(|t| t.track.id == 1);
            thread::sleep(Duration::from_millis(5));
        }
        assert!(killed && started_good, "the track after a failed download must play");
        assert!(!h.is_finished(), "the decoder must survive a file that fails");
        sh.stop.store(true, Ordering::Relaxed);
        h.join().unwrap().unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A same-rate split must render identically to the unbroken file:
    /// the resampler is carried across the join, so there is no edge.
    #[test]
    fn same_rate_join_is_bit_exact() {
        let dir = std::env::temp_dir().join(format!("sg-carry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rate = 44100u32;
        let sig = |k: usize| {
            let t = k as f32 / rate as f32;
            0.6 * (t * 440.0 * std::f32::consts::TAU).sin() + 0.3 * (t * 1234.5 * std::f32::consts::TAU).sin()
        };
        // Longer than the 2 s ring, like real tracks, so the decoder has to
        // wait and the next track is queued before the first one ends.
        let total = 8 * rate as usize;
        let cut = 4 * rate as usize + 777; // deliberately not chunk-aligned
        let whole = dir.join("whole.wav");
        let (a, b) = (dir.join("a.wav"), dir.join("b.wav"));
        write_wav(&whole, rate, total, sig);
        write_wav(&a, rate, cut, sig);
        write_wav(&b, rate, total - cut, |k| sig(k + cut));
        let mk = |id, path: PathBuf| Track { id, path };
        let (w, _) = render(&[mk(0, whole)], 48000);
        let (split, bounds) = render(&[mk(0, a), mk(1, b)], 48000);
        assert_eq!(w.len(), split.len());
        let max = w.iter().zip(&split).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
        assert!(max < 1e-6, "join differs from the unbroken render by {max}");
        let expected_boundary = (cut as f64 * 48000.0 / rate as f64).round() as u64;
        assert_eq!(bounds[1].1, expected_boundary);
        std::fs::remove_dir_all(&dir).ok();
    }

    fn two_tones(dir: &Path) -> Vec<Track> {
        std::fs::create_dir_all(dir).unwrap();
        (1..=2u64)
            .map(|id| {
                let path = dir.join(format!("{id}.wav"));
                write_wav(&path, 48_000, 48_000, |i| 0.5 * ((i as f32) * 0.05).sin());
                Track { id, path }
            })
            .collect()
    }

    fn silent(out: &[f32], from: usize, to: usize) -> bool {
        out[from * 2..to * 2].iter().all(|s| s.abs() < 1e-6)
    }

    #[test]
    fn a_wait_is_silence_between_two_tracks_and_the_second_starts_after_it() {
        let dir = std::env::temp_dir().join("vizamba-gap-basic");
        let (out, boundaries) = render_offline_gap(&two_tones(&dir), 48_000, 500, 0, CrossfadeMode::Overlap, None);
        assert_eq!(out.len() / 2, 96_000 + 24_000);
        assert_eq!(boundaries, vec![(1, 0), (2, 72_000)]);
        assert!(silent(&out, 48_000, 72_000));
        assert!(!silent(&out, 72_000, 73_000) && !silent(&out, 47_000, 48_000));
    }

    #[test]
    fn a_wait_turns_overlap_off_and_nothing_waits_after_the_last_track() {
        let dir = std::env::temp_dir().join("vizamba-gap-overlap");
        let tracks = two_tones(&dir);
        let (out, boundaries) = render_offline_gap(&tracks, 48_000, 250, 400, CrossfadeMode::Overlap, None);
        assert_eq!(out.len() / 2, 96_000 + 12_000);
        assert_eq!(boundaries[1], (2, 60_000));
        let (alone, _) = render_offline_gap(&tracks[..1], 48_000, 5_000, 0, CrossfadeMode::Overlap, None);
        assert_eq!(alone.len() / 2, 48_000);
    }

    #[test]
    fn fading_out_and_in_still_happens_around_a_wait() {
        let dir = std::env::temp_dir().join("vizamba-gap-fade");
        let (out, boundaries) = render_offline_gap(&two_tones(&dir), 48_000, 500, 200, CrossfadeMode::FadeOutIn, None);
        assert_eq!(out.len() / 2, 96_000 + 24_000);
        assert_eq!(boundaries[1], (2, 72_000));
        let loud = |from: usize| out[from * 2..(from + 480) * 2].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(loud(47_500) < 0.05 && loud(72_000) < 0.05 && loud(24_000) > 0.25 && loud(96_000) > 0.25);
    }

    #[test]
    fn a_skipped_wait_drops_only_its_silence() {
        let dir = std::env::temp_dir().join("vizamba-gap-skip");
        // Skip a quarter of a second into a ten second wait.
        let (out, boundaries) = render_offline_gap(&two_tones(&dir), 48_000, 10_000, 0, CrossfadeMode::Overlap, Some(60_000));
        let start = boundaries[1].1 as usize;
        assert!(start < 200_000, "the second track started at {start}");
        // Both tracks are whole: only silence went.
        let heard = out.iter().step_by(2).filter(|s| s.abs() > 1e-6).count();
        assert!(heard > 95_000, "{heard}");
    }

    /// A seek while the decoder is already ahead (on the next copy of a repeating song, or on the next song) stays in the
    /// song that is heard: the place is counted from its start, and what follows is queued again.
    #[test]
    fn a_seek_while_the_decoder_is_ahead_stays_in_the_heard_track() {
        for next_id in [1u64, 2] {
            let dir = std::env::temp_dir().join(format!("sg-ahead-{next_id}-{}", std::process::id()));
            let tracks = two_tones(&dir);
            let next = tracks[next_id as usize - 1].clone();
            let (prod, mut cons) = RingBuffer::<f32>::new(48_000 * 8);
            let sh = Arc::new(Shared::new());
            *lock(&sh.next) = Some(tracks[0].clone());
            let sh2 = sh.clone();
            let h = thread::spawn(move || decode_thread(prod, 48_000, 2, &sh2));
            let wait = |done: &mut dyn FnMut() -> bool| {
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while !done() {
                    assert!(std::time::Instant::now() < deadline, "timeout");
                    thread::sleep(Duration::from_millis(2));
                }
            };
            wait(&mut || !lock(&sh.tracks).is_empty());
            let first = lock(&sh.tracks).pop_front().unwrap().start_abs;
            *lock(&sh.next) = Some(next.clone());
            // Nothing is played, so the whole of the first track and part of the next one are decoded ahead.
            wait(&mut || !lock(&sh.tracks).is_empty());
            *lock(&sh.cmd) = Some(Cmd { track: tracks[0].clone(), start_ms: 500, fresh: false, heard: Some(first) });
            sh.cmd_pending.store(true, Ordering::Release);
            wait(&mut || sh.flush_pending.load(Ordering::Acquire));
            let to = sh.flush_to_abs.load(Ordering::Relaxed);
            while cons.pop().is_ok() {}
            sh.flush_pending.store(false, Ordering::Release);
            assert_eq!(to - first, 24_000, "next {next_id}: half a second into the heard track");
            // The next one follows again, and the seek itself started no track.
            wait(&mut || {
                while cons.pop().is_ok() {}
                !lock(&sh.tracks).is_empty()
            });
            let followed: Vec<(u64, u64)> = lock(&sh.tracks).iter().map(|t| (t.track.id, t.start_abs)).collect();
            sh.stop.store(true, Ordering::Relaxed);
            h.join().unwrap().unwrap();
            assert_eq!(followed, vec![(next_id, first + 48_000)]);
            std::fs::remove_dir_all(&dir).ok();
        }
    }

    #[test]
    fn what_follows_chosen_during_a_wait_survives_a_seek_back() {
        let dir = std::env::temp_dir().join("vizamba-gap-seek");
        let mut tracks = two_tones(&dir);
        let third = dir.join("3.wav");
        write_wav(&third, 48_000, 48_000, |i| 0.5 * ((i as f32) * 0.07).sin());
        tracks.push(Track { id: 3, path: third });
        let (prod, mut cons) = RingBuffer::<f32>::new(48_000 * 8);
        let sh = Arc::new(Shared::new());
        sh.gap_ms.store(30_000, Ordering::Relaxed);
        *lock(&sh.next) = Some(tracks[0].clone());
        let sh2 = sh.clone();
        let h = thread::spawn(move || decode_thread(prod, 48_000, 2, &sh2));
        // Plays like a device would (counting frames) until `done`, answering flushes.
        let mut play_until = |done: &dyn Fn(&Shared) -> bool| {
            let deadline = std::time::Instant::now() + Duration::from_secs(20);
            while !done(&sh) {
                if sh.flush_pending.load(Ordering::Acquire) {
                    while cons.pop().is_ok() {}
                    sh.played_abs.store(sh.flush_to_abs.load(Ordering::Relaxed), Ordering::Relaxed);
                    sh.flush_pending.store(false, Ordering::Release);
                }
                if sh.gap_skip.load(Ordering::Acquire) {
                    drop_wait(&mut cons, &sh, 2);
                }
                let mut popped = 0u64;
                for _ in 0..960 {
                    if cons.pop().is_err() {
                        break;
                    }
                    popped += 1;
                }
                sh.played_abs.fetch_add(popped / 2, Ordering::Relaxed);
                assert!(std::time::Instant::now() < deadline, "timeout");
                thread::sleep(Duration::from_micros(300));
            }
        };
        // The first track starts; the second is queued; play into the wait after the first.
        play_until(&|sh| !lock(&sh.tracks).is_empty());
        *lock(&sh.next) = Some(tracks[1].clone());
        play_until(&|sh| sh.gap_end.load(Ordering::Acquire) > 0 && sh.played_abs.load(Ordering::Relaxed) > sh.gap_start.load(Ordering::Acquire) + 4_800);
        // The queue changes: the third follows now. Then a seek back to the start of the first.
        {
            let mut next = lock(&sh.next);
            *next = Some(tracks[2].clone());
            sh.next_set.store(true, Ordering::Release);
        }
        *lock(&sh.cmd) = Some(Cmd { track: tracks[0].clone(), start_ms: 0, fresh: false, heard: Some(0) });
        sh.cmd_pending.store(true, Ordering::Release);
        sh.gap_ms.store(100, Ordering::Relaxed);
        play_until(&|sh| lock(&sh.tracks).iter().any(|t| t.track.id != 1));
        let followed = lock(&sh.tracks).iter().find(|t| t.track.id != 1).map(|t| t.track.id);
        sh.stop.store(true, Ordering::Relaxed);
        h.join().unwrap().unwrap();
        assert_eq!(followed, Some(3));
    }
}

pub mod outputs;
pub use outputs::{moved, moved_with_pick, outputs, Found, Kind, Moved, Seen};
