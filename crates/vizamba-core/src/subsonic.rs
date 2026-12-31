//! A client for the (Open)Subsonic REST API, as served by Navidrome.
//!
//! Authentication is the API's token scheme: every request carries the user name,
//! a random salt and `md5(password + salt)`. The password itself is never sent
//! and never appears in URLs, logs or error messages.

use crate::activity::Heard;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;
use url::Url;

/// API version we speak (1.16.1 is what OpenSubsonic builds on).
const API_VERSION: &str = "1.16.1";
const CLIENT_NAME: &str = "Vizamba";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Network or HTTP problem (the URL, which holds the auth token, is stripped).
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),
    /// The server answered, but with an error (wrong password, unknown id, ...).
    #[error("server error {code}: {message}")]
    Api { code: i64, message: String },
    #[error("unexpected response: {0}")]
    BadResponse(String),
    /// This device could not keep what was read (a full disk, a damaged database): the server is not at fault.
    #[error("could not keep the library: {0}")]
    Storage(String),
    #[error("invalid server address: {0}")]
    BadAddress(String),
    /// The id belongs to this device alone: nothing was sent.
    #[error("that is only on this device, so the server is not asked about it")]
    LocalId,
    /// The kind of server in use cannot do this (nothing was sent). The apps do not offer such things (see [`Feature`]).
    #[error("this server does not offer that")]
    Unsupported,
}

pub type Result<T> = std::result::Result<T, Error>;

/// The parameters of a call that name something by its id.
const ID_PARAMS: [&str; 4] = ["id", "songId", "songIdToAdd", "playlistId"];

/// The last line before the network: an id of this device's own is never sent.
pub(crate) fn server_id(id: &str) -> Result<()> {
    if vizamba_storage::is_local(id) {
        return Err(Error::LocalId);
    }
    Ok(())
}

/// The most a JSON answer or a cover picture may be (a bigger one is not from a sane server).
pub(crate) const MAX_JSON: u64 = 64 * 1024 * 1024;
pub(crate) const MAX_COVER: u64 = 8 * 1024 * 1024;

/// For audio and pictures: they do not pack, and a download is checked against the length the server gives.
pub(crate) fn as_it_is(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    request.header(reqwest::header::ACCEPT_ENCODING, "identity")
}

pub(crate) async fn capped(resp: reqwest::Response, max: u64) -> Result<Vec<u8>> {
    use crate::net::{read_capped, CapError};
    read_capped(resp, max).await.map_err(|e| match e {
        CapError::Network(e) => Error::Http(e.without_url()),
        CapError::TooBig => Error::BadResponse("the answer is too big".into()),
    })
}

// ---- data ----

// The library records live in the storage crate (they are what gets saved); the client
// parses the server's JSON straight into them.
pub use vizamba_storage::model::{Album, AlbumDetail, Artist, ArtistRef, Playlist, ReplayGain, Song};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WordTime {
    pub at_ms: i64,
    pub at_char: usize,
}

/// One line of lyrics; `start_ms` is set for synced lyrics.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LyricLine {
    pub start_ms: Option<i64>,
    pub text: String,
    pub words: Vec<WordTime>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lyrics {
    /// Every line has a start time (karaoke style); otherwise plain text.
    pub synced: bool,
    pub lines: Vec<LyricLine>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArtistDetail {
    pub artist: Artist,
    pub albums: Vec<Album>,
}

/// What `ping` learns about the server.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerInfo {
    pub api_version: String,
    /// "navidrome", "gonic", ... if the server says.
    pub server_type: Option<String>,
    pub server_version: Option<String>,
    /// True if the server implements the OpenSubsonic extensions.
    pub open_subsonic: bool,
}

/// A page of the server's albums.
#[derive(Debug, Clone, Default)]
pub struct AlbumPage {
    pub albums: Vec<Album>,
    /// Album id -> when it was added, in seconds since the Unix epoch; only those the server dated.
    pub created: std::collections::HashMap<String, i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlbumListKind {
    Newest,
    Recent,
    Frequent,
    Random,
    AlphabeticalByName,
    AlphabeticalByArtist,
    Starred,
}

impl AlbumListKind {
    fn as_param(self) -> &'static str {
        match self {
            AlbumListKind::Newest => "newest",
            AlbumListKind::Recent => "recent",
            AlbumListKind::Frequent => "frequent",
            AlbumListKind::Random => "random",
            AlbumListKind::AlphabeticalByName => "alphabeticalByName",
            AlbumListKind::AlphabeticalByArtist => "alphabeticalByArtist",
            AlbumListKind::Starred => "starred",
        }
    }
}

// ---- the kind of server ----

/// Which API a server speaks. Saved as `as_str()` beside the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ServerKind {
    /// OpenSubsonic: Navidrome, Gonic, Airsonic and friends.
    #[default]
    Subsonic,
    Jellyfin,
}

