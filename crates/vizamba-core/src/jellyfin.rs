use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;
use std::time::Duration;

use reqwest::Method;
use serde_json::{json, Value};
use url::Url;

use crate::subsonic::{capped, server_id, unix_secs, Album, AlbumDetail, AlbumListKind, AlbumPage, Artist, ArtistDetail, ArtistRef, Client, Error, LyricLine, Lyrics, Playlist, ReplayGain, Result, ServerBio, ServerInfo, ServerKind, Song, MAX_COVER, MAX_JSON};

/// One tick is 100 ns.
const TICKS_PER_SEC: i64 = 10_000_000;
const TICKS_PER_MS: i64 = 10_000;
const ARTIST_PAGE: u32 = 1000;
/// What a song needs besides the defaults: its file (bitrate, size) and its genres.
const SONG_FIELDS: &str = "MediaSources,Genres";
/// The most song ids sent in one address.
const IDS_PER_CALL: usize = 100;
const CLIENT_NAME: &str = "Vizamba";
/// The seed of the device id a Jellyfin server files this device under. It keeps the name from before the rename,
/// so that the server does not list the same device twice.
const DEVICE_SEED: &str = "soundera";

pub(crate) struct Session {
    token: String,
    user_id: String,
}

/// What a Jellyfin client keeps between calls.
pub(crate) struct State {
    session: RwLock<Option<Session>>,
    /// The last login did not work (no network, a wrong login): callers that would wait for one do not.
    login_failed: AtomicBool,
    /// The same for the same user on the same server, so Jellyfin's device list shows Vizamba once. It is a hash: it holds no name.
    device_id: String,
}

impl State {
    pub(crate) fn new(base: &Url, user: &str) -> Self {
        let host = format!("{}:{}", base.host_str().unwrap_or_default(), base.port_or_known_default().unwrap_or(0));
        Self { session: RwLock::new(None), login_failed: AtomicBool::new(false), device_id: format!("{:x}", md5::compute(format!("{DEVICE_SEED}:{user}@{host}"))) }
    }

    fn token(&self) -> Option<String> {
        self.session.read().ok().and_then(|s| s.as_ref().map(|s| s.token.clone()))
    }

    fn user_id(&self) -> Option<String> {
        self.session.read().ok().and_then(|s| s.as_ref().map(|s| s.user_id.clone()))
    }

    /// Put a session in. The session is never emptied (a call that is on its way always finds one); it is only replaced.
    fn set(&self, session: Session) {
        if let Ok(mut s) = self.session.write() {
            *s = Some(session);
        }
    }

    /// Put a new session in place of the one whose token is `stale`, unless another call already did.
    fn replace_if(&self, stale: &str, session: Session) {
        if let Ok(mut s) = self.session.write() {
            if s.as_ref().is_none_or(|now| now.token == stale) {
                *s = Some(session);
            }
        }
    }
}

/// An id that goes into an address: what Jellyfin hands out is hexadecimal, so anything else is not from it.
fn path_id(id: &str) -> Result<&str> {
    server_id(id)?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Err(Error::BadResponse("an id the server would not have made".into()));
    }
    Ok(id)
}

// ---- reading the answers (pure, tested on canned JSON) ----

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn number(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_i64)
}

fn count(v: &Value, key: &str) -> Option<u32> {
    number(v, key).and_then(|n| u32::try_from(n).ok())
}

fn seconds(ticks: Option<i64>) -> Option<u32> {
    ticks.filter(|t| *t >= 0).map(|t| u32::try_from(t.saturating_add(TICKS_PER_SEC / 2) / TICKS_PER_SEC).unwrap_or(u32::MAX))
}

fn has_picture(v: &Value) -> bool {
    v.pointer("/ImageTags/Primary").and_then(Value::as_str).is_some_and(|t| !t.is_empty())
}

/// The names and ids of a list of `{Name, Id}` pairs.
fn pairs(v: &Value, key: &str) -> Vec<ArtistRef> {
    v.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(|p| Some(ArtistRef { id: text(p, "Id"), name: text(p, "Name")? })).collect()
}

/// `Items` and the total the server says it has (`TotalRecordCount`).
fn items_of(answer: &Value) -> (&[Value], Option<u32>) {
    (answer.get("Items").and_then(Value::as_array).map_or(&[][..], Vec::as_slice), count(answer, "TotalRecordCount"))
}

pub(crate) fn song_of(v: &Value) -> Option<Song> {
    let id = text(v, "Id")?;
    let title = text(v, "Name")?;
    let mut artists = pairs(v, "ArtistItems");
    let names: Vec<String> = v.get("Artists").and_then(Value::as_array).into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)).collect();
    if artists.is_empty() {
        artists = names.iter().map(|n| ArtistRef { id: None, name: n.clone() }).collect();
    }
    let artist = if names.is_empty() { text(v, "AlbumArtist") } else { Some(names.join(", ")) };
    let source = v.pointer("/MediaSources/0");
    let suffix = text(v, "Container")
        .or_else(|| source.and_then(|s| text(s, "Container")))
        .map(|c| c.split(',').next().unwrap_or("").trim().to_ascii_lowercase())
        .filter(|c| !c.is_empty());
    let album_id = text(v, "AlbumId");
    let cover_art = if has_picture(v) { Some(id.clone()) } else if v.get("AlbumPrimaryImageTag").and_then(Value::as_str).is_some_and(|t| !t.is_empty()) { album_id.clone() } else { None };
    let gain = v.get("NormalizationGain").and_then(Value::as_f64).map(|g| g as f32);
    let album_gain = v.get("AlbumNormalizationGain").and_then(Value::as_f64).map(|g| g as f32);
    Some(Song {
        id,
        title,
        album: text(v, "Album"),
        album_id,
        artist,
        artist_id: artists.iter().find_map(|a| a.id.clone()),
        track: count(v, "IndexNumber"),
        disc_number: count(v, "ParentIndexNumber"),
        year: count(v, "ProductionYear"),
        genre: v.get("Genres").and_then(Value::as_array).and_then(|g| g.iter().find_map(|x| x.as_str().map(str::trim).filter(|s| !s.is_empty()))).map(str::to_string),
        duration: seconds(number(v, "RunTimeTicks")),
        cover_art,
        suffix,
        // Jellyfin says bits per second, Vizamba keeps kbit/s.
        bit_rate: source.and_then(|s| count(s, "Bitrate")).map(|b| b / 1000),
        size: source.and_then(|s| s.get("Size")).and_then(Value::as_u64),
        replay_gain: (gain.is_some() || album_gain.is_some()).then_some(ReplayGain { track_gain: gain, album_gain, track_peak: None, album_peak: None }),
        artists,
        user_rating: None,
    })
}

