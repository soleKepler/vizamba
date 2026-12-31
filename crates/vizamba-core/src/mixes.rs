//! Mixes: playlists Vizamba makes for the user, as their own private playlists on the server.


use crate::activity::{self, ActivityClient, Heard, TodayState};
use crate::subsonic::{self, Client};
use vizamba_storage::is_local;
use vizamba_storage::model::{Playlist, PlaylistContents, Song};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What the comment of a mix starts with.
pub const MARK: &str = "vizamba:mix:";
pub const MARK_TODAY: &str = "vizamba:mix:today";
/// What playlists made before the rename carry. They are read and left as they are, never written: a device not yet
/// updated knows a mix only by this.
const OLD_MARK: &str = "soundera:mix:";
const OLD_MARK_TODAY: &str = "soundera:mix:today";

const SIZE: usize = 30;
const BY_OTHERS: usize = 10;
const BY_TASTE: usize = 15;
const BY_CHANCE: usize = 5;
const PER_ARTIST: usize = 2;
/// The most songs of a listening history the service takes.
const MAX_HEARD: usize = 20_000;

pub fn is_mix(p: &Playlist) -> bool {
    p.comment.as_deref().is_some_and(|c| c.starts_with(MARK) || c.starts_with(OLD_MARK))
}

/// Whether this is the mix of the day.
pub fn is_today(p: &Playlist) -> bool {
    matches!(p.comment.as_deref(), Some(MARK_TODAY | OLD_MARK_TODAY))
}

/// Whether a playlist is listed for `me`: other people's mixes are theirs alone (an admin's server list has them).
pub fn shown(p: &Playlist, me: &str) -> bool {
    !is_mix(p) || p.owner.as_deref().is_none_or(|o| o.eq_ignore_ascii_case(me))
}

/// A small seeded generator (SplitMix64): enough to shuffle songs, and the same seed gives the same list.
pub struct Seeded(pub u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

pub struct TodayInput<'a> {
    pub songs: &'a [Song],
    pub heard: &'a [Heard],
    /// What the other people's listening suggests, the most liked first.
    pub candidates: &'a [String],
    /// The songs of the last lists, left out.
    pub recent: &'a [String],
    pub avoided: &'a (dyn Fn(&Song) -> bool + Sync),
}

/// What a song of the history counts for: repeat plays count less and less, a star counts.
fn weight(h: &Heard) -> f64 {
    (if h.starred { 3.0 } else { 0.0 }) + (1.0 + h.plays as f64).log2()
}

/// A song without an artist counts as its own.
fn artist_of(s: &Song) -> &str {
    s.artist_id.as_deref().filter(|a| !a.is_empty()).unwrap_or(&s.id)
}

struct Picker<'a> {
    free: Vec<&'a Song>,
    taken: HashSet<&'a str>,
    per_artist: HashMap<&'a str, usize>,
    out: Vec<String>,
}

impl<'a> Picker<'a> {
    fn open(&self, s: &Song) -> bool {
        self.out.len() < SIZE && !self.taken.contains(s.id.as_str()) && self.per_artist.get(artist_of(s)).copied().unwrap_or(0) < PER_ARTIST
    }

    fn take(&mut self, s: &'a Song) {
        self.taken.insert(&s.id);
        *self.per_artist.entry(artist_of(s)).or_default() += 1;
        self.out.push(s.id.clone());
    }