impl ServerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ServerKind::Subsonic => "subsonic",
            ServerKind::Jellyfin => "jellyfin",
        }
    }

    /// What was saved; anything else (a settings file from before, an empty one) is a Subsonic server.
    pub fn parse(saved: &str) -> Self {
        if saved.trim().eq_ignore_ascii_case("jellyfin") {
            ServerKind::Jellyfin
        } else {
            ServerKind::Subsonic
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feature {
    /// Star ratings of songs.
    Rating,
    /// Start radio: songs like this one.
    SimilarSongs,
    /// Share links for people without the app.
    ShareLinks,
    /// The server's internet radio stations.
    InternetRadio,
    /// Navidrome's smart playlists.
    SmartPlaylists,
    /// Today's playlist (needs Navidrome's own API and the Activity service).
    Mixes,
    /// Choosing a playlist's picture.
    PlaylistPictures,
    /// The Activity service (party, chat, your devices, profiles): its login is the Subsonic token.
    ActivityService,
    /// Who is listening on the server right now.
    ServerPresence,
    /// Handing a song to a speaker by its address.
    Casting,
}

// ---- the client ----

/// A login as an Activity service is given it, with the host of the music server it is for.
#[derive(Clone)]
pub struct ServiceAuth {
    pub server: String,
    pub user: String,
    pub token: String,
    pub salt: String,
}

/// The most song ids sent in one call.
const IDS_PER_CALL: usize = 100;

/// A login to Navidrome's own API.
pub(crate) struct NativeSession {
    token: String,
    /// The id of the user it names.
    pub user_id: String,
}

pub struct Client {
    pub(crate) http: reqwest::Client,
    pub(crate) base: Url,
    pub(crate) user: String,
    pub(crate) password: String,
    kind: ServerKind,
    /// The Jellyfin session (a token kept in memory only, never saved).
    pub(crate) jf: crate::jellyfin::State,
}

impl std::fmt::Debug for Client {
    /// The address only: never the user name, password or tokens.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").field("base", &self.base.as_str()).finish_non_exhaustive()
    }
}

impl Client {
    /// `base_url` is the server's address, e.g. `https://music.example.com`
    /// (a trailing path such as `/navidrome` is fine; without `http://` or
    /// `https://` in front, `https://` is assumed).
    pub fn new(base_url: &str, user: &str, password: &str) -> Result<Self> {
        Self::with_kind(ServerKind::Subsonic, base_url, user, password)
    }

    /// As [`Client::new`], for a server of this kind. Nothing is sent: a Jellyfin login happens on the first call (or [`Client::ready`]).
    pub fn with_kind(kind: ServerKind, base_url: &str, user: &str, password: &str) -> Result<Self> {
        // "music.example.com" is what people type: assume https when no scheme is given.
        let typed = base_url.trim();
        let full = if typed.contains("://") { typed.to_string() } else { format!("https://{typed}") };
        let mut base = Url::parse(&full).map_err(|e| Error::BadAddress(e.to_string()))?;
        if !matches!(base.scheme(), "http" | "https") {
            return Err(Error::BadAddress("the address must start with http:// or https://".into()));
        }
        // A login typed into the address would be stored and shown as part of it.
        if !base.username().is_empty() || base.password().is_some() {
            return Err(Error::BadAddress("the address must not contain a user name or password: type them in their own fields".into()));
        }
        if !base.path().ends_with('/') {
            let p = format!("{}/", base.path());
            base.set_path(&p);
        }
        // The login travels in the address, so a redirect may only stay on the same server (or go
        // from http to https on it), never hand the login to another host.
        let policy = reqwest::redirect::Policy::custom(|attempt| {
            let same_server = attempt.previous().first().is_some_and(|first| {
                first.host_str() == attempt.url().host_str()
                    && (first.port_or_known_default() == attempt.url().port_or_known_default() || attempt.url().scheme() == "https")
            });
            if attempt.previous().len() >= 5 {
                attempt.error("too many redirects")
            } else if same_server {
                attempt.follow()
            } else {
                attempt.stop()
            }
        });
        // Lists come packed, a tenth of the size (`as_it_is` for what must not). Everything goes through this one client, so the
        // server's certificate is checked for one connection and not again for each kind of call.
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(15))
            // A server that stops sending for this long is given up on (a download or a call).
            .read_timeout(std::time::Duration::from_secs(30))
            .redirect(policy)
            .gzip(true)
            .build()
            .unwrap_or_default();
        let jf = crate::jellyfin::State::new(&base, user);
        Ok(Self { http, base, user: user.to_string(), password: password.to_string(), kind, jf })
    }

    /// Whether this is the login of `other`: the same server and the same user.
    pub fn same_login(&self, other: &Client) -> bool {
        self.base == other.base && self.user == other.user
    }

    /// Which API this client speaks.
    pub fn kind(&self) -> ServerKind {
        self.kind
    }

    /// Whether the server can do this; the apps offer nothing that it cannot.
    pub fn supports(&self, feature: Feature) -> bool {
        match self.kind {
            ServerKind::Subsonic => true,
            // Everything a Jellyfin server lacks, in one place: see the design note.
            ServerKind::Jellyfin => {
                let _ = feature;
                false
            }
        }
    }

    /// Log in when this kind of server needs it and there is no session yet (nothing for Subsonic, whose token goes in
    /// every call). Callers that build a URL by hand (casting, the phone's pictures) wait for this first.
    pub async fn ready(&self) -> Result<()> {
        if self.kind == ServerKind::Jellyfin {
            self.jf_ready().await?;
        }
        Ok(())
    }

    fn jellyfin(&self) -> bool {
        self.kind == ServerKind::Jellyfin
    }

    /// `md5(password + salt)` as lower-case hex.
    fn token(password: &str, salt: &str) -> String {
        format!("{:x}", md5::compute(format!("{password}{salt}")))
    }

    /// What the activity service needs to confirm this login with the server: the user name and a fresh
    /// token and salt (never the password), and which server they are for.
    pub fn auth_for_service(&self) -> ServiceAuth {
        if self.jellyfin() {
            // No Activity service for a Jellyfin server: this carries no login, only the host (the apps do not ask, see `Feature`).
            return ServiceAuth { server: self.base.host_str().unwrap_or_default().to_string(), user: self.user.clone(), token: String::new(), salt: String::new() };
        }
        let salt = Self::salt();
        ServiceAuth { server: self.base.host_str().unwrap_or_default().to_string(), user: self.user.clone(), token: Self::token(&self.password, &salt), salt }
    }

    /// A fresh random salt (the salt is not secret, but must not repeat).
    fn salt() -> String {
        let mut h = RandomState::new().build_hasher();
        h.write_u8(1);
        let a = h.finish();
        let mut h = RandomState::new().build_hasher();
        h.write_u8(2);
        format!("{a:016x}{:016x}", h.finish())
    }

    /// The full URL of an API method with authentication and `extra` parameters.
    fn url(&self, method: &str, extra: &[(&str, String)]) -> Url {
        let mut url = self.base.join(&format!("rest/{method}")).expect("method names are valid path segments");
        let salt = Self::salt();
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("u", &self.user);
            q.append_pair("t", &Self::token(&self.password, &salt));
            q.append_pair("s", &salt);
            q.append_pair("v", API_VERSION);
            q.append_pair("c", CLIENT_NAME);
            q.append_pair("f", "json");
            for (k, v) in extra {
                q.append_pair(k, v);
            }
        }
        url
    }

    /// Call a method and return the `subsonic-response` object, or the server's error.
    async fn call(&self, method: &str, extra: &[(&str, String)]) -> Result<Value> {
        for (_, id) in extra.iter().filter(|(name, _)| ID_PARAMS.contains(name)) {
            server_id(id)?;
        }
        let resp = self
            .http
            .get(self.url(method, extra))
            .timeout(std::time::Duration::from_secs(120))
            .send()
            .await
            .map_err(|e| e.without_url())?
            .error_for_status()
            .map_err(|e| e.without_url())?;
        let bytes = capped(resp, MAX_JSON).await?;
        let body: Value = serde_json::from_slice(&bytes).map_err(|e| Error::BadResponse(e.to_string()))?;
        parse_envelope(body)
    }

    async fn get<T: DeserializeOwned>(&self, method: &str, extra: &[(&str, String)], key: &str) -> Result<T> {
        let mut resp = self.call(method, extra).await?;
        let part = resp.get_mut(key).map(Value::take).ok_or_else(|| Error::BadResponse(format!("no `{key}` in the answer")))?;
        serde_json::from_value(part).map_err(|e| Error::BadResponse(e.to_string()))
    }

    // ---- methods ----

    /// The server's address, without any login (it is what a half-read sync is matched to).
    pub fn address(&self) -> &str {
        self.base.as_str()
    }

    /// Check the address and the login.
    pub async fn ping(&self) -> Result<ServerInfo> {
        if self.jellyfin() {
            return self.jf_ping().await;
        }
        let r = self.call("ping", &[]).await?;
        Ok(server_info(&r))
    }

    /// Every artist, flattened out of the server's A-Z index.
    pub async fn artists(&self) -> Result<Vec<Artist>> {
        if self.jellyfin() {
            return self.jf_artists().await;
        }
        let r = self.call("getArtists", &[]).await?;
        parse_artists(&r)
    }

    pub async fn artist(&self, id: &str) -> Result<ArtistDetail> {
        if self.jellyfin() {
            return self.jf_artist(id).await;
        }
        #[derive(Deserialize)]
        struct Raw {
            #[serde(flatten)]
            artist: Artist,
            #[serde(default)]
            album: Vec<Album>,
        }
        let raw: Raw = self.get("getArtist", &[("id", id.to_string())], "artist").await?;
        Ok(ArtistDetail { artist: raw.artist, albums: raw.album })
    }

    pub async fn album(&self, id: &str) -> Result<AlbumDetail> {
        if self.jellyfin() {
            return self.jf_album(id).await;
        }
        let r = self.call("getAlbum", &[("id", id.to_string())]).await?;
        parse_album(&r)
    }

    /// One song by its id (for a song the local copy of the library does not know yet).
    pub async fn song(&self, id: &str) -> Result<Song> {
        if self.jellyfin() {
            return self.jf_song(id).await;
        }
        self.get("getSong", &[("id", id.to_string())], "song").await
    }

    /// Lyrics of a song if the server has any (OpenSubsonic `getLyricsBySongId`):
    /// synced ones are preferred.
    pub async fn lyrics(&self, song_id: &str) -> Result<Option<Lyrics>> {
        if self.jellyfin() {
            return self.jf_lyrics(song_id).await;
        }
        let r = self.call("getLyricsBySongId", &[("id", song_id.to_string())]).await?;
        Ok(parse_lyrics(&r))
    }

    pub async fn artist_info(&self, artist_id: &str) -> Result<ServerBio> {
        if self.jellyfin() {
            return self.jf_artist_info(artist_id).await;
        }
        let r = self.call("getArtistInfo2", &[("id", artist_id.to_string()), ("count", "0".to_string())]).await?;
        Ok(parse_artist_info(&r))
    }

    /// The songs marked as favourites.
    pub async fn starred(&self) -> Result<Vec<Song>> {
        if self.jellyfin() {
            return self.jf_starred().await;
        }
        let r = self.call("getStarred2", &[]).await?;
        let list = r.pointer("/starred2/song").and_then(Value::as_array).cloned().unwrap_or_default();
        list.into_iter().map(|a| serde_json::from_value(a).map_err(|e| Error::BadResponse(e.to_string()))).collect()
    }

    /// Mark a song as a favourite (or take the mark away).
    pub async fn set_starred(&self, song_id: &str, starred: bool) -> Result<()> {
        if self.jellyfin() {
            return self.jf_set_starred(song_id, starred).await;
        }
        self.call(if starred { "star" } else { "unstar" }, &[("id", song_id.to_string())]).await.map(|_| ())
    }

    /// Rate a song from 1 to 5 stars, or take the rating away with 0.
    pub async fn set_rating(&self, song_id: &str, rating: u8) -> Result<()> {
        if self.jellyfin() {
            return Err(Error::Unsupported);
        }
        self.call("setRating", &[("id", song_id.to_string()), ("rating", rating.min(5).to_string())]).await.map(|_| ())
    }

    pub async fn playlists(&self) -> Result<Vec<Playlist>> {
        if self.jellyfin() {
            return self.jf_playlists().await;
        }
        let r = self.call("getPlaylists", &[]).await?;
        parse_playlists(&r)
    }

    /// Make a new playlist, optionally with some songs already in it.
    pub async fn create_playlist(&self, name: &str, song_ids: &[String]) -> Result<()> {
        if self.jellyfin() {
            return self.jf_create_playlist(name, song_ids).await.map(|_| ());
        }
        if song_ids.len() > IDS_PER_CALL {
            return self.create_playlist_id(name, song_ids).await.map(|_| ());
        }
        let mut extra = vec![("name", name.to_string())];
        extra.extend(song_ids.iter().map(|id| ("songId", id.clone())));
        self.call("createPlaylist", &extra).await.map(|_| ())
    }

    /// As `create_playlist`, giving the id of the playlist that was made.
    pub async fn create_playlist_id(&self, name: &str, song_ids: &[String]) -> Result<String> {
        if self.jellyfin() {
            return self.jf_create_playlist(name, song_ids).await;
        }
        let (first, rest) = song_ids.split_at(song_ids.len().min(IDS_PER_CALL));
        let mut extra = vec![("name", name.to_string())];
        extra.extend(first.iter().map(|id| ("songId", id.clone())));
        let r = self.call("createPlaylist", &extra).await?;
        let id = r.pointer("/playlist/id").and_then(Value::as_str).map(str::to_string).ok_or_else(|| Error::BadResponse("no id for the new playlist".into()))?;
        self.append_in_parts(&id, rest).await?;
        Ok(id)
    }

    /// Songs go in the address of a call, so a long list is added a part at a time (an address can only be so long).
    async fn append_in_parts(&self, playlist_id: &str, song_ids: &[String]) -> Result<()> {
        for part in song_ids.chunks(IDS_PER_CALL) {
            self.add_to_playlist(playlist_id, part).await?;
        }
        Ok(())
    }

    /// Put exactly these songs in a playlist, in this order.
    pub async fn replace_playlist(&self, id: &str, song_ids: &[String]) -> Result<()> {
        if self.jellyfin() {
            return { let _ = (id, song_ids); Err(Error::Unsupported) };
        }
        let (first, rest) = song_ids.split_at(song_ids.len().min(IDS_PER_CALL));
        let mut extra = vec![("playlistId", id.to_string())];
        extra.extend(first.iter().map(|id| ("songId", id.clone())));
        self.call("createPlaylist", &extra).await?;
        self.append_in_parts(id, rest).await
    }

    /// Make a playlist private and give it this comment.
    pub async fn hide_playlist(&self, id: &str, comment: &str) -> Result<()> {
        if self.jellyfin() {
            return { let _ = (id, comment); Err(Error::Unsupported) };
        }
        let extra = [("playlistId", id.to_string()), ("public", "false".to_string()), ("comment", comment.to_string())];
        self.call("updatePlaylist", &extra).await.map(|_| ())
    }

    /// Whether a playlist is public, and its comment, as far as the server says.
    pub async fn playlist_visibility(&self, id: &str) -> Result<(Option<bool>, Option<String>)> {
        if self.jellyfin() {
            return { let _ = id; Err(Error::Unsupported) };
        }
        let r = self.call("getPlaylist", &[("id", id.to_string())]).await?;
        let p = r.get("playlist").ok_or_else(|| Error::BadResponse("no `playlist` in the answer".into()))?;
        Ok((p.get("public").and_then(Value::as_bool), p.get("comment").and_then(Value::as_str).map(str::to_string)))
    }

    /// Append songs to the end of a playlist.
    pub async fn add_to_playlist(&self, playlist_id: &str, song_ids: &[String]) -> Result<()> {
        if self.jellyfin() {
            return self.jf_add_to_playlist(playlist_id, song_ids).await;
        }
        let mut extra = vec![("playlistId", playlist_id.to_string())];
        extra.extend(song_ids.iter().map(|id| ("songIdToAdd", id.clone())));
        self.call("updatePlaylist", &extra).await.map(|_| ())
    }

    /// Take the song at this position (counting from 0) out of a playlist.
    pub async fn remove_from_playlist(&self, playlist_id: &str, index: usize) -> Result<()> {
        if self.jellyfin() {
            return self.jf_remove_from_playlist(playlist_id, index).await;
        }
        let extra = [("playlistId", playlist_id.to_string()), ("songIndexToRemove", index.to_string())];
        self.call("updatePlaylist", &extra).await.map(|_| ())
    }

    pub async fn delete_playlist(&self, playlist_id: &str) -> Result<()> {
        if self.jellyfin() {
            return self.jf_delete_playlist(playlist_id).await;
        }
        self.call("deletePlaylist", &[("id", playlist_id.to_string())]).await.map(|_| ())
    }

    /// A playlist with its songs, in order.
    pub async fn playlist(&self, id: &str) -> Result<(Playlist, Vec<Song>)> {
        if self.jellyfin() {
            return self.jf_playlist(id).await;
        }
        let r = self.call("getPlaylist", &[("id", id.to_string())]).await?;
        parse_playlist(&r)
    }

    /// A token for Navidrome's own API, which has what Subsonic lacks (playlist pictures, smart playlists' rules).
    async fn native_token(&self) -> Result<String> {
        Ok(self.native_login().await?.token)
    }

    /// Log in to Navidrome's own API (`POST auth/login`): the token for its calls and the id of the user it names.
    /// The password goes in this one request, so only over https (or to this computer itself); the answer's token and
    /// the password are never put in an error.
    pub(crate) async fn native_login(&self) -> Result<NativeSession> {
        let this_computer = matches!(self.base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        if self.base.scheme() != "https" && !this_computer {
            // This call sends the real password (not a token): never over an unencrypted address.
            return Err(Error::BadAddress("this is only sent over https, because it sends your password".into()));
        }
        let login = self.base.join("auth/login").map_err(|e| Error::BadAddress(e.to_string()))?;
        let answer = self
            .http
            .post(login)
            .json(&serde_json::json!({"username": self.user, "password": self.password}))
            .send()
            .await
            .map_err(|e| Error::Http(e.without_url()))?;
        if !answer.status().is_success() {
            return Err(Error::BadResponse(format!("the server's own login was refused (HTTP {})", answer.status().as_u16())));
        }
        let body = answer.json::<Value>().await.map_err(|e| Error::Http(e.without_url()))?;
        let token = body.get("token").and_then(Value::as_str).map(str::to_owned).ok_or_else(|| Error::BadResponse("the server's own login gave no token".into()))?;
        let user_id = body.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
        Ok(NativeSession { token, user_id })
    }

    /// One call to Navidrome's own API with a session from `native_login`. A status that is not a success is an
    /// [`Error::Http`] carrying it; an empty answer is `None`.
    pub(crate) async fn native_call(&self, session: &NativeSession, method: reqwest::Method, path: &str, query: &[(&str, String)], body: Option<&Value>) -> Result<Option<Value>> {
        let mut url = self.base.join(&format!("api/{path}")).map_err(|e| Error::BadAddress(e.to_string()))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query.iter().map(|(k, v)| (*k, v.as_str())));
        }
        let mut request = self.http.request(method, url).header("X-ND-Authorization", format!("Bearer {}", session.token));
        if let Some(body) = body {
            request = request.json(body);
        }
        let answer = request.send().await.map_err(|e| Error::Http(e.without_url()))?.error_for_status().map_err(|e| Error::Http(e.without_url()))?;
        let bytes = capped(answer, MAX_JSON).await?;
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(None);
        }
        serde_json::from_slice(&bytes).map(Some).map_err(|e| Error::BadResponse(e.to_string()))
    }

    /// Take the chosen picture of a playlist off the server again; it goes back to the one the server makes.
    pub async fn delete_playlist_image(&self, playlist_id: &str) -> Result<()> {
        if self.jellyfin() {
            return { let _ = playlist_id; Err(Error::Unsupported) };
        }
        server_id(playlist_id)?;
        let token = self.native_token().await?;
        let url = self.base.join(&format!("api/playlist/{playlist_id}/image")).map_err(|e| Error::BadAddress(e.to_string()))?;
        let answer = self.http.delete(url).header("X-ND-Authorization", format!("Bearer {token}")).send().await.map_err(|e| e.without_url())?;
        if answer.status().is_success() {
            Ok(())
        } else {
            Err(Error::BadResponse(format!("HTTP {}", answer.status().as_u16())))
        }
    }

    /// Set a playlist's picture on the server. Subsonic has no call for this, so it goes through
    /// Navidrome's own API: log in for a token, then upload the image to the playlist. Other
    /// servers answer with an error, which is reported as it is.
    pub async fn upload_playlist_image(&self, playlist_id: &str, bytes: Vec<u8>, file_name: &str, mime: &str) -> Result<()> {
        if self.jellyfin() {
            return { let _ = (playlist_id, bytes, file_name, mime); Err(Error::Unsupported) };
        }
        use reqwest::multipart::{Form, Part};
        server_id(playlist_id)?;
        let token = self.native_token().await?;

        let url = self.base.join(&format!("api/playlist/{playlist_id}/image")).map_err(|e| Error::BadAddress(e.to_string()))?;
        let mut last = String::new();
        // The form field is called "image"; "file" is tried as well in case a version names it so.
        for field in ["image", "file"] {
            let part = Part::bytes(bytes.clone())
                .file_name(file_name.to_owned())
                .mime_str(mime)
                .map_err(|e| Error::BadResponse(e.to_string()))?;
            let answer = self
                .http
                .post(url.clone())
                .header("X-ND-Authorization", format!("Bearer {token}"))
                .multipart(Form::new().part(field, part))
                .send()
                .await?;
            let status = answer.status();
            if status.is_success() {
                return Ok(());
            }
            last = format!("HTTP {}", status.as_u16());
            if !matches!(status.as_u16(), 400 | 415 | 422) {
                break; // not about the field name: another attempt would fail the same way
            }
        }
        Err(Error::BadResponse(format!("the server did not accept the picture ({last})")))
    }

    /// One page of every song on the server (an empty search matches everything).
    pub async fn songs_page(&self, offset: u32, count: u32) -> Result<Vec<Song>> {
        if self.jellyfin() {
            return self.jf_songs_page(offset, count).await;
        }
        parse_songs(&self.song_search(offset, count).await?)
    }

    /// What this user has played or starred, over the whole library. All of it or an error: half a history would
    /// count what is missing as never heard.
    pub async fn listening(&self) -> Result<Vec<Heard>> {
        if self.jellyfin() {
            return Err(Error::Unsupported);
        }
        const PAGE: u32 = 500;
        let mut heard = Vec::new();
        let mut seen = std::collections::HashSet::new();
        loop {
            let r = self.song_search(seen.len() as u32, PAGE).await?;
            let page = r.pointer("/searchResult3/song").and_then(Value::as_array).cloned().unwrap_or_default();
            let before = seen.len();
            for song in &page {
                let Some(id) = song.get("id").and_then(Value::as_str) else { continue };
                if !seen.insert(id.to_string()) {
                    continue;
                }
                let plays = u32::try_from(song.get("playCount").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(u32::MAX);
                let starred = song.get("starred").is_some_and(|s| !s.is_null());
                if plays > 0 || starred {
                    let artist = song.get("artistId").and_then(Value::as_str).unwrap_or_default().to_string();
                    heard.push(Heard { song: id.to_string(), artist, plays, starred });
                }
            }
            // A server that ignores the offset sends the same page again and again: stop then.
            if seen.len() == before || page.len() < PAGE as usize {
                return Ok(heard);
            }
        }
    }

    async fn song_search(&self, offset: u32, count: u32) -> Result<Value> {
        let extra = [
            ("query", String::new()),
            ("artistCount", "0".to_string()),
            ("albumCount", "0".to_string()),
            ("songCount", count.to_string()),
            ("songOffset", offset.to_string()),
        ];
        self.call("search3", &extra).await
    }

    pub async fn album_list(&self, kind: AlbumListKind, size: u32, offset: u32) -> Result<Vec<Album>> {
        Ok(self.album_page(kind, size, offset).await?.albums)
    }

    /// The same list with the date each album was added, where the server tells one.
    pub async fn album_page(&self, kind: AlbumListKind, size: u32, offset: u32) -> Result<AlbumPage> {
        if self.jellyfin() {
            return self.jf_album_page(kind, size, offset).await;
        }
        let extra = [("type", kind.as_param().to_string()), ("size", size.to_string()), ("offset", offset.to_string())];
        let r = self.call("getAlbumList2", &extra).await?;
        parse_album_page(&r)
    }

    /// Where the audio of a song can be streamed from. The URL carries the
    /// login token, so treat it like a secret: do not log it.
    /// `max_bitrate` asks the server to transcode down (0 = original).
    pub fn stream_url(&self, song_id: &str, max_bitrate: u32) -> Url {
        if self.jellyfin() {
            return self.jf_stream_url(song_id, max_bitrate);
        }
        let mut extra = vec![("id", song_id.to_string())];
        if max_bitrate > 0 {
            extra.push(("maxBitRate", max_bitrate.to_string()));
        }
        self.url("stream", &extra)
    }

    /// Start downloading a song's audio. Streaming: the body can be read piece by piece.
    pub async fn open_stream(&self, song_id: &str) -> Result<reqwest::Response> {
        if self.jellyfin() {
            return self.jf_open_stream(song_id).await;
        }
        server_id(song_id)?;
        self.open_audio(self.stream_url(song_id, 0)).await
    }

    /// The same, converted by the server to `format` at most `max_bitrate` kbit/s (for formats the engine cannot decode).
    pub async fn open_converted(&self, song_id: &str, format: &str, max_bitrate: u32) -> Result<reqwest::Response> {
        if self.jellyfin() {
            return self.jf_open_converted(song_id, format, max_bitrate).await;
        }
        server_id(song_id)?;
        let mut url = self.stream_url(song_id, max_bitrate);
        url.query_pairs_mut().append_pair("format", format);
        self.open_audio(url).await
    }

    async fn open_audio(&self, url: Url) -> Result<reqwest::Response> {
        let resp = as_it_is(self.http.get(url)).send().await.map_err(|e| e.without_url())?;
        let resp = resp.error_for_status().map_err(|e| e.without_url())?;
        // A server that cannot serve the file may answer 200 with a JSON error instead.
        if resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.contains("json")) {
            let body: Value = resp.json().await.map_err(|e| e.without_url())?;
            return Err(parse_envelope(body).err().unwrap_or_else(|| Error::BadResponse("the server sent no audio".into())));
        }
        Ok(resp)
    }

    /// Cover art of a song, album or artist (the `cover_art` id), optionally scaled to `size` pixels.
    pub fn cover_art_url(&self, cover_art_id: &str, size: Option<u32>) -> Url {
        if self.jellyfin() {
            return self.jf_cover_url(cover_art_id, size);
        }
        let mut extra = vec![("id", cover_art_id.to_string())];
        if let Some(s) = size {
            extra.push(("size", s.to_string()));
        }
        self.url("getCoverArt", &extra)
    }

    /// The picture itself (JPEG or PNG bytes), scaled to about `size` pixels.
    pub async fn cover_art(&self, cover_art_id: &str, size: u32) -> Result<Vec<u8>> {
        if self.jellyfin() {
            return self.jf_cover_art(cover_art_id, size).await;
        }
        server_id(cover_art_id)?;
        let resp = as_it_is(self.http.get(self.cover_art_url(cover_art_id, Some(size))))
            .send()
            .await
            .map_err(|e| e.without_url())?
            .error_for_status()
            .map_err(|e| e.without_url())?;
        let is_json = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.contains("json"));
        let bytes = capped(resp, MAX_COVER).await?;
        if is_json {
            // The server answered with an error object instead of a picture.
            let body: Value = serde_json::from_slice(&bytes).map_err(|e| Error::BadResponse(e.to_string()))?;
            return Err(parse_envelope(body).err().unwrap_or_else(|| Error::BadResponse("no picture".into())));
        }
        Ok(bytes.to_vec())
    }

    /// The cover as the server keeps it (no size asked, so it is not re-drawn as a still), but only when it is animated and within
    /// the limits (`animcover`); otherwise `None`. The first bytes decide: a JPEG, a PNG or a still WebP is dropped after
    /// `animcover::PROBE_BYTES`, so asking costs next to nothing for an album whose cover does not move. A GIF is read to the
    /// end (its frames can only be counted there), never past `animcover::MAX_BYTES`.
    pub async fn cover_art_animated(&self, cover_art_id: &str) -> Result<Option<Vec<u8>>> {
        use crate::animcover;
        server_id(cover_art_id)?;
        let mut resp = as_it_is(self.http.get(self.cover_art_url(cover_art_id, None)))
            .send()
            .await
            .map_err(|e| e.without_url())?
            .error_for_status()
            .map_err(|e| e.without_url())?;
        if resp.content_length().is_some_and(|n| n > animcover::MAX_BYTES) {
            return Ok(None);
        }
        let mut bytes: Vec<u8> = Vec::new();
        let mut decided = false;
        while let Some(chunk) = resp.chunk().await.map_err(|e| Error::Http(e.without_url()))? {
            if bytes.len() as u64 + chunk.len() as u64 > animcover::MAX_BYTES {
                return Ok(None);
            }
            bytes.extend_from_slice(&chunk);
            if !decided && bytes.len() >= animcover::PROBE_BYTES {
                if !animcover::could_be_animated(&bytes) {
                    return Ok(None);
                }
                decided = true;
            }
        }
        // A body shorter than the probe is no animation; one that is longer has been judged on its first bytes.
        let animated = decided && animcover::scan(&bytes).is_some_and(|s| animcover::judge(bytes.len() as u64, &s).is_ok());
        Ok(animated.then_some(bytes))
    }

    /// What everyone on the server is playing right now (`getNowPlaying`).
    pub async fn now_playing(&self) -> Result<Vec<NowPlaying>> {
        if self.jellyfin() {
            return Ok(Vec::new());
        }
        let r = self.call("getNowPlaying", &[]).await?;
        Ok(parse_now_playing(&r))
    }

    /// A user's picture (`getAvatar`), if the server keeps one.
    pub async fn avatar(&self, username: &str) -> Result<Vec<u8>> {
        if self.jellyfin() {
            return { let _ = username; Err(Error::Unsupported) };
        }
        let resp = as_it_is(self.http.get(self.url("getAvatar", &[("username", username.to_string())])))
            .send()
            .await
            .map_err(|e| e.without_url())?
            .error_for_status()
            .map_err(|e| e.without_url())?;
        let is_json = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.contains("json"));
        let bytes = capped(resp, MAX_COVER).await?;
        if is_json || bytes.is_empty() {
            return Err(Error::BadResponse("no picture".into()));
        }
        Ok(bytes.to_vec())
    }

    /// Tell the server a song is playing now (`submission = false`) or was played
    /// (`true`, with the time it started in milliseconds since the Unix epoch).
    pub async fn scrobble(&self, song_id: &str, started_at_ms: Option<i64>, submission: bool) -> Result<()> {
        if self.jellyfin() {
            return self.jf_scrobble(song_id, started_at_ms, submission).await;
        }
        let mut extra = vec![("id", song_id.to_string()), ("submission", submission.to_string())];
        if let Some(t) = started_at_ms {
            extra.push(("time", t.to_string()));
        }
        self.call("scrobble", &extra).await.map(|_| ())
    }

    // ---- discovery and sharing (`discover.rs` decides what to do with the answers) ----

    /// The OpenSubsonic extensions the server announces, by name. The method needs no login; any problem is "none".
    pub async fn extensions(&self) -> Vec<String> {
        if self.jellyfin() {
            return Vec::new();
        }
        match self.call("getOpenSubsonicExtensions", &[]).await {
            Ok(r) => crate::discover::parse_extensions(&r),
            Err(_) => Vec::new(),
        }
    }

    /// Songs like `id` (a song, an album or an artist), by the legacy `getSimilarSongs` or, with `artist`, `getSimilarSongs2`.
    pub async fn similar_songs(&self, id: &str, count: u32, artist: bool) -> Result<Vec<Song>> {
        if self.jellyfin() {
            return { let _ = (id, count, artist); Err(Error::Unsupported) };
        }
        let method = if artist { "getSimilarSongs2" } else { "getSimilarSongs" };
        let r = self.call(method, &[("id", id.to_string()), ("count", count.to_string())]).await?;
        crate::discover::parse_similar(&r)
    }

    /// Songs that sound like the song `id` (OpenSubsonic `sonicSimilarity`), the likeliest first.
    pub async fn sonic_similar(&self, id: &str, count: u32) -> Result<Vec<Song>> {
        if self.jellyfin() {
            return { let _ = (id, count); Err(Error::Unsupported) };
        }
        let r = self.call("getSonicSimilarTracks", &[("id", id.to_string()), ("count", count.to_string())]).await?;
        crate::discover::parse_sonic(&r)
    }

    /// Make a share link for songs, an album or a playlist (`ids`), optionally with a description.
    pub async fn create_share(&self, ids: &[String], description: &str) -> Result<crate::discover::Share> {
        if self.jellyfin() {
            return { let _ = (ids, description); Err(Error::Unsupported) };
        }
        let mut extra: Vec<(&str, String)> = ids.iter().map(|i| ("id", i.clone())).collect();
        if !description.is_empty() {
            extra.push(("description", description.to_string()));
        }
        let r = self.call("createShare", &extra).await?;
        crate::discover::parse_shares(&r).into_iter().next().ok_or_else(|| Error::BadResponse("the server made no share".into()))
    }

    /// The shares the user has made.
    pub async fn shares(&self) -> Result<Vec<crate::discover::Share>> {
        if self.jellyfin() {
            return Err(Error::Unsupported);
        }
        let r = self.call("getShares", &[]).await?;
        Ok(crate::discover::parse_shares(&r))
    }

    pub async fn delete_share(&self, share_id: &str) -> Result<()> {
        if self.jellyfin() {
            return { let _ = share_id; Err(Error::Unsupported) };
        }
        self.call("deleteShare", &[("id", share_id.to_string())]).await.map(|_| ())
    }

    /// The internet radio stations the server keeps (`radio.rs` reads the answer). A server without them answers with an error
    /// or an empty list: either way the caller shows the page for "no stations".
    pub async fn radio_stations(&self) -> Result<Vec<crate::radio::Station>> {
        if self.jellyfin() {
            return Err(Error::Unsupported);
        }
        let r = self.call("getInternetRadioStations", &[]).await?;
        Ok(crate::radio::parse_stations(&r))
    }

    /// What this server says about itself and how fast it answers: the base of the setup's Test button
    /// (`reach::describe`). The login is checked by the call as always.
    pub async fn ping_timed(&self) -> (std::time::Duration, Result<ServerInfo>) {
        let started = std::time::Instant::now();
        let r = self.ping().await;
        (started.elapsed(), r)
    }
}

