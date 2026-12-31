//! A small, made-up Jellyfin server for trying Vizamba's Jellyfin support and for taking its screenshots.
//!
//! ```text
//! cargo run -p vizamba-app --example demo_jellyfin            # http://127.0.0.1:8096, any user name, any password
//! cargo run -p vizamba-app --example demo_jellyfin -- 8100    # another port
//! ```
//!
//! It serves the same invented library as `demo_server` (artists, albums, songs, lyrics, drawn covers, synthesised music) in
//! Jellyfin's shapes, and answers only what Vizamba asks a Jellyfin server: the login, the library pages, covers, audio,
//! lyrics, favourites, playlists and the play reports. The token it hands out must come back on every call (in the
//! `Authorization` header or as `ApiKey`), so a client that forgets it sees a 401, as with the real server. The shapes follow
//! Jellyfin's own source (`BaseItemDto`, `QueryResult`, `LyricDto`); they are what the core's tests are written against.

use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

#[allow(dead_code)]
#[path = "demo_server.rs"]
mod demo;

const TOKEN: &str = "demo-jellyfin-token";
const USER_ID: &str = "0a1b2c3d4e5f60718293a4b5c6d7e8f9";
const TICKS: i64 = 10_000_000;

/// (id, name, entries: (entry id, song id)).
type DemoPlaylist = (String, String, Vec<(String, String)>);

struct State {
    library: demo::Library,
    favourites: Mutex<BTreeSet<String>>,
    /// (id, name, entries: (entry id, song id)).
    playlists: Mutex<Vec<DemoPlaylist>>,
    next: Mutex<u32>,
    port: u16,
}

struct Request {
    verb: String,
    path: String,
    query: HashMap<String, String>,
    auth: String,
    body: Value,
}

fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let verb = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let (mut length, mut auth) = (0usize, String::new());
    loop {
        let mut h = String::new();
        reader.read_line(&mut h).ok()?;
        if h.trim().is_empty() {
            break;
        }
        let lower = h.to_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = v.trim().parse().unwrap_or(0);
        }
        if lower.starts_with("authorization:") {
            auth = h.trim()["authorization:".len()..].trim().to_string();
        }
    }
    let mut body = vec![0; length.min(1 << 20)];
    reader.read_exact(&mut body).ok()?;
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let query = query.split('&').filter(|p| !p.is_empty()).map(|p| p.split_once('=').unwrap_or((p, ""))).map(|(k, v)| (demo::percent_decode(k).to_lowercase(), demo::percent_decode(v))).collect();
    Some(Request { verb, path: path.to_string(), query, auth, body: serde_json::from_slice(&body).unwrap_or(Value::Null) })
}

fn song_json(state: &State, id: &str, entry: Option<&str>) -> Option<Value> {
    let lib = &state.library;
    let (s, a) = lib.song(id)?;
    let artist = &lib.artists[a.artist];
    let mut v = json!({
        "Id": s.id, "Name": s.title, "Type": "Audio", "Album": a.name, "AlbumId": a.id, "AlbumArtist": artist.name,
        "AlbumPrimaryImageTag": "t", "Artists": [artist.name], "ArtistItems": [{"Name": artist.name, "Id": artist.id}],
        "IndexNumber": s.track, "ParentIndexNumber": 1, "ProductionYear": a.year, "Genres": [a.genre],
        "RunTimeTicks": i64::from(s.seconds) * TICKS, "Container": "wav", "ImageTags": {},
        "MediaSources": [{"Bitrate": 352_000, "Size": demo::wav_len(s.seconds), "Container": "wav"}],
        "UserData": {"IsFavorite": state.favourites.lock().is_ok_and(|f| f.contains(id)), "PlayCount": 0, "Played": false, "Key": id},
    });
    if let Some(e) = entry {
        v["PlaylistItemId"] = json!(e);
    }
    Some(v)
}

