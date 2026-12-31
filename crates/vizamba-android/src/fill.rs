//! Filling what is missing about artists, and saving lyrics ahead, on the phone: the computer's engine and rules
//! (`vizamba_core::filling`) run on the session. While downloads wait for Wi-Fi, so does the filling.

use std::sync::atomic::Ordering;

use serde_json::{json, Value};
use vizamba_core::filling::{self, Control, Next, Policy, Stage};

use crate::session::Session;

/// What the running (or last) fill is doing.
#[derive(Debug, Clone, Default)]
pub struct FillState {
    pub running: bool,
    pub stage: u8,
    pub done: usize,
    pub total: usize,
    /// Why the last run gave up.
    pub failed: String,
    /// How many runs have ended by themselves, so the app notices each end.
    pub ended: u64,
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

fn stage_of(web: bool) -> Stage {
    if web {
        Stage::Web
    } else {
        Stage::Server
    }
}

impl Session {
    fn fill_dirs(&self) -> filling::Dirs {
        filling::Dirs { artists: self.about_dir.clone(), server_lyrics: self.server_lyrics_dir.clone(), online_lyrics: self.online_lyrics_dir.clone(), removed: self.marks_dir.clone() }
    }

    fn fill_artists(&self) -> Vec<filling::Artist> {
        let lib = self.lib();
        lib.artists.iter().filter(|a| !vizamba_storage::is_local(&a.id)).map(|a| filling::Artist { id: a.id.clone(), name: a.name.clone(), cover: a.cover_art.clone(), albums: lib.albums_of_artist(&a.id).iter().map(|x| x.name.clone()).collect() }).collect()
    }

    fn fill_songs(&self) -> Vec<filling::Song> {
        self.lib().songs.iter().filter(|s| !vizamba_storage::is_local(&s.id)).map(|s| filling::Song { id: s.id.clone(), title: s.title.clone(), artist: s.artist.clone().unwrap_or_default(), album: s.album.clone(), duration: s.duration }).collect()
    }

    /// The artists and songs a step is about. `which` for the server: "empty" (not asked about lately), "lacking" (all that
    /// miss something) or "none".
    fn candidates(&self, web: bool, which: &str, lyrics: bool) -> (Vec<filling::Artist>, Vec<filling::Song>) {
        let dirs = self.fill_dirs();
        let all = self.fill_artists();
        let songs = if lyrics { self.fill_songs() } else { Vec::new() };
        if web {
            let empty = if which == "lacking" { filling::lacking(&dirs.artists, &all) } else { filling::still_empty(&dirs.artists, &all, now()) };
            return (empty, filling::untimed(&dirs, &songs, now()));
        }
        let artists = match which {
            "empty" => filling::without_biography(&dirs.artists, &all, false, now()),
            "lacking" => filling::lacking(&dirs.artists, &all),
            _ => Vec::new(),
        };
        (artists, songs)
    }

    /// What to do next: `{next: "nothing" | "ask" | "run", artists, songs}`. `args`: `{web, policy, lyrics, quietSongs,
    /// byHand}` (by hand: all that is missing is offered, also what was asked about before).
    pub fn fill_next(&self, args: &Value) -> Value {
        let web = args["web"].as_bool().unwrap_or(false);
        let policy = Policy::from_number(args["policy"].as_u64().unwrap_or(0) as u8);
        let lyrics = args["lyrics"].as_bool().unwrap_or(false);
        let by_hand = args["byHand"].as_bool().unwrap_or(false);
        let (artists, songs) = self.candidates(web, if by_hand { "lacking" } else { "empty" }, lyrics);
        let stage = stage_of(web);
        let unasked = by_hand || filling::any_unasked(&self.about_dir, &artists, stage) || (web && songs.len() > args["quietSongs"].as_u64().unwrap_or(0) as usize);
        let policy = if by_hand && policy == Policy::Never { Policy::Ask } else { policy };
        let next = if web { filling::after_server(policy, artists.len(), songs.len(), unasked) } else { filling::after_sync(policy, lyrics, artists.len(), unasked) };
        let next = match next {
            Next::Nothing => "nothing",
            Next::Ask => "ask",
            Next::Run => "run",
        };
        json!({ "next": next, "artists": artists.len(), "songs": songs.len() })
    }