/// One entry of `getNowPlaying`: who is playing which song, on what, and how long ago it started.
#[derive(Debug, Clone, PartialEq)]
pub struct NowPlaying {
    pub username: String,
    pub minutes_ago: u32,
    pub player: Option<String>,
    pub song: Song,
}

// ---- parsing (separate so it can be tested without a server) ----

fn parse_now_playing(r: &Value) -> Vec<NowPlaying> {
    let list = r.pointer("/nowPlaying/entry").and_then(Value::as_array).cloned().unwrap_or_default();
    list.into_iter()
        .filter_map(|e| {
            let username = e.get("username").and_then(Value::as_str)?.to_string();
            let minutes_ago = e.get("minutesAgo").and_then(Value::as_u64).unwrap_or(0) as u32;
            let player = e.get("playerName").and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_string);
            let song: Song = serde_json::from_value(e).ok()?;
            Some(NowPlaying { username, minutes_ago, player, song })
        })
        .collect()
}


fn parse_envelope(body: Value) -> Result<Value> {
    let mut resp = match body {
        Value::Object(mut o) => o.remove("subsonic-response").ok_or_else(|| Error::BadResponse("not a Subsonic answer".into()))?,
        _ => return Err(Error::BadResponse("not a JSON object".into())),
    };
    match resp.get("status").and_then(Value::as_str) {
        Some("ok") => Ok(resp),
        Some(_) => {
            let e = resp.get_mut("error").map(Value::take).unwrap_or(Value::Null);
            Err(Error::Api {
                code: e.get("code").and_then(Value::as_i64).unwrap_or(0),
                message: e.get("message").and_then(Value::as_str).unwrap_or("unknown error").to_string(),
            })
        }
        None => Err(Error::BadResponse("no status".into())),
    }
}

