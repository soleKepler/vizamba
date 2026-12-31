//! Internet radio: the stations a Subsonic server keeps (`getInternetRadioStations`) and playing one as a live stream.
//!
//! The same code runs on the computer and the phone. What needs no network is plain functions (reading the server's list,
//! telling a station's id from a song's, reading a station's playlist file, taking the song title out of the stream's own
//! metadata) so it can be tested with canned data. The stream itself is fetched by [`pump`] into a
//! [`vizamba_audio::live::Feed`], which the audio engine then plays like any file. **Nothing here touches the cache, the
//! history, the play counts, the scrobbles or the Activity service**: a station is not a song of the server's.
//!
//! A station's address belongs to the radio, not to the music server: [`pump`] never sends the server's login (it has no
//! access to it) and never follows a playlist or redirect to anything but `http` or `https`.

use serde_json::Value;
use vizamba_audio::live::Feed;

/// One station of the server's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Station {
    pub id: String,
    pub name: String,
    /// Where the audio comes from: the radio's own address.
    pub stream_url: String,
    /// The station's web page, when the server knows it.
    pub home_page_url: Option<String>,
}

/// What a station's queue entry is called by: `radio:<id>`. Such an id is not a song of the library, of this device or of the
/// server, so it never goes to a server (`vizamba_storage::is_local` does not hold for it: the sites that must leave a radio
/// out ask [`is_radio`]).
pub fn radio_id(station_id: &str) -> String {
    format!("{PREFIX}{station_id}")
}

const PREFIX: &str = "radio:";

/// Is this the id of a station (see [`radio_id`])?
pub fn is_radio(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// The station an id names.
pub fn station_of(id: &str) -> Option<&str> {
    id.strip_prefix(PREFIX)
}

/// `getInternetRadioStations`: the stations of the answer in the order the server gave them. One that is described oddly
/// (no id, no name or no address that is `http` or `https`) is left out, never the whole list. A server without the call, or
/// with no stations, sends an empty object or no list at all.
pub fn parse_stations(r: &Value) -> Vec<Station> {
    r.pointer("/internetRadioStations/internetRadioStation")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let text = |k: &str| s.get(k).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
            let stream_url = text("streamUrl").filter(|u| is_web_address(u))?;
            Some(Station { id: text("id")?, name: text("name")?, stream_url, home_page_url: text("homePageUrl").filter(|u| is_web_address(u)) })
        })
        .collect()
}

fn is_web_address(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
}

/// Many stations give the address of a playlist file (`.m3u`, `.pls`) instead of the audio. The first stream address in one.
pub fn playlist_target(body: &str) -> Option<String> {
    body.lines().map(str::trim).find_map(|line| {
        // .pls: `File1=http://...`; .m3u: the address on a line of its own, `#` lines are comments.
        let candidate = match line.split_once('=') {
            Some((key, value)) if key.trim().to_ascii_lowercase().starts_with("file") => value.trim(),
            _ => line,
        };
        (!candidate.starts_with('#') && is_web_address(candidate)).then(|| candidate.to_string())
    })
}

/// Does a response, by its address or content type, hold a playlist rather than audio?
pub fn is_playlist(url: &str, content_type: Option<&str>) -> bool {
    let path = url::Url::parse(url).map(|u| u.path().to_ascii_lowercase()).unwrap_or_default();
    let ct = content_type.unwrap_or_default().to_ascii_lowercase();
    // HLS (`.m3u8`, `application/vnd.apple.mpegurl`) is a playlist of pieces of audio, not of streams: it is not followed.
    let hls = path.ends_with(".m3u8") || ct.contains("apple");
    path.ends_with(".m3u") || path.ends_with(".pls") || (ct.contains("mpegurl") && !hls) || ct.contains("scpls")
}

/// What the stream says is playing: its own title line, when it sends one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NowPlaying {
    pub title: String,
    pub artist: Option<String>,
}

