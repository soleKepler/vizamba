use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::artistfetch::Fetched;
use crate::download::safe_file_stem;
use crate::subsonic::Client;
use crate::{artistinfo, artiststore, lrclib, lyricscache, lyricsmarks, pictures};

/// An artist that stayed empty is left alone this long.
pub const TRIED_AGAIN_MS: i64 = 30 * 24 * 3600 * 1000;
/// Saved lyrics of the server are asked for again after this long, in case they were corrected.
const LYRICS_FRESH: Duration = Duration::from_secs(30 * 24 * 3600);
/// Pauses between two questions: to the user's server, and to somebody else's.
const SERVER_PACE: Duration = Duration::from_millis(150);
const LYRICS_PACE: Duration = Duration::from_millis(500);
const WEB_PACE: Duration = Duration::from_millis(1000);
/// This many failures in a row and the run gives up: the other side cannot be reached.
const GIVE_UP: u32 = 3;
const PICTURE_PX: u32 = 300;

#[derive(Debug, Clone)]
pub struct Artist {
    pub id: String,
    pub name: String,
    pub cover: Option<String>,
    /// Their albums in the library, by name: what makes a match on the internet sure.
    pub albums: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct Dirs {
    pub artists: PathBuf,
    /// Whole lyrics as the server gave them.
    pub server_lyrics: PathBuf,
    /// Lyrics found on the internet.
    pub online_lyrics: PathBuf,
    /// Where it is noted which lyrics the user took off a song (`lyricsmarks`).
    pub removed: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Only the user's own server is asked.
    Server,
    /// Wikipedia, TheAudioDB and LRCLIB, whichever are switched on.
    Web,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub stage: Stage,
    pub artists: Vec<Artist>,
    /// Songs whose lyrics are to be saved (none: lyrics are left alone).
    pub songs: Vec<Song>,
    pub wikipedia: bool,
    pub audiodb: bool,
    pub lrclib: bool,
    pub languages: Vec<String>,
}

/// Music that is only on this device: nobody is asked about it in a run.
fn on_server(id: &str) -> bool {
    !vizamba_storage::is_local(id)
}

impl Job {
    /// The job without anything that is only on this device (it is filled only when asked for on its own page).
    fn servers_own(mut self) -> Job {
        self.artists.retain(|a| on_server(&a.id));
        self.songs.retain(|s| on_server(&s.id));
        self
    }
}

/// What the run is told before each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Go,
    /// Not now (mobile data with "Wi-Fi only"): asked again shortly.
    Wait,
    Stop,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Done {
    pub stopped: bool,
    /// Why it gave up, if it did.
    pub failed: Option<String>,
}

// ---- what is noted about each artist ----

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Marks {
    server_ms: i64,
    web_ms: i64,
    /// The server has a real picture of them (not its silhouette).
    server_picture: bool,
    mbid: Option<String>,
    asked_server: bool,
    asked_web: bool,
}

fn marks_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{}.fill", safe_file_stem(id)))
}