    /// Up to `n` songs of the groups (artists, or genres) that were listened to: a group in proportion to its
    /// weight, then any of its songs. Says how many were taken.
    fn by_group(&mut self, n: usize, weights: &HashMap<&str, f64>, group_of: impl Fn(&'a Song) -> &'a str, rng: &mut Seeded) -> usize {
        for done in 0..n {
            let mut groups: BTreeMap<&str, Vec<&'a Song>> = BTreeMap::new();
            for s in self.free.iter().copied().filter(|s| self.open(s)) {
                if weights.contains_key(group_of(s)) {
                    groups.entry(group_of(s)).or_default().push(s);
                }
            }
            let mut at = rng.unit() * groups.keys().map(|g| weights[g]).sum::<f64>();
            let Some(group) = groups.iter().find(|(g, _)| {
                at -= weights[*g];
                at < 0.0
            }).or_else(|| groups.iter().next()) else { return done };
            let song = group.1[rng.below(group.1.len())];
            self.take(song);
        }
        n
    }

    fn by_chance(&mut self, n: usize, rng: &mut Seeded) {
        for _ in 0..n {
            let open: Vec<&'a Song> = self.free.iter().copied().filter(|s| self.open(s)).collect();
            if open.is_empty() {
                return;
            }
            self.take(open[rng.below(open.len())]);
        }
    }
}

/// Today's songs: some the others like, most near what the user listens to, a few at random, none heard before.
pub fn today_list(input: &TodayInput, rng: &mut Seeded) -> Vec<String> {
    let skip: HashSet<&str> = input.heard.iter().map(|h| h.song.as_str()).chain(input.recent.iter().map(String::as_str)).collect();
    let mut seen = HashSet::new();
    let free: Vec<&Song> = input.songs.iter().filter(|s| !is_local(&s.id) && !skip.contains(s.id.as_str()) && !(input.avoided)(s) && seen.insert(s.id.as_str())).collect();

    // What was listened to, by artist and by genre.
    let genre: HashMap<&str, &str> = input.songs.iter().map(|s| (s.id.as_str(), s.genre_key())).collect();
    let (mut artists, mut genres): (HashMap<&str, f64>, HashMap<&str, f64>) = Default::default();
    for h in input.heard {
        let w = weight(h);
        if !h.artist.is_empty() {
            *artists.entry(&h.artist).or_default() += w;
        }
        if let Some(g) = genre.get(h.song.as_str()).filter(|g| !g.is_empty()) {
            *genres.entry(g).or_default() += w;
        }
    }

    let by_id: HashMap<&str, &Song> = free.iter().map(|s| (s.id.as_str(), *s)).collect();
    let mut picker = Picker { free, taken: HashSet::new(), per_artist: HashMap::new(), out: Vec::new() };
    for s in input.candidates.iter().filter_map(|id| by_id.get(id.as_str())) {
        if picker.out.len() < BY_OTHERS && picker.open(s) {
            picker.take(s);
        }
    }
    let taste = |picker: &mut Picker, n: usize, rng: &mut Seeded| {
        let done = picker.by_group(n, &artists, artist_of, rng);
        picker.by_group(n - done, &genres, Song::genre_key, rng);
    };
    taste(&mut picker, BY_TASTE, rng);
    picker.by_chance(BY_CHANCE, rng);
    // Short of 30 (a new user, nobody else sharing): more of the taste, then anything.
    let short = SIZE - picker.out.len();
    taste(&mut picker, short, rng);
    picker.by_chance(SIZE, rng);

    let mut list = picker.out;
    for i in (1..list.len()).rev() {
        list.swap(i, rng.below(i + 1));
    }
    list
}

// ---- the daily run: the same on every device, and safe to repeat ----

/// What a run has to do about the playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Keep,
    Create,
    /// A mix of this user's that the service does not know of: record it instead of making another.
    Adopt(String),
    Replace(String),
    /// Sharing is off: these mixes go.
    Remove(Vec<String>),
}

/// The recorded playlist still exists and still carries its mark. One that lost it (renamed or edited in another app)
/// is the user's own now, so a run never writes over it.
fn alive(mine: &[Playlist], id: &str) -> bool {
    mine.iter().any(|p| p.id == id && is_today(p))
}

/// `mine` is the server's playlists that this user owns.
pub fn playlist_step(share: bool, today: &TodayState, mine: &[Playlist], date: &str) -> Step {
    let marked = mine.iter().filter(|p| is_today(p));
    if !share {
        let ids: Vec<String> = marked.map(|p| p.id.clone()).collect();
        return if ids.is_empty() { Step::Keep } else { Step::Remove(ids) };
    }
    if today.songs.is_none() {
        return Step::Keep;
    }
    match today.playlist.as_deref().filter(|id| alive(mine, id)) {
        // Dates read as text sort as dates; one filled for a later day is left alone.
        Some(id) if today.written.as_deref().is_none_or(|w| w < date) => Step::Replace(id.to_string()),
        Some(_) => Step::Keep,
        None => marked.map(|p| Step::Adopt(p.id.clone())).next().unwrap_or(Step::Create),
    }
}

pub struct Run<'a> {
    pub server: &'a Client,
    pub service: &'a ActivityClient,
    /// The user's name on the music server.
    pub me: &'a str,
    /// The server's songs, as this device knows them.
    pub songs: &'a [Song],
    pub avoided: &'a (dyn Fn(&Song) -> bool + Sync),
    /// Today here, `YYYY-MM-DD`.
    pub date: &'a str,
    pub seed: u64,
    /// Whether the whole library may be read now (the phone waits for Wi-Fi).
    pub may_read: bool,
    /// What a new playlist is called.
    pub name: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    ServiceTooOld,
    NotNavidrome,
}