/// "Artist - Title" is how stations write what plays; one without that shape is only a title. Nothing at all (or only
/// separators) is `None`: the caller shows the station's name instead.
pub fn now_playing(stream_title: &str) -> Option<NowPlaying> {
    let text = stream_title.trim();
    if text.is_empty() {
        return None;
    }
    match text.split_once(" - ") {
        Some((artist, title)) if !artist.trim().is_empty() && !title.trim().is_empty() => Some(NowPlaying { title: title.trim().to_string(), artist: Some(artist.trim().to_string()) }),
        _ => Some(NowPlaying { title: text.to_string(), artist: None }),
    }
}

/// The `StreamTitle='…';` of an ICY metadata block.
pub fn stream_title(block: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(block);
    let text = text.trim_end_matches('\0');
    let rest = &text[text.find("StreamTitle='")? + "StreamTitle='".len()..];
    // The value ends at the `';` that is followed by another field or the end: a title may hold a quote of its own.
    let end = rest.find("';").or_else(|| rest.strip_suffix('\'').map(str::len))?;
    Some(rest[..end].trim().to_string())
}

/// Takes the audio out of a stream that has metadata woven in (the `Icy-MetaData: 1` convention): after every `interval`
/// bytes of audio there is a length byte (in 16-byte units) and that much metadata. It works on pieces of any size.
pub struct IcyReader {
    interval: usize,
    /// Audio bytes left before the next length byte.
    audio_left: usize,
    /// The metadata block being read: how many bytes are still to come, and what has come.
    block_left: usize,
    block: Vec<u8>,
    expecting_length: bool,
}

impl IcyReader {
    /// `interval` is the `icy-metaint` header; 0 or none means the stream has no metadata (use [`IcyReader::none`]).
    pub fn new(interval: usize) -> Self {
        Self { interval, audio_left: interval, block_left: 0, block: Vec::new(), expecting_length: false }
    }

    /// A stream with no metadata: every byte is audio.
    pub fn none() -> Self {
        Self::new(0)
    }

    /// Feed a piece of the stream: the audio in it is added to `audio`, and each title line that completes is given to `title`.
    pub fn feed(&mut self, mut data: &[u8], audio: &mut Vec<u8>, mut title: impl FnMut(String)) {
        if self.interval == 0 {
            audio.extend_from_slice(data);
            return;
        }
        while !data.is_empty() {
            if self.block_left > 0 {
                let take = self.block_left.min(data.len());
                self.block.extend_from_slice(&data[..take]);
                data = &data[take..];
                self.block_left -= take;
                if self.block_left == 0 {
                    if let Some(t) = stream_title(&self.block) {
                        title(t);
                    }
                    self.block.clear();
                    self.audio_left = self.interval;
                }
            } else if self.expecting_length {
                self.expecting_length = false;
                self.block_left = usize::from(data[0]) * 16;
                data = &data[1..];
                if self.block_left == 0 {
                    self.audio_left = self.interval;
                }
            } else {
                let take = self.audio_left.min(data.len());
                audio.extend_from_slice(&data[..take]);
                data = &data[take..];
                self.audio_left -= take;
                if self.audio_left == 0 {
                    self.expecting_length = true;
                }
            }
        }
    }
}

/// Why a station could not be played, in the terms a notice needs.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Network(#[from] reqwest::Error),
    /// The address is not a web address, or the station answered with something that is not audio.
    #[error("{0}")]
    NotAStream(String),
}

/// The most a station's playlist file may be.
const MAX_PLAYLIST: usize = 64 * 1024;
/// How many playlists are followed before the audio (a playlist of playlists is not a stream).
const MAX_HOPS: usize = 3;

/// Fetch the station at `url` and write its audio into `feed` until it ends, fails, or `stop` is set (checked with every piece
/// that arrives, so a station that has gone quiet is let go by its read timeout). `on_title` is told each title the stream
/// sends (not the station's name). A clean end of the stream, or a stop, is `Ok`: the caller decides whether to start it again.
/// The feed is finished when this returns, so the engine ends the track instead of waiting for more.
pub async fn pump(url: &str, feed: &Feed, stop: &std::sync::atomic::AtomicBool, on_title: impl FnMut(String) + Send) -> Result<(), Error> {
    let result = pump_inner(url, feed, stop, on_title).await;
    feed.finish();
    result
}

