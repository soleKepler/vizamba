//! The whole library held in memory: instant browsing, and search-as-you-type.
//!
//! It is built from the database at start-up and again after each sync. A library of
//! 100,000 songs is a few tens of megabytes, which is nothing next to the speed gained.

use std::collections::{HashMap, HashSet};

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::local::is_local;
use crate::model::{Album, AlbumDetail, Artist, Counts, Genre, PlaylistContents, SearchResult, Song};

pub struct LibrarySnapshot {
    /// A to Z by name.
    pub artists: Vec<Artist>,
    /// By artist, then year, then name.
    pub albums: Vec<Album>,
    /// A to Z by title.
    pub songs: Vec<Song>,
    /// A to Z; songs without a genre come last under the name "".
    pub genres: Vec<Genre>,
    pub playlists: Vec<PlaylistContents>,
    /// Ids of the favourite songs.
    pub favourites: HashSet<String>,
    pub counts: Counts,
    /// Seconds since the Unix epoch.
    pub last_sync: Option<i64>,
    album_pos: HashMap<String, usize>,
    song_pos: HashMap<String, usize>,
    /// Song positions (in `songs`) of each album, in disc and track order.
    album_songs: HashMap<String, Vec<usize>>,
    artist_hay: Vec<String>,
    album_hay: Vec<String>,
    song_hay: Vec<String>,
    /// Local song id -> the file it is.
    local_keys: HashMap<String, String>,
    /// Local songs kept out of the library's lists: found by id only.
    aside: HashMap<String, Song>,
    /// Album id -> when it was added, and whether the listed songs of this device are part of it.
    added: HashMap<String, (i64, bool)>,
}

impl std::fmt::Debug for LibrarySnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibrarySnapshot").field("counts", &self.counts).field("last_sync", &self.last_sync).finish_non_exhaustive()
    }
}

fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// Below this many items one thread is faster than starting several.
const PARALLEL_FROM: usize = 20_000;

/// Cut `scored` down to its `limit` best, best first: highest score first, ties in the library's own (alphabetical)
/// order. Only those few are sorted: a short word can match half a library.
fn keep_best(scored: &mut Vec<(u32, usize)>, limit: usize) {
    let order = |a: &(u32, usize), b: &(u32, usize)| b.0.cmp(&a.0).then(a.1.cmp(&b.1));
    if limit == 0 {
        scored.clear();
        return;
    }
    if scored.len() > limit {
        scored.select_nth_unstable_by(limit - 1, order);
        scored.truncate(limit);
    }
    scored.sort_by(order);
}