fn album_json(state: &State, id: &str) -> Option<Value> {
    let lib = &state.library;
    let a = lib.albums.iter().find(|a| a.id == id)?;
    let artist = &lib.artists[a.artist];
    let n = a.id.trim_start_matches("al").parse::<i64>().unwrap_or(0);
    Some(json!({
        "Id": a.id, "Name": a.name, "Type": "MusicAlbum", "AlbumArtist": artist.name, "AlbumArtists": [{"Name": artist.name, "Id": artist.id}],
        "ArtistItems": [{"Name": artist.name, "Id": artist.id}], "ProductionYear": a.year, "ChildCount": a.songs.len(),
        "RunTimeTicks": a.songs.iter().map(|s| i64::from(s.seconds)).sum::<i64>() * TICKS, "ImageTags": {"Primary": "t"},
        // Newer albums have higher numbers, so "recently added" has an order.
        "DateCreated": format!("2024-{:02}-{:02}T10:00:00.0000000Z", 1 + n % 12, 1 + n % 27),
    }))
}

fn artist_json(state: &State, id: &str) -> Option<Value> {
    let a = state.library.artists.iter().find(|a| a.id == id)?;
    Some(json!({"Id": a.id, "Name": a.name, "Type": "MusicArtist", "ImageTags": {"Primary": "t"}, "Overview": a.bio, "ProviderIds": {}}))
}

fn playlist_json(state: &State, id: &str) -> Option<Value> {
    let p = state.playlists.lock().ok()?;
    let (id, name, entries) = p.iter().find(|(i, ..)| i == id)?;
    Some(json!({"Id": id, "Name": name, "Type": "Playlist", "ChildCount": entries.len(), "ImageTags": {}}))
}

fn page(items: Vec<Value>, q: &HashMap<String, String>) -> Value {
    let total = items.len();
    let start: usize = q.get("startindex").and_then(|v| v.parse().ok()).unwrap_or(0);
    let limit: usize = q.get("limit").and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
    json!({"Items": items.into_iter().skip(start).take(limit).collect::<Vec<_>>(), "TotalRecordCount": total, "StartIndex": start})
}

