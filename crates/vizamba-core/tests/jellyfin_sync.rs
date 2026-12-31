//! A whole library sync against a made-up Jellyfin server: the same `fetch_all` the Subsonic servers use, the same stored library.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use serde_json::{json, Value};
use vizamba_core::subsonic::{Client, ServerKind};
use vizamba_core::sync::fetch_all;
use vizamba_storage::Storage;

const SONGS: usize = 1200;
const ALBUMS: usize = 40;

fn song(i: usize) -> Value {
    let (album, artist) = (i % ALBUMS, i % ALBUMS % 4);
    json!({
        "Id": format!("s{i}"), "Name": format!("Song {i}"), "Album": format!("Album {album}"), "AlbumId": format!("al{album}"),
        "AlbumArtist": format!("Artist {artist}"), "Artists": [format!("Artist {artist}")], "ArtistItems": [{"Name": format!("Artist {artist}"), "Id": format!("ar{artist}")}],
        "IndexNumber": i / ALBUMS + 1, "RunTimeTicks": 1_800_000_000i64, "Genres": ["Test"], "Container": "mp3", "AlbumPrimaryImageTag": "t",
        "MediaSources": [{"Bitrate": 320_000, "Size": 7_000_000, "Container": "mp3"}],
    })
}

fn page(all: Vec<Value>, q: &HashMap<String, String>) -> Value {
    let start: usize = q.get("startIndex").and_then(|v| v.parse().ok()).unwrap_or(0);
    let limit: usize = q.get("limit").and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
    json!({"Items": all.iter().skip(start).take(limit).cloned().collect::<Vec<_>>(), "TotalRecordCount": all.len(), "StartIndex": start})
}

/// `nameless`: the song the server gives no name (a blank title tag).
fn start(nameless: Option<usize>) -> (String, Arc<AtomicUsize>) {
    let logins = Arc::new(AtomicUsize::new(0));
    let count = logins.clone();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut length = 0;
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                if h.trim().is_empty() {
                    break;
                }
                if let Some(v) = h.to_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let target = line.split_whitespace().nth(1).unwrap().to_string();
            let (path, query) = target.split_once('?').unwrap_or((&target, ""));
            let q: HashMap<String, String> = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.replace("%2C", ","))).collect();
            let types = q.get("includeItemTypes").cloned().unwrap_or_default();
            let answer = match (line.split_whitespace().next().unwrap(), path) {
                ("POST", "/Users/AuthenticateByName") => {
                    count.fetch_add(1, Ordering::SeqCst);
                    json!({"AccessToken": "t", "User": {"Id": "u"}})
                }
                ("GET", "/Artists/AlbumArtists") => page((0..4).map(|a| json!({"Id": format!("ar{a}"), "Name": format!("Artist {a}")})).collect(), &q),
                ("GET", "/Items") if types == "MusicAlbum" => page((0..ALBUMS).map(|a| json!({"Id": format!("al{a}"), "Name": format!("Album {a}"), "AlbumArtist": format!("Artist {}", a % 4), "AlbumArtists": [{"Name": format!("Artist {}", a % 4), "Id": format!("ar{}", a % 4)}], "ChildCount": SONGS / ALBUMS, "DateCreated": "2024-01-02T03:04:05.0000000Z"})).collect(), &q),
                ("GET", "/Items") if types == "Audio" && q.get("filters").is_some_and(|f| f == "IsFavorite") => page(vec![song(3), song(7)], &q),
                ("GET", "/Items") if types == "Audio" => page((0..SONGS).map(|i| { let mut s = song(i); if Some(i) == nameless { s["Name"] = json!(" "); } s }).collect(), &q),
                ("GET", "/Items") if types == "Playlist" => page(vec![json!({"Id": "pl1", "Name": "Mix", "ChildCount": 2})], &q),
                ("GET", "/Items/pl1") => json!({"Id": "pl1", "Name": "Mix", "ChildCount": 2}),
                ("GET", "/Playlists/pl1/Items") => page(vec![song(1), song(2)], &q),
                _ => Value::Null,
            };
            let text = answer.to_string();
            let status = if answer.is_null() { "404 X" } else { "200 OK" };
            let _ = write!(reader.get_mut(), "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len());
        }
    });
    (url, logins)
}

#[test]
fn a_jellyfin_library_is_read_and_stored_like_any_other() {
    let (url, logins) = start(None);
    let dir = std::env::temp_dir().join(format!("vizamba-jellyfin-sync-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let storage = Storage::open(&dir.join("db.redb")).unwrap();
    let client = Client::with_kind(ServerKind::Jellyfin, &url, "u", "p").unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();

    let stage = storage.sync_stage().unwrap();
    let fetched = rt.block_on(fetch_all(&client, &stage, &url, 10, |_| {})).expect("the sync reads everything");
    // A login for the same device can end the one before it, so the calls made side by side share one.
    assert_eq!(logins.load(Ordering::SeqCst), 1, "logins");
    assert_eq!(fetched.songs as usize, SONGS);
    assert_eq!(fetched.favourites, ["s3", "s7"]);
    assert_eq!(fetched.playlists.len(), 1);
    assert_eq!(fetched.playlists[0].song_ids, ["s1", "s2"]);

    storage.library().replace_from_stage(&stage, &fetched.playlists, &fetched.favourites, 5).unwrap();
    stage.finish();
    let lib = storage.library().snapshot().unwrap();
    assert_eq!((lib.counts.songs, lib.counts.albums, lib.counts.artists), (SONGS as u32, ALBUMS as u32, 4));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_song_without_a_name_does_not_end_the_library_there() {
    let (url, _) = start(Some(20));
    let dir = std::env::temp_dir().join(format!("vizamba-jellyfin-nameless-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let storage = Storage::open(&dir.join("db.redb")).unwrap();
    let client = Client::with_kind(ServerKind::Jellyfin, &url, "u", "p").unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    let stage = storage.sync_stage().unwrap();
    let fetched = rt.block_on(fetch_all(&client, &stage, &url, 10, |_| {})).unwrap();
    storage.library().replace_from_stage(&stage, &fetched.playlists, &fetched.favourites, 5).unwrap();
    // The first page is one song short of full; the ones after it are still read.
    assert_eq!(storage.library().snapshot().unwrap().counts.songs as usize, SONGS - 1);
    let _ = std::fs::remove_dir_all(&dir);
}