pub(crate) fn album_of(v: &Value) -> Option<Album> {
    let id = text(v, "Id")?;
    let mut artists = pairs(v, "AlbumArtists");
    if artists.is_empty() {
        artists = pairs(v, "ArtistItems");
    }
    Some(Album {
        cover_art: has_picture(v).then(|| id.clone()),
        name: text(v, "Name")?,
        artist: text(v, "AlbumArtist").or_else(|| artists.first().map(|a| a.name.clone())),
        artist_id: artists.iter().find_map(|a| a.id.clone()),
        year: count(v, "ProductionYear"),
        song_count: count(v, "ChildCount"),
        duration: seconds(number(v, "RunTimeTicks")),
        artists,
        id,
    })
}

pub(crate) fn artist_of(v: &Value) -> Option<Artist> {
    let id = text(v, "Id")?;
    Some(Artist { name: text(v, "Name")?, album_count: count(v, "AlbumCount"), cover_art: has_picture(v).then(|| id.clone()), id })
}

pub(crate) fn playlist_of(v: &Value) -> Option<Playlist> {
    let id = text(v, "Id")?;
    Some(Playlist {
        name: text(v, "Name")?,
        song_count: count(v, "ChildCount").or_else(|| count(v, "RecursiveItemCount")),
        duration: seconds(number(v, "RunTimeTicks")),
        owner: None,
        cover_art: has_picture(v).then(|| id.clone()),
        comment: None,
        id,
    })
}

/// `GET /Audio/{id}/Lyrics`: `Lyrics[{Text, Start?}]`, `Start` in ticks.
pub(crate) fn lyrics_of(v: &Value) -> Option<Lyrics> {
    let list = v.get("Lyrics")?.as_array()?;
    let mut lines: Vec<LyricLine> = list
        .iter()
        .map(|l| LyricLine { start_ms: number(l, "Start").map(|t| t / TICKS_PER_MS), text: l.get("Text").and_then(Value::as_str).unwrap_or("").to_string(), words: Vec::new() })
        .collect();
    // An instrumental often comes back as one empty line: that is no lyrics.
    if lines.iter().all(|l| l.text.trim().is_empty()) {
        return None;
    }
    let synced = !lines.is_empty() && lines.iter().all(|l| l.start_ms.is_some());
    if synced {
        lines.sort_by_key(|l| l.start_ms.unwrap_or(0));
    } else {
        for l in &mut lines {
            l.start_ms = None;
        }
    }
    Some(Lyrics { synced, lines })
}

/// `GET /System/Info/Public`.
pub(crate) fn info_of(public: &Value) -> ServerInfo {
    let version = text(public, "Version");
    ServerInfo { api_version: version.clone().unwrap_or_default(), server_type: Some("jellyfin".into()), server_version: version, open_subsonic: false }
}

/// Is this what a Jellyfin server says about itself? (Navidrome's Jellyfin API says its own name.)
pub(crate) fn is_jellyfin(public: &Value) -> bool {
    text(public, "ProductName").is_some_and(|p| p.to_ascii_lowercase().contains("jellyfin"))
}

fn session_of(v: &Value) -> Result<Session> {
    let token = text(v, "AccessToken").ok_or_else(|| Error::BadResponse("the server's login gave no token".into()))?;
    let user_id = v.pointer("/User/Id").and_then(Value::as_str).map(str::to_string).filter(|u| !u.is_empty()).ok_or_else(|| Error::BadResponse("the server's login named no user".into()))?;
    Ok(Session { token, user_id })
}