/// `make` for every item, in order, spread over the machine's cores when there are many items (folding the text of a
/// huge library is the longest part of loading it).
fn folded_in_parallel<T: Sync>(items: &[T], make: impl Fn(&T) -> String + Sync) -> Vec<String> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(8);
    if items.len() < PARALLEL_FROM || threads < 2 {
        return items.iter().map(&make).collect();
    }
    let chunk = items.len().div_ceil(threads);
    let make = &make;
    std::thread::scope(|scope| {
        let parts: Vec<_> = items.chunks(chunk).map(|part| scope.spawn(move || part.iter().map(make).collect::<Vec<String>>())).collect();
        parts.into_iter().flat_map(|p| p.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

impl LibrarySnapshot {
    pub fn build(
        mut artists: Vec<Artist>,
        mut albums: Vec<Album>,
        mut songs: Vec<Song>,
        playlists: Vec<PlaylistContents>,
        favourites: HashSet<String>,
        last_sync: Option<i64>,
    ) -> LibrarySnapshot {
        // The lower-case key is made once for each item (not again at every comparison): at 500 000 songs that is
        // the difference between 10 million small strings and 500 000.
        artists.sort_by_cached_key(|a| lower(&a.name));
        albums.sort_by_cached_key(|a| (lower(a.artist.as_deref().unwrap_or("")), a.year, lower(&a.name)));
        songs.sort_by_cached_key(|s| lower(&s.title));

        let mut genre_counts: HashMap<String, u32> = HashMap::new();
        for s in &songs {
            *genre_counts.entry(s.genre_key().to_string()).or_default() += 1;
        }
        let mut genres: Vec<Genre> =
            genre_counts.into_iter().map(|(name, song_count)| Genre { name, song_count }).collect();
        // A to Z, with "no genre" last.
        genres.sort_by_key(|g| (g.name.is_empty(), lower(&g.name)));

        let album_pos = albums.iter().enumerate().map(|(i, a)| (a.id.clone(), i)).collect();
        let song_pos = songs.iter().enumerate().map(|(i, s)| (s.id.clone(), i)).collect();
        let mut album_songs: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, s) in songs.iter().enumerate() {
            album_songs.entry(s.album_id.clone().unwrap_or_default()).or_default().push(i);
        }
        for list in album_songs.values_mut() {
            // In an album holding files of this device, a song without a disc number is on the first disc (files
            // often leave it out) and a file without a track number comes after the numbered songs. An album of
            // the server alone keeps its order.
            let first_disc = u32::from(list.iter().any(|&i| crate::is_local(&songs[i].id)));
            list.sort_by_key(|&i| {
                let s = &songs[i];
                (s.disc_number.unwrap_or(first_disc), crate::is_local(&s.id) && s.track.is_none(), s.track.unwrap_or(0), lower(&s.title))
            });
        }

        let artist_hay = folded_in_parallel(&artists, |a| crate::textmatch::fold(&a.name));
        let album_hay = folded_in_parallel(&albums, |a| crate::textmatch::fold(&format!("{} {}", a.name, a.artist.as_deref().unwrap_or(""))));
        let song_hay = folded_in_parallel(&songs, |s| crate::textmatch::fold(&format!("{} {} {}", s.title, s.artist.as_deref().unwrap_or(""), s.album.as_deref().unwrap_or(""))));

        let counts = Counts { artists: artists.len() as u32, albums: albums.len() as u32, songs: songs.len() as u32 };
        LibrarySnapshot {
            artists,
            albums,
            songs,
            genres,
            playlists,
            favourites,
            counts,
            last_sync,
            album_pos,
            song_pos,
            album_songs,
            artist_hay,
            album_hay,
            song_hay,
            local_keys: HashMap::new(),
            aside: HashMap::new(),
            added: HashMap::new(),
        }
    }

    /// Note when the albums were added: the server's date of each, and the file time of each
    /// listed song of this device (`files`, by song id). An album is as new as its newest part.
    pub fn with_added(mut self, server: HashMap<String, i64>, files: &HashMap<String, i64>) -> LibrarySnapshot {
        self.added = server.into_iter().filter(|(id, _)| self.album_pos.contains_key(id)).map(|(id, at)| (id, (at, false))).collect();
        for (song, &at) in files {
            let Some(album) = self.song_pos.get(song).and_then(|&i| self.songs[i].album_id.clone()) else { continue };
            let entry = self.added.entry(album).or_insert((at, true));
            *entry = (entry.0.max(at), true);
        }
        self
    }

    /// The dated albums, newest first: the album, when it was added, and whether music of this device is in it.
    pub fn recently_added(&self) -> Vec<(&Album, i64, bool)> {
        let mut out: Vec<(&Album, i64, bool)> = self.albums.iter().filter_map(|a| self.added.get(&a.id).map(|&(at, here)| (a, at, here))).collect();
        out.sort_by_key(|(a, at, _)| (std::cmp::Reverse(*at), lower(&a.name)));
        out
    }

    /// A song of the library's lists: unlike `song`, not one kept apart.
    pub fn listed(&self, id: &str) -> Option<&Song> {
        self.song_pos.get(id).map(|&i| &self.songs[i])
    }

    /// The songs these ids are, those kept apart among them, A to Z by title. An id the library
    /// does not know (its file left, or the server added it since the last sync) is left out.
    pub fn favourite_songs(&self, ids: &HashSet<String>) -> Vec<&Song> {
        let mut out: Vec<&Song> = self.songs.iter().filter(|s| ids.contains(&s.id)).chain(self.aside.values().filter(|s| ids.contains(&s.id))).collect();
        out.sort_by_key(|s| (lower(&s.title), s.id.clone()));
        out
    }

    /// Note which files the local songs are, and keep `aside` reachable by id alone.
    pub(crate) fn with_local(mut self, keys: HashMap<String, String>, aside: Vec<Song>) -> LibrarySnapshot {
        self.local_keys = keys;
        self.aside = aside.into_iter().map(|s| (s.id.clone(), s)).collect();
        self
    }

    /// The file a local song is (a path on the computer, an address on the phone).
    pub fn local_key(&self, id: &str) -> Option<&str> {
        self.local_keys.get(id).map(String::as_str)
    }

    /// Is all of this artist's music on this device? The server has no part in a local id.
    pub fn local_only_artist(&self, id: &str) -> bool {
        is_local(id)
    }

    /// Is all of this album on this device?
    pub fn local_only_album(&self, id: &str) -> bool {
        is_local(id)
    }

    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
    }

    pub fn song(&self, id: &str) -> Option<&Song> {
        self.song_pos.get(id).map(|&i| &self.songs[i]).or_else(|| self.aside.get(id))
    }

    pub fn album(&self, id: &str) -> Option<&Album> {
        self.album_pos.get(id).map(|&i| &self.albums[i])
    }

    /// An album with its songs in disc and track order.
    pub fn album_detail(&self, id: &str) -> Option<AlbumDetail> {
        let album = self.album(id)?.clone();
        let songs = self.album_songs.get(id).map(|v| v.iter().map(|&i| self.songs[i].clone()).collect()).unwrap_or_default();
        Some(AlbumDetail { album, songs })
    }

    pub fn albums_of_artist(&self, artist_id: &str) -> Vec<&Album> {
        let mut v: Vec<&Album> = self.albums.iter().filter(|a| a.artist_id.as_deref() == Some(artist_id)).collect();
        v.sort_by_key(|a| (std::cmp::Reverse(a.year), lower(&a.name))); // newest first
        v
    }

    /// Albums with at least one song of this genre ("" = songs without a genre).
    pub fn albums_in_genre(&self, genre: &str) -> Vec<&Album> {
        let wanted: HashSet<&str> =
            self.songs.iter().filter(|s| s.genre_key() == genre).filter_map(|s| s.album_id.as_deref()).collect();
        self.albums.iter().filter(|a| wanted.contains(a.id.as_str())).collect()
    }

    /// Fuzzy search over artist, album and song names (an album also matches its artist, and a
    /// song its artist and album), best matches first.
    pub fn search(&self, query: &str, limit: usize) -> SearchResult {
        // Text and query are folded the same way (case, accents and marks, ß and ss, İ and ı, ...), whatever the language.
        let query = crate::textmatch::fold(query.trim());
        if query.is_empty() {
            return SearchResult::default();
        }
        let pattern = Pattern::parse(&query, CaseMatching::Ignore, Normalization::Never);
        let score_part = |hay: &[String], first: usize| -> Vec<(u32, usize)> {
            let mut matcher = Matcher::new(Config::DEFAULT);
            let mut buf = Vec::new();
            let mut scored: Vec<(u32, usize)> = hay.iter().enumerate().filter_map(|(i, h)| pattern.score(Utf32Str::new(h, &mut buf), &mut matcher).map(|s| (s, first + i))).collect();
            keep_best(&mut scored, limit);
            scored
        };
        let best = |hay: &[String]| -> Vec<usize> {
            // A big library is scored on every core (500 000 songs take 40 ms on one, a typed letter should not
            // wait for that); a small one on this thread.
            let threads = std::thread::available_parallelism().map_or(1, usize::from).min(8);
            let mut scored: Vec<(u32, usize)> = if hay.len() < PARALLEL_FROM || threads < 2 {
                score_part(hay, 0)
            } else {
                let chunk = hay.len().div_ceil(threads);
                let score_part = &score_part;
                std::thread::scope(|scope| {
                    let parts: Vec<_> = hay.chunks(chunk).enumerate().map(|(n, part)| scope.spawn(move || score_part(part, n * chunk))).collect();
                    parts.into_iter().flat_map(|p| p.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
                })
            };
            keep_best(&mut scored, limit);
            scored.into_iter().map(|(_, i)| i).collect()
        };
        SearchResult {
            artists: best(&self.artist_hay).into_iter().map(|i| self.artists[i].clone()).collect(),
            albums: best(&self.album_hay).into_iter().map(|i| self.albums[i].clone()).collect(),
            songs: best(&self.song_hay).into_iter().map(|i| self.songs[i].clone()).collect(),
        }
    }
}

/// Recently added: a server's newest albums as it lists them now, with this device's music among them by date. A listed
/// album with no date anywhere arrived after the last sync, so it stays at the front. Without the server's list this is
/// what this device knows. `mine` is `LibrarySnapshot::recently_added`; only what `keep` lets through is shown.
pub fn mix_recent<'a>(live: &'a [Album], live_added: &HashMap<String, i64>, mine: impl Iterator<Item = (&'a Album, i64, bool)>, keep: impl Fn(&Album) -> bool, limit: usize) -> Vec<&'a Album> {
    if live.is_empty() {
        return mine.map(|(a, ..)| a).filter(|a| keep(a)).take(limit).collect();
    }
    let mine: Vec<_> = mine.collect();
    let mut seen = std::collections::HashSet::new();
    let known: HashMap<&str, i64> = mine.iter().map(|&(a, at, _)| (a.id.as_str(), at)).collect();
    let mut rows: Vec<(i64, &Album)> = Vec::new();
    for a in live {
        if seen.insert(a.id.as_str()) {
            rows.push((live_added.get(&a.id).copied().max(known.get(a.id.as_str()).copied()).unwrap_or(i64::MAX), a));
        }
    }
    // Only what holds music of this device joins: anything else the server no longer lists is not brought back.
    rows.extend(mine.iter().filter(|&&(a, _, here)| here && seen.insert(a.id.as_str())).map(|&(a, at, _)| (at, a)));
    rows.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    rows.into_iter().map(|(_, a)| a).filter(|a| keep(a)).take(limit).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn artist(id: &str, name: &str) -> Artist {
        Artist { id: id.into(), name: name.into(), album_count: None, cover_art: None }
    }

    pub(crate) fn album(id: &str, name: &str, artist: &str, artist_id: &str, year: u32) -> Album {
        Album {
            id: id.into(),
            name: name.into(),
            artist: Some(artist.into()),
            artist_id: Some(artist_id.into()),
            year: Some(year),
            song_count: Some(2),
            duration: Some(400),
            cover_art: Some(format!("al-{id}")),
            artists: Vec::new(),
        }
    }

    pub(crate) fn song(id: &str, title: &str, album: &str, album_id: &str, artist: &str, track: u32) -> Song {
        Song {
            id: id.into(),
            title: title.into(),
            album: Some(album.into()),
            album_id: Some(album_id.into()),
            artist: Some(artist.into()),
            artist_id: None,
            track: Some(track),
            disc_number: Some(1),
            year: None,
            genre: None,
            duration: Some(200),
            cover_art: None,
            suffix: Some("flac".into()),
            bit_rate: None,
            size: None,
            replay_gain: None,
            artists: Vec::new(),
            user_rating: None,
        }
    }

    pub(crate) fn sample() -> LibrarySnapshot {
        let mut s1 = song("s1", "Night Drive", "Neon Hours", "al1", "Aurora Lane", 1);
        s1.genre = Some("Synthwave".into());
        let mut s2 = song("s2", "Forty Floors", "Neon Hours", "al1", "Aurora Lane", 2);
        s2.genre = Some("Synthwave".into());
        let s3 = song("s3", "Static Bloom", "Dry Ice", "al3", "Halden", 1);
        LibrarySnapshot::build(
            vec![artist("ar1", "Aurora Lane"), artist("ar2", "björk"), artist("ar3", "Halden")],
            vec![
                album("al1", "Neon Hours", "Aurora Lane", "ar1", 2021),
                album("al2", "Afterglow", "Aurora Lane", "ar1", 2023),
                album("al3", "Dry Ice", "Halden", "ar3", 2019),
            ],
            vec![s2, s1, s3],
            vec![],
            ["s1".to_string()].into(),
            Some(1_700_000_000),
        )
    }

    #[test]
    fn keeping_the_best_scores_sorts_only_what_it_keeps() {
        let mut scored = vec![(5, 3), (9, 7), (9, 2), (1, 0), (5, 1), (7, 9)];
        keep_best(&mut scored, 4);
        // Highest first, a tie in the library's own order.
        assert_eq!(scored, [(9, 2), (9, 7), (7, 9), (5, 1)]);
        let mut few = vec![(1, 4), (2, 5)];
        keep_best(&mut few, 10);
        assert_eq!(few, [(2, 5), (1, 4)]);
        let mut none = vec![(1, 4)];
        keep_best(&mut none, 0);
        assert!(none.is_empty());
    }

    /// A library big enough to be searched on several cores finds exactly what searching on one finds, in the same order.
    #[test]
    fn a_big_library_is_searched_the_same_way_as_a_small_one() {
        let words = ["Love", "Night", "River", "Fire", "Ghost", "Silver", "Café", "Storm"];
        let n = PARALLEL_FROM + 5_000;
        let songs: Vec<Song> = (0..n)
            .map(|i| song(&format!("s{i}"), &format!("{} {} {}", words[i % 8], words[(i / 8) % 8], i), "An album", "al1", "An artist", 1))
            .collect();
        let big = LibrarySnapshot::build(vec![], vec![], songs.clone(), vec![], HashSet::new(), None);
        let found = big.search("cafe night", 30).songs;
        assert_eq!(found.len(), 30);
        // The same scoring done in one piece, by hand.
        let pattern = Pattern::parse("cafe night", CaseMatching::Ignore, Normalization::Never);
        let mut matcher = Matcher::new(Config::DEFAULT);
        let mut buf = Vec::new();
        let mut want: Vec<(u32, usize)> = big.song_hay.iter().enumerate().filter_map(|(i, h)| pattern.score(Utf32Str::new(h, &mut buf), &mut matcher).map(|s| (s, i))).collect();
        want.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let want: Vec<&str> = want.iter().take(30).map(|&(_, i)| big.songs[i].id.as_str()).collect();
        assert_eq!(found.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), want);
        // The folded text of every song is in step with the sorted list (the parts were put back in order).
        assert_eq!(big.song_hay.len(), n);
        assert!(big.song_hay.iter().zip(&big.songs).step_by(997).all(|(h, s)| *h == crate::textmatch::fold(&format!("{} {} {}", s.title, s.artist.as_deref().unwrap_or(""), s.album.as_deref().unwrap_or("")))));
    }

    #[test]
    fn a_file_without_a_disc_or_track_number_does_not_jump_ahead_in_a_shared_album() {
        let first = song("s1", "One", "Neon Hours", "al1", "Aurora Lane", 1);
        let mut other_disc = song("s9", "Disc Two", "Neon Hours", "al1", "Aurora Lane", 1);
        other_disc.disc_number = Some(2);
        let mut tagged = song("local:s:a", "Eleventh", "Neon Hours", "al1", "Aurora Lane", 11);
        tagged.disc_number = None;
        let mut untagged = song("local:s:b", "A memo", "Neon Hours", "al1", "Aurora Lane", 0);
        untagged.disc_number = None;
        untagged.track = None;
        let s = LibrarySnapshot::build(vec![artist("ar1", "Aurora Lane")], vec![album("al1", "Neon Hours", "Aurora Lane", "ar1", 2021)], vec![untagged, other_disc, tagged, first], vec![], Default::default(), None);
        let order: Vec<String> = s.album_detail("al1").unwrap().songs.into_iter().map(|s| s.id).collect();
        assert_eq!(order, ["s1", "local:s:a", "local:s:b", "s9"]);
    }

    #[test]
    fn an_album_of_the_server_alone_keeps_its_order() {
        let first = song("s1", "Numbered", "Neon Hours", "al1", "Aurora Lane", 1);
        let mut bare = song("s2", "No disc", "Neon Hours", "al1", "Aurora Lane", 5);
        bare.disc_number = None;
        let s = LibrarySnapshot::build(vec![artist("ar1", "Aurora Lane")], vec![album("al1", "Neon Hours", "Aurora Lane", "ar1", 2021)], vec![first, bare], vec![], Default::default(), None);
        let order: Vec<String> = s.album_detail("al1").unwrap().songs.into_iter().map(|s| s.id).collect();
        assert_eq!(order, ["s2", "s1"], "as before local music: a missing disc number comes first");
    }

    #[test]
    fn lists_are_sorted_and_counted() {
        let s = sample();
        assert_eq!(s.counts, Counts { artists: 3, albums: 3, songs: 3 });
        assert_eq!(s.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Aurora Lane", "björk", "Halden"]);
        assert_eq!(s.songs.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["Forty Floors", "Night Drive", "Static Bloom"]);
        assert_eq!(
            s.genres,
            vec![Genre { name: "Synthwave".into(), song_count: 2 }, Genre { name: String::new(), song_count: 1 }]
        );
        assert!(s.favourites.contains("s1"));
        assert_eq!(s.song("s3").map(|x| x.title.as_str()), Some("Static Bloom"));
        assert!(s.song("zz").is_none());
    }

    #[test]
    fn albums_carry_their_songs_in_track_order() {
        let s = sample();
        let d = s.album_detail("al1").unwrap();
        assert_eq!(d.songs.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), ["Night Drive", "Forty Floors"]);
        assert!(s.album_detail("nope").is_none());
        assert_eq!(s.albums_of_artist("ar1").iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Afterglow", "Neon Hours"]);
        assert_eq!(s.albums_in_genre("Synthwave").len(), 1);
        assert_eq!(s.albums_in_genre("").len(), 1); // the album with the untagged song
    }

    #[test]
    fn search_ignores_case_accents_and_marks_in_any_script() {
        let artists = vec![artist("a1", "Sezen Aksu"), artist("a2", "Fairuz"), artist("a3", "Beyoncé")];
        let albums = vec![album("al1", "Gülümse", "Sezen Aksu", "a1", 1991)];
        let songs = vec![
            song("s1", "Işık", "Gülümse", "al1", "Sezen Aksu", 1),
            song("s2", "مرحبا", "x", "al2", "Fairuz", 1),
            song("s3", "Straße", "x", "al3", "Beyoncé", 1),
            song("s4", "夜空に輝く星", "x", "al4", "Someone", 1),
        ];
        let s = LibrarySnapshot::build(artists, albums, songs, Vec::new(), HashSet::new(), None);
        assert_eq!(s.search("ISIK", 5).songs[0].title, "Işık");
        assert_eq!(s.search("gulumse", 5).albums[0].name, "Gülümse");
        assert_eq!(s.search("مَرْحَبًا", 5).songs[0].title, "مرحبا");
        assert_eq!(s.search("STRASSE", 5).songs[0].title, "Straße");
        assert_eq!(s.search("beyonce", 5).artists[0].name, "Beyoncé");
        assert_eq!(s.search("輝く", 5).songs.len(), 1);
    }

    #[test]
    fn search_is_fuzzy_ranked_and_case_insensitive() {
        let s = sample();
        let r = s.search("nght drv", 10); // missing letters still find "Night Drive"
        assert_eq!(r.songs.first().map(|x| x.title.as_str()), Some("Night Drive"));
        let r = s.search("HALDEN", 10);
        assert_eq!((r.artists.len(), r.albums.len(), r.songs.len()), (1, 1, 1));
        let r = s.search("neon", 10);
        assert_eq!(r.albums[0].name, "Neon Hours");
        assert_eq!(r.songs.len(), 2); // songs on that album
        assert!(s.search("zzzzqx", 10).songs.is_empty());
        assert_eq!(s.search("", 10), SearchResult::default());
        assert_eq!(s.search("a", 1).songs.len(), 1); // the limit is respected
    }
}
