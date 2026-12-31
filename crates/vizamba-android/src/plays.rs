//! Plays counted on the phone, told to the server. Each one is written down before it is sent and removed once the server
//! has it, so a play counted while the server cannot be reached goes later.

use vizamba_core::scrobble::{Action, Scrobbler};
use vizamba_core::subsonic::{Client, Error};
use vizamba_storage::Storage;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

/// How long unsent plays wait for another try, as on the computer.
const RETRY: Duration = Duration::from_secs(60);

/// Two rounds at once would send a play twice. One for the whole program: sessions are replaced and share the database.
static SENDING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Sends what waits, at once and then whenever `wake` says there is more, until the session is retired.
pub(crate) async fn sender(client: Arc<Client>, storage: Storage, wake: Arc<Notify>) {
    loop {
        if send(&client, &storage).await {
            let _ = tokio::time::timeout(RETRY, wake.notified()).await;
        } else {
            wake.notified().await;
        }
    }
}

/// Sends the plays that wait, oldest first. True: some are still waiting.
async fn send(client: &Client, storage: &Storage) -> bool {
    let _one = SENDING.lock().await;
    let mut left = false;
    for play in storage.state().pending_scrobbles().unwrap_or_default() {
        match client.scrobble(&play.song_id, Some(play.started_ms as i64), true).await {
            // Error 70: the server no longer has the song, so it will never take this play.
            Ok(()) | Err(Error::Api { code: 70, .. }) => {
                if let Err(e) = storage.state().remove_scrobble(&play) {
                    log::warn!("a sent play could not be taken off the list: {e}");
                    left = true;
                }
            }
            // The server answered: this play waits, the ones after it may still be taken.
            Err(e @ Error::Api { .. }) => {
                log::warn!("the server did not take a play: {e}");
                left = true;
            }
            Err(e) => {
                log::warn!("plays wait for the server: {e}");
                return true;
            }
        }
    }
    left
}

/// The most one look at the player can add: a longer gap means nobody was looking.
const LOOK_AT_MOST: Duration = Duration::from_secs(2);

/// How long the song that plays has been listened to, counted by the computer's rules.
/// What the player says at one moment.
pub(crate) struct Look {
    pub playing: bool,
    pub position: Duration,
    pub duration: Duration,
    pub at: Instant,
    /// The same moment, in milliseconds since the Unix epoch.
    pub at_ms: i64,
}

#[derive(Default)]
pub(crate) struct Listening {
    scrobbler: Scrobbler,
    play: u64,
    /// When the last look was, and where the song was then.
    last: Option<(Instant, Duration)>,
}

