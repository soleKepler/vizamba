//! A made-up OpenSubsonic server of N songs on a local port, shared by the sync tests and the speed test
//! (`examples/bench_library.rs`). It answers just what a library sync asks, instantly, and can be made to fail.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const WORDS: [&str; 63] = [
    "Love", "Night", "River", "Fire", "Ghost", "Silver", "Golden", "Heart", "Dream", "Storm", "Blue", "Moon", "Sun", "Rain", "Road", "Home", "Wild", "Dark", "Light", "City", "Ocean", "Winter",
    "Summer", "Echo", "Shadow", "Glass", "Paper", "Stone", "Velvet", "Electric", "Lonely", "Burning", "Fading", "Falling", "Rising", "Hollow", "Crystal", "Mirror", "Garden", "Desert", "Forest",
    "Island", "Bridge", "Window", "Letter", "Story", "Song", "Dance", "Kiss", "Time", "Memory", "Angel", "Devil", "Sugar", "Honey", "Thunder", "Whisper", "Planet", "Highway", "Midnight", "Morning",
    "Café", "Ångström",
];
const GENRES: [&str; 12] = ["Rock", "Pop", "Jazz", "Ambient", "Metal", "Folk", "Electronic", "Classical", "Hip-Hop", "Soul", "Blues", "Punk"];
pub const SONGS_PER_ALBUM: usize = 12;
pub const ALBUMS_PER_ARTIST: usize = 8;

/// A tiny deterministic random source, so every run builds the same library.
fn mix(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ceb9fe1a85ec53);
    x ^ (x >> 33)
}

fn words(seed: u64, n: u64) -> String {
    (0..n).map(|i| WORDS[(mix(seed * 31 + i) % WORDS.len() as u64) as usize]).collect::<Vec<_>>().join(" ")
}

pub struct Shape {
    pub songs: usize,
    pub albums: usize,
    pub artists: usize,
}

fn artist_name(a: usize) -> String {
    format!("{} {}", words(a as u64 + 7, 2), a)
}
fn album_name(a: usize) -> String {
    format!("{} {}", words(a as u64 + 9_000_000, 2), a)
}