#[derive(Debug, Clone)]
pub enum Outcome {
    Off,
    Unsupported(Reason),
    Waiting,
    /// The playlist as the server holds it after the run, whoever filled it.
    Done(Option<PlaylistContents>),
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error(transparent)]
    Server(#[from] subsonic::Error),
    #[error(transparent)]
    Service(#[from] activity::Error),
}

/// Bring today's playlist up to date. Every device may run this at any time: the service holds the first list and
/// the first playlist, and the others take those.
pub async fn run_today(run: Run<'_>) -> Result<Outcome, RunError> {
    let Run { server, service, date, .. } = run;
    if !service.supports_mixes().await? {
        return Ok(Outcome::Unsupported(Reason::ServiceTooOld));
    }
    // Only Navidrome is known to tell each user's own play counts and to keep a playlist private.
    if server.ping().await?.server_type.as_deref() != Some("navidrome") {
        return Ok(Outcome::Unsupported(Reason::NotNavidrome));
    }
    let mut state = service.mixes(date).await?;
    if state.share && state.today.songs.is_none() {
        if !run.may_read {
            return Ok(Outcome::Waiting);
        }
        let mut heard = server.listening().await?;
        // The service takes the heaviest; for picking, all of it counts as heard.
        heard.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
        service.put_listening(date, &heard[..heard.len().min(MAX_HEARD)]).await?;
        state = service.mixes(date).await?;
        let input = TodayInput { songs: run.songs, heard: &heard, candidates: &state.today.candidates, recent: &state.today.recent, avoided: run.avoided };
        let list = today_list(&input, &mut Seeded(run.seed));
        if state.today.songs.is_none() && !list.is_empty() {
            state.today.songs = Some(service.put_today(date, &list).await?);
        }
    }

    let mine: Vec<Playlist> = server.playlists().await?.into_iter().filter(|p| p.owner.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(run.me))).collect();
    // What this device would write: the day's list without what it avoids or does not know.
    let known: HashMap<&str, &Song> = run.songs.iter().map(|s| (s.id.as_str(), s)).collect();
    let wanted: Vec<String> = state.today.songs.iter().flatten().filter(|id| known.get(id.as_str()).is_some_and(|s| !(run.avoided)(s))).cloned().collect();
    let dead = state.today.playlist.as_deref().filter(|id| !alive(&mine, id));
    let fill = |id: String| {
        let wanted = &wanted;
        async move {
            if !wanted.is_empty() {
                server.replace_playlist(&id, wanted).await?;
                service.put_mix_written(date).await?;
            }
            Ok::<_, RunError>(id)
        }
    };

    let playlist = match playlist_step(state.share, &state.today, &mine, date) {
        Step::Remove(ids) => {
            for id in ids {
                server.delete_playlist(&id).await?;
            }
            None
        }
        _ if !state.share => None,
        Step::Keep => state.today.playlist.clone().filter(|_| dead.is_none()),
        Step::Create if wanted.is_empty() => None,
        Step::Create => {
            let id = server.create_playlist_id(run.name, &wanted).await?;
            // Every mix carries its mark: one that cannot be marked and hidden is taken away again.
            if let Err(e) = server.hide_playlist(&id, MARK_TODAY).await {
                let _ = server.delete_playlist(&id).await;
                return Err(e.into());
            }
            let stands = service.put_mix_playlist(&id, dead).await?;
            if stands == id {
                service.put_mix_written(date).await?;
            } else {
                // Another device made one first.
                let _ = server.delete_playlist(&id).await;
            }
            Some(stands)
        }
        Step::Adopt(found) => {
            let stands = service.put_mix_playlist(&found, dead).await?;
            // Newly recorded, so not yet filled as far as anyone knows.
            Some(if stands == found { fill(found).await? } else { stands })
        }
        Step::Replace(id) => Some(fill(id).await?),
    };
    if !state.share {
        return Ok(Outcome::Off);
    }
    let Some(id) = playlist else { return Ok(Outcome::Done(None)) };
    let (playlist, songs) = server.playlist(&id).await?;
    Ok(Outcome::Done(Some(PlaylistContents { playlist, song_ids: songs.into_iter().map(|s| s.id).collect() })))
}

