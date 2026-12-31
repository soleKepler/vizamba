//! When to tell the server what is playing.
//!
//! The usual rules (Last.fm's, which Navidrome follows): announce a song as "now
//! playing" when it starts, and count it as played once you have really listened to it
//! for half its length or four minutes, whichever comes first. Songs shorter than 30
//! seconds never count. Only listening time counts: pausing stops the clock, and
//! skipping ahead does not add to it.

/// What the app should tell the server.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    NowPlaying(String),
    /// Song id and when it started (milliseconds since the Unix epoch).
    Submit(String, i64),
}

/// What of these the server may be told: nothing about a song that is only on this device.
pub fn for_server(actions: Vec<Action>) -> Vec<Action> {
    actions.into_iter().filter(|a| match a { Action::NowPlaying(id) | Action::Submit(id, _) => !vizamba_storage::is_local(id) }).collect()
}

struct Session {
    song_id: String,
    started_ms: i64,
    /// Length in seconds, 0 while unknown.
    duration: f64,
    listened: f64,
    submitted: bool,
}

#[derive(Default)]
pub struct Scrobbler {
    current: Option<Session>,
}

const MIN_SONG_SECS: f64 = 30.0;
const MAX_LISTEN_SECS: f64 = 240.0;

impl Scrobbler {
    pub fn new() -> Self {
        Self::default()
    }

    /// A song started playing (`song_id` is `None` for local files, which are not reported).
    pub fn started(&mut self, song_id: Option<&str>, now_ms: i64) -> Vec<Action> {
        self.current = song_id.map(|id| Session {
            song_id: id.to_string(),
            started_ms: now_ms,
            duration: 0.0,
            listened: 0.0,
            submitted: false,
        });
        song_id.map(|id| Action::NowPlaying(id.to_string())).into_iter().collect()
    }

    /// (listened seconds, seconds needed, already counted) for the current song.
    pub fn progress(&self) -> Option<(f64, f64, bool)> {
        let s = self.current.as_ref()?;
        let needed = if s.duration > 0.0 { (s.duration / 2.0).min(MAX_LISTEN_SECS) } else { MAX_LISTEN_SECS };
        Some((s.listened, needed, s.submitted))
    }

    /// `dt` seconds passed; `playing` is false while paused; `duration` is the song's length.
    pub fn tick(&mut self, dt: f64, playing: bool, duration: f64) -> Vec<Action> {
        let Some(s) = self.current.as_mut() else { return Vec::new() };
        if duration > 0.0 {
            s.duration = duration;
        }
        if playing {
            s.listened += dt;
        }
        let long_enough = s.duration == 0.0 || s.duration >= MIN_SONG_SECS;
        let needed = if s.duration > 0.0 { (s.duration / 2.0).min(MAX_LISTEN_SECS) } else { MAX_LISTEN_SECS };
        if !s.submitted && long_enough && s.listened >= needed {
            s.submitted = true;
            return vec![Action::Submit(s.song_id.clone(), s.started_ms)];
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listen(s: &mut Scrobbler, secs: u32, duration: f64) -> Vec<Action> {
        (0..secs).flat_map(|_| s.tick(1.0, true, duration)).collect()
    }

    #[test]
    fn announces_then_counts_after_half_the_song() {
        let mut s = Scrobbler::new();
        assert_eq!(s.started(Some("a"), 1000), vec![Action::NowPlaying("a".into())]);
        assert!(listen(&mut s, 99, 200.0).is_empty());
        assert_eq!(listen(&mut s, 1, 200.0), vec![Action::Submit("a".into(), 1000)]);
        assert!(listen(&mut s, 100, 200.0).is_empty(), "counted only once");
    }

    #[test]
    fn a_local_play_queues_no_scrobble() {
        let mut s = Scrobbler::new();
        let mut actions = s.started(Some("local:s:0123"), 1000);
        actions.extend(listen(&mut s, 100, 200.0));
        assert!(actions.contains(&Action::Submit("local:s:0123".into(), 1000)), "the play is still counted here");
        assert!(for_server(actions).is_empty(), "and nothing of it is for the server");
        let mut s = Scrobbler::new();
        let actions = s.started(Some("a"), 1000);
        assert_eq!(for_server(actions.clone()), actions);
    }

    #[test]
    fn long_songs_count_after_four_minutes() {
        let mut s = Scrobbler::new();
        s.started(Some("long"), 5);
        assert!(listen(&mut s, 239, 1800.0).is_empty());
        assert_eq!(listen(&mut s, 1, 1800.0).len(), 1);
    }

    #[test]
    fn pausing_stops_the_clock_and_short_songs_never_count() {
        let mut s = Scrobbler::new();
        s.started(Some("a"), 0);
        for _ in 0..500 {
            assert!(s.tick(1.0, false, 200.0).is_empty()); // paused
        }
        let mut short = Scrobbler::new();
        short.started(Some("jingle"), 0);
        assert!(listen(&mut short, 100, 20.0).is_empty());
    }

    #[test]
    fn a_new_song_starts_a_new_count_and_local_files_are_ignored() {
        let mut s = Scrobbler::new();
        s.started(Some("a"), 0);
        listen(&mut s, 90, 200.0);
        s.started(Some("b"), 90_000); // skipped before half: "a" is never submitted
        assert!(listen(&mut s, 99, 200.0).is_empty());
        assert_eq!(listen(&mut s, 1, 200.0), vec![Action::Submit("b".into(), 90_000)]);
        assert!(s.started(None, 0).is_empty());
        assert!(listen(&mut s, 500, 200.0).is_empty());
    }
}