fn artist_json(a: usize) -> String {
    format!(r#"{{"id":"ar{a}","name":"{}","albumCount":{ALBUMS_PER_ARTIST},"coverArt":"ar{a}"}}"#, artist_name(a))
}
fn album_json(a: usize) -> String {
    let ar = a / ALBUMS_PER_ARTIST;
    format!(
        r#"{{"id":"al{a}","name":"{}","artist":"{}","artistId":"ar{ar}","year":{},"songCount":{SONGS_PER_ALBUM},"duration":2800,"coverArt":"al{a}","genre":"{}","created":"2024-03-01T12:34:56.789Z","artists":[{{"id":"ar{ar}","name":"{}"}}]}}"#,
        album_name(a),
        artist_name(ar),
        1960 + mix(a as u64) % 64,
        GENRES[(mix(a as u64 + 3) % 12) as usize],
        artist_name(ar)
    )
}
fn song_json(i: usize) -> String {
    let al = i / SONGS_PER_ALBUM;
    let ar = al / ALBUMS_PER_ARTIST;
    format!(
        r#"{{"id":"s{i}","title":"{}","album":"{}","albumId":"al{al}","artist":"{}","artistId":"ar{ar}","track":{},"discNumber":1,"year":{},"genre":"{}","duration":{},"coverArt":"al{al}","suffix":"flac","bitRate":900,"size":30000000,"contentType":"audio/flac","isDir":false,"artists":[{{"id":"ar{ar}","name":"{}"}}]}}"#,
        words(i as u64 + 5, 3),
        album_name(al),
        artist_name(ar),
        i % SONGS_PER_ALBUM + 1,
        1960 + mix(al as u64) % 64,
        GENRES[(mix(al as u64 + 3) % 12) as usize],
        120 + mix(i as u64) % 300,
        artist_name(ar)
    )
}

fn playlist_json(p: usize) -> String {
    format!(r#"{{"id":"pl{p}","name":"List {p}","songCount":1,"duration":200}}"#)
}

fn answer(shape: &Shape, method: &str, q: &std::collections::HashMap<String, String>, most: usize, playlists: usize) -> String {
    let num = |k: &str, d: usize| q.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let head = r#""status":"ok","version":"1.16.1","type":"navidrome","serverVersion":"0.60","openSubsonic":true"#;
    let body = match method {
        "getArtists" => {
            let list = (0..shape.artists).map(artist_json).collect::<Vec<_>>().join(",");
            format!(r#","artists":{{"ignoredArticles":"","index":[{{"name":"A","artist":[{list}]}}]}}"#)
        }
        "getAlbumList2" => {
            let (from, size) = (num("offset", 0), num("size", 20).min(most));
            let list = (from..(from + size).min(shape.albums)).map(album_json).collect::<Vec<_>>().join(",");
            format!(r#","albumList2":{{"album":[{list}]}}"#)
        }
        "search3" => {
            let (from, size) = (num("songOffset", 0), num("songCount", 20).min(most));
            let list = (from..(from + size).min(shape.songs)).map(song_json).collect::<Vec<_>>().join(",");
            format!(r#","searchResult3":{{"song":[{list}]}}"#)
        }
        "getPlaylists" => {
            let list = (0..playlists).map(playlist_json).collect::<Vec<_>>().join(",");
            format!(r#","playlists":{{"playlist":[{list}]}}"#)
        }
        "getPlaylist" => {
            let id = q.get("id").and_then(|v| v.strip_prefix("pl")).and_then(|v| v.parse().ok()).unwrap_or(0);
            let head = playlist_json(id);
            format!(r#","playlist":{},"entry":[{}]}}"#, head.trim_end_matches('}'), song_json(id))
        }
        "getStarred2" => r#","starred2":{}"#.to_string(),
        _ => String::new(),
    };
    format!(r#"{{"subsonic-response":{{{head}{body}}}}}"#)
}

/// A running fake server.
#[derive(Clone)]
pub struct FakeServer {
    pub port: u16,
    pub shape: Arc<Shape>,
    /// The offset of every page of songs asked for, in order.
    pub song_offsets: Arc<Mutex<Vec<usize>>>,
    /// Songs from this place on are answered with an error (never, at first).
    pub fail_from_song: Arc<AtomicUsize>,
    /// The most songs or albums this server puts in one page, whatever is asked for.
    pub page_most: Arc<AtomicUsize>,
    /// How many playlists it has, of one song each.
    pub playlists: Arc<AtomicUsize>,
    /// How long every answer takes, as over a network.
    pub delay_ms: Arc<AtomicUsize>,
    /// How many requests are being answered now, and the most there were at once.
    pub busy: Arc<(AtomicUsize, AtomicUsize)>,
    /// The method and the `accept-encoding` of every request ("" without one).
    pub encodings: Arc<Mutex<Vec<(String, String)>>>,
}

impl FakeServer {
    pub fn start(songs: usize) -> FakeServer {
        let albums = songs.div_ceil(SONGS_PER_ALBUM);
        let shape = Arc::new(Shape { songs, albums, artists: albums.div_ceil(ALBUMS_PER_ARTIST) });
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().expect("address").port();
        let server = FakeServer {
            port,
            shape,
            song_offsets: Arc::default(),
            fail_from_song: Arc::new(AtomicUsize::new(usize::MAX)),
            page_most: Arc::new(AtomicUsize::new(usize::MAX)),
            playlists: Arc::default(),
            delay_ms: Arc::default(),
            busy: Arc::default(),
            encodings: Arc::default(),
        };
        let own = server.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let server = own.clone();
                std::thread::spawn(move || server.handle(stream));
            }
        });
        server
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn handle(&self, mut stream: TcpStream) {
        let (mut line, mut encoding) = (String::new(), String::new());
        {
            let mut reader = BufReader::new(&stream);
            if reader.read_line(&mut line).is_err() {
                return;
            }
            let mut other = String::new();
            while reader.read_line(&mut other).is_ok_and(|n| n > 2) {
                if let Some(v) = other.to_lowercase().strip_prefix("accept-encoding:") {
                    encoding = v.trim().to_string();
                }
                other.clear();
            }
        }
        let target = line.split_whitespace().nth(1).unwrap_or("/");
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let method = path.rsplit('/').next().unwrap_or("").trim_end_matches(".view");
        let q: std::collections::HashMap<String, String> = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let now = self.busy.0.fetch_add(1, Ordering::SeqCst) + 1;
        self.busy.1.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(self.delay_ms.load(Ordering::Relaxed) as u64));
        self.busy.0.fetch_sub(1, Ordering::SeqCst);
        self.encodings.lock().unwrap_or_else(|p| p.into_inner()).push((method.to_string(), encoding.clone()));
        if method == "search3" {
            let from = q.get("songOffset").and_then(|v| v.parse().ok()).unwrap_or(0);
            if from >= self.fail_from_song.load(Ordering::Relaxed) {
                let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                return;
            }
            self.song_offsets.lock().unwrap_or_else(|p| p.into_inner()).push(from);
        }
        let mut body = answer(&self.shape, method, &q, self.page_most.load(Ordering::Relaxed), self.playlists.load(Ordering::Relaxed)).into_bytes();
        let mut packed = "";
        if encoding.contains("gzip") {
            let mut to = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            let _ = to.write_all(&body);
            body = to.finish().unwrap_or_default();
            packed = "Content-Encoding: gzip\r\n";
        }
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{packed}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
    }
}