fn server_info(r: &Value) -> ServerInfo {
    let text = |k: &str| r.get(k).and_then(Value::as_str).map(str::to_string);
    ServerInfo {
        api_version: text("version").unwrap_or_default(),
        server_type: text("type"),
        server_version: text("serverVersion"),
        open_subsonic: r.get("openSubsonic").and_then(Value::as_bool).unwrap_or(false),
    }
}

fn parse_artists(r: &Value) -> Result<Vec<Artist>> {
    let mut out = Vec::new();
    let indexes = r.pointer("/artists/index").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    for index in indexes {
        for a in index.get("artist").and_then(Value::as_array).into_iter().flatten() {
            out.push(Artist::deserialize(a).map_err(|e| Error::BadResponse(e.to_string()))?);
        }
    }
    Ok(out)
}

fn parse_album(r: &Value) -> Result<AlbumDetail> {
    let a = r.get("album").ok_or_else(|| Error::BadResponse("no `album` in the answer".into()))?;
    let songs = a.get("song").and_then(Value::as_array).cloned().unwrap_or_default();
    Ok(AlbumDetail {
        album: serde_json::from_value(a.clone()).map_err(|e| Error::BadResponse(e.to_string()))?,
        songs: songs
            .into_iter()
            .map(|s| serde_json::from_value(s).map_err(|e| Error::BadResponse(e.to_string())))
            .collect::<Result<_>>()?,
    })
}