/// Switch sharing on or off. Off also deletes the mixes; one that cannot be deleted now goes with the next run.
pub async fn switch(server: &Client, service: &ActivityClient, on: bool) -> Result<(), RunError> {
    let recorded = service.mix_share(on).await?;
    if recorded.is_empty() {
        return Ok(());
    }
    // Only a playlist that still carries its mark: one the user has made their own is left alone.
    if let Ok(mine) = server.playlists().await {
        for id in recorded.iter().filter(|id| alive(&mine, id)) {
            let _ = server.delete_playlist(id).await;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::Heard;
    use serde_json::json;
    use vizamba_storage::model::{Playlist, Song};
    use std::collections::{HashMap, HashSet};

    fn song(id: &str, artist: &str) -> Song {
        serde_json::from_value(json!({"id": id, "title": id, "artistId": artist})).unwrap()
    }

    /// `n` songs, `per` to an artist.
    fn library(n: usize, per: usize) -> Vec<Song> {
        (0..n).map(|i| song(&format!("s{i}"), &format!("a{}", i / per))).collect()
    }

    fn heard(song: &str, artist: &str, plays: u32) -> Heard {
        Heard { song: song.into(), artist: artist.into(), plays, starred: false }
    }

    fn list(songs: &[Song], heard: &[Heard], candidates: &[String], recent: &[String], seed: u64) -> Vec<String> {
        today_list(&TodayInput { songs, heard, candidates, recent, avoided: &|s| s.id == "avoided" }, &mut Seeded(seed))
    }

    fn most_of_one_artist(songs: &[Song], picked: &[String]) -> usize {
        let mut count: HashMap<&str, usize> = HashMap::new();
        for id in picked {
            *count.entry(songs.iter().find(|s| &s.id == id).unwrap().artist_id.as_deref().unwrap()).or_default() += 1;
        }
        count.into_values().max().unwrap_or(0)
    }

    #[test]
    fn thirty_unheard_songs_two_an_artist() {
        let songs = library(100, 2);
        let picked = list(&songs, &[], &[], &[], 1);
        assert_eq!(picked.len(), 30);
        assert_eq!(picked.iter().collect::<HashSet<_>>().len(), 30);
        assert!(most_of_one_artist(&songs, &picked) <= 2);
        // Many songs to an artist: the cap, not the length, is what holds.
        let songs = library(100, 10);
        let picked = list(&songs, &[], &[], &[], 1);
        assert_eq!((picked.len(), most_of_one_artist(&songs, &picked)), (20, 2));
    }

    #[test]
    fn what_must_not_be_there_is_not() {
        let mut songs = vec![song("heard", "h"), song("starred", "s"), song("recent", "r"), song("avoided", "v"), song("local:s:x", "l")];
        songs.extend(library(10, 1));
        let history = [heard("heard", "h", 3), Heard { song: "starred".into(), artist: "s".into(), plays: 0, starred: true }];
        for seed in 0..20 {
            let picked = list(&songs, &history, &["heard".into(), "local:s:x".into()], &["recent".into()], seed);
            for bad in ["heard", "starred", "recent", "avoided", "local:s:x"] {
                assert!(!picked.iter().any(|p| p == bad), "{bad} with seed {seed}");
            }
            assert_eq!(picked.len(), 10);
        }
    }

    #[test]
    fn the_others_get_their_ten() {
        let songs = library(200, 1);
        let mut candidates: Vec<String> = vec!["nowhere".into()];
        candidates.extend((100..120).map(|i| format!("s{i}")));
        let picked = list(&songs, &[], &candidates, &[], 1);
        assert_eq!(picked.len(), 30);
        assert!(picked.iter().filter(|p| candidates.contains(p)).count() >= 10);
        assert!(!picked.contains(&"nowhere".to_string()));
    }

    #[test]
    fn taste_leads_to_a_known_artist() {
        let mut songs = library(300, 1);
        songs.push(song("played", "A"));
        songs.extend((0..5).map(|i| song(&format!("A{i}"), "A")));
        for seed in 0..20 {
            let picked = list(&songs, &[heard("played", "A", 40)], &[], &[], seed);
            assert_eq!(picked.iter().filter(|p| p.starts_with('A')).count(), 2, "seed {seed}");
        }
    }

    #[test]
    fn a_known_genre_leads_when_its_artists_are_used_up() {
        let genre = |id: &str, artist: &str, g: &str| -> Song { serde_json::from_value(json!({"id": id, "title": id, "artistId": artist, "genre": g})).unwrap() };
        let mut songs = library(300, 1);
        songs.push(genre("played", "A", "Dub"));
        songs.extend((0..20).map(|i| genre(&format!("d{i}"), &format!("d{i}"), "Dub")));
        let picked = list(&songs, &[heard("played", "A", 40)], &[], &[], 1);
        assert!(picked.iter().filter(|p| p.starts_with('d')).count() >= 15);
    }

    #[test]
    fn a_small_library_gives_a_short_list() {
        assert_eq!(list(&library(5, 1), &[], &[], &[], 1).len(), 5);
        assert!(list(&[], &[], &[], &[], 1).is_empty());
    }

    #[test]
    fn the_same_seed_gives_the_same_list() {
        let songs = library(200, 2);
        let history = [heard("s0", "a0", 3), heard("s10", "a5", 9)];
        assert_eq!(list(&songs, &history, &[], &[], 7), list(&songs, &history, &[], &[], 7));
        assert_ne!(list(&songs, &history, &[], &[], 7), list(&songs, &history, &[], &[], 8));
    }

    #[test]
    fn another_persons_mix_is_hidden() {
        let playlist = |owner: &str, comment: Option<&str>| Playlist { id: "p".into(), name: "Today".into(), song_count: None, duration: None, owner: Some(owner.into()), cover_art: None, comment: comment.map(Into::into) };
        assert!(!shown(&playlist("bob", Some(MARK_TODAY)), "alice"));
        assert!(shown(&playlist("alice", Some(MARK_TODAY)), "Alice"));
        assert!(shown(&playlist("bob", Some("road trip")), "alice"));
        assert!(shown(&playlist("bob", None), "alice"));
        assert!(is_mix(&playlist("bob", Some(MARK_TODAY))) && !is_mix(&playlist("bob", None)));
        let old = playlist("alice", Some("soundera:mix:today"));
        assert!(is_mix(&old) && is_today(&old) && !shown(&playlist("bob", Some("soundera:mix:today")), "alice"), "made before the rename");
    }

    // ---- the daily run ----

    use crate::activity::{ActivityClient, TodayState};
    use crate::subsonic::{Client, ServiceAuth};
    use serde_json::Value;
    use std::sync::{Arc, Mutex};

    const DATE: &str = "2026-12-08";

    fn playlist(id: &str, owner: &str, comment: Option<&str>) -> Playlist {
        Playlist { id: id.into(), name: "Today".into(), song_count: None, duration: None, owner: Some(owner.into()), cover_art: None, comment: comment.map(Into::into) }
    }

    #[test]
    fn the_playlist_step_follows_the_state() {
        let (t, p) = (playlist("t1", "alice", Some(MARK_TODAY)), playlist("p1", "alice", None));
        let both = [t.clone(), p.clone()];
        let state = |songs: bool, id: Option<&str>, written: Option<&str>| TodayState { songs: songs.then(|| vec!["s1".into()]), candidates: vec![], recent: vec![], playlist: id.map(Into::into), written: written.map(Into::into) };
        let step = |share, today: TodayState, mine: &[Playlist]| playlist_step(share, &today, mine, DATE);
        assert_eq!(step(false, state(true, Some("t1"), Some(DATE)), &both), Step::Remove(vec!["t1".into()]));
        assert_eq!(step(false, state(true, None, None), std::slice::from_ref(&p)), Step::Keep);
        assert_eq!(step(true, state(false, None, None), std::slice::from_ref(&t)), Step::Keep);
        assert_eq!(step(true, state(true, None, None), std::slice::from_ref(&p)), Step::Create);
        assert_eq!(step(true, state(true, None, None), std::slice::from_ref(&t)), Step::Adopt("t1".into()));
        assert_eq!(step(true, state(true, Some("gone"), Some(DATE)), std::slice::from_ref(&p)), Step::Create);
        assert_eq!(step(true, state(true, Some("gone"), Some(DATE)), std::slice::from_ref(&t)), Step::Adopt("t1".into()));
        assert_eq!(step(true, state(true, Some("t1"), None), std::slice::from_ref(&t)), Step::Replace("t1".into()));
        assert_eq!(step(true, state(true, Some("t1"), Some("2026-12-07")), std::slice::from_ref(&t)), Step::Replace("t1".into()));
        assert_eq!(step(true, state(true, Some("t1"), Some(DATE)), std::slice::from_ref(&t)), Step::Keep);
        // A recorded playlist that lost its mark (renamed or edited in another app) is the user's own now: never overwritten.
        assert_eq!(step(true, state(true, Some("p1"), Some("2026-12-07")), std::slice::from_ref(&p)), Step::Create);
        assert_eq!(step(true, state(true, Some("p1"), Some("2026-12-07")), &both), Step::Adopt("t1".into()));
        // A device a day behind never overwrites.
        assert_eq!(step(true, state(true, Some("t1"), Some("2026-12-09")), std::slice::from_ref(&t)), Step::Keep);
    }

    type Log = Arc<Mutex<Vec<String>>>;

    /// Both servers on this machine. Each route is the start of a request ("GET /rest/ping") and its answers in turn,
    /// the last one repeating; `null` is a server error. Music server answers are wrapped as it wraps them.
    async fn world(routes: Vec<(&'static str, Vec<Value>)>) -> (Client, ActivityClient, Log) {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let log: Log = Arc::default();
        let seen = log.clone();
        std::thread::spawn(move || {
            let mut routes = routes;
            routes.push(("POST /activity/v1/login", vec![json!({"session": "t", "expires_at": 9})]));
            for stream in listener.incoming() {
                let mut reader = BufReader::new(stream.unwrap());
                let (mut line, mut header, mut length) = (String::new(), String::new(), 0usize);
                reader.read_line(&mut line).unwrap();
                while reader.read_line(&mut header).unwrap() > 2 {
                    if let Some(n) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    header.clear();
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                seen.lock().unwrap().push(format!("{} {}", line.trim_end_matches(" HTTP/1.1\r\n"), String::from_utf8_lossy(&body)));
                let (status, answer) = match routes.iter_mut().find(|(start, _)| line.starts_with(start)) {
                    None => (404, String::new()),
                    Some((start, answers)) => match if answers.len() > 1 { answers.remove(0) } else { answers[0].clone() } {
                        Value::Null => (500, String::new()),
                        mut answer => {
                            if start.contains("/rest/") {
                                answer["status"] = json!("ok");
                                answer = json!({ "subsonic-response": answer });
                            }
                            (200, answer.to_string())
                        }
                    },
                };
                let _ = write!(reader.get_mut(), "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", answer.len());
            }
        });
        let server = Client::new(&address, "alice", "pw").unwrap();
        let mut service = ActivityClient::new(&address).unwrap();
        service.login(&ServiceAuth { server: "127.0.0.1".into(), user: "alice".into(), token: "t".into(), salt: "s".into() }).await.unwrap();
        (server, service, log)
    }

    fn state(share: bool, songs: Option<&[&str]>, playlist: Option<&str>, written: Option<&str>) -> Value {
        json!({"share": share, "listened": null, "today": {"songs": songs, "candidates": [], "recent": [], "playlist": playlist, "written": written}})
    }

    fn usual(mixes: Vec<Value>, playlists: Value) -> Vec<(&'static str, Vec<Value>)> {
        vec![
            ("GET /activity/v1/health", vec![json!({"version": "0.7.0"})]),
            ("GET /rest/ping", vec![json!({"type": "navidrome"})]),
            ("GET /activity/v1/mixes?date=2026-12-08", mixes),
            ("GET /rest/getPlaylists", vec![json!({"playlists": {"playlist": playlists}})]),
        ]
    }

    fn held(id: &str, songs: &[&str]) -> Value {
        json!({"playlist": {"id": id, "name": "Today", "owner": "alice", "comment": MARK_TODAY,
            "entry": songs.iter().map(|s| json!({"id": s, "title": s})).collect::<Vec<_>>()}})
    }

    fn mine(id: &str) -> Value {
        json!({"id": id, "name": "Today", "owner": "alice", "comment": MARK_TODAY})
    }

    async fn run(server: &Client, service: &ActivityClient, songs: &[Song], may_read: bool) -> Result<Outcome, RunError> {
        run_today(Run { server, service, me: "alice", songs, avoided: &|s: &Song| s.id == "avoided", date: DATE, seed: 1, may_read, name: "Today" }).await
    }

    fn asked(log: &Log, start: &str) -> Vec<String> {
        log.lock().unwrap().iter().filter(|l| l.starts_with(start)).cloned().collect()
    }

    fn done(outcome: Outcome) -> (String, Vec<String>) {
        match outcome {
            Outcome::Done(Some(p)) => (p.playlist.id, p.song_ids),
            other => panic!("{other:?}"),
        }
    }

    /// The desktop runs it as a task, which has to be `Send`.
    #[allow(dead_code)]
    fn the_run_can_move_between_threads(run: Run<'static>) {
        fn send<T: Send>(_: T) {}
        send(run_today(run));
    }

    #[tokio::test]
    async fn a_list_the_other_device_wrote_is_returned() {
        let mut routes = usual(vec![state(true, Some(&["s1", "s2"]), Some("t1"), Some(DATE))], json!([mine("t1")]));
        routes.push(("GET /rest/getPlaylist?", vec![held("t1", &["s1", "s2"])]));
        let (server, service, log) = world(routes).await;
        let outcome = run(&server, &service, &[], true).await.unwrap();
        assert_eq!(done(outcome), ("t1".into(), vec!["s1".into(), "s2".into()]));
        for writing in ["PUT ", "GET /rest/createPlaylist", "GET /rest/updatePlaylist", "GET /rest/deletePlaylist", "GET /rest/search3"] {
            assert!(asked(&log, writing).is_empty(), "{writing}");
        }
    }

    #[tokio::test]
    async fn the_first_run_of_a_day_picks_writes_and_reports() {
        let mut routes = usual(vec![state(true, None, None, None), state(true, None, None, None)], json!([]));
        routes.extend([
            ("GET /rest/search3", vec![json!({"searchResult3": {"song": [{"id": "old", "artistId": "x", "playCount": 3}]}})]),
            ("PUT /activity/v1/mixes/listening", vec![json!({})]),
            ("PUT /activity/v1/mixes/today", vec![json!({"songs": ["new", "avoided", "unknown"]})]),
            ("GET /rest/createPlaylist?", vec![json!({"playlist": {"id": "p2"}})]),
            ("GET /rest/updatePlaylist", vec![json!({})]),
            ("PUT /activity/v1/mixes/playlist", vec![json!({"playlist": "p2"})]),
            ("PUT /activity/v1/mixes/written", vec![json!({})]),
            ("GET /rest/getPlaylist?", vec![held("p2", &["new"])]),
        ]);
        let (server, service, log) = world(routes).await;
        let songs = [song("old", "x"), song("new", "x"), song("avoided", "y")];
        assert_eq!(done(run(&server, &service, &songs, true).await.unwrap()).0, "p2");
        assert!(asked(&log, "PUT /activity/v1/mixes/listening")[0].contains(r#""song":"old""#));
        assert!(asked(&log, "PUT /activity/v1/mixes/today")[0].contains(r#""songs":["new"]"#));
        // Written without what this device avoids or does not know.
        let made = &asked(&log, "GET /rest/createPlaylist")[0];
        assert!(made.contains("songId=new") && !made.contains("songId=avoided") && !made.contains("songId=unknown"), "{made}");
        assert!(asked(&log, "GET /rest/updatePlaylist")[0].contains("public=false&comment=vizamba%3Amix%3Atoday"));
        assert_eq!(asked(&log, "PUT /activity/v1/mixes/written").len(), 1);
    }

    #[tokio::test]
    async fn what_is_left_out_of_a_huge_history_still_counts_as_heard() {
        let page = |from: usize, n: usize| {
            let songs: Vec<_> = (from..from + n).map(|i| json!({"id": format!("h{i}"), "playCount": 5})).collect();
            json!({"searchResult3": {"song": songs}})
        };
        // One song more than the service takes, and it is the least played.
        let mut pages: Vec<Value> = (0..MAX_HEARD / 500).map(|p| page(p * 500, 500)).collect();
        pages.push(json!({"searchResult3": {"song": [{"id": "light", "playCount": 1}]}}));
        let mut routes = usual(vec![state(true, None, None, None)], json!([]));
        routes.extend([
            ("GET /rest/search3", pages),
            ("PUT /activity/v1/mixes/listening", vec![json!({})]),
            ("PUT /activity/v1/mixes/today", vec![Value::Null]),
        ]);
        let (server, service, log) = world(routes).await;
        let _ = run(&server, &service, &[song("light", "x"), song("new", "y")], true).await;
        assert!(!asked(&log, "PUT /activity/v1/mixes/listening")[0].contains(r#""light""#));
        let offered = &asked(&log, "PUT /activity/v1/mixes/today")[0];
        assert!(offered.contains(r#""songs":["new"]"#), "{offered}");
    }

    #[tokio::test]
    async fn losing_the_race_deletes_what_was_just_made() {
        let mut routes = usual(vec![state(true, Some(&["s1"]), None, None)], json!([]));
        routes.extend([
            ("GET /rest/createPlaylist?", vec![json!({"playlist": {"id": "p2"}})]),
            ("GET /rest/updatePlaylist", vec![json!({})]),
            ("PUT /activity/v1/mixes/playlist", vec![json!({"playlist": "p1"})]),
            ("GET /rest/deletePlaylist", vec![json!({})]),
            ("GET /rest/getPlaylist?", vec![held("p1", &["s1"])]),
        ]);
        let (server, service, log) = world(routes).await;
        assert_eq!(done(run(&server, &service, &[song("s1", "x")], true).await.unwrap()).0, "p1");
        assert!(asked(&log, "GET /rest/deletePlaylist")[0].contains("id=p2"));
        assert!(asked(&log, "PUT /activity/v1/mixes/written").is_empty());
    }

    #[tokio::test]
    async fn a_playlist_that_cannot_be_hidden_is_not_left_behind() {
        let mut routes = usual(vec![state(true, Some(&["s1"]), None, None)], json!([]));
        routes.extend([
            ("GET /rest/createPlaylist?", vec![json!({"playlist": {"id": "p2"}})]),
            ("GET /rest/updatePlaylist", vec![Value::Null]),
            ("GET /rest/deletePlaylist", vec![json!({})]),
        ]);
        let (server, service, log) = world(routes).await;
        assert!(run(&server, &service, &[song("s1", "x")], true).await.is_err());
        assert!(asked(&log, "GET /rest/deletePlaylist")[0].contains("id=p2"));
        assert!(asked(&log, "PUT ").is_empty());
    }

    #[tokio::test]
    async fn an_old_playlist_is_filled_again() {
        let mut routes = usual(vec![state(true, Some(&["s1"]), Some("t1"), Some("2026-12-07"))], json!([mine("t1")]));
        routes.extend([
            ("GET /rest/createPlaylist?", vec![json!({})]),
            ("PUT /activity/v1/mixes/written", vec![json!({})]),
            ("GET /rest/getPlaylist?", vec![held("t1", &["s1"])]),
        ]);
        let (server, service, log) = world(routes).await;
        assert_eq!(done(run(&server, &service, &[song("s1", "x")], true).await.unwrap()).0, "t1");
        assert!(asked(&log, "GET /rest/createPlaylist")[0].contains("playlistId=t1&songId=s1"));
        assert_eq!(asked(&log, "PUT /activity/v1/mixes/written").len(), 1);
    }

    #[tokio::test]
    async fn sharing_switched_off_elsewhere_removes_only_my_mix() {
        let others = json!([mine("t1"), {"id": "b1", "name": "Today", "owner": "bob", "comment": MARK_TODAY}, {"id": "p1", "name": "Road", "owner": "alice"}]);
        let mut routes = usual(vec![state(false, None, None, None)], others);
        routes.push(("GET /rest/deletePlaylist", vec![json!({})]));
        let (server, service, log) = world(routes).await;
        assert!(matches!(run(&server, &service, &[], true).await.unwrap(), Outcome::Off));
        let deleted = asked(&log, "GET /rest/deletePlaylist");
        assert!(deleted.len() == 1 && deleted[0].contains("id=t1"), "{deleted:?}");
        assert!(asked(&log, "GET /rest/search3").is_empty());
    }

    #[tokio::test]
    async fn nothing_is_read_or_sent_when_reading_has_to_wait_or_fails() {
        let mut routes = usual(vec![state(true, None, None, None)], json!([]));
        routes.push(("GET /rest/search3", vec![Value::Null]));
        let (server, service, log) = world(routes).await;
        assert!(matches!(run(&server, &service, &[], false).await.unwrap(), Outcome::Waiting));
        assert!(asked(&log, "GET /rest/search3").is_empty());
        assert!(run(&server, &service, &[], true).await.is_err());
        assert!(asked(&log, "PUT ").is_empty());
    }

    #[tokio::test]
    async fn an_old_service_or_another_server_is_said() {
        let (server, service, _) = world(vec![("GET /activity/v1/health", vec![json!({"version": "0.6.0"})])]).await;
        assert!(matches!(run(&server, &service, &[], true).await.unwrap(), Outcome::Unsupported(Reason::ServiceTooOld)));
        let (server, service, log) = world(vec![("GET /activity/v1/health", vec![json!({"version": "0.7.0"})]), ("GET /rest/ping", vec![json!({"type": "gonic"})])]).await;
        assert!(matches!(run(&server, &service, &[], true).await.unwrap(), Outcome::Unsupported(Reason::NotNavidrome)));
        assert!(asked(&log, "GET /activity/v1/mixes").is_empty());
    }

    #[tokio::test]
    async fn switching_off_deletes_what_the_service_names() {
        // "kept" no longer carries the mark: the user has made it their own playlist.
        let listed = json!({"playlists": {"playlist": [mine("t1"), {"id": "kept", "name": "Road", "owner": "alice"}]}});
        let (server, service, log) = world(vec![("PUT /activity/v1/mixes/share", vec![json!({"playlists": ["t1", "kept"]})]), ("GET /rest/getPlaylists", vec![listed]), ("GET /rest/deletePlaylist", vec![json!({})])]).await;
        switch(&server, &service, false).await.unwrap();
        assert!(asked(&log, "PUT /activity/v1/mixes/share")[0].contains(r#"{"on":false}"#));
        let deleted = asked(&log, "GET /rest/deletePlaylist");
        assert!(deleted.len() == 1 && deleted[0].contains("id=t1"), "{deleted:?}");
    }
}