fn answer(state: &State, r: &Request) -> (u16, Value) {
    let segments: Vec<&str> = r.path.trim_matches('/').split('/').collect();
    let lib = &state.library;
    let user = || r.query.contains_key("userid");
    match (r.verb.as_str(), segments.as_slice()) {
        ("GET", ["Artists", "AlbumArtists"]) if user() => {
            let mut all: Vec<_> = lib.artists.iter().filter_map(|a| artist_json(state, &a.id)).collect();
            all.sort_by_key(|a| a["Name"].as_str().unwrap_or("").to_string());
            (200, page(all, &r.query))
        }
        ("GET", ["Items"]) if user() => {
            let types = r.query.get("includeitemtypes").map(String::as_str).unwrap_or("");
            let favourites = r.query.get("filters").is_some_and(|f| f.contains("IsFavorite"));
            let items: Vec<Value> = match types {
                "MusicAlbum" => {
                    let mut albums: Vec<&demo::Album> = lib.albums.iter().collect();
                    if let Some(artist) = r.query.get("albumartistids") {
                        albums.retain(|a| &lib.artists[a.artist].id == artist);
                    }
                    let by = r.query.get("sortby").map(String::as_str).unwrap_or("SortName");
                    match by {
                        "DateCreated" => albums.sort_by_key(|a| std::cmp::Reverse(album_json(state, &a.id).and_then(|j| j["DateCreated"].as_str().map(str::to_string)))),
                        "ProductionYear,SortName" => albums.sort_by_key(|a| (a.year, a.name.clone())),
                        "Random" => albums.sort_by_key(|a| demo::mix(a.id.len() as u64 * 31 + a.year as u64)),
                        _ => albums.sort_by_key(|a| a.name.to_lowercase()),
                    }
                    albums.iter().filter_map(|a| album_json(state, &a.id)).collect()
                }
                "Audio" => {
                    let mut songs: Vec<&demo::Song> = if let Some(parent) = r.query.get("parentid") {
                        lib.albums.iter().filter(|a| &a.id == parent).flat_map(|a| a.songs.iter()).collect()
                    } else {
                        lib.all_songs().into_iter().map(|(s, _)| s).collect()
                    };
                    if favourites {
                        let f = state.favourites.lock().map(|f| f.clone()).unwrap_or_default();
                        songs.retain(|s| f.contains(&s.id));
                    }
                    if !r.query.contains_key("parentid") {
                        songs.sort_by_key(|s| s.title.to_lowercase());
                    }
                    songs.iter().filter_map(|s| song_json(state, &s.id, None)).collect()
                }
                "Playlist" => {
                    let ids: Vec<String> = state.playlists.lock().map(|p| p.iter().map(|(i, ..)| i.clone()).collect()).unwrap_or_default();
                    ids.iter().filter_map(|i| playlist_json(state, i)).collect()
                }
                _ => Vec::new(),
            };
            (200, page(items, &r.query))
        }
        ("GET", ["Items", id]) => match song_json(state, id, None).or_else(|| album_json(state, id)).or_else(|| artist_json(state, id)).or_else(|| playlist_json(state, id)) {
            Some(v) => (200, v),
            None => (404, Value::Null),
        },
        ("GET", ["Audio", id, "Lyrics"]) => match lib.song(id) {
            Some((s, _)) => {
                let seed = demo::mix(s.id.bytes().fold(7u64, |a, b| a * 31 + b as u64));
                let lines: Vec<Value> = demo::lyrics(seed, s.seconds).iter().map(|l| json!({"Text": l["value"], "Start": l["start"].as_i64().unwrap_or(0) * (TICKS / 1000)})).collect();
                (200, json!({"Metadata": {"IsSynced": true}, "Lyrics": lines}))
            }
            None => (404, Value::Null),
        },
        ("POST" | "DELETE", ["UserFavoriteItems", id]) => {
            if let Ok(mut f) = state.favourites.lock() {
                if r.verb == "POST" {
                    f.insert(id.to_string());
                } else {
                    f.remove(*id);
                }
            }
            (200, json!({"IsFavorite": r.verb == "POST", "Key": id}))
        }
        ("POST", ["Playlists"]) => {
            let ids: Vec<String> = r.body["Ids"].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(str::to_string)).collect();
            let mut next = state.next.lock().unwrap();
            *next += 1;
            let id = format!("pl{}", 100 + *next);
            let entries = ids.into_iter().map(|s| (format!("e{}", { *next += 1; *next }), s)).collect();
            state.playlists.lock().unwrap().push((id.clone(), r.body["Name"].as_str().unwrap_or("New playlist").to_string(), entries));
            (200, json!({"Id": id}))
        }
        ("POST", ["Playlists", id, "Items"]) => {
            let mut next = state.next.lock().unwrap();
            if let Some(p) = state.playlists.lock().unwrap().iter_mut().find(|(i, ..)| i == id) {
                for s in r.query.get("ids").map(String::as_str).unwrap_or("").split(',').filter(|s| !s.is_empty()) {
                    *next += 1;
                    p.2.push((format!("e{}", *next), s.to_string()));
                }
            }
            (204, Value::Null)
        }
        ("DELETE", ["Playlists", id, "Items"]) => {
            let gone: Vec<&str> = r.query.get("entryids").map(String::as_str).unwrap_or("").split(',').collect();
            if let Some(p) = state.playlists.lock().unwrap().iter_mut().find(|(i, ..)| i == id) {
                p.2.retain(|(e, _)| !gone.contains(&e.as_str()));
            }
            (204, Value::Null)
        }
        ("GET", ["Playlists", id, "Items"]) => {
            let entries = state.playlists.lock().unwrap().iter().find(|(i, ..)| i == id).map(|p| p.2.clone()).unwrap_or_default();
            (200, page(entries.iter().filter_map(|(e, s)| song_json(state, s, Some(e))).collect(), &r.query))
        }
        ("DELETE", ["Items", id]) => {
            state.playlists.lock().unwrap().retain(|(i, ..)| i != id);
            (204, Value::Null)
        }
        ("POST", ["Sessions", "Playing", ..]) => {
            eprintln!("  now playing: {}", r.body["ItemId"].as_str().unwrap_or("?"));
            (204, Value::Null)
        }
        ("POST", ["UserPlayedItems", id]) => {
            eprintln!("  counted as played: {id} (at {})", r.query.get("dateplayed").map(String::as_str).unwrap_or("now"));
            (200, json!({"Played": true, "PlayCount": 1, "Key": id}))
        }
        _ => (404, Value::Null),
    }
}

