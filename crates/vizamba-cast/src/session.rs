//! One casting session: a task that talks to one player and a handle the app reads and commands without waiting.
//!
//! The app asks [`Session::status`] every tick (no network), sends commands (they return at once), and learns that a
//! song ended from [`Session::take_ended`], which says so exactly once for each song that was loaded.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use crate::castv2::CastDriver;
use crate::upnp::UpnpDriver;
use crate::{Media, Renderer, Result, Target};

/// How often a player is looked at.
const POLL: Duration = Duration::from_secs(1);
/// After Play or Pause the player's own word is not taken for this long (it may not have caught up).
const HOLD: Duration = Duration::from_millis(1500);
/// A player that fails this many looks in a row is taken for gone.
const LOST_AFTER: u32 = 5;
/// So is one that has not answered for this long, whatever a failed look costs: Windows takes about two seconds to say
/// that a connection was refused, and a speaker that says nothing at all is only given up on after several.
const LOST_WAIT: Duration = Duration::from_secs(5);

/// Whether a player that has failed `failures` looks in a row, the first of them begun `silent` ago, is gone. One failed
/// look, however slow, is never enough.
fn gone(failures: u32, silent: Duration) -> bool {
    failures >= LOST_AFTER || (failures >= 2 && silent >= LOST_WAIT)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Connected, nothing loaded.
    Ready,
    /// A song was sent and has not started yet.
    Loading,
    Playing,
    Paused,
    /// The song ended or was stopped.
    Stopped,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub state: State,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    /// 0 to 1, as the player reports it (none until it has).
    pub volume: Option<f32>,
    pub muted: bool,
    /// The last thing that went wrong with a command, in words.
    pub error: Option<String>,
    /// The player stopped answering.
    pub lost: bool,
}

impl Default for Status {
    fn default() -> Self {
        Self { state: State::Ready, position_ms: 0, duration_ms: None, volume: None, muted: false, error: None, lost: false }
    }
}

/// What a driver saw when it looked at its player.
#[derive(Clone, Debug, Default)]
pub struct Observed {
    /// States seen since the last look, before the latest (a short song can play and end between two looks).
    pub earlier: Vec<Raw>,
    pub state: Option<Raw>,
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    /// The player could not be reached.
    pub failed: bool,
    /// The player says something went wrong with the media.
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raw {
    Loading,
    Playing,
    Paused,
    Stopped,
}

/// Knows when a song has ended: it was seen playing and then the player stopped by itself, counted once. A stop the
/// program asked for, and what a player says while it still loads the next song, never count.
#[derive(Debug, Default)]
pub struct Tracker {
    seen_playing: bool,
    active: bool,
}

impl Tracker {
    /// A song was loaded.
    pub fn begin(&mut self) {
        (self.seen_playing, self.active) = (false, true);
    }

    /// The program stopped it, or there is nothing loaded: no end will be reported.
    pub fn cancel(&mut self) {
        self.active = false;
    }