impl Listening {
    /// One look at the player. `play` stays the same for as long as it is one play, also on a new output. Gives when the
    /// play began (`at_ms` of its first look), once, at the moment it counts.
    pub(crate) fn tick(&mut self, song: &str, play: u64, look: Look) -> Option<i64> {
        if play != self.play {
            self.play = play;
            self.last = None;
            self.scrobbler.started(Some(song), look.at_ms);
        }
        // The time since the last look was heard if the song moved on in it: not in a wait or a stall, and a jump is worth
        // no more than the time it took.
        let heard = self.last.filter(|(_, from)| look.position > *from).map_or(Duration::ZERO, |(at, _)| look.at.duration_since(at).min(LOOK_AT_MOST));
        self.last = Some((look.at, look.position));
        self.scrobbler.tick(heard.as_secs_f64(), look.playing, look.duration.as_secs_f64()).into_iter().find_map(|a| match a {
            Action::Submit(_, began) => Some(began),
            Action::NowPlaying(_) => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Listening, Look};
    use crate::session::Session;
    use std::io::{Read, Write};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const DOWN: u8 = 0;
    const OK: u8 = 1;
    const GONE: u8 = 2;

    /// A server that notes every request and answers as `mode` says.
    fn server(mode: u8) -> (String, Arc<AtomicU8>, Arc<Mutex<Vec<String>>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (mode, seen) = (Arc::new(AtomicU8::new(mode)), Arc::new(Mutex::new(Vec::new())));
        let (answer, log) = (mode.clone(), seen.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (mut request, mut chunk) = (Vec::new(), [0u8; 4096]);
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let Ok(n @ 1..) = stream.read(&mut chunk) else { break };
                    request.extend_from_slice(&chunk[..n]);
                }
                log.lock().unwrap().push(String::from_utf8_lossy(&request).lines().next().unwrap_or_default().to_string());
                let (status, body) = match answer.load(Ordering::SeqCst) {
                    OK => ("200 OK", r#"{"subsonic-response":{"status":"ok"}}"#),
                    GONE => ("200 OK", r#"{"subsonic-response":{"status":"failed","error":{"code":70,"message":"not found"}}}"#),
                    _ => ("503 Service Unavailable", ""),
                };
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (url, mode, seen)
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vizamba-plays-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn connect(url: &str, dir: &std::path::Path, previous: Option<&Session>) -> Session {
        Session::connect(url, "alice", "pw", dir, previous, false, false).unwrap()
    }

    fn waiting(s: &Session) -> Vec<String> {
        s.storage().state().pending_scrobbles().unwrap().into_iter().map(|p| p.song_id).collect()
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(10), "{what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The plays the server was told about (the library's own questions are left out).
    fn scrobbles(seen: &Mutex<Vec<String>>) -> Vec<String> {
        seen.lock().unwrap().iter().filter(|r| r.contains("/rest/scrobble")).cloned().collect()
    }

    #[test]
    fn a_counted_play_reaches_the_server() {
        let (url, _, seen) = server(OK);
        let s = connect(&url, &folder("sent"), None);
        s.count_play("s1", 1000);
        until("the play was not sent", || !scrobbles(&seen).is_empty() && waiting(&s).is_empty());
        let sent = scrobbles(&seen);
        assert_eq!(sent.len(), 1, "{sent:?}");
        for part in ["id=s1", "time=1000", "submission=true"] {
            assert!(sent[0].contains(part), "{part} missing in {}", sent[0]);
        }
    }

    #[test]
    fn a_play_the_server_could_not_take_is_kept_and_sent_later() {
        let (url, mode, seen) = server(DOWN);
        let dir = folder("later");
        let first = connect(&url, &dir, None);
        first.count_play("s1", 1000);
        until("nothing was tried", || !scrobbles(&seen).is_empty());
        assert_eq!(waiting(&first), ["s1"]);

        // A later start of the app, with the server back: no new play is needed.
        mode.store(OK, Ordering::SeqCst);
        first.retire();
        let second = connect(&url, &dir, Some(&first));
        until("the kept play was not sent", || waiting(&second).is_empty());

        // And a new play takes the ones that wait with it.
        mode.store(DOWN, Ordering::SeqCst);
        second.count_play("s2", 2000);
        until("nothing was tried", || scrobbles(&seen).iter().any(|r| r.contains("id=s2")));
        mode.store(OK, Ordering::SeqCst);
        second.count_play("s3", 3000);
        until("the plays were not sent", || waiting(&second).is_empty());
        assert!(scrobbles(&seen).iter().any(|r| r.contains("id=s3")));
    }

    #[test]
    fn a_file_of_the_phone_is_never_sent() {
        let (url, _, seen) = server(OK);
        let s = connect(&url, &folder("localplay"), None);
        s.count_play(&vizamba_storage::local_song_id("content://a"), 1000);
        assert!(waiting(&s).is_empty());
        // A server's play after it shows the sender has had its turn.
        s.count_play("s1", 2000);
        until("the play was not sent", || !scrobbles(&seen).is_empty() && waiting(&s).is_empty());
        assert!(seen.lock().unwrap().iter().all(|r| !r.contains("local")), "{:?}", seen.lock().unwrap());
    }

    #[test]
    fn a_song_the_server_no_longer_has_is_given_up() {
        let (url, _, seen) = server(GONE);
        let s = connect(&url, &folder("gone"), None);
        s.count_play("s1", 1000);
        until("the play is still waiting", || !scrobbles(&seen).is_empty() && waiting(&s).is_empty());
    }

    #[test]
    fn plays_for_a_server_that_was_left_go_to_nobody() {
        let (url, _, _) = server(DOWN);
        let (other, _, seen) = server(OK);
        let dir = folder("left");
        let first = connect(&url, &dir, None);
        first.count_play("s1", 1000);
        first.retire();
        let second = connect(&other, &dir, Some(&first));
        assert!(waiting(&second).is_empty(), "another server");

        second.retire();
        let third = connect(&url, &dir, Some(&second));
        third.count_play("s2", 2000);
        third.retire();
        let bob = Session::connect(&url, "bob", "pw", &dir, Some(&third), false, false).unwrap();
        assert!(waiting(&bob).is_empty(), "another user of the same server");

        bob.retire();
        let third = connect(&url, &dir, Some(&bob));
        third.count_play("s2", 2000);
        third.retire();
        let local = Session::local(&dir, Some(&third), true, true).unwrap();
        assert!(waiting(&local).is_empty(), "disconnected");
        local.count_play("s3", 3000);
        assert!(waiting(&local).is_empty(), "no server to tell");
        assert!(scrobbles(&seen).is_empty(), "{:?}", seen.lock().unwrap());
    }

    /// A player looked at every half second, as the phone does.
    struct Player {
        listening: Listening,
        now: Instant,
        position_ms: u64,
        duration_ms: u64,
        play: u64,
        counted: Vec<i64>,
    }

    impl Player {
        fn new(seconds: u64) -> Self {
            let mut p = Player { listening: Listening::default(), now: Instant::now(), position_ms: 0, duration_ms: seconds * 1000, play: 1, counted: Vec::new() };
            p.look(true);
            p
        }

        fn look(&mut self, playing: bool) {
            let look = Look { playing, position: Duration::from_millis(self.position_ms), duration: Duration::from_millis(self.duration_ms), at: self.now, at_ms: 1000 * self.play as i64 };
            self.counted.extend(self.listening.tick("s1", self.play, look));
        }

        /// `seconds` go by; `moving`: the song moves with them.
        fn pass(&mut self, seconds: u64, playing: bool, moving: bool) {
            for _ in 0..seconds * 2 {
                self.now += Duration::from_millis(500);
                if moving {
                    self.position_ms = (self.position_ms + 500).min(self.duration_ms);
                }
                self.look(playing);
            }
        }

        fn listen(&mut self, seconds: u64) {
            self.pass(seconds, true, true);
        }
    }

    #[test]
    fn a_play_counts_once_after_half_the_song_has_been_listened_to() {
        let mut p = Player::new(200);
        p.listen(99);
        assert!(p.counted.is_empty());
        p.listen(1);
        assert_eq!(p.counted, [1000], "with when it began");
        // Going back and hearing it again is the same play.
        p.position_ms = 0;
        p.listen(150);
        assert_eq!(p.counted.len(), 1);
    }

    #[test]
    fn skipping_ahead_is_not_listening() {
        let mut p = Player::new(200);
        p.listen(10);
        p.position_ms = 150_000;
        p.listen(40);
        assert!(p.counted.is_empty());
    }

    #[test]
    fn a_pause_and_a_song_that_stands_still_are_not_listening() {
        let mut p = Player::new(200);
        p.listen(50);
        p.pass(300, false, false);
        // The wait between songs, or a download that has not arrived: playing, but nothing moves.
        p.pass(300, true, false);
        assert!(p.counted.is_empty());
        // A jump made while paused is not heard either.
        p.pass(1, false, false);
        p.position_ms = 180_000;
        p.pass(1, false, false);
        p.listen(1);
        assert!(p.counted.is_empty());
    }

    #[test]
    fn a_long_silence_between_two_looks_is_not_listening() {
        let mut p = Player::new(200);
        // The app was not looking for ten minutes, and the song is somewhere else.
        p.now += Duration::from_secs(600);
        p.position_ms = 150_000;
        p.look(true);
        assert!(p.counted.is_empty());
    }

    #[test]
    fn long_songs_count_after_four_minutes_and_short_ones_never() {
        let mut p = Player::new(1800);
        p.listen(239);
        assert!(p.counted.is_empty());
        p.listen(1);
        assert_eq!(p.counted.len(), 1);
        let mut short = Player::new(20);
        short.listen(20);
        assert!(short.counted.is_empty());
    }

    #[test]
    fn a_new_play_starts_a_new_count_and_a_new_output_does_not() {
        let mut p = Player::new(200);
        p.listen(60);
        // The output was opened again: the same play, a little further back.
        p.position_ms -= 2000;
        p.listen(41);
        assert_eq!(p.counted, [1000]);
        // The same song again (repeat one).
        (p.play, p.position_ms) = (2, 0);
        p.look(true);
        p.listen(100);
        assert_eq!(p.counted, [1000, 2000]);
    }
}