fn handle(mut stream: TcpStream, state: Arc<State>) {
    let Some(r) = read_request(&stream) else { return };
    let json_body = |status: u16, v: &Value| {
        let text = if v.is_null() { String::new() } else { v.to_string() };
        (format!("{status} X"), "application/json", text.into_bytes())
    };
    let (status, kind, body): (String, &str, Vec<u8>) = match (r.verb.as_str(), r.path.trim_matches('/')) {
        ("GET", "System/Info/Public") => json_body(200, &json!({"ProductName": "Jellyfin Server", "ServerName": "Vizamba demo", "Version": "10.10.3", "Id": "demo", "LocalAddress": format!("http://127.0.0.1:{}", state.port)})),
        ("POST", "Users/AuthenticateByName") => {
            let wanted = !r.body["Username"].as_str().unwrap_or("").is_empty() && !r.body["Pw"].as_str().unwrap_or("").is_empty();
            if wanted && r.auth.starts_with("MediaBrowser ") {
                eprintln!("  login: {}", r.body["Username"].as_str().unwrap_or(""));
                json_body(200, &json!({"AccessToken": TOKEN, "ServerId": "demo", "User": {"Id": USER_ID, "Name": r.body["Username"]}}))
            } else {
                json_body(401, &json!("Error processing request."))
            }
        }
        _ => {
            // Everything else needs the token, in the header or as ApiKey.
            let ok = r.auth.contains(&format!("Token=\"{TOKEN}\"")) || r.query.get("apikey").is_some_and(|k| k == TOKEN);
            if !ok {
                json_body(401, &Value::Null)
            } else if let (true, ["Items", id, "Images", "Primary"]) | (true, ["Audio", id, "stream" | "universal"]) = (r.verb == "GET", r.path.trim_matches('/').split('/').collect::<Vec<_>>().as_slice()) {
                let lib = &state.library;
                if r.path.contains("/Images/") {
                    let digits: u64 = lib.song(id).map_or(id.to_string(), |(_, a)| a.id.clone()).chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0);
                    let number = if id.starts_with("ar") { 40 + digits } else { digits };
                    let side = r.query.get("maxwidth").and_then(|v| v.parse().ok()).unwrap_or(300);
                    ("200 OK".into(), "image/png", demo::make_cover(number, side))
                } else {
                    match lib.song(id) {
                        Some((s, _)) => ("200 OK".into(), "audio/wav", demo::make_wav(demo::mix(s.id.bytes().fold(7u64, |a, b| a * 31 + b as u64)), s.seconds)),
                        None => ("404 Not Found".into(), "text/plain", b"no such song".to_vec()),
                    }
                }
            } else {
                let (s, v) = answer(&state, &r);
                json_body(s, &v)
            }
        }
    };
    demo::respond(&mut stream, &status, kind, &body);
}

fn main() {
    let port: u16 = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(8096);
    let library = demo::build_library();
    let ids: Vec<String> = library.all_songs().iter().map(|(s, _)| s.id.clone()).collect();
    let take = |from: usize, step: usize, n: usize| -> Vec<(String, String)> { (0..n).map(|i| (format!("e{from}_{i}"), ids[(from + i * step) % ids.len()].clone())).collect() };
    let playlists = vec![("pl1".to_string(), "Late night drive".to_string(), take(12, 7, 14)), ("pl2".to_string(), "Deep focus".to_string(), take(30, 5, 18)), ("pl3".to_string(), "Sunday morning".to_string(), take(55, 3, 12))];
    let favourites: BTreeSet<String> = (0..16).map(|i| ids[(3 + i * 17) % ids.len()].clone()).collect();
    let state = Arc::new(State { library, favourites: Mutex::new(favourites), playlists: Mutex::new(playlists), next: Mutex::new(0), port });
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| panic!("cannot listen on port {port}: {e}"));
    let total: usize = state.library.albums.iter().map(|a| a.songs.len()).sum();
    eprintln!("Vizamba demo Jellyfin server: {} artists, {} albums, {total} songs on http://127.0.0.1:{port} (any user name and password)", state.library.artists.len(), state.library.albums.len());
    for conn in listener.incoming().flatten() {
        let state = state.clone();
        std::thread::spawn(move || handle(conn, state));
    }
}