pub(crate) fn lrc_time_ms(text: &str) -> Option<i64> {
    let (m, rest) = text.trim().split_once(':')?;
    let minutes: i64 = m.trim().parse().ok().filter(|v| (0..=100_000).contains(v))?;
    let (s, frac) = rest.split_once(['.', ':']).unwrap_or((rest, ""));
    let seconds: i64 = s.trim().parse().ok().filter(|v| (0..=1_000_000).contains(v))?;
    if !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let frac_ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 100,
        2 => frac.parse::<i64>().ok()? * 10,
        _ => frac.get(..3)?.parse::<i64>().ok()?,
    };
    Some((minutes * 60 + seconds) * 1000 + frac_ms)
}

pub(crate) fn take_word_times(text: &str) -> (String, Vec<WordTime>) {
    if !text.contains('<') {
        return (text.to_string(), Vec::new());
    }
    let (mut out, mut words, mut rest) = (String::with_capacity(text.len()), Vec::new(), text);
    while let Some(open) = rest.find('<') {
        let Some(close) = rest[open..].find('>').map(|i| open + i) else { break };
        match lrc_time_ms(&rest[open + 1..close]) {
            Some(at_ms) => {
                out.push_str(&rest[..open]);
                words.push(WordTime { at_ms, at_char: out.chars().count() });
            }
            None => out.push_str(&rest[..=close]),
        }
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    (out, words)
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ServerBio {
    pub text: String,
    pub url: Option<String>,
    pub musicbrainz_id: Option<String>,
}

pub fn parse_artist_info(r: &Value) -> ServerBio {
    let info = &r["artistInfo2"];
    let (text, link) = crate::artistinfo::clean_biography(info["biography"].as_str().unwrap_or(""));
    let url = link.or_else(|| info["lastFmUrl"].as_str().filter(|u| u.starts_with("https://")).map(str::to_string));
    let musicbrainz_id = info["musicBrainzId"].as_str().filter(|m| !m.is_empty()).map(str::to_string);
    ServerBio { text, url, musicbrainz_id }
}

fn parse_lyrics(r: &Value) -> Option<Lyrics> {
    let list = r.pointer("/lyricsList/structuredLyrics")?.as_array()?;
    let pick = list.iter().find(|l| l.get("synced").and_then(Value::as_bool) == Some(true)).or_else(|| list.first())?;
    let synced = pick.get("synced").and_then(Value::as_bool).unwrap_or(false);
    // As in LRC files: a positive offset shows the lyrics sooner, so the times move earlier.
    let offset = pick.get("offset").and_then(Value::as_i64).unwrap_or(0);
    let lines: Vec<LyricLine> = pick
        .get("line")?
        .as_array()?
        .iter()
        .map(|l| {
            let (text, words) = take_word_times(l.get("value").and_then(Value::as_str).unwrap_or(""));
            let words: Vec<WordTime> = words.into_iter().map(|w| WordTime { at_ms: w.at_ms.saturating_sub(offset), ..w }).collect();
            let start = if synced { l.get("start").and_then(Value::as_i64).map(|t| t.saturating_sub(offset)) } else { None };
            LyricLine { start_ms: start.or_else(|| words.first().map(|w| w.at_ms)), text, words }
        })
        .collect();
    // Songs without lyrics (instrumentals) often come back as one empty line: that is no lyrics.
    if lines.iter().all(|l| l.text.trim().is_empty()) {
        return None;
    }
    let mut lines = lines;
    let synced = synced || (!lines.is_empty() && lines.iter().all(|l| l.start_ms.is_some()));
    if synced {
        lines.sort_by_key(|l| l.start_ms.unwrap_or(0)); // a file with lines out of order must not confuse the lookup
    }
    Some(Lyrics { synced, lines })
}

fn parse_playlists(r: &Value) -> Result<Vec<Playlist>> {
    let list = r.pointer("/playlists/playlist").and_then(Value::as_array).cloned().unwrap_or_default();
    list.into_iter().map(|a| serde_json::from_value(a).map_err(|e| Error::BadResponse(e.to_string()))).collect()
}

fn parse_playlist(r: &Value) -> Result<(Playlist, Vec<Song>)> {
    let p = r.get("playlist").ok_or_else(|| Error::BadResponse("no `playlist` in the answer".into()))?;
    let songs = p.get("entry").and_then(Value::as_array).cloned().unwrap_or_default();
    Ok((
        serde_json::from_value(p.clone()).map_err(|e| Error::BadResponse(e.to_string()))?,
        songs.into_iter().map(|s| serde_json::from_value(s).map_err(|e| Error::BadResponse(e.to_string()))).collect::<Result<_>>()?,
    ))
}

fn parse_songs(r: &Value) -> Result<Vec<Song>> {
    // Read from the answer where it stands: copying a page of 500 songs first only to take it apart again was a
    // third of the time a big sync spent in the parser.
    let list = r.pointer("/searchResult3/song").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    list.iter().map(|a| Song::deserialize(a).map_err(|e| Error::BadResponse(e.to_string()))).collect()
}

fn parse_album_list(r: &Value) -> Result<Vec<Album>> {
    let list = r.pointer("/albumList2/album").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    list.iter().map(|a| Album::deserialize(a).map_err(|e| Error::BadResponse(e.to_string()))).collect()
}

fn parse_album_page(r: &Value) -> Result<AlbumPage> {
    let albums = parse_album_list(r)?;
    let list = r.pointer("/albumList2/album").and_then(Value::as_array);
    let created = list.into_iter().flatten().filter_map(|a| Some((a.get("id")?.as_str()?.to_string(), unix_secs(a.get("created")?.as_str()?)?))).collect();
    Ok(AlbumPage { albums, created })
}

/// An ISO 8601 date and time ("2024-03-01T12:34:56.789+01:00") as seconds since the Unix epoch;
/// one without a zone is taken as UTC. Anything else is no date.
pub(crate) fn unix_secs(stamp: &str) -> Option<i64> {
    let b = stamp.as_bytes();
    let num = |from: usize, to: usize| -> Option<i64> {
        let part = b.get(from..to)?;
        part.iter().all(u8::is_ascii_digit).then(|| part.iter().fold(0, |n, d| n * 10 + i64::from(d - b'0')))
    };
    let sep = |at: usize, c: u8| (b.get(at) == Some(&c)).then_some(());
    let (y, m, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, min, s) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    for (at, c) in [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')] {
        sep(at, c)?;
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let month_days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if d < 1 || d > month_days || h > 23 || min > 59 || s > 60 {
        return None;
    }
    let mut at = 19;
    if b.get(at) == Some(&b'.') {
        at += 1;
        while b.get(at).is_some_and(u8::is_ascii_digit) {
            at += 1;
        }
    }
    let zone = match b.get(at) {
        None => 0,
        Some(b'Z') if at + 1 == b.len() => 0,
        Some(&sign @ (b'+' | b'-')) => {
            let (hours, minutes) = match b.len() - at - 1 {
                5 if b[at + 3] == b':' => (num(at + 1, at + 3)?, num(at + 4, at + 6)?),
                4 => (num(at + 1, at + 3)?, num(at + 3, at + 5)?),
                _ => return None,
            };
            let off = hours * 3600 + minutes * 60;
            if sign == b'+' {
                off
            } else {
                -off
            }
        }
        _ => return None,
    };
    // Days since 1970-01-01, counting years from March so the leap day comes last.
    let y = if m <= 2 { y - 1 } else { y };
    let (era, year) = (y.div_euclid(400), y.rem_euclid(400));
    let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let day = year * 365 + year / 4 - year / 100 + day_of_year;
    Some((era * 146_097 + day - 719_468) * 86_400 + h * 3600 + min * 60 + s - zone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_servers_album_dates_are_read() {
        assert_eq!(unix_secs("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(unix_secs("2024-03-01T12:34:56.123456789Z"), Some(1_709_296_496));
        assert_eq!(unix_secs("2024-03-01T12:34:56+01:00"), Some(1_709_292_896));
        assert_eq!(unix_secs("2024-03-01T12:34:56-0330"), Some(1_709_309_096));
        assert_eq!(unix_secs("2024-03-01T12:34:56"), Some(1_709_296_496));
        for bad in ["", "yesterday", "2024-13-01T00:00:00Z", "2024-02-30T00:00:00Z", "2024-03-01", "2024-03-01T25:00:00Z", "2024-03-01T12:34:56+ab:cd", "ǽǽǽǽ-ǽǽ-ǽǽTǽǽ:ǽǽ:ǽǽ"] {
            assert_eq!(unix_secs(bad), None, "{bad:?}");
        }
        // A missing or garbled date is only a missing date: the albums are still read.
        let r = json!({"albumList2": {"album": [
            {"id": "a", "name": "One", "created": "1970-01-02T00:00:00Z"},
            {"id": "b", "name": "Two", "created": "soon"},
            {"id": "c", "name": "Three"},
            {"id": "d", "name": "Four", "created": 12},
        ]}});
        let page = parse_album_page(&r).unwrap();
        assert_eq!(page.albums.len(), 4);
        assert_eq!(page.created, [("a".to_string(), 86_400)].into());
    }

    #[test]
    fn a_playlist_brings_the_servers_picture_of_it() {
        let (list, _) = parse_playlist(&json!({ "playlist": { "id": "p", "name": "Mix", "coverArt": "pl-p_ab", "entry": [] } })).unwrap();
        assert_eq!(list.cover_art.as_deref(), Some("pl-p_ab"));
    }

    #[test]
    fn now_playing_lists_who_plays_what() {
        let r = json!({"nowPlaying": {"entry": [
            {"id": "s1", "title": "One", "artist": "A", "username": "bea", "minutesAgo": 2, "playerName": "Vizamba"},
            {"id": "s2", "title": "Two", "username": "cem"},
            {"title": "no id or user"}
        ]}});
        let got = parse_now_playing(&r);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].username.as_str(), got[0].minutes_ago, got[0].song.title.as_str()), ("bea", 2, "One"));
        assert_eq!(got[0].player.as_deref(), Some("Vizamba"));
        assert_eq!(got[1].minutes_ago, 0);
        assert!(parse_now_playing(&json!({})).is_empty());
    }

    #[test]
    fn token_matches_the_documented_example() {
        // From the Subsonic API documentation: password "sesame", salt "c19b2d".
        assert_eq!(Client::token("sesame", "c19b2d"), "26719a1196d2a940705a59634eb18eab");
    }

    #[test]
    fn urls_carry_a_token_but_never_the_password() {
        let c = Client::new("https://music.example.com/navidrome", "alice", "hunter2").unwrap();
        let url = c.stream_url("song-1", 0);
        assert_eq!(url.path(), "/navidrome/rest/stream");
        let pairs: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(pairs["u"], "alice");
        assert_eq!(pairs["id"], "song-1");
        assert_eq!(pairs["f"], "json");
        assert_eq!(pairs["t"], Client::token("hunter2", &pairs["s"]));
        assert!(!url.as_str().contains("hunter2"));
        // Every URL gets its own salt.
        assert_ne!(c.stream_url("x", 0).query_pairs().find(|(k, _)| k == "s"), c.stream_url("x", 0).query_pairs().find(|(k, _)| k == "s"));
        // Optional parameters.
        assert!(c.stream_url("s", 192).as_str().contains("maxBitRate=192"));
        assert!(c.cover_art_url("al-1", Some(300)).as_str().contains("size=300"));
        // No size: the picture as the server keeps it (an animated cover stays animated).
        assert!(!c.cover_art_url("al-1", None).as_str().contains("size="));
    }

    #[test]
    fn repeated_parameters_are_sent_as_given() {
        let c = Client::new("https://m.example", "a", "b").unwrap();
        let url = c.url("createPlaylist", &[("name", "Road trip".into()), ("songId", "s1".into()), ("songId", "s2".into())]);
        let ids: Vec<_> = url.query_pairs().filter(|(k, _)| k == "songId").map(|(_, v)| v.into_owned()).collect();
        assert_eq!(ids, ["s1", "s2"]);
        assert!(url.query_pairs().any(|(k, v)| k == "name" && v == "Road trip"));
    }

    #[test]
    fn bad_addresses_are_rejected() {
        assert!(Client::new("not a url", "a", "b").is_err());
        assert!(Client::new("ftp://example.com", "a", "b").is_err());
        assert!(Client::new("http://localhost:4533", "a", "b").is_ok());
        // No scheme: https is assumed (an explicit http:// is kept).
        let c = Client::new("music.example.com", "a", "b").unwrap();
        assert_eq!(c.stream_url("x", 0).scheme(), "https");
        assert_eq!(Client::new("http://nas.local:4533", "a", "b").unwrap().stream_url("x", 0).scheme(), "http");
    }

    #[test]
    fn server_errors_become_errors() {
        let body = json!({"subsonic-response": {"status": "failed", "version": "1.16.1",
            "error": {"code": 40, "message": "Wrong username or password"}}});
        match parse_envelope(body) {
            Err(Error::Api { code: 40, message }) => assert_eq!(message, "Wrong username or password"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(parse_envelope(json!({"hello": 1})), Err(Error::BadResponse(_))));
    }

    #[test]
    fn ping_reports_the_server() {
        let r = parse_envelope(json!({"subsonic-response": {"status": "ok", "version": "1.16.1",
            "type": "navidrome", "serverVersion": "0.53.3", "openSubsonic": true}}))
        .unwrap();
        let info = server_info(&r);
        assert_eq!(info.server_type.as_deref(), Some("navidrome"));
        assert!(info.open_subsonic);
    }

    #[test]
    fn a_song_and_an_album_carry_every_credited_artist_with_or_without_an_id() {
        use vizamba_storage::model::{Album, Song};
        let song: Song = serde_json::from_value(json!({"id": "s", "title": "Duet", "artist": "A & B", "artistId": "a", "artists": [{"id": "a", "name": "A"}, {"name": "B"}]})).unwrap();
        assert_eq!(song.artists.len(), 2);
        assert_eq!((song.artists[0].id.as_deref(), song.artists[1].id.as_deref(), song.artists[1].name.as_str()), (Some("a"), None, "B"));
        let plain: Song = serde_json::from_value(json!({"id": "s", "title": "Solo"})).unwrap();
        assert!(plain.artists.is_empty() && plain.user_rating.is_none());
        let rated: Song = serde_json::from_value(json!({"id": "s", "title": "Rated", "userRating": 4})).unwrap();
        assert_eq!(rated.user_rating, Some(4));
        let album: Album = serde_json::from_value(json!({"id": "al", "name": "Album", "artists": [{"id": "a", "name": "A"}]})).unwrap();
        assert_eq!(album.artists.len(), 1);
    }

    #[test]
    fn artists_are_flattened_from_the_index() {
        let r = parse_envelope(json!({"subsonic-response": {"status": "ok", "artists": {"index": [
            {"name": "A", "artist": [{"id": "1", "name": "Aurora", "albumCount": 3}]},
            {"name": "B", "artist": [{"id": "2", "name": "Björk"}, {"id": "3", "name": "Beck", "coverArt": "ar-3"}]}
        ]}}}))
        .unwrap();
        let a = parse_artists(&r).unwrap();
        assert_eq!(a.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["Aurora", "Björk", "Beck"]);
        assert_eq!(a[0].album_count, Some(3));
        assert_eq!(a[2].cover_art.as_deref(), Some("ar-3"));
    }

    #[test]
    fn albums_and_songs_parse_including_replaygain() {
        let r = parse_envelope(json!({"subsonic-response": {"status": "ok", "album": {
            "id": "al-1", "name": "Neon Hours", "artist": "Aurora Lane", "year": 2021, "songCount": 2, "duration": 400,
            "song": [
                {"id": "s1", "title": "Night Drive", "track": 1, "duration": 214, "suffix": "flac", "bitRate": 900,
                 "replayGain": {"trackGain": -6.5, "trackPeak": 0.98}},
                {"id": "s2", "title": "Forty Floors", "track": 2}
            ]}}}))
        .unwrap();
        let d = parse_album(&r).unwrap();
        assert_eq!(d.album.name, "Neon Hours");
        assert_eq!(d.songs.len(), 2);
        assert_eq!(d.songs[0].replay_gain.unwrap().track_gain, Some(-6.5));
        assert_eq!(d.songs[1].duration, None);
    }

    #[test]
    fn word_times_are_read_out_of_a_line_and_the_text_is_clean() {
        assert_eq!(lrc_time_ms("0:01"), Some(1000));
        assert_eq!(lrc_time_ms("1:02.3"), Some(62300));
        assert_eq!(lrc_time_ms("1:02.34"), Some(62340));
        assert_eq!(lrc_time_ms("1:02.345"), Some(62345));
        assert_eq!(lrc_time_ms("nonsense"), None);
        let (text, words) = take_word_times("<00:12.34>Hello <00:12.90>world");
        assert_eq!(text, "Hello world");
        assert_eq!(words, vec![WordTime { at_ms: 12340, at_char: 0 }, WordTime { at_ms: 12900, at_char: 6 }]);
        let (text, words) = take_word_times("plain words");
        assert_eq!((text.as_str(), words.len()), ("plain words", 0));
        let (text, words) = take_word_times("a <b> c");
        assert_eq!((text.as_str(), words.len()), ("a <b> c", 0));
    }

    #[test]
    fn lyrics_parse_and_prefer_synced() {
        let r = parse_envelope(json!({"subsonic-response": {"status": "ok", "lyricsList": {"structuredLyrics": [
            {"synced": false, "line": [{"value": "plain one"}]},
            {"synced": true, "offset": 100, "line": [{"start": 1000, "value": "first"}, {"start": 4000, "value": "second"}]}]}}}))
        .unwrap();
        let l = parse_lyrics(&r).unwrap();
        assert!(l.synced);
        assert_eq!(l.lines.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["first", "second"]);
        assert_eq!(l.lines[0].start_ms, Some(900)); // a positive offset shows the lyrics sooner
        let plain = parse_envelope(json!({"subsonic-response": {"status": "ok", "lyricsList": {"structuredLyrics": [
            {"synced": false, "line": [{"value": "a"}, {"value": "b"}]}]}}}))
        .unwrap();
        let p = parse_lyrics(&plain).unwrap();
        assert!(!p.synced && p.lines[1].start_ms.is_none());
        // No lyrics: an empty list, or nothing at all.
        let none = parse_envelope(json!({"subsonic-response": {"status": "ok", "lyricsList": {}}})).unwrap();
        assert!(parse_lyrics(&none).is_none());
    }

    #[test]
    fn empty_or_unordered_lyrics_are_handled() {
        // An instrumental: one blank line is no lyrics at all.
        let blank = parse_envelope(json!({"subsonic-response": {"status": "ok", "lyricsList": {"structuredLyrics": [
            {"synced": false, "line": [{"value": ""}]}]}}}))
        .unwrap();
        assert!(parse_lyrics(&blank).is_none());
        let blank_synced = parse_envelope(json!({"subsonic-response": {"status": "ok", "lyricsList": {"structuredLyrics": [
            {"synced": true, "line": [{"start": 0, "value": "  "}, {"start": 500, "value": ""}]}]}}}))
        .unwrap();
        assert!(parse_lyrics(&blank_synced).is_none());
        // Lines out of order are sorted by time.
        let messy = parse_envelope(json!({"subsonic-response": {"status": "ok", "lyricsList": {"structuredLyrics": [
            {"synced": true, "line": [{"start": 9000, "value": "later"}, {"start": 1000, "value": "earlier"}]}]}}}))
        .unwrap();
        assert_eq!(parse_lyrics(&messy).unwrap().lines[0].text, "earlier");
    }

    #[test]
    fn playlists_parse() {
        let r = parse_envelope(json!({"subsonic-response": {"status": "ok", "playlists": {"playlist": [
            {"id": "p1", "name": "Road trip", "songCount": 12, "duration": 2400, "owner": "me"}, {"id": "p2", "name": "Empty"}]}}}))
        .unwrap();
        let l = parse_playlists(&r).unwrap();
        assert_eq!(l.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Road trip", "Empty"]);
        assert_eq!(l[0].song_count, Some(12));
        let one = parse_envelope(json!({"subsonic-response": {"status": "ok", "playlist": {"id": "p1", "name": "Road trip",
            "entry": [{"id": "s1", "title": "One"}, {"id": "s2", "title": "Two"}]}}}))
        .unwrap();
        let (p, songs) = parse_playlist(&one).unwrap();
        assert_eq!((p.id.as_str(), songs.len()), ("p1", 2));
        // A playlist with no songs omits the key.
        let empty = parse_envelope(json!({"subsonic-response": {"status": "ok", "playlist": {"id": "p", "name": "n"}}})).unwrap();
        assert!(parse_playlist(&empty).unwrap().1.is_empty());
    }

    #[test]
    fn song_pages_parse() {
        let r = parse_envelope(json!({"subsonic-response": {"status": "ok", "searchResult3": {"song": [
            {"id": "s1", "title": "One", "albumId": "a"}, {"id": "s2", "title": "Two"}]}}}))
        .unwrap();
        let l = parse_songs(&r).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].album_id.as_deref(), Some("a"));
        // No songs left: an empty page (the server may leave the key out).
        assert!(parse_songs(&parse_envelope(json!({"subsonic-response": {"status": "ok"}})).unwrap()).unwrap().is_empty());
    }

    #[test]
    fn album_lists_parse() {
        let r = parse_envelope(json!({"subsonic-response": {"status": "ok", "albumList2": {"album": [
            {"id": "a", "name": "One"}, {"id": "b", "title": "Two", "artist": "Someone"}]}}}))
        .unwrap();
        let l = parse_album_list(&r).unwrap();
        assert_eq!(l.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
        assert!(parse_album_list(&parse_envelope(json!({"subsonic-response": {"status": "ok"}})).unwrap()).unwrap().is_empty());
    }

    #[tokio::test]
    async fn no_local_id_leaves_the_computer() {
        // Nothing listens there: a request that went out would come back as a network error.
        let c = Client::new("http://127.0.0.1:9", "u", "p").unwrap();
        let tls = Client::new("https://127.0.0.1:9", "u", "p").unwrap();
        let id = "local:s:x";
        let song = || vec![id.to_string()];
        let refused = [
            c.set_starred(id, true).await.err(),
            c.set_rating(id, 3).await.err(),
            c.scrobble(id, None, false).await.err(),
            c.scrobble(id, Some(5), true).await.err(),
            c.create_playlist("n", &song()).await.err(),
            c.add_to_playlist("p1", &song()).await.err(),
            c.add_to_playlist("local:p:1", &["s1".to_string()]).await.err(),
            c.remove_from_playlist("local:p:1", 0).await.err(),
            c.delete_playlist("local:p:1").await.err(),
            c.playlist("local:p:1").await.err(),
            c.create_playlist_id("n", &song()).await.err(),
            c.replace_playlist("local:p:1", &["s1".to_string()]).await.err(),
            c.hide_playlist("local:p:1", "m").await.err(),
            c.playlist_visibility("local:p:1").await.err(),
            c.artist("local:a:x").await.err(),
            c.album("local:b:x").await.err(),
            c.song(id).await.err(),
            c.lyrics(id).await.err(),
            c.artist_info("local:a:x").await.err(),
            c.open_stream(id).await.err(),
            c.open_converted(id, "mp3", 192).await.err(),
            c.cover_art("local-9f3a", 64).await.err(),
            c.cover_art_animated("local-9f3a").await.err(),
            tls.upload_playlist_image("local:p:1", vec![1], "a.png", "image/png").await.err(),
            tls.delete_playlist_image("local:p:1").await.err(),
        ];
        for (i, e) in refused.iter().enumerate() {
            assert!(matches!(e, Some(Error::LocalId)), "call {i}: {e:?}");
        }
        // The server's own ids still go, and a name is not an id.
        assert!(matches!(c.set_starred("s1", true).await, Err(Error::Http(_))));
        assert!(matches!(c.create_playlist("local-band", &[]).await, Err(Error::Http(_))));
    }

    /// A stand-in music server on this machine: answers the requests in turn and returns their request lines.
    fn stand_in(answers: Vec<(u16, String)>) -> (Client, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = Client::new(&format!("http://{}", listener.local_addr().unwrap()), "u", "p").unwrap();
        listener.set_nonblocking(true).unwrap();
        let seen = std::thread::spawn(move || {
            answers
                .into_iter()
                .map(|(status, body)| {
                    let since = std::time::Instant::now();
                    let mut stream = loop {
                        match listener.accept() {
                            Ok((stream, _)) => break stream,
                            Err(_) if since.elapsed() < std::time::Duration::from_secs(5) => std::thread::sleep(std::time::Duration::from_millis(10)),
                            Err(e) => panic!("the next request did not come: {e}"),
                        }
                    };
                    stream.set_nonblocking(false).unwrap();
                    let mut head = Vec::new();
                    let mut byte = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                        head.push(byte[0]);
                    }
                    let _ = write!(stream, "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                    String::from_utf8_lossy(&head).lines().next().unwrap_or_default().to_string()
                })
                .collect()
        });
        (client, seen)
    }

    fn ok(mut body: serde_json::Value) -> (u16, String) {
        body["status"] = json!("ok");
        (200, json!({ "subsonic-response": body }).to_string())
    }

    #[tokio::test]
    async fn listening_keeps_only_heard_or_starred_songs() {
        let (c, _seen) = stand_in(vec![ok(json!({"searchResult3": {"song": [
            {"id": "a", "artistId": "x", "playCount": 4},
            {"id": "b", "starred": "2026-01-01T00:00:00Z"},
            {"id": "c"},
        ]}}))]);
        let heard = |song: &str, artist: &str, plays, starred| Heard { song: song.into(), artist: artist.into(), plays, starred };
        assert_eq!(c.listening().await.unwrap(), [heard("a", "x", 4, false), heard("b", "", 0, true)]);
    }

    #[tokio::test]
    async fn a_failed_page_fails_the_whole_listening() {
        let page: Vec<_> = (0..500).map(|i| json!({"id": format!("s{i}"), "playCount": 1})).collect();
        let (c, seen) = stand_in(vec![ok(json!({"searchResult3": {"song": page}})), (500, String::new())]);
        assert!(c.listening().await.is_err());
        assert!(seen.join().unwrap()[1].contains("songOffset=500"));
    }

    #[tokio::test]
    async fn a_new_playlists_id_is_read_from_the_answer() {
        let (c, seen) = stand_in(vec![ok(json!({"playlist": {"id": "p9", "name": "Today"}})), ok(json!({}))]);
        assert_eq!(c.create_playlist_id("Today", &["s1".to_string()]).await.unwrap(), "p9");
        assert!(c.create_playlist_id("Today", &[]).await.is_err());
        assert!(seen.join().unwrap()[0].contains("/rest/createPlaylist?"));
    }

    #[tokio::test]
    async fn a_mix_playlist_is_replaced_hidden_and_read_back() {
        let (c, seen) = stand_in(vec![ok(json!({})), ok(json!({})), ok(json!({"playlist": {"id": "p9", "name": "Today", "public": false, "comment": "vizamba:mix:today"}}))]);
        c.replace_playlist("p9", &["s1".to_string(), "s2".to_string()]).await.unwrap();
        c.hide_playlist("p9", "vizamba:mix:today").await.unwrap();
        assert_eq!(c.playlist_visibility("p9").await.unwrap(), (Some(false), Some("vizamba:mix:today".to_string())));
        let seen = seen.join().unwrap();
        assert!(seen[0].contains("/rest/createPlaylist?") && seen[0].contains("playlistId=p9&songId=s1&songId=s2"), "{}", seen[0]);
        assert!(seen[1].contains("/rest/updatePlaylist?") && seen[1].contains("playlistId=p9&public=false&comment=vizamba%3Amix%3Atoday"), "{}", seen[1]);
    }
}