/// Seconds since the Unix epoch as `2026-12-18T10:20:30Z`.
pub(crate) fn iso_of(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    // Days since 1970-01-01 to a calendar date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// What `sortBy`, `sortOrder` and `filters` ask for each kind of album list.
fn album_query(kind: AlbumListKind) -> (&'static str, &'static str, Option<&'static str>) {
    match kind {
        AlbumListKind::Newest => ("DateCreated", "Descending", None),
        AlbumListKind::Recent => ("DatePlayed", "Descending", Some("IsPlayed")),
        AlbumListKind::Frequent => ("PlayCount", "Descending", Some("IsPlayed")),
        AlbumListKind::Random => ("Random", "Ascending", None),
        AlbumListKind::AlphabeticalByName => ("SortName", "Ascending", None),
        AlbumListKind::AlphabeticalByArtist => ("AlbumArtist,SortName", "Ascending", None),
        AlbumListKind::Starred => ("SortName", "Ascending", Some("IsFavorite")),
    }
}

// ---- the calls ----

impl Client {
    /// `Authorization: MediaBrowser …`, with the token once there is one. The only header Jellyfin reads without its legacy switch.
    fn jf_header(&self, token: Option<&str>) -> String {
        let mut h = format!("MediaBrowser Client=\"{CLIENT_NAME}\", Device=\"{CLIENT_NAME}\", DeviceId=\"{}\", Version=\"{}\"", self.jf.device_id, env!("CARGO_PKG_VERSION"));
        if let Some(t) = token {
            h.push_str(&format!(", Token=\"{t}\""));
        }
        h
    }

    async fn jf_login(&self) -> Result<Session> {
        let url = self.base.join("Users/AuthenticateByName").map_err(|e| Error::BadAddress(e.to_string()))?;
        let resp = self
            .http
            .post(url)
            .header(reqwest::header::AUTHORIZATION, self.jf_header(None))
            .json(&json!({"Username": self.user, "Pw": self.password}))
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| Error::Http(e.without_url()))?;
        if matches!(resp.status().as_u16(), 400 | 401 | 403) {
            return Err(Error::Api { code: 40, message: "Wrong user name or password.".into() });
        }
        let resp = resp.error_for_status().map_err(|e| Error::Http(e.without_url()))?;
        let bytes = capped(resp, MAX_JSON).await?;
        let body: Value = serde_json::from_slice(&bytes).map_err(|e| Error::BadResponse(e.to_string()))?;
        session_of(&body)
    }

    /// Opens the way to the server with one small call, alone: Jellyfin signs in (each of several calls made side by side would do
    /// that for itself, and a new login can end the one before), any other is asked whether it is there. What is asked next need
    /// not have the server's certificate checked again, which is slow on a phone.
    pub async fn warm(&self) -> Result<()> {
        if self.kind() == crate::subsonic::ServerKind::Jellyfin {
            return self.jf_ready().await;
        }
        self.ping().await.map(|_| ())
    }

    pub(crate) async fn jf_ready(&self) -> Result<()> {
        if self.jf.token().is_none() {
            match self.jf_login().await {
                Ok(session) => {
                    self.jf.login_failed.store(false, Ordering::Relaxed);
                    self.jf.set(session);
                }
                Err(e) => {
                    self.jf.login_failed.store(true, Ordering::Relaxed);
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    fn jf_user(&self) -> Result<String> {
        self.jf.user_id().ok_or_else(|| Error::BadResponse("not signed in".into()))
    }

    /// One call with the session: logs in first when there is none, and once more when the server says the token is no good.
    async fn jf_raw(&self, method: Method, path: &str, query: &[(&str, String)], body: Option<&Value>, timeout: Option<Duration>) -> Result<reqwest::Response> {
        for attempt in 0..2 {
            self.jf_ready().await?;
            let token = self.jf.token().ok_or_else(|| Error::BadResponse("not signed in".into()))?;
            let mut url = self.base.join(path).map_err(|e| Error::BadAddress(e.to_string()))?;
            if !query.is_empty() {
                url.query_pairs_mut().extend_pairs(query.iter().map(|(k, v)| (*k, v.as_str())));
            }
            let mut request = self.http.request(method.clone(), url).header(reqwest::header::AUTHORIZATION, self.jf_header(Some(&token)));
            // Lists have a time limit; pictures and audio have none.
            request = match timeout {
                Some(t) => request.timeout(t),
                None => crate::subsonic::as_it_is(request),
            };
            if let Some(b) = body {
                request = request.json(b);
            }
            let resp = request.send().await.map_err(|e| Error::Http(e.without_url()))?;
            if resp.status() == reqwest::StatusCode::UNAUTHORIZED && attempt == 0 {
                // The token is no good any more: a new one, unless a call that ran at the same time has already made one.
                let fresh = self.jf_login().await?;
                self.jf.replace_if(&token, fresh);
                continue;
            }
            return resp.error_for_status().map_err(|e| Error::Http(e.without_url()));
        }
        Err(Error::BadResponse("the server did not accept the login".into()))
    }

    /// One call whose answer is JSON (or nothing).
    async fn jf_send(&self, method: Method, path: &str, query: &[(&str, String)], body: Option<&Value>) -> Result<Value> {
        let resp = self.jf_raw(method, path, query, body, Some(Duration::from_secs(120))).await?;
        let bytes = capped(resp, MAX_JSON).await?;
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&bytes).map_err(|e| Error::BadResponse(e.to_string()))
    }

    async fn jf_get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        self.jf_send(Method::GET, path, query, None).await
    }

    /// `GET /Items` with the user's id and these parameters.
    async fn jf_items(&self, query: &[(&str, String)]) -> Result<Value> {
        self.jf_ready().await?;
        let mut q = vec![("userId", self.jf_user()?)];
        q.extend(query.iter().map(|(k, v)| (*k, v.clone())));
        self.jf_get("Items", &q).await
    }

    /// One item by its id.
    async fn jf_item(&self, id: &str) -> Result<Value> {
        self.jf_ready().await?;
        let id = path_id(id)?;
        self.jf_get(&format!("Items/{id}"), &[("userId", self.jf_user()?)]).await
    }

    pub(crate) async fn jf_ping(&self) -> Result<ServerInfo> {
        // A fresh login every time: ping is how a typed login is checked. The session in use is replaced, never emptied, so a
        // sync that runs at the same time does not find itself signed out.
        let fresh = self.jf_login().await?;
        self.jf.set(fresh);
        let public = self.jf_public().await?;
        Ok(info_of(&public))
    }

    /// `GET /System/Info/Public`: no login needed.
    pub(crate) async fn jf_public(&self) -> Result<Value> {
        let url = self.base.join("System/Info/Public").map_err(|e| Error::BadAddress(e.to_string()))?;
        let resp = self.http.get(url).timeout(Duration::from_secs(15)).send().await.map_err(|e| Error::Http(e.without_url()))?.error_for_status().map_err(|e| Error::Http(e.without_url()))?;
        let bytes = capped(resp, MAX_JSON).await?;
        serde_json::from_slice(&bytes).map_err(|e| Error::BadResponse(e.to_string()))
    }

    /// Which kind of server is at this address: a Jellyfin server says so at `/System/Info/Public`; anything else is taken
    /// for a Subsonic server (its own login tells the rest). Nothing is sent but that one request, and no login.
    pub async fn detect_kind(address: &str) -> ServerKind {
        let Ok(probe) = Client::with_kind(ServerKind::Jellyfin, address, "", "") else { return ServerKind::Subsonic };
        match probe.jf_public().await {
            // A server that also answers the Subsonic API (Navidrome with its Jellyfin API on) stays a Subsonic server: that API is
            // the richer one there.
            Ok(public) if is_jellyfin(&public) && !probe.speaks_subsonic().await => ServerKind::Jellyfin,
            _ => ServerKind::Subsonic,
        }
    }

    /// Does `rest/ping` answer with a Subsonic envelope? (Without a login it says "failed", but it is still that envelope.)
    async fn speaks_subsonic(&self) -> bool {
        let Ok(mut url) = self.base.join("rest/ping") else { return false };
        url.query_pairs_mut().append_pair("v", "1.16.1").append_pair("c", CLIENT_NAME).append_pair("f", "json");
        let Ok(resp) = self.http.get(url).timeout(Duration::from_secs(15)).send().await else { return false };
        match capped(resp, MAX_JSON).await {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes).is_ok_and(|v| v.get("subsonic-response").is_some()),
            Err(_) => false,
        }
    }

    /// Wait up to `limit` for a session, but not at all when the last login failed (an offline start must not stall on it).
    /// True when there is one.
    pub async fn ready_within(&self, limit: Duration) -> bool {
        if self.kind() != ServerKind::Jellyfin {
            return true;
        }
        if self.jf.token().is_some() {
            return true;
        }
        if self.jf.login_failed.load(Ordering::Relaxed) {
            return false;
        }
        tokio::time::timeout(limit, self.jf_ready()).await.is_ok_and(|r| r.is_ok())
    }

    pub(crate) async fn jf_artists(&self) -> Result<Vec<Artist>> {
        self.jf_ready().await?;
        let mut out = Vec::new();
        // Counted apart from `out`: an artist that cannot be read is left out of it, and the next page starts after them.
        let mut read = 0;
        loop {
            let q = [("userId", self.jf_user()?), ("startIndex", read.to_string()), ("limit", ARTIST_PAGE.to_string()), ("enableTotalRecordCount", "true".into())];
            let answer = self.jf_get("Artists/AlbumArtists", &q).await?;
            let (items, total) = items_of(&answer);
            let before = out.len();
            out.extend(items.iter().filter_map(artist_of));
            read += items.len();
            // A server that gives no total may cut its pages short: then the end is an empty one. The same page over again
            // (a server that ignores the start) is the end too.
            let again = before > 0 && out.get(before).map(|a: &Artist| &a.id) == out.first().map(|a| &a.id);
            if again {
                out.truncate(before);
            }
            if items.is_empty() || again || total.is_some_and(|t| read >= t as usize) {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn jf_artist(&self, id: &str) -> Result<ArtistDetail> {
        let item = self.jf_item(id).await?;
        let artist = artist_of(&item).ok_or_else(|| Error::BadResponse("no artist in the answer".into()))?;
        let answer = self
            .jf_items(&[
                ("includeItemTypes", "MusicAlbum".into()),
                ("recursive", "true".into()),
                ("albumArtistIds", path_id(id)?.into()),
                ("sortBy", "ProductionYear,SortName".into()),
                ("fields", "ChildCount".into()),
            ])
            .await?;
        Ok(ArtistDetail { artist, albums: items_of(&answer).0.iter().filter_map(album_of).collect() })
    }

    pub(crate) async fn jf_album(&self, id: &str) -> Result<AlbumDetail> {
        let item = self.jf_item(id).await?;
        let album = album_of(&item).ok_or_else(|| Error::BadResponse("no album in the answer".into()))?;
        let answer = self
            .jf_items(&[("includeItemTypes", "Audio".into()), ("parentId", path_id(id)?.into()), ("recursive", "true".into()), ("sortBy", "ParentIndexNumber,IndexNumber,SortName".into()), ("fields", SONG_FIELDS.into())])
            .await?;
        Ok(AlbumDetail { album, songs: items_of(&answer).0.iter().filter_map(song_of).collect() })
    }

    pub(crate) async fn jf_song(&self, id: &str) -> Result<Song> {
        song_of(&self.jf_item(id).await?).ok_or_else(|| Error::BadResponse("no song in the answer".into()))
    }

    pub(crate) async fn jf_songs_page(&self, offset: u32, count: u32) -> Result<Vec<Song>> {
        let answer = self
            .jf_items(&[
                ("includeItemTypes", "Audio".into()),
                ("recursive", "true".into()),
                ("sortBy", "SortName".into()),
                ("fields", SONG_FIELDS.into()),
                ("startIndex", offset.to_string()),
                ("limit", count.to_string()),
                ("enableTotalRecordCount", "false".into()),
            ])
            .await?;
        Ok(items_of(&answer).0.iter().filter_map(song_of).collect())
    }

    pub(crate) async fn jf_album_page(&self, kind: AlbumListKind, size: u32, offset: u32) -> Result<AlbumPage> {
        let (sort, order, filter) = album_query(kind);
        let mut q: Vec<(&str, String)> = vec![
            ("includeItemTypes", "MusicAlbum".into()),
            ("recursive", "true".into()),
            ("sortBy", sort.into()),
            ("sortOrder", order.into()),
            ("fields", "DateCreated,ChildCount".into()),
            ("startIndex", offset.to_string()),
            ("limit", size.to_string()),
            ("enableTotalRecordCount", "false".into()),
        ];
        if let Some(f) = filter {
            q.push(("filters", f.into()));
        }
        let answer = self.jf_items(&q).await?;
        let items = items_of(&answer).0;
        let albums = items.iter().filter_map(album_of).collect();
        let created = items.iter().filter_map(|a| Some((text(a, "Id")?, unix_secs(&text(a, "DateCreated")?)?))).collect();
        Ok(AlbumPage { albums, created })
    }

    pub(crate) async fn jf_starred(&self) -> Result<Vec<Song>> {
        let answer = self.jf_items(&[("includeItemTypes", "Audio".into()), ("recursive", "true".into()), ("filters", "IsFavorite".into()), ("fields", SONG_FIELDS.into())]).await?;
        Ok(items_of(&answer).0.iter().filter_map(song_of).collect())
    }

    pub(crate) async fn jf_set_starred(&self, id: &str, starred: bool) -> Result<()> {
        self.jf_ready().await?;
        let path = format!("UserFavoriteItems/{}", path_id(id)?);
        let method = if starred { Method::POST } else { Method::DELETE };
        self.jf_send(method, &path, &[("userId", self.jf_user()?)], None).await.map(|_| ())
    }

    pub(crate) async fn jf_playlists(&self) -> Result<Vec<Playlist>> {
        let answer = self.jf_items(&[("includeItemTypes", "Playlist".into()), ("recursive", "true".into()), ("fields", "ChildCount".into())]).await?;
        Ok(items_of(&answer).0.iter().filter_map(playlist_of).collect())
    }

    /// The items of a playlist as the server lists them, with the entry id each one has in it.
    async fn jf_playlist_entries(&self, id: &str) -> Result<Vec<Value>> {
        self.jf_ready().await?;
        let path = format!("Playlists/{}/Items", path_id(id)?);
        let answer = self.jf_get(&path, &[("userId", self.jf_user()?), ("fields", SONG_FIELDS.into())]).await?;
        Ok(items_of(&answer).0.to_vec())
    }

    pub(crate) async fn jf_playlist(&self, id: &str) -> Result<(Playlist, Vec<Song>)> {
        let item = self.jf_item(id).await?;
        let mut playlist = playlist_of(&item).ok_or_else(|| Error::BadResponse("no playlist in the answer".into()))?;
        let songs: Vec<Song> = self.jf_playlist_entries(id).await?.iter().filter_map(song_of).collect();
        playlist.song_count = Some(songs.len() as u32);
        Ok((playlist, songs))
    }

    pub(crate) async fn jf_create_playlist(&self, name: &str, song_ids: &[String]) -> Result<String> {
        self.jf_ready().await?;
        for id in song_ids {
            path_id(id)?;
        }
        let (first, rest) = song_ids.split_at(song_ids.len().min(IDS_PER_CALL));
        let body = json!({"Name": name, "Ids": first, "UserId": self.jf_user()?, "MediaType": "Audio", "IsPublic": false});
        let made = self.jf_send(Method::POST, "Playlists", &[], Some(&body)).await?;
        let id = text(&made, "Id").ok_or_else(|| Error::BadResponse("no id for the new playlist".into()))?;
        self.jf_add_to_playlist(&id, rest).await?;
        Ok(id)
    }

    pub(crate) async fn jf_add_to_playlist(&self, playlist_id: &str, song_ids: &[String]) -> Result<()> {
        self.jf_ready().await?;
        let path = format!("Playlists/{}/Items", path_id(playlist_id)?);
        for part in song_ids.chunks(IDS_PER_CALL) {
            let ids = part.iter().map(|i| path_id(i).map(str::to_string)).collect::<Result<Vec<_>>>()?;
            self.jf_send(Method::POST, &path, &[("ids", ids.join(",")), ("userId", self.jf_user()?)], None).await?;
        }
        Ok(())
    }

    /// Take the song at this position out: Jellyfin removes by the entry id the playlist gave it, so the list is read first.
    pub(crate) async fn jf_remove_from_playlist(&self, playlist_id: &str, index: usize) -> Result<()> {
        let entries = self.jf_playlist_entries(playlist_id).await?;
        let entry = entries.get(index).and_then(|e| text(e, "PlaylistItemId")).ok_or_else(|| Error::BadResponse("the playlist has no song there".into()))?;
        let path = format!("Playlists/{}/Items", path_id(playlist_id)?);
        self.jf_send(Method::DELETE, &path, &[("entryIds", entry)], None).await.map(|_| ())
    }

    pub(crate) async fn jf_delete_playlist(&self, playlist_id: &str) -> Result<()> {
        let path = format!("Items/{}", path_id(playlist_id)?);
        self.jf_send(Method::DELETE, &path, &[], None).await.map(|_| ())
    }

    pub(crate) async fn jf_lyrics(&self, song_id: &str) -> Result<Option<Lyrics>> {
        let path = format!("Audio/{}/Lyrics", path_id(song_id)?);
        match self.jf_get(&path, &[]).await {
            Ok(answer) => Ok(lyrics_of(&answer)),
            // "No lyrics" is a 404, not a failure.
            Err(Error::Http(e)) if e.status().is_some_and(|s| s.as_u16() == 404) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub(crate) async fn jf_artist_info(&self, artist_id: &str) -> Result<ServerBio> {
        let item = self.jf_item(artist_id).await?;
        let (text_, link) = crate::artistinfo::clean_biography(item.get("Overview").and_then(Value::as_str).unwrap_or(""));
        let musicbrainz_id = item.pointer("/ProviderIds/MusicBrainzArtist").and_then(Value::as_str).filter(|m| !m.is_empty()).map(str::to_string);
        Ok(ServerBio { text: text_, url: link.filter(|u| u.starts_with("https://")), musicbrainz_id })
    }

    /// Tell the server a song is playing now, or that it was played (`started_at_ms` is when it began).
    pub(crate) async fn jf_scrobble(&self, song_id: &str, started_at_ms: Option<i64>, submission: bool) -> Result<()> {
        self.jf_ready().await?;
        let id = path_id(song_id)?;
        if submission {
            let mut q = vec![("userId", self.jf_user()?)];
            if let Some(t) = started_at_ms {
                q.push(("datePlayed", iso_of(t.div_euclid(1000))));
            }
            self.jf_send(Method::POST, &format!("UserPlayedItems/{id}"), &q, None).await.map(|_| ())
        } else {
            let body = json!({"ItemId": id, "PlayMethod": "DirectStream", "CanSeek": true, "PositionTicks": 0});
            self.jf_send(Method::POST, "Sessions/Playing", &[], Some(&body)).await.map(|_| ())
        }
    }

    pub(crate) async fn jf_cover_art(&self, id: &str, size: u32) -> Result<Vec<u8>> {
        let path = format!("Items/{}/Images/Primary", path_id(id)?);
        let side = size.to_string();
        let resp = self.jf_raw(Method::GET, &path, &[("maxWidth", side.clone()), ("maxHeight", side), ("quality", "90".into())], None, None).await?;
        let is_image = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_none_or(|t| t.starts_with("image/"));
        let bytes = capped(resp, MAX_COVER).await?;
        if !is_image || bytes.is_empty() {
            return Err(Error::BadResponse("no picture".into()));
        }
        Ok(bytes)
    }

    pub(crate) async fn jf_open_stream(&self, song_id: &str) -> Result<reqwest::Response> {
        let path = format!("Audio/{}/stream", path_id(song_id)?);
        self.jf_audio(&path, &[("static", "true".into())]).await
    }

    pub(crate) async fn jf_open_converted(&self, song_id: &str, format: &str, max_bitrate: u32) -> Result<reqwest::Response> {
        let path = format!("Audio/{}/universal", path_id(song_id)?);
        self.jf_ready().await?;
        let mut q = vec![
            ("userId", self.jf_user()?),
            ("deviceId", self.jf.device_id.clone()),
            ("container", format.to_string()),
            ("audioCodec", format.to_string()),
            ("transcodingContainer", format.to_string()),
            ("transcodingProtocol", "http".into()),
        ];
        if max_bitrate > 0 {
            q.push(("maxStreamingBitrate", (u64::from(max_bitrate) * 1000).to_string()));
        }
        self.jf_audio(&path, &q).await
    }

    async fn jf_audio(&self, path: &str, query: &[(&str, String)]) -> Result<reqwest::Response> {
        let resp = self.jf_raw(Method::GET, path, query, None, None).await?;
        // A server that cannot serve the file may answer 200 with a JSON error instead.
        if resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.contains("json")) {
            return Err(Error::BadResponse("the server sent no audio".into()));
        }
        Ok(resp)
    }

    /// An address for the audio of a song that carries the token (`ApiKey`): a secret, for a speaker or a player that cannot send
    /// a header. Without a session (nothing has been called yet) it has no token; callers wait for [`Client::ready`] first.
    pub(crate) fn jf_stream_url(&self, song_id: &str, max_bitrate: u32) -> Url {
        let mut url = self.base.join(&format!("Audio/{song_id}/stream")).expect("an id is a valid path segment");
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("static", if max_bitrate == 0 { "true" } else { "false" });
            if max_bitrate > 0 {
                q.append_pair("audioBitRate", &(u64::from(max_bitrate) * 1000).to_string());
            }
            if let Some(t) = self.jf.token() {
                q.append_pair("ApiKey", &t);
            }
        }
        url
    }

    pub(crate) fn jf_cover_url(&self, id: &str, size: Option<u32>) -> Url {
        let mut url = self.base.join(&format!("Items/{id}/Images/Primary")).expect("an id is a valid path segment");
        {
            let mut q = url.query_pairs_mut();
            if let Some(s) = size {
                q.append_pair("maxWidth", &s.to_string());
                q.append_pair("maxHeight", &s.to_string());
            }
            if let Some(t) = self.jf.token() {
                q.append_pair("ApiKey", &t);
            }
        }
        url
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<String>>>;

    fn song_json() -> Value {
        json!({
            "Id": "a1b2", "Name": "Night Drive", "Album": "Neon", "AlbumId": "c3d4", "AlbumArtist": "Nova",
            "Artists": ["Nova", "Guest"], "ArtistItems": [{"Name": "Nova", "Id": "e5"}, {"Name": "Guest", "Id": "f6"}],
            "IndexNumber": 3, "ParentIndexNumber": 2, "ProductionYear": 2019, "Genres": ["Synthwave", "Pop"],
            "RunTimeTicks": 2_105_000_000i64, "Container": "flac,mp3", "AlbumPrimaryImageTag": "tag", "ImageTags": {},
            "NormalizationGain": -6.5,
            "MediaSources": [{"Bitrate": 912_000, "Size": 24_000_000u64, "Container": "flac"}]
        })
    }

    #[test]
    fn a_song_becomes_the_record_the_library_keeps() {
        let s = song_of(&song_json()).unwrap();
        assert_eq!((s.id.as_str(), s.title.as_str(), s.album.as_deref(), s.album_id.as_deref()), ("a1b2", "Night Drive", Some("Neon"), Some("c3d4")));
        assert_eq!(s.artist.as_deref(), Some("Nova, Guest"));
        assert_eq!(s.artist_id.as_deref(), Some("e5"));
        assert_eq!(s.artists.len(), 2);
        assert_eq!((s.track, s.disc_number, s.year), (Some(3), Some(2), Some(2019)));
        assert_eq!(s.genre.as_deref(), Some("Synthwave"));
        assert_eq!(s.duration, Some(211)); // 210.5 s, rounded
        assert_eq!(s.suffix.as_deref(), Some("flac"));
        assert_eq!((s.bit_rate, s.size), (Some(912), Some(24_000_000)));
        // No picture of its own: the album's.
        assert_eq!(s.cover_art.as_deref(), Some("c3d4"));
        assert_eq!(s.replay_gain.and_then(|g| g.track_gain), Some(-6.5));
        assert_eq!(s.user_rating, None);
    }

    #[test]
    fn a_song_with_its_own_picture_uses_it_and_a_bare_one_still_reads() {
        let mut j = song_json();
        j["ImageTags"] = json!({"Primary": "t"});
        assert_eq!(song_of(&j).unwrap().cover_art.as_deref(), Some("a1b2"));
        let bare = song_of(&json!({"Id": "x", "Name": "Plain"})).unwrap();
        assert_eq!((bare.cover_art, bare.duration, bare.artists.len(), bare.suffix), (None, None, 0, None));
        assert!(song_of(&json!({"Name": "No id"})).is_none());
        assert!(song_of(&json!({"Id": "x"})).is_none());
    }

    #[test]
    fn albums_artists_and_playlists_are_read() {
        let a = album_of(&json!({"Id": "al1", "Name": "Neon", "AlbumArtist": "Nova", "AlbumArtists": [{"Name": "Nova", "Id": "ar1"}], "ProductionYear": 2019, "ChildCount": 10, "RunTimeTicks": 12_000_000_000i64, "ImageTags": {"Primary": "t"}})).unwrap();
        assert_eq!((a.name.as_str(), a.artist.as_deref(), a.artist_id.as_deref(), a.year, a.song_count, a.duration), ("Neon", Some("Nova"), Some("ar1"), Some(2019), Some(10), Some(1200)));
        assert_eq!(a.cover_art.as_deref(), Some("al1"));
        let ar = artist_of(&json!({"Id": "ar1", "Name": "Nova"})).unwrap();
        assert_eq!((ar.album_count, ar.cover_art), (None, None));
        let p = playlist_of(&json!({"Id": "pl", "Name": "Drive", "ChildCount": 14, "ImageTags": {}})).unwrap();
        assert_eq!((p.song_count, p.cover_art, p.owner), (Some(14), None, None));
    }

    #[test]
    fn lyrics_are_synced_only_when_every_line_has_a_time() {
        let synced = lyrics_of(&json!({"Lyrics": [{"Text": "b", "Start": 50_000_000i64}, {"Text": "a", "Start": 10_000_000i64}]})).unwrap();
        assert!(synced.synced);
        assert_eq!((synced.lines[0].text.as_str(), synced.lines[0].start_ms), ("a", Some(1000)));
        let plain = lyrics_of(&json!({"Lyrics": [{"Text": "one"}, {"Text": "two", "Start": 5}]})).unwrap();
        assert!(!plain.synced);
        assert!(plain.lines.iter().all(|l| l.start_ms.is_none()));
        assert!(lyrics_of(&json!({"Lyrics": [{"Text": " "}]})).is_none());
        assert!(lyrics_of(&json!({})).is_none());
    }

    #[test]
    fn the_login_answer_must_name_a_token_and_a_user() {
        assert!(session_of(&json!({"AccessToken": "t", "User": {"Id": "u"}})).is_ok());
        assert!(session_of(&json!({"User": {"Id": "u"}})).is_err());
        assert!(session_of(&json!({"AccessToken": "t"})).is_err());
    }

    #[test]
    fn a_jellyfin_server_is_told_from_the_name_it_gives() {
        assert!(is_jellyfin(&json!({"ProductName": "Jellyfin Server", "Version": "10.10.3"})));
        assert!(!is_jellyfin(&json!({"ProductName": "Navidrome"})));
        assert!(!is_jellyfin(&json!({})));
        let info = info_of(&json!({"ProductName": "Jellyfin Server", "Version": "10.10.3"}));
        assert_eq!((info.server_type.as_deref(), info.server_version.as_deref(), info.open_subsonic), (Some("jellyfin"), Some("10.10.3"), false));
    }

    #[test]
    fn dates_are_written_and_read_the_same_way() {
        assert_eq!(iso_of(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_of(1_781_778_030), "2026-06-18T10:20:30Z");
        for secs in [0, 86_399, 951_782_400, 1_700_000_000, 1_781_778_030] {
            assert_eq!(unix_secs(&iso_of(secs)), Some(secs));
        }
        // Jellyfin writes seven decimals and a Z.
        assert_eq!(unix_secs("2024-05-01T12:34:56.1234567Z"), Some(1_714_566_896));
    }

    #[test]
    fn an_id_that_jellyfin_would_not_have_made_never_reaches_an_address() {
        assert!(path_id("0a1b2c3d4e5f60718293a4b5c6d7e8f9").is_ok());
        assert!(path_id("../Users").is_err());
        assert!(path_id("").is_err());
        assert!(path_id("a?b").is_err());
        assert!(matches!(path_id("local-1"), Err(Error::LocalId)));
    }

    // ---- the calls, against a server on this computer ----

    /// Each route (the start of the request line) answers from its queue; the last answer stays. Every request is written
    /// down as `line | authorization | body`.
    fn serve(routes: Vec<(&'static str, Vec<(u16, Value)>)>) -> (Client, Seen) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: Seen = Arc::default();
        let log = seen.clone();
        let mut queues: Vec<(&'static str, VecDeque<(u16, Value)>)> = routes.into_iter().map(|(r, a)| (r, a.into())).collect();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let (mut length, mut auth) = (0, String::new());
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    let lower = h.to_lowercase();
                    if let Some(v) = lower.strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                    if lower.starts_with("authorization:") {
                        auth = h.trim()["authorization:".len()..].trim().to_string();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let line = line.trim_end_matches(" HTTP/1.1\r\n").to_string();
                log.lock().unwrap().push(format!("{line} | {auth} | {}", String::from_utf8_lossy(&body)));
                let (status, answer) = queues
                    .iter_mut()
                    .find(|(start, _)| line.starts_with(start))
                    .map_or((404, Value::Null), |(_, q)| if q.len() > 1 { q.pop_front().unwrap() } else { q.front().cloned().unwrap() });
                let text = if answer.is_null() { String::new() } else { answer.to_string() };
                let _ = write!(reader.get_mut(), "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len());
            }
        });
        (Client::with_kind(ServerKind::Jellyfin, &format!("http://127.0.0.1:{port}"), "alice", "pw-secret").unwrap(), seen)
    }

    fn login() -> (&'static str, Vec<(u16, Value)>) {
        ("POST /Users/AuthenticateByName", vec![(200, json!({"AccessToken": "tok-1", "ServerId": "s", "User": {"Id": "u1", "Name": "alice"}}))])
    }

    #[tokio::test]
    async fn ping_logs_in_with_the_password_once_and_names_the_server() {
        let (client, seen) = serve(vec![login(), ("GET /System/Info/Public", vec![(200, json!({"ProductName": "Jellyfin Server", "Version": "10.10.3", "Id": "x"}))])]);
        let info = client.ping().await.unwrap();
        assert_eq!((info.server_type.as_deref(), info.server_version.as_deref()), (Some("jellyfin"), Some("10.10.3")));
        let seen = seen.lock().unwrap();
        assert!(seen[0].starts_with("POST /Users/AuthenticateByName"));
        assert!(seen[0].contains("MediaBrowser Client=\"Vizamba\"") && !seen[0].contains("Token="), "{}", seen[0]);
        assert!(seen[0].contains("\"Pw\":\"pw-secret\"") && seen[0].contains("\"Username\":\"alice\""));
        assert!(!seen[1].contains("pw-secret"));
        assert!(!format!("{client:?}").contains("tok-1"));
    }

    #[tokio::test]
    async fn a_ping_and_a_sync_at_the_same_time_never_find_themselves_signed_out() {
        let page = json!({"Items": [song_json()], "TotalRecordCount": 1});
        let (client, _) = serve(vec![login(), ("GET /System/Info/Public", vec![(200, json!({"ProductName": "Jellyfin Server", "Version": "10.10.3"}))]), ("GET /Items?", vec![(200, page)])]);
        let client = Arc::new(client);
        let mut jobs = Vec::new();
        for i in 0..12 {
            let c = client.clone();
            jobs.push(tokio::spawn(async move { if i % 3 == 0 { c.ping().await.map(|_| ()) } else { c.songs_page(0, 10).await.map(|_| ()) } }));
        }
        for j in jobs {
            j.await.unwrap().expect("no call fails for want of a session");
        }
    }

    #[tokio::test]
    async fn a_wrong_login_is_the_usual_wrong_login() {
        let (client, _) = serve(vec![("POST /Users/AuthenticateByName", vec![(401, json!("Error processing request."))])]);
        assert!(matches!(client.ping().await, Err(Error::Api { code: 40, .. })));
    }

    #[tokio::test]
    async fn songs_are_asked_for_a_page_at_a_time_with_the_token_in_the_header_only() {
        let page = json!({"Items": [song_json()], "TotalRecordCount": 1, "StartIndex": 500});
        let (client, seen) = serve(vec![login(), ("GET /Items?", vec![(200, page)])]);
        let songs = client.songs_page(500, 500).await.unwrap();
        assert_eq!(songs.len(), 1);
        let seen = seen.lock().unwrap();
        let ask = &seen[1];
        assert!(ask.contains("includeItemTypes=Audio") && ask.contains("recursive=true") && ask.contains("startIndex=500") && ask.contains("limit=500") && ask.contains("userId=u1"), "{ask}");
        assert!(ask.contains("Token=\"tok-1\""), "{ask}");
        assert!(!ask.split(" | ").next().unwrap().contains("tok-1"), "no token in the address: {ask}");
    }

    #[tokio::test]
    async fn a_token_the_server_no_longer_knows_is_replaced_once() {
        let page = json!({"Items": [], "TotalRecordCount": 0});
        let (client, seen) = serve(vec![
            ("POST /Users/AuthenticateByName", vec![(200, json!({"AccessToken": "old", "User": {"Id": "u1"}})), (200, json!({"AccessToken": "new", "User": {"Id": "u1"}}))]),
            ("GET /Items?", vec![(401, Value::Null), (200, page)]),
        ]);
        assert!(client.songs_page(0, 10).await.unwrap().is_empty());
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 4, "{seen:?}");
        assert!(seen[1].contains("Token=\"old\"") && seen[3].contains("Token=\"new\""));
    }

    #[tokio::test]
    async fn the_library_is_read_with_the_same_calls_the_sync_makes() {
        let artists = json!({"Items": [{"Id": "ar1", "Name": "Nova"}], "TotalRecordCount": 1});
        let albums = json!({"Items": [{"Id": "al1", "Name": "Neon", "DateCreated": "2024-05-01T12:34:56.1234567Z", "AlbumArtists": [{"Name": "Nova", "Id": "ar1"}]}], "TotalRecordCount": 1});
        let (client, seen) = serve(vec![login(), ("GET /Artists/AlbumArtists", vec![(200, artists)]), ("GET /Items?", vec![(200, albums)])]);
        assert_eq!(client.artists().await.unwrap()[0].name, "Nova");
        let page = client.album_page(AlbumListKind::Newest, 50, 0).await.unwrap();
        assert_eq!(page.albums[0].artist_id.as_deref(), Some("ar1"));
        assert_eq!(page.created.get("al1"), Some(&1_714_566_896));
        let seen = seen.lock().unwrap();
        assert!(seen[2].contains("includeItemTypes=MusicAlbum") && seen[2].contains("sortBy=DateCreated") && seen[2].contains("sortOrder=Descending"), "{}", seen[2]);
    }

    #[tokio::test]
    async fn a_playlist_is_made_added_to_and_emptied_by_entry_id() {
        let entries = json!({"Items": [{"Id": "s1", "Name": "One", "PlaylistItemId": "e1"}, {"Id": "s2", "Name": "Two", "PlaylistItemId": "e2"}]});
        let (client, seen) = serve(vec![
            login(),
            ("POST /Playlists/pl9/Items", vec![(204, Value::Null)]),
            ("POST /Playlists", vec![(200, json!({"Id": "pl9"}))]),
            ("GET /Playlists/pl9/Items", vec![(200, entries)]),
            ("DELETE /Playlists/pl9/Items", vec![(204, Value::Null)]),
            ("DELETE /Items/pl9", vec![(204, Value::Null)]),
        ]);
        let ids = vec!["s1".to_string(), "s2".to_string()];
        let id = client.create_playlist_id("Drive", &ids).await.unwrap();
        assert_eq!(id, "pl9");
        client.add_to_playlist(&id, &["s3".to_string()]).await.unwrap();
        client.remove_from_playlist(&id, 1).await.unwrap();
        client.delete_playlist(&id).await.unwrap();
        let seen = seen.lock().unwrap();
        let create = seen.iter().find(|l| l.starts_with("POST /Playlists | ")).unwrap();
        assert!(create.contains("\"Name\":\"Drive\"") && create.contains("\"Ids\":[\"s1\",\"s2\"]") && create.contains("\"MediaType\":\"Audio\"") && create.contains("\"UserId\":\"u1\""), "{create}");
        assert!(seen.iter().any(|l| l.starts_with("POST /Playlists/pl9/Items?ids=s3&userId=u1")));
        assert!(seen.iter().any(|l| l.starts_with("DELETE /Playlists/pl9/Items?entryIds=e2")), "{seen:?}");
        assert!(seen.iter().any(|l| l.starts_with("DELETE /Items/pl9")));
    }

    #[tokio::test]
    async fn favourites_and_plays_are_reported_the_jellyfin_way() {
        let (client, seen) = serve(vec![
            login(),
            ("POST /UserFavoriteItems/s1", vec![(200, json!({"IsFavorite": true}))]),
            ("DELETE /UserFavoriteItems/s1", vec![(200, json!({"IsFavorite": false}))]),
            ("POST /Sessions/Playing", vec![(204, Value::Null)]),
            ("POST /UserPlayedItems/s1", vec![(200, json!({"Played": true}))]),
        ]);
        client.set_starred("s1", true).await.unwrap();
        client.set_starred("s1", false).await.unwrap();
        client.scrobble("s1", None, false).await.unwrap();
        client.scrobble("s1", Some(1_781_778_030_000), true).await.unwrap();
        let seen = seen.lock().unwrap();
        assert!(seen.iter().any(|l| l.starts_with("POST /UserFavoriteItems/s1?userId=u1")));
        assert!(seen.iter().any(|l| l.starts_with("DELETE /UserFavoriteItems/s1?userId=u1")));
        assert!(seen.iter().any(|l| l.starts_with("POST /Sessions/Playing") && l.contains("\"ItemId\":\"s1\"")));
        assert!(seen.iter().any(|l| l.starts_with("POST /UserPlayedItems/s1?userId=u1&datePlayed=2026-06-18T10%3A20%3A30Z")), "{seen:?}");
    }

    #[tokio::test]
    async fn lyrics_come_back_and_none_is_not_a_failure() {
        let (client, _) = serve(vec![login(), ("GET /Audio/s1/Lyrics", vec![(200, json!({"Lyrics": [{"Text": "la", "Start": 10_000_000i64}]}))]), ("GET /Audio/s2/Lyrics", vec![(404, Value::Null)])]);
        assert!(client.lyrics("s1").await.unwrap().is_some_and(|l| l.synced));
        assert!(client.lyrics("s2").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn what_only_a_subsonic_server_can_do_is_refused_before_anything_is_sent() {
        let client = Client::with_kind(ServerKind::Jellyfin, "http://127.0.0.1:1", "u", "p").unwrap();
        assert!(matches!(client.set_rating("s1", 3).await, Err(Error::Unsupported)));
        assert!(matches!(client.similar_songs("s1", 5, false).await, Err(Error::Unsupported)));
        assert!(matches!(client.radio_stations().await, Err(Error::Unsupported)));
        assert!(matches!(client.create_share(&["s1".into()], "").await, Err(Error::Unsupported)));
        assert!(client.extensions().await.is_empty());
        for f in [crate::subsonic::Feature::Rating, crate::subsonic::Feature::ActivityService, crate::subsonic::Feature::SmartPlaylists] {
            assert!(!client.supports(f));
            assert!(Client::new("http://127.0.0.1:1", "u", "p").unwrap().supports(f));
        }
    }

    #[tokio::test]
    async fn the_address_for_a_speaker_carries_the_token_only_once_there_is_one() {
        let (client, _) = serve(vec![login(), ("GET /System/Info/Public", vec![(200, json!({"ProductName": "Jellyfin Server"}))])]);
        assert!(!client.stream_url("s1", 0).as_str().contains("ApiKey"));
        client.ready().await.unwrap();
        let url = client.stream_url("s1", 0);
        assert!(url.path().ends_with("/Audio/s1/stream") && url.query().unwrap().contains("static=true") && url.query().unwrap().contains("ApiKey=tok-1"), "{url}");
        assert!(client.cover_art_url("c1", Some(64)).query().unwrap().contains("maxWidth=64"));
    }

    #[tokio::test]
    async fn the_kind_is_found_from_what_the_server_says_about_itself() {
        let (jf, _) = serve(vec![("GET /System/Info/Public", vec![(200, json!({"ProductName": "Jellyfin Server", "Version": "10.10.3"}))])]);
        assert_eq!(Client::detect_kind(jf.address()).await, ServerKind::Jellyfin);
        let (other, _) = serve(vec![("GET /System/Info/Public", vec![(404, Value::Null)])]);
        assert_eq!(Client::detect_kind(other.address()).await, ServerKind::Subsonic);
        assert_eq!(Client::detect_kind("http://127.0.0.1:1").await, ServerKind::Subsonic);
        // A Navidrome with its Jellyfin API on says "Jellyfin" at /System/Info/Public but answers the Subsonic API too: Subsonic wins.
        let (both, _) = serve(vec![
            ("GET /System/Info/Public", vec![(200, json!({"ProductName": "Jellyfin Server", "Version": "10.10.3"}))]),
            ("GET /rest/ping", vec![(200, json!({"subsonic-response": {"status": "failed", "version": "1.16.1", "error": {"code": 10, "message": "missing"}}}))]),
        ]);
        assert_eq!(Client::detect_kind(both.address()).await, ServerKind::Subsonic);
        assert_eq!(ServerKind::parse("jellyfin"), ServerKind::Jellyfin);
        assert_eq!(ServerKind::parse(""), ServerKind::Subsonic);
        assert_eq!(ServerKind::parse(ServerKind::Jellyfin.as_str()), ServerKind::Jellyfin);
    }
}