    /// Returns true once, when the loaded song has ended.
    pub fn observe(&mut self, raw: Raw) -> bool {
        if !self.active {
            return false;
        }
        match raw {
            Raw::Playing => self.seen_playing = true,
            Raw::Stopped if self.seen_playing => {
                self.active = false;
                return true;
            }
            _ => {}
        }
        false
    }
}

struct Shared {
    status: Status,
    /// When `status.position_ms` was true.
    at: Instant,
    ended: bool,
}

enum Cmd {
    Load { media: Box<Media>, start_ms: u64, autoplay: bool },
    Play,
    Pause,
    Seek(u64),
    Stop,
    Volume(f32),
    Mute(bool),
    Close,
}

enum Driver {
    Upnp(UpnpDriver),
    Cast(CastDriver),
}

impl Driver {
    async fn load(&mut self, media: &Media, start_ms: u64, autoplay: bool) -> Result<()> {
        match self {
            Driver::Upnp(d) => d.load(media, start_ms, autoplay).await,
            Driver::Cast(d) => d.load(media, start_ms, autoplay).await,
        }
    }
    async fn play(&mut self) -> Result<()> {
        match self {
            Driver::Upnp(d) => d.play().await,
            Driver::Cast(d) => d.play().await,
        }
    }
    async fn pause(&mut self) -> Result<()> {
        match self {
            Driver::Upnp(d) => d.pause().await,
            Driver::Cast(d) => d.pause().await,
        }
    }
    async fn seek(&mut self, ms: u64) -> Result<()> {
        match self {
            Driver::Upnp(d) => d.seek(ms).await,
            Driver::Cast(d) => d.seek(ms).await,
        }
    }
    async fn stop(&mut self) -> Result<()> {
        match self {
            Driver::Upnp(d) => d.stop().await,
            Driver::Cast(d) => d.stop().await,
        }
    }
    async fn set_volume(&mut self, level: f32) -> Result<()> {
        match self {
            Driver::Upnp(d) => d.set_volume(level).await,
            Driver::Cast(d) => d.set_volume(level).await,
        }
    }
    async fn set_muted(&mut self, muted: bool) -> Result<()> {
        match self {
            Driver::Upnp(d) => d.set_muted(muted).await,
            Driver::Cast(d) => d.set_muted(muted).await,
        }
    }
    /// Looks at the player (waits at most about a second).
    async fn look(&mut self) -> Observed {
        match self {
            Driver::Upnp(d) => d.look().await,
            Driver::Cast(d) => d.look().await,
        }
    }
    async fn close(&mut self) {
        match self {
            Driver::Upnp(d) => d.close().await,
            Driver::Cast(d) => d.close().await,
        }
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

/// The handle. Dropping it ends the session (the player is told to stop).
pub struct Session {
    shared: Arc<Mutex<Shared>>,
    tx: mpsc::UnboundedSender<Cmd>,
}

impl Session {
    /// Connects to `renderer` (for Cast this launches the default media receiver on it). Must run inside the tokio runtime.
    pub async fn connect(renderer: &Renderer) -> Result<Session> {
        let driver = match &renderer.target {
            Target::Upnp { transport, rendering } => Driver::Upnp(UpnpDriver::new(transport, rendering.as_deref())?),
            Target::Cast { addr } => Driver::Cast(CastDriver::connect(*addr).await?),
        };
        Ok(Self::start(driver))
    }

    fn start(driver: Driver) -> Session {
        let shared = Arc::new(Mutex::new(Shared { status: Status::default(), at: Instant::now(), ended: false }));
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(run(driver, rx, shared.clone()));
        Session { shared, tx }
    }

    /// Sends a song. `start_ms` is where it begins; without `autoplay` it waits for Play.
    pub fn load(&self, media: Media, start_ms: u64, autoplay: bool) {
        // A song that ended before this one was loaded is not this one's end.
        self.lock().ended = false;
        let _ = self.tx.send(Cmd::Load { media: Box::new(media), start_ms, autoplay });
    }
    pub fn play(&self) {
        let _ = self.tx.send(Cmd::Play);
    }
    pub fn pause(&self) {
        let _ = self.tx.send(Cmd::Pause);
    }
    pub fn seek(&self, ms: u64) {
        let _ = self.tx.send(Cmd::Seek(ms));
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
    /// 0 to 1.
    pub fn set_volume(&self, level: f32) {
        let _ = self.tx.send(Cmd::Volume(level.clamp(0.0, 1.0)));
    }
    pub fn set_muted(&self, muted: bool) {
        let _ = self.tx.send(Cmd::Mute(muted));
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What the player is doing now (the position moves on between looks while it plays). No network.
    pub fn status(&self) -> Status {
        let s = self.lock();
        let mut status = s.status.clone();
        if status.state == State::Playing {
            let moved = s.at.elapsed().as_millis() as u64;
            status.position_ms = status.position_ms.saturating_add(moved);
            if let Some(d) = status.duration_ms {
                status.position_ms = status.position_ms.min(d);
            }
        }
        status
    }

    /// True once when the song that was loaded has played to its end.
    pub fn take_ended(&self) -> bool {
        std::mem::take(&mut self.lock().ended)
    }

    /// Takes the last error (it is shown once).
    pub fn take_error(&self) -> Option<String> {
        self.lock().status.error.take()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // The task stops the player and lets go of it; the handle does not wait.
        let _ = self.tx.send(Cmd::Close);
    }
}

fn update(shared: &Mutex<Shared>, f: impl FnOnce(&mut Shared)) {
    let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut s);
}

async fn run(mut driver: Driver, mut rx: mpsc::UnboundedReceiver<Cmd>, shared: Arc<Mutex<Shared>>) {
    let mut tracker = Tracker::default();
    let mut hold_until = Instant::now();
    // Just after a song was loaded the player may still speak of the one before: its word does not count as an end.
    let mut quiet_until = Instant::now();
    let mut failures = 0u32;
    // When the first of the looks now failing was begun.
    let mut silent_since = Instant::now();
    let mut next_look = Instant::now() + POLL;
    loop {
        let wait = next_look.saturating_duration_since(Instant::now());
        tokio::select! {
            biased;
            cmd = rx.recv() => {
                let Some(cmd) = cmd else { break };
                if matches!(cmd, Cmd::Close) {
                    break;
                }
                let result = match cmd {
                    Cmd::Load { media, start_ms, autoplay } => {
                        tracker.begin();
                        quiet_until = Instant::now() + HOLD * 2;
                        update(&shared, |s| {
                            s.status = Status { state: State::Loading, position_ms: start_ms, duration_ms: media.duration_ms, volume: s.status.volume, muted: s.status.muted, error: None, lost: false };
                            s.at = Instant::now();
                            s.ended = false;
                        });
                        hold_until = Instant::now() + HOLD;
                        let r = driver.load(&media, start_ms, autoplay).await;
                        if r.is_ok() && !autoplay {
                            update(&shared, |s| s.status.state = State::Paused);
                        }
                        r
                    }
                    Cmd::Play => {
                        hold_until = Instant::now() + HOLD;
                        update(&shared, |s| (s.status.state, s.at) = (State::Playing, Instant::now()));
                        driver.play().await
                    }
                    Cmd::Pause => {
                        hold_until = Instant::now() + HOLD;
                        update(&shared, |s| {
                            if s.status.state == State::Playing {
                                s.status.position_ms = s.status.position_ms.saturating_add(s.at.elapsed().as_millis() as u64);
                            }
                            s.status.state = State::Paused;
                            s.at = Instant::now();
                        });
                        driver.pause().await
                    }
                    Cmd::Seek(ms) => {
                        update(&shared, |s| (s.status.position_ms, s.at) = (ms, Instant::now()));
                        hold_until = Instant::now() + HOLD;
                        driver.seek(ms).await
                    }
                    Cmd::Stop => {
                        tracker.cancel();
                        update(&shared, |s| (s.status.state, s.at) = (State::Stopped, Instant::now()));
                        driver.stop().await
                    }
                    Cmd::Volume(v) => {
                        update(&shared, |s| s.status.volume = Some(v));
                        driver.set_volume(v).await
                    }
                    Cmd::Mute(m) => {
                        update(&shared, |s| s.status.muted = m);
                        driver.set_muted(m).await
                    }
                    Cmd::Close => unreachable!("handled above"),
                };
                if let Err(e) = result {
                    log::warn!("a speaker did not take a command: {e}");
                    update(&shared, |s| s.status.error = Some(e.0));
                }
            }
            _ = tokio::time::sleep(wait) => {
                let asked = Instant::now();
                let seen = driver.look().await;
                next_look = Instant::now() + POLL;
                if seen.failed {
                    failures += 1;
                    if failures == 1 {
                        silent_since = asked;
                    }
                    if gone(failures, silent_since.elapsed()) {
                        update(&shared, |s| s.status.lost = true);
                    }
                    continue;
                }
                failures = 0;
                let counts = Instant::now() >= quiet_until;
                let mut ended = false;
                if counts {
                    for raw in seen.earlier.iter().chain(seen.state.iter()) {
                        ended |= tracker.observe(*raw);
                    }
                }
                let held = Instant::now() < hold_until;
                update(&shared, |s| {
                    s.status.lost = false;
                    if let Some(v) = seen.volume {
                        s.status.volume = Some(v);
                    }
                    if let Some(m) = seen.muted {
                        s.status.muted = m;
                    }
                    if let Some(e) = seen.error {
                        s.status.error = Some(e);
                    }
                    if ended {
                        s.status.state = State::Stopped;
                        s.ended = true;
                        s.at = Instant::now();
                        return;
                    }
                    if held || s.status.state == State::Stopped {
                        return;
                    }
                    if let Some(d) = seen.duration_ms.filter(|d| *d > 0) {
                        s.status.duration_ms = Some(d);
                    }
                    if let Some(p) = seen.position_ms {
                        s.status.position_ms = p;
                        s.at = Instant::now();
                    }
                    match seen.state {
                        Some(Raw::Playing) => s.status.state = State::Playing,
                        Some(Raw::Paused) => s.status.state = State::Paused,
                        Some(Raw::Loading) => s.status.state = State::Loading,
                        Some(Raw::Stopped) | None => {}
                    }
                });
            }
        }
    }
    driver.stop().await.ok();
    driver.close().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_is_gone_after_five_seconds_of_silence_or_five_failed_looks() {
        let s = Duration::from_secs;
        assert!(!gone(1, s(20)), "one slow look is not enough");
        assert!(!gone(4, s(4)));
        assert!(gone(2, s(5)), "slow failures count by the time they take");
        assert!(gone(5, s(4)), "quick failures count by their number");
    }

    #[test]
    fn a_song_ends_once_after_it_was_seen_playing() {
        let mut t = Tracker::default();
        t.begin();
        assert!(!t.observe(Raw::Stopped), "stopped before it ever played is the load not having started");
        assert!(!t.observe(Raw::Loading));
        assert!(!t.observe(Raw::Playing));
        assert!(!t.observe(Raw::Paused), "a pause is not an end");
        assert!(!t.observe(Raw::Playing));
        assert!(t.observe(Raw::Stopped));
        assert!(!t.observe(Raw::Stopped), "once");
    }

    #[test]
    fn a_stop_asked_for_is_not_an_end_and_a_new_load_starts_again() {
        let mut t = Tracker::default();
        t.begin();
        t.observe(Raw::Playing);
        t.cancel();
        assert!(!t.observe(Raw::Stopped));
        // The next song: the old song's stopped state seen first must not end it.
        t.begin();
        assert!(!t.observe(Raw::Stopped));
        t.observe(Raw::Playing);
        assert!(t.observe(Raw::Stopped));
    }
}