    /// Notes that what is empty now was offered, so a "not now" stays quiet until something new appears.
    pub fn fill_asked(&self, web: bool) {
        let (artists, _) = self.candidates(web, "empty", false);
        filling::mark_asked(&self.about_dir, &artists, stage_of(web));
    }

    pub fn fill_lacking(&self) -> usize {
        filling::lacking(&self.about_dir, &self.fill_artists()).len()
    }

    /// Starts a run, ending any before it. `args`: `{web, artists: "empty" | "lacking" | "none", lyrics, wikipedia, audiodb,
    /// lrclib, languages}`. Says whether there was anything to do.
    pub fn fill_start(&self, args: &Value) -> bool {
        // Whatever was running ends, also when there turns out to be nothing to do with what is switched on now.
        self.fill_stop();
        let Some(client) = self.client.clone() else { return false };
        let flag = |k: &str| args[k].as_bool().unwrap_or(false);
        let web = flag("web");
        let which = args["artists"].as_str().unwrap_or("none");
        let (mut artists, mut songs) = self.candidates(web, which, flag("lyrics"));
        if web {
            if which == "none" || !(flag("wikipedia") || flag("audiodb")) {
                artists.clear();
            }
            if !flag("lrclib") {
                songs.clear();
            }
        }
        if artists.is_empty() && songs.is_empty() {
            return false;
        }
        let stage = stage_of(web);
        let languages = args["languages"].as_str().unwrap_or("en").split(',').filter(|l| !l.is_empty()).map(str::to_string).collect();
        let total = artists.len() + songs.len();
        let job = filling::Job { stage, artists, songs, wikipedia: flag("wikipedia"), audiodb: flag("audiodb"), lrclib: flag("lrclib"), languages };
        let generation = self.fill_generation.fetch_add(1, Ordering::SeqCst) + 1;
        if let Ok(mut s) = self.fill_state.lock() {
            *s = FillState { running: true, stage: web as u8, done: 0, total, failed: String::new(), ended: s.ended };
        }
        let (dirs, current, state, hold) = (self.fill_dirs(), self.fill_generation.clone(), self.fill_state.clone(), self.hold_offline.clone());
        let (pictures, watched) = (self.pictures_dir.clone(), self.fill_generation.clone());
        self.rt.spawn(async move {
            let control = move || {
                if current.load(Ordering::SeqCst) != generation {
                    Control::Stop
                } else if hold.load(Ordering::Relaxed) {
                    Control::Wait
                } else {
                    Control::Go
                }
            };
            let progress = {
                let state = state.clone();
                move |done: usize, total: usize, artist: Option<String>| {
                    if let Ok(mut s) = state.lock() {
                        (s.done, s.total) = (done, total);
                    }
                    // A picture made for the lists is made again.
                    if let Some(id) = artist {
                        let _ = std::fs::remove_file(pictures.join(format!("{}.fetched", vizamba_core::download::safe_file_stem(&id))));
                    }
                }
            };
            let end = filling::run(client, dirs, job, control, progress).await;
            if watched.load(Ordering::SeqCst) == generation {
                if let Ok(mut s) = state.lock() {
                    s.running = false;
                    s.failed = end.failed.unwrap_or_default();
                    s.ended += 1;
                }
            }
        });
        true
    }

    pub fn fill_stop(&self) {
        self.fill_generation.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut s) = self.fill_state.lock() {
            s.running = false;
        }
    }

    /// `{running, web, done, total, failed, ended}`.
    pub fn fill_status(&self) -> Value {
        let s = self.fill_state.lock().map(|s| s.clone()).unwrap_or_default();
        json!({ "running": s.running, "web": s.stage == 1, "done": s.done, "total": s.total, "failed": s.failed, "ended": s.ended })
    }
}