async fn pump_inner(url: &str, feed: &Feed, stop: &std::sync::atomic::AtomicBool, mut on_title: impl FnMut(String) + Send) -> Result<(), Error> {
    use std::sync::atomic::Ordering;
    let http = reqwest::Client::builder()
        .user_agent(crate::artistinfo::USER_AGENT)
        .connect_timeout(std::time::Duration::from_secs(15))
        // A station that sends nothing for this long is given up on.
        .read_timeout(std::time::Duration::from_secs(30))
        .build()?;
    let mut url = url.to_string();
    for _ in 0..=MAX_HOPS {
        if !is_web_address(&url) {
            return Err(Error::NotAStream("the station's address is not a web address".into()));
        }
        let mut resp = http.get(&url).header("Icy-MetaData", "1").send().await?.error_for_status()?;
        let content_type = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).map(str::to_string);
        if is_playlist(&url, content_type.as_deref()) {
            let mut body = Vec::new();
            while let Some(chunk) = resp.chunk().await? {
                body.extend_from_slice(&chunk);
                if body.len() > MAX_PLAYLIST {
                    return Err(Error::NotAStream("the station's playlist is too big".into()));
                }
            }
            url = playlist_target(&String::from_utf8_lossy(&body)).ok_or_else(|| Error::NotAStream("the station's playlist has no stream in it".into()))?;
            continue;
        }
        if content_type.as_deref().is_some_and(|ct| ct.to_ascii_lowercase().starts_with("text/") || ct.to_ascii_lowercase().contains("html") || ct.to_ascii_lowercase().contains("video")) {
            return Err(Error::NotAStream("the address is not an audio stream".into()));
        }
        let interval = resp.headers().get("icy-metaint").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
        let mut icy = IcyReader::new(interval);
        let mut audio = Vec::new();
        while let Some(chunk) = resp.chunk().await? {
            if stop.load(Ordering::Acquire) {
                break;
            }
            audio.clear();
            icy.feed(&chunk, &mut audio, &mut on_title);
            feed.push(&audio);
        }
        return Ok(());
    }
    Err(Error::NotAStream("the station's playlists lead to more playlists".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stations_are_read_from_the_servers_answer() {
        let r = json!({ "status": "ok", "internetRadioStations": { "internetRadioStation": [
            { "id": "1", "name": "Jazz FM", "streamUrl": "http://stream.example/jazz", "homePageUrl": "https://jazz.example" },
            { "id": "2", "name": "  Rock  ", "streamUrl": "https://stream.example/rock.mp3" },
            { "id": "3", "name": "No address" },
            { "id": "4", "name": "Odd address", "streamUrl": "file:///etc/passwd" },
            { "name": "No id", "streamUrl": "http://x.example/a" },
            { "id": "6", "name": "Odd page", "streamUrl": "http://x.example/a", "homePageUrl": "javascript:alert(1)" }
        ] } });
        let got = parse_stations(&r);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0], Station { id: "1".into(), name: "Jazz FM".into(), stream_url: "http://stream.example/jazz".into(), home_page_url: Some("https://jazz.example".into()) });
        assert_eq!(got[1].name, "Rock");
        assert_eq!(got[1].home_page_url, None);
        assert_eq!(got[2].home_page_url, None, "a page that is not a web address is dropped, the station stays");
    }

    #[test]
    fn a_server_without_stations_gives_an_empty_list() {
        assert!(parse_stations(&json!({ "status": "ok" })).is_empty());
        assert!(parse_stations(&json!({ "internetRadioStations": {} })).is_empty());
        assert!(parse_stations(&json!({ "internetRadioStations": { "internetRadioStation": "nope" } })).is_empty());
    }

    #[test]
    fn a_station_id_is_not_a_song_id() {
        assert_eq!(radio_id("42"), "radio:42");
        assert!(is_radio("radio:42"));
        assert!(!is_radio("local:s:1"));
        assert!(!is_radio("al-12"));
        assert_eq!(station_of("radio:42"), Some("42"));
        assert_eq!(station_of("42"), None);
        assert!(!vizamba_storage::is_local(&radio_id("42")), "it is not a file of this device either");
    }

    #[test]
    fn a_playlist_file_leads_to_the_stream() {
        let pls = "[playlist]\nNumberOfEntries=1\nFile1=http://ice.example:8000/live\nTitle1=Live\nLength1=-1\nVersion=2\n";
        assert_eq!(playlist_target(pls).as_deref(), Some("http://ice.example:8000/live"));
        let m3u = "#EXTM3U\n#EXTINF:-1,Live\n\nhttps://ice.example/live.aac\nhttps://backup.example/live.aac\n";
        assert_eq!(playlist_target(m3u).as_deref(), Some("https://ice.example/live.aac"));
        assert_eq!(playlist_target("#EXTM3U\nlocal.mp3\n"), None);
        assert_eq!(playlist_target("File1=ftp://x.example/a\n"), None);
        assert_eq!(playlist_target(""), None);
    }

    #[test]
    fn playlists_are_told_from_audio() {
        assert!(is_playlist("http://x.example/live.pls", None));
        assert!(is_playlist("http://x.example/live.M3U", Some("audio/mpeg")));
        assert!(is_playlist("http://x.example/listen", Some("audio/x-mpegurl")));
        assert!(is_playlist("http://x.example/listen", Some("audio/x-scpls")));
        assert!(!is_playlist("http://x.example/live", Some("audio/mpeg")));
        assert!(!is_playlist("http://x.example/live.m3u8", Some("application/vnd.apple.mpegurl")), "HLS is not a playlist of streams");
    }

    #[test]
    fn the_title_comes_out_of_the_metadata_block() {
        assert_eq!(stream_title(b"StreamTitle='Miles Davis - So What';StreamUrl='';\0\0\0"), Some("Miles Davis - So What".into()));
        assert_eq!(stream_title(b"StreamTitle='';"), Some(String::new()));
        assert_eq!(stream_title(b"StreamTitle='It's Alright';StreamUrl='x';"), Some("It's Alright".into()));
        assert_eq!(stream_title(b"StreamTitle='Only title'"), Some("Only title".into()));
        assert_eq!(stream_title(b"StreamUrl='x';"), None);
    }

    #[test]
    fn what_plays_is_split_into_artist_and_title() {
        assert_eq!(now_playing("Miles Davis - So What"), Some(NowPlaying { title: "So What".into(), artist: Some("Miles Davis".into()) }));
        assert_eq!(now_playing("  News at six "), Some(NowPlaying { title: "News at six".into(), artist: None }));
        assert_eq!(now_playing("A - B - C"), Some(NowPlaying { title: "B - C".into(), artist: Some("A".into()) }));
        assert_eq!(now_playing(" - "), Some(NowPlaying { title: "-".into(), artist: None }));
        assert_eq!(now_playing(""), None);
        assert_eq!(now_playing("   "), None);
    }

    fn weave(audio: &[u8], interval: usize, titles: &[&str]) -> Vec<u8> {
        let mut out = Vec::new();
        for (i, chunk) in audio.chunks(interval).enumerate() {
            out.extend_from_slice(chunk);
            if chunk.len() < interval {
                break;
            }
            match titles.get(i) {
                Some(t) if !t.is_empty() => {
                    let mut block = format!("StreamTitle='{t}';").into_bytes();
                    block.resize(block.len().div_ceil(16) * 16, 0);
                    out.push((block.len() / 16) as u8);
                    out.extend(block);
                }
                _ => out.push(0),
            }
        }
        out
    }

    #[test]
    fn the_audio_is_taken_out_of_a_stream_with_titles_in_it() {
        let audio: Vec<u8> = (0..=255u8).cycle().take(100).collect();
        let stream = weave(&audio, 20, &["A - One", "", "B - Two"]);
        // Fed in pieces of every size, including one byte at a time, the result is the same.
        for piece in [1usize, 3, 7, 20, 33, 1000] {
            let mut icy = IcyReader::new(20);
            let (mut got, mut titles) = (Vec::new(), Vec::new());
            for part in stream.chunks(piece) {
                icy.feed(part, &mut got, |t| titles.push(t));
            }
            assert_eq!(got, audio, "pieces of {piece}");
            assert_eq!(titles, ["A - One", "B - Two"], "pieces of {piece}");
        }
    }

    #[test]
    fn a_stream_with_no_metadata_is_all_audio() {
        let mut icy = IcyReader::none();
        let mut got = Vec::new();
        icy.feed(b"abcdef", &mut got, |_| panic!("no titles"));
        assert_eq!(got, b"abcdef");
    }

    /// A station on this machine: answers one request with `head` (the response line and headers) and then `body`.
    async fn station(head: &'static str, body: Vec<u8>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let body = body.clone();
                tokio::spawn(async move {
                    let mut request = [0u8; 2048];
                    let n = socket.read(&mut request).await.unwrap_or(0);
                    let request = String::from_utf8_lossy(&request[..n]).to_ascii_lowercase();
                    // The login of the music server is never in a station's request; the metadata is asked for.
                    assert!(request.contains("icy-metadata: 1"), "{request}");
                    assert!(!request.contains("authorization") && !request.contains("cookie"), "{request}");
                    let _ = socket.write_all(head.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                });
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn a_station_is_played_into_the_feed_with_its_titles_taken_out() {
        let audio: Vec<u8> = (0..=255u8).cycle().take(64).collect();
        let body = weave(&audio, 16, &["Miles Davis - So What", "", "Next - Song"]);
        let url = station("HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\nicy-metaint: 16\r\nConnection: close\r\n\r\n", body).await;
        let feed = vizamba_audio::live::open();
        let stop = std::sync::atomic::AtomicBool::new(false);
        let mut titles = Vec::new();
        pump(&url, &feed, &stop, |t| titles.push(t)).await.unwrap();
        assert_eq!(titles, ["Miles Davis - So What", "Next - Song"]);
        let mut reader = vizamba_audio::live::source(&feed.path(), Vec::new()).unwrap();
        let mut got = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut got).unwrap();
        assert_eq!(got, audio, "only the audio is in the feed, and the feed is finished");
    }

    #[tokio::test]
    async fn a_station_behind_a_playlist_file_is_followed() {
        let audio = vec![7u8; 100];
        let stream_url = station("HTTP/1.0 200 OK\r\nContent-Type: audio/aacp\r\nConnection: close\r\n\r\n", audio.clone()).await;
        let playlist = format!("[playlist]\nFile1={stream_url}/live\n");
        let head: &'static str = Box::leak(format!("HTTP/1.0 200 OK\r\nContent-Type: audio/x-scpls\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", playlist.len()).into_boxed_str());
        let url = station(head, playlist.into_bytes()).await;
        let feed = vizamba_audio::live::open();
        let stop = std::sync::atomic::AtomicBool::new(false);
        pump(&url, &feed, &stop, |_| {}).await.unwrap();
        let mut reader = vizamba_audio::live::source(&feed.path(), Vec::new()).unwrap();
        let mut got = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut got).unwrap();
        assert_eq!(got, audio);
    }

    #[tokio::test]
    async fn a_page_that_is_not_audio_is_refused() {
        let url = station("HTTP/1.0 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n", b"<html></html>".to_vec()).await;
        let feed = vizamba_audio::live::open();
        let stop = std::sync::atomic::AtomicBool::new(false);
        assert!(matches!(pump(&url, &feed, &stop, |_| {}).await, Err(Error::NotAStream(_))));
        assert_eq!(feed.buffered(), 0);
    }

    #[tokio::test]
    async fn a_stop_lets_the_station_go() {
        let body = vec![1u8; 4096];
        let url = station("HTTP/1.0 200 OK\r\nContent-Type: audio/mpeg\r\nConnection: close\r\n\r\n", body).await;
        let feed = vizamba_audio::live::open();
        let stop = std::sync::atomic::AtomicBool::new(true);
        pump(&url, &feed, &stop, |_| {}).await.unwrap();
        assert_eq!(feed.buffered(), 0, "stopped before the first piece was kept");
    }

    #[tokio::test]
    async fn an_address_that_is_not_a_web_address_is_refused_before_anything_is_sent() {
        let feed = vizamba_audio::live::open();
        let stop = std::sync::atomic::AtomicBool::new(false);
        let err = pump("file:///etc/passwd", &feed, &stop, |_| {}).await.unwrap_err();
        assert!(matches!(err, Error::NotAStream(_)));
        assert_eq!(feed.buffered(), 0);
    }
}