fn marks(dir: &Path, id: &str) -> Marks {
    std::fs::read(marks_path(dir, id)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn note(dir: &Path, id: &str, marks: &Marks) {
    if std::fs::create_dir_all(dir).is_ok() {
        if let Ok(bytes) = serde_json::to_vec(marks) {
            let _ = std::fs::write(marks_path(dir, id), bytes);
        }
    }
}

fn has_biography(dir: &Path, id: &str) -> bool {
    artiststore::load(dir, id).is_some_and(|i| !i.text.is_empty())
}

fn has_picture(dir: &Path, id: &str) -> bool {
    marks(dir, id).server_picture || artiststore::image_path(dir, id).exists()
}

/// The artists with no biography kept here: all of them, or only those the server has not been asked about lately.
pub fn without_biography(dir: &Path, artists: &[Artist], all: bool, now_ms: i64) -> Vec<Artist> {
    artists.iter().filter(|a| on_server(&a.id) && !has_biography(dir, &a.id) && (all || now_ms - marks(dir, &a.id).server_ms >= TRIED_AGAIN_MS)).cloned().collect()
}

/// The artists missing a biography or a picture, however lately they were asked about: what "Get now" takes.
pub fn lacking(dir: &Path, artists: &[Artist]) -> Vec<Artist> {
    artists.iter().filter(|a| on_server(&a.id) && (!has_biography(dir, &a.id) || !has_picture(dir, &a.id))).cloned().collect()
}

/// The artists the server left without a biography or a picture, and the internet has not been asked about lately.
pub fn still_empty(dir: &Path, artists: &[Artist], now_ms: i64) -> Vec<Artist> {
    artists
        .iter()
        .filter(|a| {
            let m = marks(dir, &a.id);
            on_server(&a.id) && m.server_ms > 0 && now_ms - m.web_ms >= TRIED_AGAIN_MS && (!has_biography(dir, &a.id) || !has_picture(dir, &a.id))
        })
        .cloned()
        .collect()
}

/// Whether any of these has not been offered to the user yet (a "not now" stays quiet until new ones appear).
pub fn any_unasked(dir: &Path, artists: &[Artist], stage: Stage) -> bool {
    artists.iter().any(|a| {
        let m = marks(dir, &a.id);
        !match stage {
            Stage::Server => m.asked_server,
            Stage::Web => m.asked_web,
        }
    })
}

pub fn mark_asked(dir: &Path, artists: &[Artist], stage: Stage) {
    for a in artists {
        let mut m = marks(dir, &a.id);
        match stage {
            Stage::Server => m.asked_server = true,
            Stage::Web => m.asked_web = true,
        }
        note(dir, &a.id, &m);
    }
}

// ---- lyrics ----

fn fresh(dir: &Path, key: &str) -> bool {
    let file = dir.join(format!("{}.json", safe_file_stem(key)));
    file.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age < LYRICS_FRESH)
}

/// Has the server been asked for this song's lyrics, and is the answer still good?
fn server_known(dirs: &Dirs, id: &str, now_ms: i64) -> bool {
    fresh(&dirs.server_lyrics, id) || lyricscache::recently_none(&dirs.server_lyrics, id, now_ms)
}

/// Is there nothing with times to show for this song, so that the internet could be asked?
fn wants_online(dirs: &Dirs, id: &str, now_ms: i64) -> bool {
    let removed = lyricsmarks::removed(&dirs.removed, id);
    if removed.online {
        return false;
    }
    let server_timed = !removed.server && lyricscache::load_lyrics(&dirs.server_lyrics, id).is_some_and(|l| l.synced);
    !server_timed && lyricscache::load_lyrics(&dirs.online_lyrics, id).is_none() && !lyricscache::recently_none(&dirs.online_lyrics, id, now_ms)
}

/// The songs the server has been asked about that still have no lyrics with times, and could be asked at LRCLIB.
pub fn untimed(dirs: &Dirs, songs: &[Song], now_ms: i64) -> Vec<Song> {
    songs.iter().filter(|s| on_server(&s.id) && !s.artist.trim().is_empty() && server_known(dirs, &s.id, now_ms) && wants_online(dirs, &s.id, now_ms)).cloned().collect()
}

// ---- the steps ----

/// Asks the user's server about one artist: the biography, the MusicBrainz id, and whether it has a real picture.
/// Says whether anything that is shown changed.
async fn server_artist(client: &Client, dir: &Path, a: &Artist, now_ms: i64) -> Result<bool, String> {
    let before = (has_biography(dir, &a.id), has_picture(dir, &a.id));
    let bio = client.artist_info(&a.id).await.map_err(|e| e.to_string())?;
    let mut m = marks(dir, &a.id);
    m.mbid = bio.musicbrainz_id.clone().or(m.mbid);
    // A biography kept here already (perhaps from Wikipedia) stays: this run is for what is missing.
    if !bio.text.is_empty() && !before.0 {
        let from_lastfm = bio.url.as_deref().is_some_and(|u| u.contains("last.fm"));
        let found = Fetched { text: bio.text, source: "server".into(), title: if from_lastfm { "Last.fm".into() } else { String::new() }, url: bio.url.unwrap_or_default(), image: None, mbid: bio.musicbrainz_id };
        artiststore::keep(dir, &a.id, &a.name, &found, now_ms).map_err(|e| e.to_string())?;
    }
    if let Some(cover) = &a.cover {
        // A cover that cannot be had counts as none.
        m.server_picture = client.cover_art(cover, PICTURE_PX).await.is_ok_and(|b| pictures::decode_limited(&b).is_some() && !pictures::is_silhouette(&b));
    }
    m.server_ms = now_ms;
    note(dir, &a.id, &m);
    Ok(before != (has_biography(dir, &a.id), has_picture(dir, &a.id)))
}

/// Asks the internet about one artist the server left empty. Only a sure match is taken: the server's MusicBrainz id, or the
/// name together with one of their albums.
async fn web_artist(job: &Job, dir: &Path, a: &Artist, now_ms: i64) -> Result<bool, String> {
    let before = (has_biography(dir, &a.id), has_picture(dir, &a.id));
    let mut m = marks(dir, &a.id);
    let want_bio = job.wikipedia && !has_biography(dir, &a.id);
    let want_picture = (job.wikipedia || job.audiodb) && !has_picture(dir, &a.id);
    if want_bio || want_picture {
        if m.mbid.is_none() {
            m.mbid = artistinfo::mbid_by_album(&a.name, &a.albums).await.map_err(|e| e.to_string())?;
        }
        if let Some(mbid) = m.mbid.clone() {
            let mut found = Fetched { mbid: Some(mbid.clone()), ..Fetched::default() };
            if job.wikipedia {
                if let Some((page, image)) = artistinfo::wikipedia_by_id(&mbid, &job.languages).await.map_err(|e| e.to_string())? {
                    if want_bio {
                        found.text = page.text;
                        found.source = format!("wikipedia:{}", page.lang);
                        found.title = page.title;
                        found.url = page.page_url;
                    }
                    if want_picture {
                        found.image = image;
                    }
                }
            }
            if job.audiodb && want_picture && found.image.is_none() {
                found.image = artistinfo::fetch_audiodb_image(&a.name, Some(&mbid)).await.map_err(|e| e.to_string())?;
            }
            if !found.text.is_empty() || found.image.is_some() {
                artiststore::keep(dir, &a.id, &a.name, &found, now_ms).map_err(|e| e.to_string())?;
            }
        }
    }
    m.web_ms = now_ms;
    note(dir, &a.id, &m);
    Ok(before != (has_biography(dir, &a.id), has_picture(dir, &a.id)))
}

/// Saves the server's lyrics of one song, whole (with word times). `false` when nothing had to be asked.
async fn server_song(client: &Client, dirs: &Dirs, s: &Song, now_ms: i64) -> Result<bool, String> {
    if server_known(dirs, &s.id, now_ms) {
        return Ok(false);
    }
    match client.lyrics(&s.id).await.map_err(|e| e.to_string())? {
        Some(l) if l.lines.iter().any(|x| !x.text.trim().is_empty()) => lyricscache::save_lyrics(&dirs.server_lyrics, &s.id, &l).map_err(|e| e.to_string())?,
        _ => lyricscache::mark_none(&dirs.server_lyrics, &s.id, now_ms),
    }
    Ok(true)
}

/// Asks LRCLIB for a song with nothing timed. `false` when nothing had to be asked.
async fn web_song(dirs: &Dirs, s: &Song, now_ms: i64) -> Result<bool, String> {
    if s.artist.trim().is_empty() || !wants_online(dirs, &s.id, now_ms) {
        return Ok(false);
    }
    match lrclib::lookup(&s.artist, &s.title, s.album.as_deref(), s.duration).await.map_err(|e| e.to_string())? {
        Some(l) => lyricscache::save_lyrics(&dirs.online_lyrics, &s.id, &l).map_err(|e| e.to_string())?,
        None => lyricscache::mark_none(&dirs.online_lyrics, &s.id, now_ms),
    }
    Ok(true)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Runs a job to its end, or until it is told to stop or the other side cannot be reached. `progress` is told how many steps
/// are done of how many, and which artist's data changed.
pub async fn run(client: Arc<Client>, dirs: Dirs, job: Job, control: impl Fn() -> Control + Send, progress: impl Fn(usize, usize, Option<String>) + Send) -> Done {
    let job = job.servers_own();
    let artists = if job.stage == Stage::Web && !(job.wikipedia || job.audiodb) { 0 } else { job.artists.len() };
    let songs = if job.stage == Stage::Web && !job.lrclib { 0 } else { job.songs.len() };
    let total = artists + songs;
    let mut failures = 0u32;
    for step in 0..total {
        loop {
            match control() {
                Control::Go => break,
                Control::Wait => tokio::time::sleep(Duration::from_secs(5)).await,
                Control::Stop => return Done { stopped: true, failed: None },
            }
        }
        let now = now_ms();
        let (result, changed, pace) = if step < artists {
            let a = &job.artists[step];
            let result = match job.stage {
                Stage::Server => server_artist(&client, &dirs.artists, a, now).await,
                Stage::Web => web_artist(&job, &dirs.artists, a, now).await,
            };
            let pace = if job.stage == Stage::Server { SERVER_PACE } else { WEB_PACE };
            let changed = matches!(result, Ok(true)).then(|| a.id.clone());
            (result.map(|_| true), changed, pace)
        } else {
            let s = &job.songs[step - artists];
            match job.stage {
                Stage::Server => (server_song(&client, &dirs, s, now).await, None, LYRICS_PACE),
                Stage::Web => (web_song(&dirs, s, now).await, None, WEB_PACE),
            }
        };
        match result {
            Ok(asked) => {
                failures = 0;
                progress(step + 1, total, changed.filter(|_| asked));
                if asked {
                    tokio::time::sleep(pace).await;
                }
            }
            Err(why) => {
                failures += 1;
                if failures >= GIVE_UP {
                    return Done { stopped: false, failed: Some(why) };
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }
    }
    Done::default()
}

// ---- what to ask, and when ----

/// What the user chose for one step of the filling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Policy {
    #[default]
    Ask,
    Always,
    Never,
}

impl Policy {
    pub fn from_number(n: u8) -> Policy {
        match n {
            1 => Policy::Always,
            2 => Policy::Never,
            _ => Policy::Ask,
        }
    }

    pub fn number(self) -> u8 {
        match self {
            Policy::Ask => 0,
            Policy::Always => 1,
            Policy::Never => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Nothing,
    Ask,
    Run,
}

/// After a sync: ask about the server, run it (with the artists only if `Policy::Always`; lyrics ahead run in any case), or
/// leave things be.
pub fn after_sync(server: Policy, lyrics_ahead: bool, empty: usize, unasked: bool) -> Next {
    match server {
        Policy::Always if empty > 0 => Next::Run,
        Policy::Ask if empty > 0 && unasked => Next::Ask,
        _ if lyrics_ahead => Next::Run,
        _ => Next::Nothing,
    }
}

/// After the server was asked: the internet, if something is still missing and the user wants (or has not been asked about) it.
pub fn after_server(web: Policy, empty: usize, untimed: usize, unasked: bool) -> Next {
    match web {
        _ if empty + untimed == 0 => Next::Nothing,
        Policy::Always => Next::Run,
        Policy::Ask if unasked => Next::Ask,
        _ => Next::Nothing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subsonic::{LyricLine, Lyrics};

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sg-filling-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn artist(id: &str) -> Artist {
        Artist { id: id.into(), name: id.into(), cover: None, albums: vec![] }
    }

    #[test]
    fn filling_skips_local_artists() {
        let d = dir("local");
        let all = [artist("a"), artist("local:a:0123")];
        let names = |v: Vec<Artist>| v.into_iter().map(|a| a.id).collect::<Vec<_>>();
        let now = 100 * TRIED_AGAIN_MS;
        assert_eq!(names(without_biography(&d, &all, true, now)), ["a"]);
        assert_eq!(names(lacking(&d, &all)), ["a"]);
        for a in &all {
            note(&d, &a.id, &Marks { server_ms: 1, ..Marks::default() });
        }
        assert_eq!(names(still_empty(&d, &all, now)), ["a"]);
        let job = Job { stage: Stage::Server, artists: all.to_vec(), songs: Vec::new(), wikipedia: false, audiodb: false, lrclib: false, languages: Vec::new() };
        assert_eq!(names(job.servers_own().artists), ["a"], "a run given one by mistake leaves it out");
    }

    #[test]
    fn who_is_empty_is_worked_out_from_what_is_kept_and_tried() {
        let d = dir("who");
        let all = [artist("a"), artist("b"), artist("c")];
        let found = Fetched { text: "Text".into(), source: "server".into(), ..Fetched::default() };
        artiststore::keep(&d, "a", "a", &found, 1).unwrap();
        let now = 100 * TRIED_AGAIN_MS;
        assert_eq!(without_biography(&d, &all, false, now).len(), 2);
        assert!(still_empty(&d, &all, now).is_empty(), "the server was asked about nobody yet");
        // The server was asked about b just now: b is not offered again, and is what is left for the internet.
        note(&d, "b", &Marks { server_ms: now - 10, ..Marks::default() });
        assert_eq!(without_biography(&d, &all, false, now).iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["c"]);
        assert_eq!(without_biography(&d, &all, true, now).len(), 2, "asking by hand takes all of them");
        assert_eq!(still_empty(&d, &all, now).len(), 1);
        assert!(any_unasked(&d, &all, Stage::Server));
        mark_asked(&d, &all, Stage::Server);
        assert!(!any_unasked(&d, &all, Stage::Server) && any_unasked(&d, &all, Stage::Web));
        // Tried on the internet: left alone for a month.
        note(&d, "b", &Marks { server_ms: now - 10, web_ms: now - 10, ..Marks::default() });
        assert!(still_empty(&d, &all, now).is_empty() && still_empty(&d, &all, now + TRIED_AGAIN_MS).len() == 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn songs_without_timed_lyrics_are_those_lrclib_could_help() {
        let d = dir("songs");
        let dirs = Dirs { artists: d.join("a"), server_lyrics: d.join("s"), online_lyrics: d.join("o"), removed: d.join("r") };
        let song = |id: &str| Song { id: id.into(), title: id.into(), artist: "x".into(), album: None, duration: None };
        let all = [song("timed"), song("plain"), song("none"), song("unasked"), song("taken")];
        let lyrics = |synced| Lyrics { synced, lines: vec![LyricLine { start_ms: synced.then_some(0), text: "x".into(), words: Vec::new() }] };
        let now = now_ms();
        lyricscache::save_lyrics(&dirs.server_lyrics, "timed", &lyrics(true)).unwrap();
        lyricscache::save_lyrics(&dirs.server_lyrics, "plain", &lyrics(false)).unwrap();
        lyricscache::mark_none(&dirs.server_lyrics, "none", now);
        lyricscache::mark_none(&dirs.server_lyrics, "taken", now);
        lyricsmarks::remove(&dirs.removed, "taken", lyricsmarks::Kind::Online).unwrap();
        assert_eq!(untimed(&dirs, &all, now).iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["plain", "none"]);
        lyricscache::save_lyrics(&dirs.online_lyrics, "plain", &lyrics(true)).unwrap();
        lyricscache::mark_none(&dirs.online_lyrics, "none", now);
        assert!(untimed(&dirs, &all, now).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn what_is_asked_follows_the_choices() {
        use Policy::*;
        assert_eq!(after_sync(Ask, false, 5, true), Next::Ask);
        assert_eq!(after_sync(Ask, false, 5, false), Next::Nothing);
        assert_eq!(after_sync(Ask, true, 5, false), Next::Run, "lyrics ahead go on after a not-now");
        assert_eq!(after_sync(Always, false, 5, false), Next::Run);
        assert_eq!(after_sync(Never, false, 5, true), Next::Nothing);
        assert_eq!(after_sync(Always, false, 0, false), Next::Nothing);
        assert_eq!(after_server(Ask, 0, 0, true), Next::Nothing);
        assert_eq!(after_server(Ask, 0, 3, true), Next::Ask);
        assert_eq!(after_server(Ask, 2, 0, false), Next::Nothing);
        assert_eq!(after_server(Always, 2, 0, false), Next::Run);
        assert_eq!(after_server(Never, 2, 3, true), Next::Nothing);
        assert_eq!(Policy::from_number(Always.number()), Always);
    }
}
