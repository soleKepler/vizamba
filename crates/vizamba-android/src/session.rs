//! The server session: the login, the local copy of the library and the song downloads. Kotlin only passes strings in and
//! gets JSON out; everything that decides something (what the library holds, how songs are found, which file plays) is the
//! shared Rust code, so the phone and the desktop app agree.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use vizamba_storage::model::PlaylistContents;
use serde_json::{json, Value};
use vizamba_core::reach::Finding;
use vizamba_core::download;
use vizamba_core::subsonic::Client;
use vizamba_core::sync;
use vizamba_core::{lyricscache, lyricsmarks};
use vizamba_storage::model::{CacheEntry, CacheKind, OfflineAlbum, PendingScrobble};
use vizamba_audio::smart;
use vizamba_core::mixes;
use vizamba_storage::{is_local, local_song_id, mix_recent, song_key, LibrarySnapshot, LocalFile, Storage};

/// What belongs to downloading. A new login to the same server takes it over from the one before, so that what is on its
/// way arrives (a library sync logs in anew) and no song is written by two downloads at once.
#[derive(Clone)]
struct Downloads {
    rt: Arc<tokio::runtime::Runtime>,
    failed: Arc<Mutex<std::collections::BTreeSet<String>>>,
    inflight: Arc<Mutex<Flights>>,
    gate: Arc<tokio::sync::Semaphore>,
    at_once: usize,
    offline: Arc<Mutex<Vec<OfflineAlbum>>>,
    cache_limit: Arc<std::sync::atomic::AtomicU64>,
}

#[derive(Default)]
struct SmartLists {
    at: Option<std::time::Instant>,
    ids: std::collections::HashSet<String>,
    asking: bool,
}

/// How long an answer about smart playlists is kept before the server is asked again.
const SMART_EVERY: std::time::Duration = std::time::Duration::from_secs(300);

pub struct Session {
    pub(crate) rt: tokio::runtime::Runtime,
    /// Downloads run here (see [`Downloads`]), with a client of their own: a connection belongs to the runtime it was
    /// made on.
    download_rt: Arc<tokio::runtime::Runtime>,
    download_client: Option<Arc<Client>>,
    /// The music server; `None` while the phone is used without one (its own files are then the library).
    pub(crate) client: Option<Arc<Client>>,
    /// Whether the files on the phone are listed beside a server's library (they always are without a server).
    include: std::sync::atomic::AtomicBool,
    /// How many music files the last scan of the phone found, listed or not.
    local_count: std::sync::atomic::AtomicUsize,
    data_dir: PathBuf,
    storage: Storage,
    /// Counts how often the copy of a server's library was thrown away, shared by the sessions on one database; `born` is
    /// the count this session started with. A session from before may not write the old server's library back.
    epoch: Arc<Mutex<u64>>,
    born: u64,
    snapshot: Mutex<Arc<LibrarySnapshot>>,
    status: Arc<Mutex<String>>,
    /// Where songs are downloaded to; the user may choose another place.
    cache_dir: std::sync::RwLock<PathBuf>,
    /// Songs whose download gave up.
    failed: Arc<Mutex<std::collections::BTreeSet<String>>>,
    /// How many kept songs may download at once.
    at_once: std::sync::atomic::AtomicUsize,
    /// File types of songs learnt from the server because the library copy lacks them (id -> suffix).
    pub(crate) learned: Mutex<std::collections::HashMap<String, Option<String>>>,
    /// The favourite songs (ids): the library snapshot is read-only, so changes are kept here.
    favourites: Mutex<std::collections::HashSet<String>>,
    /// Lyrics already looked up this session (`Null` = none found).
    lyrics: Mutex<std::collections::HashMap<String, Value>>,
    /// Where it is noted which songs had lyrics taken off them (`lyricsmarks`).
    pub(crate) marks_dir: PathBuf,
    /// Whole lyrics saved ahead from the server, and those found at LRCLIB.
    pub(crate) server_lyrics_dir: PathBuf,
    pub(crate) online_lyrics_dir: PathBuf,
    /// Which playlists fill themselves (a Navidrome's smart playlists), looked for in the background.
    smart_lists: Arc<Mutex<SmartLists>>,
    pub(crate) fill_generation: Arc<std::sync::atomic::AtomicU64>,
    pub(crate) fill_state: Arc<Mutex<crate::fill::FillState>>,
    /// What is kept about artists (`artiststore`), and the pictures made for the lists.
    pub(crate) about_dir: PathBuf,
    pub(crate) pictures_dir: PathBuf,
    /// Albums and single songs kept for offline listening (never cleaned out of the cache).
    offline: Arc<Mutex<Vec<OfflineAlbum>>>,
    /// The most the song cache may hold, in bytes (what is kept offline does not count towards what is removed).
    cache_limit: Arc<std::sync::atomic::AtomicU64>,
    /// While set (mobile data with "Wi-Fi only"), kept items are not downloaded; they are taken up when it is cleared.
    pub(crate) hold_offline: Arc<std::sync::atomic::AtomicBool>,
    /// The songs being downloaded (`Active`) or waiting for their turn as part of something kept (`Queued`).
    inflight: Arc<Mutex<Flights>>,
    /// How many kept songs download at once: a kept album never takes all the bandwidth from a song that is playing.
    gate: Arc<tokio::sync::Semaphore>,
    /// The lyrics of the library folded for searching them (filled in the background, kept in the database), the songs already
    /// asked about (id, when, whether they have lyrics), the switch that allows asking and the number of the gathering run (a new
    /// one ends the old).
    lyrics_index: Arc<Mutex<vizamba_storage::LyricsIndex>>,
    lyrics_known: Arc<Mutex<std::collections::HashMap<String, (u64, bool)>>>,
    lyrics_on: Arc<std::sync::atomic::AtomicBool>,
    lyrics_run: Arc<std::sync::atomic::AtomicU64>,
    /// The Activity service: its address and the signed-in client.
    activity: Mutex<Option<(String, Arc<tokio::sync::Mutex<vizamba_core::activity::ActivityClient>>)>>,
    /// Tells the sender of counted plays that there is one more.
    plays: Arc<tokio::sync::Notify>,
    sender: Option<tokio::task::JoinHandle<()>>,
}

/// The downloads by the file they write (with the song it is of): one song may be on its way at two qualities, when the
/// network changed in between.
type Flights = std::collections::HashMap<(String, PathBuf), Flight>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flight {
    Queued,
    Active,
    /// On its way, and a player waits for it: a hold leaves it alone (playing is allowed on mobile data).
    Wanted,
}

/// What a session is opened on: the database, the song folder of the session before, and the count of thrown-away libraries.
type Database = (Storage, Option<PathBuf>, Arc<Mutex<u64>>);

/// Kept songs download this many at a time.
const KEPT_AT_ONCE: usize = 2;

/// One music file as Kotlin's scan of the chosen folder read it.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFile {
    /// Its address in the system's file picker.
    pub key: String,
    pub title: String,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub album_artist: Option<String>,
    #[serde(default)]
    pub genre: Option<String>,
    /// `local-<hash>`: the picture `localcovers/<hash>.jpg`.
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub track: Option<u32>,
    #[serde(default)]
    pub disc: Option<u32>,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub secs: u32,
    #[serde(default)]
    pub modified: i64,
}

impl From<ScannedFile> for LocalFile {
    fn from(f: ScannedFile) -> LocalFile {
        LocalFile {
            key: f.key,
            title: f.title,
            artist: f.artist,
            album: f.album,
            album_artist: f.album_artist,
            genre: f.genre,
            cover: f.cover,
            track: f.track,
            disc: f.disc,
            year: f.year,
            secs: f.secs,
            modified: f.modified,
        }
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Session {
    /// The music server, for what only a server can do.
    pub(crate) fn client(&self) -> Result<&Arc<Client>, String> {
        self.client.as_ref().ok_or_else(|| "not connected".to_string())
    }

    pub fn has_server(&self) -> bool {
        self.client.is_some()
    }

    /// "subsonic" or "jellyfin" ("" without a server).
    pub fn server_kind(&self) -> &'static str {
        self.client.as_ref().map_or("", |c| c.kind().as_str())
    }

    pub(crate) fn client_auth(&self) -> Result<vizamba_core::subsonic::ServiceAuth, String> {
        let client = self.client()?;
        // The Activity service signs in with a Subsonic login: a Jellyfin server has none to give.
        if !client.supports(vizamba_core::subsonic::Feature::ActivityService) {
            return Err("The Activity service works with Navidrome and other Subsonic servers only.".into());
        }
        Ok(client.auth_for_service())
    }

    pub(crate) fn rt_block_on<F: std::future::Future>(&self, f: F) -> F::Output {
        self.rt.block_on(f)
    }

    pub(crate) fn set_activity(&self, value: Option<(String, vizamba_core::activity::ActivityClient)>) {
        if let Ok(mut a) = self.activity.lock() {
            *a = value.map(|(address, client)| (address, Arc::new(tokio::sync::Mutex::new(client))));
        }
    }

    pub(crate) fn activity_address(&self) -> Option<String> {
        self.activity.lock().ok().and_then(|a| a.as_ref().map(|(address, _)| address.clone()))
    }

    pub(crate) fn activity_handle(&self) -> Option<Arc<tokio::sync::Mutex<vizamba_core::activity::ActivityClient>>> {
        self.activity.lock().ok().and_then(|a| a.as_ref().map(|(_, c)| c.clone()))
    }

    /// Log in and open the local library in `data_dir`. Fails with the reason in words.
    /// `verify` asks the server once (a new login must be checked); the app's start leaves it out so the local library shows at once, even with a slow or no connection.
    /// Logs in and opens the library. `previous` (the session in use) is left as it is: its database is shared, and whoever
    /// asked for the new one retires it once this has worked.
    #[cfg(test)]
    pub fn connect(url: &str, user: &str, password: &str, data_dir: &Path, previous: Option<&Session>, verify: bool, include: bool) -> Result<Session, String> {
        Self::connect_kind("", url, user, password, data_dir, previous, verify, include)
    }

    /// As `connect`, for a server of this `kind` ("subsonic" or "jellyfin"). An empty kind is found out from the server when
    /// `verify` asks it anyway (a new login), else it is a Subsonic server (the app's start never waits for the network).
    #[allow(clippy::too_many_arguments)]
    pub fn connect_kind(kind: &str, url: &str, user: &str, password: &str, data_dir: &Path, previous: Option<&Session>, verify: bool, include: bool) -> Result<Session, String> {
        let started = std::time::Instant::now();
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?;
        let kind = match kind {
            "" if verify => rt.block_on(Client::detect_kind(url)),
            other => vizamba_core::subsonic::ServerKind::parse(other),
        };
        // Why the server did not take the login is said as TEST would find it: its JSON stands in the reason's place.
        let refused = |found| crate::radio::reach_json(&found).to_string();
        let client = Arc::new(Client::with_kind(kind, url, user, password).map_err(|e| refused(Finding::BadAddress(e.to_string())))?);
        if verify {
            rt.block_on(client.ping()).map_err(|e| refused(vizamba_core::reach::find(&Err(e), 0)))?;
        }
        log::info!("connect: server answered after {} ms", started.elapsed().as_millis());
        let (storage, old_cache, epoch) = Self::database(data_dir, previous)?;
        // Another server, or another user of the same one, means another library: what was stored belongs to the old login.
        let library = storage.library();
        let other_user = previous.and_then(|old| old.client.as_ref()).is_some_and(|old| !old.same_login(&client));
        if other_user || library.library_url().ok().flatten().as_deref().is_some_and(|stored| stored != url) {
            Self::forget_library(&storage, &epoch)?;
        }
        let opened = started.elapsed().as_millis();
        let same_server = library.library_url().ok().flatten().as_deref() == Some(url);
        let carried = previous.filter(|old| same_server && old.client.is_some()).map(Self::downloads);
        library.set_library_url(url).map_err(|e| e.to_string())?;
        let download_client = Arc::new(Client::with_kind(kind, url, user, password).map_err(|e| e.to_string())?);
        // The way to the server is opened in the background, so neither the start nor the first call waits for it. (Jellyfin's
        // pictures are fetched by address, which needs its session: the one that downloads signs in too.)
        let (early, quiet) = (client.clone(), download_client.clone());
        rt.spawn(async move {
            if !verify {
                let _ = early.warm().await;
            }
            let _ = quiet.ready().await;
        });
        let session = Self::new(rt, Some((client, download_client)), (storage, old_cache, epoch), data_dir, include, carried)?;
        log::info!("connect: database open at {opened} ms, library read into memory at {} ms ({} songs)", started.elapsed().as_millis(), session.lib().counts.songs);
        Ok(session)
    }

    /// The library without a server: the music files on the phone. `forget_server` also removes the copy of a server's
    /// library that is stored (a disconnect); the phone's own music and what belongs to it stay.
    pub fn local(data_dir: &Path, previous: Option<&Session>, forget_server: bool, include: bool) -> Result<Session, String> {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?;
        let (storage, old_cache, epoch) = Self::database(data_dir, previous)?;
        if forget_server {
            Self::forget_library(&storage, &epoch)?;
        }
        Self::new(rt, None, (storage, old_cache, epoch), data_dir, include, None)
    }

    fn downloads(old: &Session) -> Downloads {
        Downloads {
            rt: old.download_rt.clone(),
            failed: old.failed.clone(),
            inflight: old.inflight.clone(),
            gate: old.gate.clone(),
            at_once: old.at_once.load(std::sync::atomic::Ordering::Relaxed),
            offline: old.offline.clone(),
            cache_limit: old.cache_limit.clone(),
        }
    }

    /// The database can be open once: a new session shares the one of the old.
    fn database(data_dir: &Path, previous: Option<&Session>) -> Result<Database, String> {
        Ok(match previous {
            Some(old) => (old.storage.clone(), Some(old.dir()), old.epoch.clone()),
            None => (Storage::open(&data_dir.join("vizamba.redb")).map_err(|e| e.to_string())?, None, Default::default()),
        })
    }

    /// Throws away the stored copy of a server's library; a sync still running for it no longer writes.
    fn forget_library(storage: &Storage, epoch: &Mutex<u64>) -> Result<(), String> {
        let mut now = epoch.lock().unwrap_or_else(|p| p.into_inner());
        *now += 1;
        // Plays not yet sent are for the server that is left.
        storage.state().clear_scrobbles().map_err(|e| e.to_string())?;
        storage.discard_sync_stage();
        storage.library().clear().map_err(|e| e.to_string())
    }

    fn new(rt: tokio::runtime::Runtime, clients: Option<(Arc<Client>, Arc<Client>)>, (storage, old_cache, epoch): Database, data_dir: &Path, include: bool, carried: Option<Downloads>) -> Result<Session, String> {
        let (client, download_client) = clients.map_or((None, None), |(a, b)| (Some(a), Some(b)));
        let born = *epoch.lock().unwrap_or_else(|p| p.into_inner());
        let downloads = match carried {
            Some(carried) => carried,
            None => {
                let at_once = AT_ONCE.load(std::sync::atomic::Ordering::Relaxed);
                Downloads {
                    rt: Arc::new(tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?),
                    failed: Arc::new(Mutex::new(Default::default())),
                    inflight: Arc::new(Mutex::new(std::collections::HashMap::new())),
                    gate: Arc::new(tokio::sync::Semaphore::new(at_once)),
                    at_once,
                    offline: Arc::new(Mutex::new(storage.cache().offline_albums().unwrap_or_default())),
                    cache_limit: Arc::new(std::sync::atomic::AtomicU64::new(CACHE_LIMIT.load(std::sync::atomic::Ordering::Relaxed))),
                }
            }
        };
        let mut session = Session {
            plays: Default::default(),
            sender: None,
            learned: Mutex::default(),
            rt,
            client,
            download_rt: downloads.rt,
            download_client,
            include: std::sync::atomic::AtomicBool::new(include),
            local_count: Default::default(),
            data_dir: data_dir.to_path_buf(),
            storage,
            epoch,
            born,
            snapshot: Mutex::new(Arc::new(LibrarySnapshot::build(Vec::new(), Vec::new(), Vec::new(), Vec::new(), Default::default(), None))),
            status: Arc::new(Mutex::new(String::new())),
            smart_lists: Arc::default(),
            cache_dir: std::sync::RwLock::new(chosen_dir().or(old_cache).unwrap_or_else(|| data_dir.join("cache"))),
            at_once: std::sync::atomic::AtomicUsize::new(downloads.at_once),
            failed: downloads.failed,
            favourites: Mutex::default(),
            lyrics: Mutex::new(std::collections::HashMap::new()),
            marks_dir: data_dir.join("lyrics-removed"),
            server_lyrics_dir: data_dir.join("lyrics-server"),
            online_lyrics_dir: data_dir.join("lyrics-online"),
            fill_generation: Default::default(),
            fill_state: Default::default(),
            about_dir: data_dir.join("artists"),
            pictures_dir: data_dir.join("artist-pictures"),
            offline: downloads.offline,
            cache_limit: downloads.cache_limit,
            hold_offline: HOLD_OFFLINE.clone(),
            inflight: downloads.inflight,
            gate: downloads.gate,
            lyrics_index: Arc::new(Mutex::new(vizamba_storage::LyricsIndex::default())),
            lyrics_known: Arc::new(Mutex::new(std::collections::HashMap::new())),
            lyrics_on: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            lyrics_run: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            activity: Mutex::new(None),
        };
        // Once a run, before anything downloads: what the app left half-fetched when it was last closed goes.
        static SWEPT: std::sync::Once = std::sync::Once::new();
        SWEPT.call_once(|| download::clean_parts(&session.dir()));
        session.reread()?;
        session.sync_kept();
        if let Some(client) = session.client.clone() {
            session.sender = Some(session.rt.spawn(crate::plays::sender(client, session.storage.clone(), session.plays.clone())));
        }
        Ok(session)
    }

    /// A play of a server's song counted (`started_ms`: when it began, since the Unix epoch): written down, and the sender
    /// is told. A file of the phone is nobody's business, and without a server there is nobody to tell.
    pub fn count_play(&self, song_id: &str, started_ms: i64) {
        if self.client.is_none() || is_local(song_id) {
            return;
        }
        let play = PendingScrobble { song_id: song_id.to_string(), started_ms: started_ms.max(0) as u64 };
        if let Err(e) = self.storage.state().add_scrobble(&play) {
            log::warn!("a play could not be kept to be sent: {e}");
        }
        self.plays.notify_one();
    }

    /// Ends what runs on its own, once another session has taken over.
    pub fn retire(&self) {
        self.lyrics_run.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.fill_stop();
        if let Some(sender) = &self.sender {
            sender.abort();
        }
    }

    /// Reads the stored library into memory again, with the files of the phone listed or kept apart.
    fn reread(&self) -> Result<(), String> {
        let library = self.storage.library();
        let include = !self.has_server() || self.include.load(std::sync::atomic::Ordering::SeqCst);
        let fresh = library.snapshot_with(include).map_err(|e| e.to_string())?;
        self.local_count.store(library.local_files().map_err(|e| e.to_string())?.len(), std::sync::atomic::Ordering::SeqCst);
        if let Ok(mut f) = self.favourites.lock() {
            *f = fresh.favourites.clone();
        }
        if let Ok(mut s) = self.snapshot.lock() {
            *s = Arc::new(fresh);
        }
        Ok(())
    }

    /// Stores what a sync read from the server (`store`); false when the library it belongs to was thrown away meanwhile (a
    /// disconnect, another server).
    fn store_synced(&self, store: impl FnOnce(&vizamba_storage::LibraryRepo) -> vizamba_storage::Result<()>) -> Result<bool, String> {
        let now = self.epoch.lock().unwrap_or_else(|p| p.into_inner());
        if *now != self.born {
            return Ok(false);
        }
        store(&self.storage.library()).map_err(|e| e.to_string())?;
        self.reread()?;
        Ok(true)
    }

    #[cfg(test)]
    fn keep_synced(&self, data: &vizamba_storage::SyncData) -> Result<bool, String> {
        self.store_synced(|library| library.replace_all(data, now_secs()))
    }

    /// The user's name on the music server ("" without one).
    pub(crate) fn me(&self) -> String {
        self.client.as_ref().map(|c| c.auth_for_service().user).unwrap_or_default()
    }

    /// Stores one playlist the server just answered with; true when what is stored changed. Like a sync, it writes
    /// nothing for a library that was thrown away meanwhile.
    pub(crate) fn hold_playlist(&self, list: &vizamba_storage::model::PlaylistContents) -> Result<bool, String> {
        let now = self.epoch.lock().unwrap_or_else(|p| p.into_inner());
        if *now != self.born || self.lib().playlists.contains(list) {
            return Ok(false);
        }
        self.storage.library().upsert_playlist(list).map_err(|e| e.to_string())?;
        self.reread()?;
        Ok(true)
    }

    /// Takes this user's daily mixes out of the stored library, but for `keep`; true when there were any.
    pub(crate) fn drop_mixes(&self, keep: Option<&str>) -> Result<bool, String> {
        let now = self.epoch.lock().unwrap_or_else(|p| p.into_inner());
        if *now != self.born {
            return Ok(false);
        }
        let me = self.me();
        let gone: Vec<String> = self
            .lib()
            .playlists
            .iter()
            .map(|p| &p.playlist)
            .filter(|p| mixes::is_today(p) && mixes::shown(p, &me) && Some(p.id.as_str()) != keep)
            .map(|p| p.id.clone())
            .collect();
        for id in &gone {
            self.storage.library().remove_playlist(id).map_err(|e| e.to_string())?;
        }
        if !gone.is_empty() {
            self.reread()?;
        }
        Ok(!gone.is_empty())
    }

    /// Whether the phone's own music is listed beside the server's.
    pub fn set_include(&self, on: bool) -> Result<(), String> {
        self.include.store(on, std::sync::atomic::Ordering::SeqCst);
        self.reread()
    }

    /// What a scan of the chosen folder found, in place of the list before. Answers how many files there are.
    pub fn local_scan(&self, files: Vec<ScannedFile>) -> Result<usize, String> {
        let files: Vec<LocalFile> = files.into_iter().map(LocalFile::from).collect();
        self.storage.library().set_local_files(&files).map_err(|e| e.to_string())?;
        self.reread()?;
        Ok(files.len())
    }

    /// Every file of the phone as a song, by artist, album, disc, track and title; also when kept apart.
    pub fn local_songs(&self) -> Value {
        let mut files = self.storage.library().local_files().unwrap_or_default();
        let text = |t: &Option<String>| t.as_deref().unwrap_or("").to_lowercase();
        files.sort_by_cached_key(|f| (text(&f.artist), text(&f.album), f.disc.unwrap_or(0), f.track.unwrap_or(0), f.title.to_lowercase()));
        let lib = self.lib();
        let songs: Vec<_> = files.iter().filter_map(|f| lib.song(&local_song_id(&f.key))).collect();
        serde_json::to_value(songs).unwrap_or(Value::Null)
    }

    /// The file a local song is (`null` for anything else).
    pub fn local_key(&self, id: &str) -> Value {
        self.lib().local_key(id).map_or(Value::Null, |k| Value::String(k.to_string()))
    }

    /// Read the whole library from the server into the local copy. `status()` says how far it is.
    pub fn sync(&self) -> Result<(), String> {
        let status = self.status.clone();
        let progress = move |line: String| {
            if let Ok(mut s) = status.lock() {
                *s = line;
            }
        };
        // What is read is kept page by page in a file beside the database, so a sync that was stopped (the app closed,
        // the network gone) goes on from the page it had reached.
        let start = std::time::Instant::now();
        let stage = self.storage.sync_stage().map_err(|e| e.to_string())?;
        let url = self.client()?.address().to_string();
        let fetched = self.rt.block_on(sync::fetch_all(self.client()?, &stage, &url, now_secs(), move |p| progress(p.words()))).map_err(|e| {
            log::warn!("sync: {e}");
            crate::radio::sync_failure(e)
        })?;
        let read = start.elapsed();
        // Straight from the file into the library, page by page: a big library is not held in memory a second time.
        // A server that answers with nothing (it may be scanning) must not empty a library that has songs.
        let mut refused = false;
        let kept = self.store_synced(|library| {
            refused = fetched.songs == 0 && library.snapshot()?.counts.songs > 0;
            if refused {
                return Ok(());
            }
            library.replace_from_stage(&stage, &fetched.playlists, &fetched.favourites, now_secs())
        });
        // Stored (or thrown away on purpose): there is nothing to go on from. A failed store keeps the stage.
        if kept.is_ok() {
            stage.finish();
        }
        let kept = kept?;
        log::info!("sync: {} songs and {} playlists read in {} ms, stored in {} ms; {:?}", fetched.songs, fetched.playlists.len(), read.as_millis(), (start.elapsed() - read).as_millis(), fetched.took);
        if let Ok(mut s) = self.status.lock() {
            s.clear();
        }
        if refused {
            // In the app's English, which it translates.
            return Err("The server sent no songs, so the library was kept as it was.".to_string());
        }
        if kept {
            self.gather_lyrics();
        }
        Ok(())
    }

    pub fn favourites(&self) -> Value {
        let ids: Vec<String> = self.favourites.lock().map(|f| f.iter().cloned().collect()).unwrap_or_default();
        serde_json::to_value(ids).unwrap_or(Value::Null)
    }

    /// Mark a song as a favourite (or not) on the server, then here.
    pub fn star(&self, song_id: &str, on: bool) -> Result<(), String> {
        // A file of this phone is a favourite here and nowhere else.
        if !is_local(song_id) {
            self.rt.block_on(self.client()?.set_starred(song_id, on)).map_err(|e| e.to_string())?;
        }
        self.storage.library().set_favourite(song_id, on).map_err(|e| e.to_string())?;
        if let Ok(mut f) = self.favourites.lock() {
            if on {
                f.insert(song_id.to_string());
            } else {
                f.remove(song_id);
            }
        }
        Ok(())
    }

    /// The lyrics of a song: the server's, and, when `lrclib` is on and the server has none (or none with times), LRCLIB's. The
    /// answer is `null` or `{source, synced, lines: [{startMs, text, words: [{atMs, atChar}]}]}`. Blocks while it asks.
    pub fn lyrics(&self, song_id: &str, lrclib: bool, saved_first: bool) -> Value {
        let key = format!("{song_id}:{lrclib}");
        if let Some(found) = self.lyrics.lock().ok().and_then(|m| m.get(&key).cloned()) {
            return found;
        }
        let usable = |l: &vizamba_core::subsonic::Lyrics| l.lines.iter().any(|x| !x.text.trim().is_empty());
        // What the user took off this song is neither shown nor asked for.
        let removed = lyricsmarks::removed(&self.marks_dir, song_id);
        // What was saved ahead is shown at once, also without the server.
        let saved = || lyricscache::load_lyrics(&self.server_lyrics_dir, song_id);
        let failed = std::cell::Cell::new(false);
        let asked = || {
            let answer = match &self.client {
                Some(c) if !is_local(song_id) => self.rt.block_on(c.lyrics(song_id)),
                _ => Ok(None),
            };
            failed.set(failed.get() || answer.is_err());
            answer
        };
        // Saved ahead first while that is switched on; else the server, and what was saved when it cannot be asked.
        let server = || if saved_first { saved().or_else(|| asked().ok().flatten()) } else { asked().unwrap_or_else(|_| saved()) };
        let mut best = (!removed.server).then(|| server().filter(usable).map(|l| ("server", l))).flatten();
        if lrclib && !removed.online && best.as_ref().is_none_or(|(_, l)| !l.synced) {
            if let Some(song) = self.lib().song(song_id) {
                let artist = song.artist.clone().unwrap_or_default();
                let found = lyricscache::load_lyrics(&self.online_lyrics_dir, song_id).or_else(|| {
                    let answer = self.rt.block_on(vizamba_core::lrclib::lookup(&artist, &song.title, song.album.as_deref(), song.duration));
                    failed.set(failed.get() || answer.is_err());
                    let found = answer.ok().flatten().filter(usable);
                    if let Some(l) = &found {
                        let _ = lyricscache::save_lyrics(&self.online_lyrics_dir, song_id, l);
                    }
                    found
                });
                if let Some(online) = found {
                    // A version with times replaces plain text; plain text is only used when there is nothing else.
                    if online.synced || best.is_none() {
                        best = Some(("lrclib", online));
                    }
                }
            }
        }
        // A server that could not be asked has not said there are none: it is asked again next time.
        let unknown = best.is_none() && failed.get();
        let value = match best {
            Some((source, l)) => json!({
                "source": source,
                "synced": l.synced,
                "lines": l.lines.iter().map(|x| json!({
                    "startMs": x.start_ms,
                    "text": x.text,
                    "words": x.words.iter().map(|w| json!({ "atMs": w.at_ms, "atChar": w.at_char })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            }),
            None => Value::Null,
        };
        if let Some(mut m) = self.lyrics.lock().ok().filter(|_| !unknown) {
            m.insert(key, value.clone());
        }
        value
    }

    /// The kind of lyrics a song has to take away: the kind that was shown, else the server's when the library has them.
    fn lyrics_there(&self, song_id: &str) -> Option<lyricsmarks::Kind> {
        let shown = self.lyrics.lock().ok().and_then(|m| [true, false].iter().find_map(|l| m.get(&format!("{song_id}:{l}")).filter(|v| !v.is_null()).map(|v| v["source"] == "lrclib")));
        match shown {
            Some(true) => Some(lyricsmarks::Kind::Online),
            Some(false) => Some(lyricsmarks::Kind::Server),
            None => {
                let held = !lyricsmarks::removed(&self.marks_dir, song_id).server && self.storage.lyrics_index().get(song_id).ok().flatten().is_some_and(|row| row.lines.iter().any(|(_, t)| !t.trim().is_empty()));
                held.then_some(lyricsmarks::Kind::Server)
            }
        }
    }

    fn forget_lyrics(&self, song_id: &str) {
        if let Ok(mut m) = self.lyrics.lock() {
            m.remove(&format!("{song_id}:true"));
            m.remove(&format!("{song_id}:false"));
        }
    }

    /// `{has, removed}`: whether the song has lyrics to take off it, and whether some were.
    pub fn lyrics_state(&self, song_id: &str) -> Value {
        json!({ "has": self.lyrics_there(song_id).is_some(), "removed": lyricsmarks::removed(&self.marks_dir, song_id).any() })
    }

    /// Takes the lyrics a song shows off it (a wrong match). `false` when that could not be noted.
    pub fn lyrics_remove(&self, song_id: &str) -> Value {
        let done = self.lyrics_there(song_id).is_some_and(|kind| lyricsmarks::remove(&self.marks_dir, song_id, kind).is_ok());
        self.forget_lyrics(song_id);
        Value::Bool(done)
    }

    pub fn lyrics_bring_back(&self, song_id: &str) -> Value {
        let done = lyricsmarks::bring_back(&self.marks_dir, song_id).is_ok();
        self.forget_lyrics(song_id);
        Value::Bool(done)
    }

    pub fn status(&self) -> String {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub(crate) fn lib(&self) -> Arc<LibrarySnapshot> {
        self.snapshot.lock().map(|s| s.clone()).unwrap_or_else(|p| p.into_inner().clone())
    }

    pub fn counts(&self) -> Value {
        let l = self.lib();
        let server_songs = l.songs.iter().filter(|s| !is_local(&s.id)).count();
        let local_songs = self.local_count.load(std::sync::atomic::Ordering::SeqCst);
        json!({ "artists": l.counts.artists, "albums": l.counts.albums, "songs": l.counts.songs, "lastSync": l.last_sync, "serverSongs": server_songs, "localSongs": local_songs, "hasServer": self.has_server() })
    }

    fn page<T: serde::Serialize>(items: &[T], offset: usize, limit: usize) -> Value {
        serde_json::to_value(items.iter().skip(offset).take(limit).collect::<Vec<_>>()).unwrap_or(Value::Null)
    }

    pub fn artists(&self, offset: usize, limit: usize) -> Value {
        Self::page(&self.lib().artists, offset, limit)
    }

    pub fn albums(&self, offset: usize, limit: usize) -> Value {
        Self::page(&self.lib().albums, offset, limit)
    }

    /// The server's own lists of albums (`frequent` = most played, `newest` = recently added); empty when it cannot be asked.
    pub fn album_list(&self, kind: &str, size: u32) -> Value {
        use vizamba_core::subsonic::AlbumListKind;
        let kind = match kind {
            "frequent" => AlbumListKind::Frequent,
            "newest" => AlbumListKind::Newest,
            _ => AlbumListKind::Random,
        };
        let newest = matches!(kind, AlbumListKind::Newest);
        let live = self.client.as_ref().and_then(|c| self.rt.block_on(c.album_list(kind, size, 0)).ok()).unwrap_or_default();
        let list = |albums: Value| if albums.is_array() { albums } else { Value::Array(vec![]) };
        if !newest {
            return list(serde_json::to_value(live).unwrap_or_default());
        }
        // Recently added holds the phone's own music too, by the date of its files.
        let lib = self.lib();
        let mixed = mix_recent(&live, &Default::default(), lib.recently_added().into_iter(), |_| true, size as usize);
        list(serde_json::to_value(mixed).unwrap_or_default())
    }

    pub fn songs(&self, offset: usize, limit: usize) -> Value {
        Self::page(&self.lib().songs, offset, limit)
    }

    /// Every distinct cover id the library mentions (albums, songs, artists, playlists), for fetching them ahead.
    pub fn cover_ids(&self) -> Value {
        let l = self.lib();
        let mut seen = std::collections::HashSet::new();
        let ids: Vec<&String> = l
            .albums
            .iter()
            .filter_map(|a| a.cover_art.as_ref())
            .chain(l.songs.iter().filter_map(|s| s.cover_art.as_ref()))
            .chain(l.artists.iter().filter_map(|a| a.cover_art.as_ref()))
            .chain(l.playlists.iter().filter_map(|p| p.playlist.cover_art.as_ref()))
            .filter(|id| !is_local(id) && seen.insert(id.as_str()))
            .collect();
        serde_json::to_value(ids).unwrap_or(Value::Null)
    }

    pub fn song_info(&self, id: &str) -> Value {
        match self.lib().song(id) {
            Some(s) => serde_json::to_value(s).unwrap_or(Value::Null),
            None => json!({}),
        }
    }

    pub fn artist(&self, id: &str) -> Value {
        match self.lib().artists.iter().find(|a| a.id == id) {
            Some(a) => serde_json::to_value(a).unwrap_or(Value::Null),
            None => Value::Null,
        }
    }

    /// A playlist's picture: the server's own (one chosen for it, or the collage the server makes), else the cover of its
    /// first song that has one.
    fn playlist_cover(l: &LibrarySnapshot, p: &vizamba_storage::model::PlaylistContents) -> Option<String> {
        p.playlist.cover_art.clone().or_else(|| p.song_ids.iter().filter_map(|id| l.song(id)).find_map(|s| s.cover_art.clone()))
    }

    fn device_list(&self, id: &str) -> Result<PlaylistContents, String> {
        if !id.starts_with("local:p:") {
            return Err("Only playlists kept on this phone can be changed here.".to_string());
        }
        let lists = self.storage.library().local_playlists().map_err(|e| e.to_string())?;
        lists.into_iter().find(|p| p.playlist.id == id).ok_or_else(|| "This playlist is gone.".to_string())
    }

    fn keep_list(&self, list: &PlaylistContents) -> Result<(), String> {
        self.storage.library().save_local_playlist(list).map_err(|_| "Could not save the playlist.".to_string())?;
        self.reread()
    }

    /// A new playlist on this phone holding one song. Answers its id.
    pub fn playlist_new(&self, song_id: &str, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the playlist a name.".to_string());
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let id = vizamba_storage::local_playlist_id(now);
        let playlist = vizamba_storage::model::Playlist { id: id.clone(), name: name.to_string(), song_count: None, duration: None, owner: None, cover_art: None, comment: None };
        self.keep_list(&PlaylistContents { playlist, song_ids: vec![song_id.to_string()] })?;
        Ok(id)
    }

    /// Put a song at the end of a playlist of this phone; false when it is in it already.
    pub fn playlist_add(&self, playlist_id: &str, song_id: &str) -> Result<bool, String> {
        let mut list = self.device_list(playlist_id)?;
        if list.song_ids.iter().any(|s| s == song_id) {
            return Ok(false);
        }
        list.song_ids.push(song_id.to_string());
        self.keep_list(&list)?;
        Ok(true)
    }

    pub fn playlist_remove(&self, playlist_id: &str, song_id: &str) -> Result<(), String> {
        let mut list = self.device_list(playlist_id)?;
        list.song_ids.retain(|s| s != song_id);
        self.keep_list(&list)
    }

    pub fn playlist_delete(&self, playlist_id: &str) -> Result<(), String> {
        if !is_local(playlist_id) {
            if self.lib().playlists.iter().any(|p| p.playlist.id == playlist_id && mixes::is_mix(&p.playlist)) {
                return Err("Today's playlist renews by itself. Keep it first to delete it.".to_string());
            }
            self.rt.block_on(self.client()?.delete_playlist(playlist_id)).map_err(|_| "Could not delete the playlist.".to_string())?;
            self.storage.library().remove_playlist(playlist_id).map_err(|_| "Could not save the playlist.".to_string())?;
            return self.reread();
        }
        self.device_list(playlist_id)?;
        self.storage.library().delete_local_playlist(playlist_id).map_err(|_| "Could not save the playlist.".to_string())?;
        self.reread()
    }

    /// The ids of the playlists that fill themselves, as far as is known now. A newer answer is asked for in the
    /// background (the call never waits for the server), so a marker may show one look later.
    fn smart_ids(&self) -> std::collections::HashSet<String> {
        let Some(client) = self.client.clone() else { return Default::default() };
        let mut known = self.smart_lists.lock().unwrap();
        if !known.asking && known.at.is_none_or(|t| t.elapsed() > SMART_EVERY) {
            known.asking = true;
            let cache = self.smart_lists.clone();
            self.rt.spawn(async move {
                let found = async {
                    if !vizamba_core::smartplaylist::is_navidrome(&client.ping().await.ok()?) {
                        return Some(Default::default());
                    }
                    vizamba_core::smartplaylist::smart_ids(&client).await.ok()
                }
                .await;
                let mut known = cache.lock().unwrap();
                known.asking = false;
                // A failed asking (plain http, no network) is not repeated for a while either.
                known.at = Some(std::time::Instant::now());
                if let Some(ids) = found {
                    known.ids = ids;
                }
            });
        }
        known.ids.clone()
    }

    pub fn playlists(&self) -> Value {
        let (l, me) = (self.lib(), self.me());
        let smart_ids = self.smart_ids();
        let rows: Vec<Value> = l
            .playlists
            .iter()
            // Another person's mix is theirs alone.
            .filter(|p| mixes::shown(&p.playlist, &me))
            .map(|p| {
                let mut row = serde_json::to_value(&p.playlist).unwrap_or(Value::Null);
                if let (Some(map), Some(cover)) = (row.as_object_mut(), Self::playlist_cover(&l, p)) {
                    map.insert("coverArt".to_string(), Value::String(cover));
                }
                // A playlist of this phone counts what can be played now: a song whose file or server is gone keeps its place.
                if let Some(map) = row.as_object_mut().filter(|_| is_local(&p.playlist.id)) {
                    map.insert("songCount".to_string(), json!(p.song_ids.iter().filter(|id| l.song(id).is_some()).count()));
                }
                // Playlists a ListenBrainz plugin made for this user: Home's "Made for you" row (the matching is the core's).
                if let Some(map) = row.as_object_mut() {
                    let made = vizamba_core::discover::is_made_for_you(&p.playlist, &me);
                    map.insert("madeForYou".to_string(), Value::Bool(made));
                    map.insert("smart".to_string(), Value::Bool(smart_ids.contains(&p.playlist.id)));
                    if made {
                        // The name without the plugin's "ListenBrainz " in front; whether it was there says where it comes from.
                        let (short, from_plugin) = vizamba_core::discover::made_for_you_name(&p.playlist);
                        map.insert("shortName".to_string(), Value::String(short));
                        map.insert("fromPlugin".to_string(), Value::Bool(from_plugin));
                    }
                }
                row
            })
            .collect();
        Value::Array(rows)
    }

    pub fn playlist_songs(&self, id: &str) -> Value {
        let l = self.lib();
        let songs: Vec<_> = l.playlists.iter().find(|p| p.playlist.id == id).map(|p| p.song_ids.iter().filter_map(|s| l.song(s)).collect()).unwrap_or_default();
        serde_json::to_value(songs).unwrap_or(Value::Null)
    }

    pub fn artist_albums(&self, id: &str) -> Value {
        serde_json::to_value(self.lib().albums_of_artist(id)).unwrap_or(Value::Null)
    }

    /// The songs credited to an artist, by album and track.
    pub fn artist_songs(&self, id: &str) -> Value {
        let l = self.lib();
        let mut songs: Vec<&vizamba_storage::model::Song> = l.songs.iter().filter(|s| s.artist_id.as_deref() == Some(id)).collect();
        songs.sort_by_key(|s| (s.album.clone().unwrap_or_default().to_lowercase(), s.disc_number.unwrap_or(0), s.track.unwrap_or(0)));
        serde_json::to_value(songs).unwrap_or(Value::Null)
    }

    pub fn album(&self, id: &str) -> Value {
        match self.lib().album_detail(id) {
            Some(d) => json!({ "album": d.album, "songs": d.songs }),
            None => Value::Null,
        }
    }

    /// Asks the server for the lyrics of the songs the index does not have, one at a time and at most twice a second (a song
    /// without lyrics is asked again after a week), and keeps them in the database, so that searching lyrics is instant and never
    /// asks the server. Waits while the switch is off or the phone holds downloads (mobile data with "Wi-Fi only"). A new call
    /// ends the run before it.
    pub fn gather_lyrics(&self) {
        use std::sync::atomic::Ordering::SeqCst;
        let run = self.lyrics_run.fetch_add(1, SeqCst) + 1;
        let (client, storage, index, known) = (self.client.clone(), self.storage.clone(), self.lyrics_index.clone(), self.lyrics_known.clone());
        let (on, hold, current) = (self.lyrics_on.clone(), self.hold_offline.clone(), self.lyrics_run.clone());
        let ids: Vec<String> = self.lib().songs.iter().filter(|s| !is_local(&s.id)).map(|s| s.id.clone()).collect();
        self.rt.spawn(async move {
            let loaded = {
                let storage = storage.clone();
                tokio::task::spawn_blocking(move || {
                    let repo = storage.lyrics_index();
                    (repo.load().unwrap_or_default(), repo.known().unwrap_or_default())
                })
                .await
                .unwrap_or_default()
            };
            if current.load(SeqCst) != run {
                return;
            }
            if let (Ok(mut i), Ok(mut k)) = (index.lock(), known.lock()) {
                *i = loaded.0;
                *k = loaded.1.into_iter().map(|(id, at, has)| (id, (at, has))).collect();
            }
            // Without a server there is nobody to ask.
            let Some(client) = client else { return };
            const WEEK_MS: u64 = 7 * 24 * 3600 * 1000;
            for id in ids {
                let now = now_secs() as u64 * 1000;
                let due = match known.lock().ok().and_then(|k| k.get(&id).copied()) {
                    None => true,
                    Some((at, has)) => !has && now.saturating_sub(at) > WEEK_MS,
                };
                if !due {
                    continue;
                }
                while !on.load(SeqCst) || hold.load(SeqCst) {
                    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                    if current.load(SeqCst) != run {
                        return;
                    }
                }
                if current.load(SeqCst) != run {
                    return;
                }
                match client.lyrics(&id).await {
                    Ok(found) => {
                        let row = match found {
                            Some(l) => vizamba_storage::IndexedLyrics { synced: l.synced, lines: l.lines.iter().map(|x| (x.start_ms.unwrap_or(-1), x.text.clone())).collect(), fetched_ms: now },
                            None => vizamba_storage::IndexedLyrics { synced: false, lines: Vec::new(), fetched_ms: now },
                        };
                        let _ = storage.lyrics_index().put(&id, &row);
                        let has = !row.lines.is_empty();
                        if let Ok(mut k) = known.lock() {
                            k.insert(id.clone(), (now, has));
                        }
                        if has {
                            if let Ok(mut i) = index.lock() {
                                i.add(&id, row.lines.iter().map(|(_, t)| t.as_str()));
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    }
                    // No connection: try the next one later, not in a hurry.
                    Err(_) => tokio::time::sleep(std::time::Duration::from_secs(5)).await,
                }
            }
        });
    }

    pub fn set_lyrics_gathering(&self, on: bool) {
        self.lyrics_on.store(on, std::sync::atomic::Ordering::SeqCst);
    }

    /// How far the gathering is: songs asked about, songs that have lyrics, songs in all.
    pub fn lyrics_status(&self) -> Value {
        let asked = self.lyrics_known.lock().map(|k| k.len()).unwrap_or(0);
        let with = self.lyrics_index.lock().map(|i| i.len()).unwrap_or(0);
        json!({ "asked": asked, "withLyrics": with, "total": self.lib().songs.iter().filter(|s| !is_local(&s.id)).count(), "on": self.lyrics_on.load(std::sync::atomic::Ordering::SeqCst) })
    }

    /// The songs whose lyrics hold the search, best first: the song, the line the match is on with the one before and after, how
    /// many times it is found and (for synced lyrics) when that line starts.
    pub fn lyrics_search(&self, query: &str) -> Value {
        let q = vizamba_storage::textmatch::Query::new(query);
        if q.is_empty() {
            return json!([]);
        }
        let hits = self.lyrics_index.lock().map(|i| i.search(&q, 30)).unwrap_or_default();
        let lib = self.lib();
        let rows: Vec<Value> = hits
            .iter()
            .filter_map(|h| {
                let song = lib.song(&h.song_id)?;
                if lyricsmarks::removed(&self.marks_dir, &h.song_id).server {
                    return None;
                }
                let row = self.storage.lyrics_index().get(&h.song_id).ok().flatten()?;
                let line = |i: Option<usize>| i.and_then(|i| row.lines.get(i)).map(|l| l.1.clone()).unwrap_or_default();
                let start = row.synced.then(|| row.lines.get(h.line).map(|l| l.0)).flatten().filter(|ms| *ms >= 0);
                Some(json!({ "song": song, "matches": h.matches, "before": line(h.line.checked_sub(1)), "text": line(Some(h.line)), "after": line(Some(h.line + 1)), "startMs": start }))
            })
            .collect();
        Value::Array(rows)
    }

    pub fn search(&self, query: &str) -> Value {
        let r = self.lib().search(query, 40);
        json!({ "artists": r.artists, "albums": r.albums, "songs": r.songs })
    }

    pub fn cover_url(&self, id: &str, size: u32) -> String {
        // A picture of the phone's own music is a file; its id is never part of a server address.
        if is_local(id) {
            return id.strip_prefix("local-").map_or_else(String::new, |hash| format!("file://{}/localcovers/{hash}.jpg", self.data_dir.display()));
        }
        self.client.as_ref().map_or_else(String::new, |c| {
            // A Jellyfin address carries the session's token: it is there before the first picture is asked for (a login that is
            // still on its way is waited for, a little).
            if c.kind() == vizamba_core::subsonic::ServerKind::Jellyfin {
                let _ = self.rt.block_on(c.ready_within(std::time::Duration::from_secs(2)));
            }
            c.cover_art_url(id, (size > 0).then_some(size)).to_string()
        })
    }

    /// Where `song_id` is (or will be) on the phone, starting its download when it is not there yet. The engine plays the
    /// file while it is still being written.
    pub fn song_path(&self, song_id: &str) -> Result<PathBuf, String> {
        if is_local(song_id) {
            return Err("that song is a file on this phone: it is played from there".into());
        }
        let suffix = match self.lib().song(song_id) {
            Some(song) => song.suffix.clone(),
            None => self.learned.lock().ok().and_then(|l| l.get(song_id).cloned()).ok_or_else(|| "that song is not in the library".to_string())?,
        };
        let dest = download::cache_path(&self.dir(), song_id, suffix.as_deref());
        // A copy that stopped downloading early is fetched again.
        if download::is_short(&dest, self.lib().song(song_id).and_then(|s| s.size)) {
            download::discard(&self.dir(), &dest);
        }
        self.ensure_downloaded(song_id, &dest)?;
        Ok(dest)
    }

    /// Throws away a cached song the player could not play to its end, so that it is fetched again (a kept one right away).
    pub(crate) fn discard_broken(&self, path: &Path) -> bool {
        let stem = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.split('.').next());
        let size = stem.and_then(|stem| self.lib().songs.iter().find(|s| download::safe_file_stem(&s.id) == stem).and_then(|s| s.size));
        let gone = !download::is_whole(path, size) && download::discard(&self.dir(), path);
        if gone {
            self.resume_offline();
        }
        gone
    }

    /// A song another device handed over that the phone's copy of the library does not have yet: its file type is asked of
    /// the server, so that it can be fetched and played. Blocks.
    pub fn learn_song(&self, song_id: &str) -> bool {
        if self.lib().song(song_id).is_some() {
            return true;
        }
        let Some(client) = &self.client else { return false };
        let Ok(song) = self.rt.block_on(client.song(song_id)) else { return false };
        self.learned.lock().map(|mut l| l.insert(song_id.to_string(), song.suffix)).is_ok()
    }

    /// Starts the download of a song unless it is there (or on its way).
    fn ensure_downloaded(&self, song_id: &str, dest: &Path) -> Result<(), String> {
        self.ensure_downloaded_with(song_id, dest, 0)
    }

    /// The same, and a download that fails (a lost connection) is tried again `retries` more times, a little later each time.
    /// `retries > 0` means it is part of something kept: it waits for its turn (two at a time) and never delays a song being played.
    /// A song that is wanted for playing starts at once, even when it was only waiting in the kept queue.
    fn ensure_downloaded_with(&self, song_id: &str, dest: &Path, retries: u32) -> Result<(), String> {
        if dest.exists() {
            let _ = self.storage.cache().touch(&song_key(song_id), now_secs() as u64 * 1000);
            return Ok(());
        }
        let background = retries > 0;
        let key = (song_id.to_string(), dest.to_path_buf());
        {
            let mut flights = self.inflight.lock().map_err(|_| "busy".to_string())?;
            match flights.get(&key).copied() {
                Some(Flight::Wanted) => return Ok(()),
                Some(Flight::Active) => {
                    if !background {
                        flights.insert(key.clone(), Flight::Wanted);
                        // Between two tries there is no file yet for the player to wait on.
                        if !dest.exists() && !vizamba_audio::growing::part_path(dest).exists() {
                            download::prepare(dest).map_err(|e| e.to_string())?;
                        }
                    }
                    return Ok(());
                }
                Some(Flight::Queued) if background => return Ok(()),
                _ => {
                    flights.insert(key.clone(), if background { Flight::Queued } else { Flight::Active });
                }
            }
        }
        if !background {
            if let Err(e) = download::prepare(dest) {
                if let Ok(mut f) = self.inflight.lock() {
                    f.remove(&key);
                }
                return Err(e.to_string());
            }
        }
        let client = match self.download_client.clone() {
            Some(c) => c,
            None => {
                if let Ok(mut f) = self.inflight.lock() {
                    f.remove(&key);
                }
                return Err("not connected".into());
            }
        };
        let (id, target) = (song_id.to_string(), dest.to_path_buf());
        let storage = self.storage.clone();
        let (offline, limit) = (self.offline.clone(), self.cache_limit.clone());
        let failed = self.failed.clone();
        let (inflight, gate) = (self.inflight.clone(), self.gate.clone());
        self.download_rt.spawn(async move {
            let finish = |inflight: &Arc<Mutex<Flights>>| {
                if let Ok(mut f) = inflight.lock() {
                    f.remove(&key);
                }
            };
            let mut _permit = None;
            if background {
                _permit = gate.clone().acquire_owned().await.ok();
                // While it waited, a song that is played may have started it, or it may have arrived some other way, or
                // downloads may have been held. Under one lock: a song wanted for playing never finds it taken and let go.
                let ours = inflight
                    .lock()
                    .map(|mut f| {
                        if f.get(&key) != Some(&Flight::Queued) {
                            false
                        } else if held() {
                            f.remove(&key);
                            false
                        } else {
                            f.insert(key.clone(), Flight::Active);
                            true
                        }
                    })
                    .unwrap_or(false);
                if !ours {
                    return;
                }
                if target.exists() || download::prepare(&target).is_err() {
                    finish(&inflight);
                    return;
                }
            }
            let mut attempt = 0u32;
            loop {
                match download::download(&client, &id, &target).await {
                    Ok(()) => {
                        record_and_clean(&storage, &id, &target, &offline, limit.load(std::sync::atomic::Ordering::Relaxed));
                        break;
                    }
                    Err(e) => {
                        log::warn!("download of {id} failed: {e}");
                        // Held meanwhile (the switch itself often breaks the download): not a failure, and no other try.
                        if background && let_go(&inflight, &key) {
                            return;
                        }
                        if attempt >= retries {
                            if let Ok(mut f) = failed.lock() {
                                f.insert(id.clone());
                            }
                            break;
                        }
                        attempt += 1;
                        for _ in 0..2u64 << attempt.min(5) {
                            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            if background && let_go(&inflight, &key) {
                                return;
                            }
                        }
                        if download::prepare(&target).is_err() {
                            break;
                        }
                    }
                }
            }
            finish(&inflight);
        });
        Ok(())
    }

    fn song_file(&self, song_id: &str, suffix: Option<&str>) -> PathBuf {
        download::cache_path(&self.dir(), song_id, suffix)
    }

    /// Is the whole song on the phone (not just started)?
    fn is_ready(&self, song_id: &str, suffix: Option<&str>) -> bool {
        self.song_file(song_id, suffix).exists()
    }

    /// Keeps an album (`album:<id>`), a playlist (`playlist:<id>`) or one song (`song:<id>`) for offline listening and starts
    /// downloading what is missing.
    pub fn keep(&self, kind: &str, id: &str) -> Result<(), String> {
        let lib = self.lib();
        let (record_id, name, songs): (String, String, Vec<(String, Option<String>)>) = match kind {
            "album" => {
                let d = lib.album_detail(id).ok_or("that album is not in the library")?;
                (format!("album:{id}"), d.album.name.clone(), d.songs.iter().map(|s| (s.id.clone(), s.suffix.clone())).collect())
            }
            "playlist" => {
                let p = lib.playlists.iter().find(|p| p.playlist.id == id).ok_or("that playlist is not in the library")?;
                (format!("playlist:{id}"), p.playlist.name.clone(), p.song_ids.iter().filter_map(|s| lib.song(s)).map(|s| (s.id.clone(), s.suffix.clone())).collect())
            }
            _ => {
                let s = lib.song(id).ok_or("that song is not in the library")?;
                (format!("song:{id}"), s.title.clone(), vec![(s.id.clone(), s.suffix.clone())])
            }
        };
        // The phone's own files are here already.
        let songs: Vec<_> = songs.into_iter().filter(|(id, _)| !is_local(id)).collect();
        if songs.is_empty() {
            return Err("those songs are files on this phone already".into());
        }
        let record = OfflineAlbum { id: record_id, name, songs };
        self.storage.cache().put_offline_album(&record).map_err(|e| e.to_string())?;
        if let Ok(mut o) = self.offline.lock() {
            o.retain(|x| x.id != record.id);
            o.push(record.clone());
        }
        self.sync_kept();
        self.fetch_missing(&record);
        Ok(())
    }

    fn fetch_missing(&self, record: &OfflineAlbum) {
        if !self.has_server() || self.hold_offline.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        for (id, suffix) in &record.songs {
            let dest = download::kept_path(&self.dir(), id, suffix.as_deref());
            if !dest.exists() {
                if let Err(e) = self.ensure_downloaded_with(id, &dest, 6) {
                    log::warn!("offline: {e}");
                }
            }
        }
    }

    pub fn storage(&self) -> &Storage {
        &self.storage
    }

    pub fn library_now(&self) -> Arc<LibrarySnapshot> {
        self.lib()
    }

    pub fn kept_records(&self) -> Vec<OfflineAlbum> {
        self.offline.lock().map(|o| o.clone()).unwrap_or_default()
    }

    pub fn downloading_now(&self) -> usize {
        self.inflight.lock().map(|f| f.len()).unwrap_or(0)
    }

    pub fn failed(&self) -> usize {
        self.failed.lock().map(|f| f.len()).unwrap_or(0)
    }

    pub fn forget_failed(&self) {
        if let Ok(mut f) = self.failed.lock() {
            f.clear();
        }
    }

    pub fn favourite_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.favourites.lock().map(|f| f.iter().cloned().collect()).unwrap_or_default();
        ids.sort();
        ids
    }

    pub fn library_playlists(&self) -> Value {
        let (library, me) = (self.lib(), self.me());
        Value::Array(library.playlists.iter().filter(|p| mixes::shown(&p.playlist, &me)).map(|p| json!({ "id": p.playlist.id, "name": p.playlist.name, "cover": Self::playlist_cover(&library, p) })).collect())
    }

    /// The ids of the albums added to the server last.
    pub fn newest_albums(&self, n: u32) -> Option<Vec<String>> {
        let client = self.client.as_ref()?;
        self.rt.block_on(client.album_list(vizamba_core::subsonic::AlbumListKind::Newest, n, 0)).ok().map(|list| list.into_iter().map(|a| a.id).collect())
    }

    /// Make the records made by rules exactly `records`, and fetch what they lack.
    pub fn set_rule_records(&self, records: Vec<OfflineAlbum>) {
        let gone: Vec<String> = self.kept_records().into_iter().filter(|o| o.id.starts_with(vizamba_storage::auto_offline::AUTO) && !records.iter().any(|r| r.id == o.id)).map(|o| o.id).collect();
        gone.iter().for_each(|id| {
            let _ = self.release(id);
        });
        for record in records {
            if let Err(e) = self.storage.cache().put_offline_album(&record) {
                log::warn!("could not save a kept list: {e}");
                continue;
            }
            if let Ok(mut o) = self.offline.lock() {
                o.retain(|x| x.id != record.id);
                o.push(record.clone());
            }
            self.sync_kept();
            self.fetch_missing(&record);
        }
    }

    pub fn dir(&self) -> PathBuf {
        self.cache_dir.read().map(|d| d.clone()).unwrap_or_default()
    }

    /// Songs go to `to` from now on. `moving` 1 brings everything there, 2 only the kept songs (the rest is removed).
    pub fn set_song_dir(&self, to: &Path, moving: i32) -> Result<(), String> {
        let from = self.dir();
        if moving > 0 {
            let kept: std::collections::HashSet<String> = self.offline.lock().map(|o| o.iter().flat_map(|r| r.songs.iter().map(|(s, _)| format!("{}.", download::safe_file_stem(s)))).collect()).unwrap_or_default();
            download::move_songs(&from, to, (moving == 2).then_some(&kept)).map_err(|e| e.to_string())?;
            // The index knows each song by its place.
            let cache = self.storage.cache();
            for e in cache.entries(CacheKind::Song).unwrap_or_default() {
                let old = Path::new(&e.path);
                let Some(name) = old.file_name().filter(|_| old.parent() == Some(from.as_path())) else { continue };
                let new = to.join(name);
                if new.exists() {
                    let _ = cache.record(&CacheEntry { path: new.to_string_lossy().into_owned(), ..e.clone() });
                } else {
                    let _ = cache.remove(&e.key);
                }
            }
        }
        if let Ok(mut d) = self.cache_dir.write() {
            *d = to.to_path_buf();
        }
        self.resume_offline();
        Ok(())
    }

    pub fn set_at_once(&self, n: usize) {
        let n = choose_at_once(n);
        let was = self.at_once.swap(n, std::sync::atomic::Ordering::Relaxed);
        if n > was {
            self.gate.add_permits(n - was);
        } else if was > n {
            self.gate.forget_permits(was - n);
        }
    }

    /// Whatever quality of a kept song is on the phone plays.
    pub fn sync_kept(&self) {
        let ids: Vec<String> = self.offline.lock().map(|o| o.iter().flat_map(|r| r.songs.iter().map(|(id, _)| id.clone())).collect()).unwrap_or_default();
        download::set_kept(ids);
    }

    /// A song's measured loudness, and smart fade's measure of it. A song that is wholly on the phone and not measured yet is
    /// measured on a thread of low priority (the next call finds it).
    pub fn measured(&self, song_id: &str) -> (Option<(f32, f32)>, Option<smart::Edges>) {
        let lib = self.storage.library();
        let edges = lib.edges(song_id, smart::VERSION).ok().flatten().map(smart::Edges::from_numbers);
        let loudness = lib.loudness(song_id).ok().flatten();
        if edges.is_none() {
            let suffix = self.lib().song(song_id).and_then(|s| s.suffix.clone());
            let path = download::cache_path(&self.dir(), song_id, suffix.as_deref());
            if path.exists() {
                measure(self.storage.clone(), song_id.to_string(), path);
            }
        }
        (loudness, edges)
    }

    /// Measures a file of this phone from the path given (the caller keeps it open meanwhile), once. Blocks while it listens:
    /// call it on a thread of its own.
    pub fn measure_local(&self, song_id: &str, path: &Path) {
        let known = self.storage.library().edges(song_id, smart::VERSION).ok().flatten().is_some();
        if is_local(song_id) && !known && claim(song_id) {
            listen(&self.storage, song_id, path);
        }
    }

    /// Do two songs follow each other on one album?
    pub fn run_on(&self, first: &str, second: &str) -> bool {
        let lib = self.lib();
        match (lib.song(first), lib.song(second)) {
            (Some(a), Some(b)) => a.album_id.is_some() && a.album_id == b.album_id && a.disc_number == b.disc_number && matches!((a.track, b.track), (Some(x), Some(y)) if y == x + 1),
            _ => false,
        }
    }

    /// Takes up what was kept but not finished (the app was closed in the middle).
    pub fn resume_offline(&self) {
        let records = self.offline.lock().map(|o| o.clone()).unwrap_or_default();
        for r in &records {
            // A part file nobody writes any more would look like a download in progress: clean it first.
            for (id, suffix) in &r.songs {
                let dest = download::kept_path(&self.dir(), id, suffix.as_deref());
                let part = vizamba_audio::growing::part_path(&dest);
                if !dest.exists() && part.exists() && !self.writing(&dest) {
                    let _ = std::fs::remove_file(&part);
                    let _ = std::fs::remove_file(vizamba_audio::growing::len_path(&dest));
                }
            }
            self.fetch_missing(r);
        }
    }

    /// Is this song being downloaded (or waiting for its turn) by this session right now?
    fn downloading(&self, song_id: &str) -> bool {
        self.inflight.lock().map(|f| f.keys().any(|(id, _)| id == song_id)).unwrap_or(true)
    }

    /// Is a download on its way to this file?
    fn writing(&self, dest: &Path) -> bool {
        self.inflight.lock().map(|f| f.keys().any(|(_, to)| to == dest)).unwrap_or(true)
    }

    /// Lets a kept album, playlist or song go: its files stay until the cache needs room.
    pub fn release(&self, record_id: &str) -> Result<(), String> {
        self.storage.cache().remove_offline_album(record_id).map_err(|e| e.to_string())?;
        if let Ok(mut o) = self.offline.lock() {
            o.retain(|x| x.id != record_id);
        }
        self.sync_kept();
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn keep_for_test(&self, record: OfflineAlbum) {
        self.storage.cache().put_offline_album(&record).unwrap();
        self.offline.lock().unwrap().push(record);
    }

    /// What is kept: `[{id, name, songs, ready}]`.
    pub fn offline_list(&self) -> Value {
        let records = self.offline.lock().map(|o| o.clone()).unwrap_or_default();
        let library = self.lib();
        let rows: Vec<Value> = records
            .iter()
            .map(|r| {
                let ready = r.songs.iter().filter(|(id, suffix)| self.is_ready(id, suffix.as_deref())).count();
                let busy = r.songs.iter().filter(|(id, _)| self.downloading(id)).count();
                // The picture of the kept thing: a playlist's own; none for the favourites (they show a star); otherwise that
                // of its first song that has one (an album's songs share the album's).
                let kind = r.id.strip_prefix(vizamba_storage::auto_offline::AUTO).unwrap_or(&r.id);
                let list = kind.strip_prefix("playlist:").and_then(|id| library.playlists.iter().find(|p| p.playlist.id == id));
                let cover = match list {
                    Some(p) => Self::playlist_cover(&library, p),
                    None if kind == "favourites" => None,
                    None => r.songs.iter().find_map(|(id, _)| library.song(id)?.cover_art.clone()),
                };
                json!({ "id": r.id, "name": r.name, "songs": r.songs.len(), "ready": ready, "busy": busy, "cover": cover })
            })
            .collect();
        Value::Array(rows)
    }

    /// The ids of the songs that are fully on the phone and kept (so they play without a connection).
    pub fn offline_ids(&self) -> Value {
        let records = self.offline.lock().map(|o| o.clone()).unwrap_or_default();
        let mut ids = std::collections::BTreeSet::new();
        for r in &records {
            for (id, suffix) in &r.songs {
                if self.is_ready(id, suffix.as_deref()) {
                    ids.insert(id.clone());
                }
            }
        }
        serde_json::to_value(ids).unwrap_or(Value::Null)
    }

    /// How much the song cache holds on the phone, in bytes.
    pub fn cache_size(&self) -> u64 {
        self.storage.cache().total_size(CacheKind::Song).unwrap_or(0)
    }

    pub fn set_cache_limit(&self, bytes: u64) {
        choose_cache_limit(bytes);
        self.cache_limit.store(bytes, std::sync::atomic::Ordering::Relaxed);
        record_and_clean(&self.storage, "", Path::new(""), &self.offline, bytes);
    }

    /// Takes everything out of the cache that is not kept offline.
    pub fn clear_cache(&self) {
        record_and_clean(&self.storage, "", Path::new(""), &self.offline, 0);
    }
}

/// Offline downloads are held (mobile data with "Wi-Fi only", "Pause all"). One for the process, so that it can be told before
/// there is a session and every session starts with it.
static HOLD_OFFLINE: std::sync::LazyLock<Arc<std::sync::atomic::AtomicBool>> = std::sync::LazyLock::new(Default::default);

fn held() -> bool {
    HOLD_OFFLINE.load(std::sync::atomic::Ordering::Relaxed)
}

/// While downloads are held, forgets a kept song's download that no player waits for: it is taken up again with the others once they are allowed.
/// Looked at under the lock, so that an "allowed again" arriving now finds it gone and starts it anew.
fn let_go(inflight: &Mutex<Flights>, key: &(String, PathBuf)) -> bool {
    let Ok(mut flights) = inflight.lock() else { return false };
    let go = held() && flights.get(key) != Some(&Flight::Wanted);
    if go {
        flights.remove(key);
    }
    go
}

/// True when this lets held downloads go on again: only a real change counts (the connection reports itself often).
pub fn hold_offline(hold: bool) -> bool {
    HOLD_OFFLINE.swap(hold, std::sync::atomic::Ordering::Relaxed) && !hold
}

/// "Downloads at once" as chosen: told as the app starts, so every session begins with it.
static AT_ONCE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(KEPT_AT_ONCE);

/// Remembers the choice, and gives it as it is used.
pub fn choose_at_once(n: usize) -> usize {
    let n = n.clamp(1, 6);
    AT_ONCE.store(n, std::sync::atomic::Ordering::Relaxed);
    n
}

/// The room for recently played songs as chosen (bytes): told as the app starts, so every session begins with it and none
/// removes songs there is room for. 2 GB until told.
static CACHE_LIMIT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(2 << 30);

pub fn choose_cache_limit(bytes: u64) {
    CACHE_LIMIT.store(bytes, std::sync::atomic::Ordering::Relaxed);
}

/// The folder the user chose for songs, told before connecting.
pub static CHOSEN_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

fn chosen_dir() -> Option<PathBuf> {
    CHOSEN_DIR.lock().ok().and_then(|d| d.clone())
}

pub fn now_ms() -> u64 {
    now_secs() as u64 * 1000
}

/// Songs are measured one at a time.
static MEASURING: Mutex<()> = Mutex::new(());
/// The songs waiting to be measured or being measured.
static QUEUED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Takes a song's place among those being measured; false when it has one already.
fn claim(song_id: &str) -> bool {
    match QUEUED.lock() {
        Ok(mut q) if !q.iter().any(|s| s == song_id) => {
            q.push(song_id.to_string());
            true
        }
        _ => false,
    }
}

/// Listens to a song's file on this thread, made one of low priority, and keeps what it found under the song's id. The
/// song's place (`claim`) is given up when it is done.
fn listen(storage: &Storage, song_id: &str, path: &Path) {
    let _one = MEASURING.lock();
    vizamba_audio::lower_priority();
    let params = vizamba_audio::track::TrackParams { enabled: false, ..Default::default() };
    match vizamba_audio::analyze_with(path, params) {
        Ok(a) if a.complete => {
            let lib = storage.library();
            if let Some(lufs) = a.lufs {
                let _ = lib.set_loudness(song_id, lufs, a.peak);
            }
            let _ = lib.set_edges(song_id, smart::VERSION, smart::edges(&a.levels).numbers());
        }
        Ok(_) => {}
        Err(e) => log::warn!("{song_id} could not be measured: {e:#}"),
    }
    if let Ok(mut q) = QUEUED.lock() {
        q.retain(|s| s != song_id);
    }
}

fn measure(storage: Storage, song_id: String, path: PathBuf) {
    if claim(&song_id) {
        std::thread::spawn(move || listen(&storage, &song_id, &path));
    }
}

/// Notes a finished download in the cache index and removes the oldest songs that are not kept when the cache is over its limit.
fn record_and_clean(storage: &Storage, song_id: &str, path: &Path, offline: &Arc<Mutex<Vec<OfflineAlbum>>>, limit: u64) {
    let cache = storage.cache();
    if !song_id.is_empty() {
        if let Ok(meta) = std::fs::metadata(path) {
            let entry = CacheEntry { key: song_key(song_id), path: path.to_string_lossy().to_string(), size: meta.len(), last_access_ms: now_secs() as u64 * 1000, kind: CacheKind::Song };
            let _ = cache.record(&entry);
        }
    }
    let keep: std::collections::HashSet<String> = offline.lock().map(|o| o.iter().flat_map(|r| r.songs.iter().map(|(id, _)| song_key(id))).collect()).unwrap_or_default();
    // Songs kept offline do not count against the room for recently played ones (as on the computer).
    let mut kept = keep.clone();
    kept.extend(cache.offline_keys().unwrap_or_default());
    let kept_bytes: u64 = cache.entries(CacheKind::Song).map(|all| all.iter().filter(|e| kept.contains(&e.key)).map(|e| e.size).sum()).unwrap_or(0);
    if let Ok(removed) = cache.evict(CacheKind::Song, limit.saturating_add(kept_bytes), &keep) {
        for e in removed {
            let _ = std::fs::remove_file(&e.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizamba_storage::model::Song;
    use vizamba_storage::SyncData;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("se-android-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn scanned(key: &str, title: &str) -> ScannedFile {
        serde_json::from_value(json!({ "key": key, "title": title, "artist": "Halden", "album": "Tides", "secs": 100, "modified": 10 })).unwrap()
    }

    fn id(key: &str) -> String {
        vizamba_storage::local_song_id(key)
    }

    #[test]
    fn kept_songs_do_not_use_up_the_room_for_recently_played_ones() {
        let dir = folder("cache-limit");
        let storage = Storage::open(&dir.join("db")).unwrap();
        let file = |name: &str, len: usize| {
            let path = dir.join(name);
            std::fs::write(&path, vec![0u8; len]).unwrap();
            path
        };
        let (kept, played) = (file("kept", 300), file("played", 100));
        let offline = Arc::new(Mutex::new(vec![OfflineAlbum { id: "al".into(), name: "Kept".into(), songs: vec![("k".into(), None)] }]));
        record_and_clean(&storage, "k", &kept, &offline, 150);
        record_and_clean(&storage, "p", &played, &offline, 150);
        assert!(kept.exists());
        assert!(played.exists(), "a song within the limit stays, however much is kept offline");
    }

    #[test]
    fn a_session_without_a_server_shows_the_scanned_files() {
        let dir = folder("no-server");
        let s = Session::local(&dir, None, false, false).unwrap();
        assert_eq!(s.local_scan(vec![scanned("content://a", "Morning"), scanned("content://b", "Evening")]).unwrap(), 2);
        let c = s.counts();
        assert_eq!((c["songs"].as_u64(), c["serverSongs"].as_u64(), c["localSongs"].as_u64(), c["hasServer"].as_bool()), (Some(2), Some(0), Some(2), Some(false)));
        assert_eq!(s.songs(0, 10).as_array().unwrap().len(), 2);
        assert_eq!(s.search("morn")["songs"][0]["title"], "Morning");
        assert_eq!(s.local_songs().as_array().unwrap().len(), 2);
        assert_eq!(s.local_key(&id("content://a")), "content://a");
        assert!(s.local_key("nope").is_null());
    }

    /// A session signed in as `user` whose library holds the songs s1 to s3 and these playlists. Nothing is asked of any server.
    fn signed_in(name: &str, user: &str, playlists: Vec<vizamba_storage::model::PlaylistContents>) -> Session {
        let s = Session::connect("http://127.0.0.1:9", user, "made-up", &folder(name), None, false, false).unwrap();
        let songs = ["s1", "s2", "s3"].map(|id| serde_json::from_value::<Song>(json!({ "id": id, "title": id })).unwrap()).into();
        assert!(s.keep_synced(&SyncData { songs, playlists, ..Default::default() }).unwrap());
        s
    }

    fn list(id: &str, owner: &str, mix: bool, songs: &[&str]) -> vizamba_storage::model::PlaylistContents {
        let playlist = serde_json::from_value(json!({ "id": id, "name": id, "owner": owner, "comment": mix.then_some("vizamba:mix:today") })).unwrap();
        vizamba_storage::model::PlaylistContents { playlist, song_ids: songs.iter().map(|s| s.to_string()).collect() }
    }

    fn ids(rows: Value) -> Vec<String> {
        rows.as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn another_persons_mix_is_not_listed_on_the_phone() {
        let s = signed_in("others-mix", "alice", vec![list("t", "alice", true, &["s1"]), list("b", "bob", true, &["s1"]), list("r", "bob", false, &["s1"])]);
        assert_eq!(ids(s.playlists()), ["r", "t"]);
        assert_eq!(ids(s.library_playlists()), ["r", "t"], "nor offered to be kept offline");
    }

    #[test]
    fn a_stored_mix_changes_what_the_playlist_shows() {
        let s = signed_in("held-mix", "alice", Vec::new());
        assert!(s.hold_playlist(&list("t", "alice", true, &["s1", "s2"])).unwrap());
        assert_eq!(ids(s.playlist_songs("t")), ["s1", "s2"]);
        assert!(s.hold_playlist(&list("t", "alice", true, &["s3"])).unwrap());
        assert_eq!(ids(s.playlist_songs("t")), ["s3"]);
        assert!(!s.hold_playlist(&list("t", "alice", true, &["s3"])).unwrap(), "the same list again is no change");
        // The mixes that are not the one kept go, and other playlists stay.
        s.hold_playlist(&list("r", "alice", false, &["s1"])).unwrap();
        assert!(s.drop_mixes(None).unwrap());
        assert_eq!(ids(s.playlists()), ["r"]);
        assert!(!s.drop_mixes(None).unwrap());
    }

    #[test]
    fn forgetting_the_server_keeps_local_music_and_favourites() {
        let dir = folder("forget");
        let old = Session::local(&dir, None, false, false).unwrap();
        let song = serde_json::from_value(json!({ "id": "s1", "title": "Server song" })).unwrap();
        old.storage().library().replace_all(&vizamba_storage::SyncData { songs: vec![song], ..Default::default() }, 1).unwrap();
        old.local_scan(vec![scanned("content://a", "Mine")]).unwrap();
        old.storage().library().set_favourite(&id("content://a"), true).unwrap();
        let s = Session::local(&dir, Some(&old), true, false).unwrap();
        assert!(s.song_info("s1")["id"].is_null());
        assert_eq!(s.song_info(&id("content://a"))["title"], "Mine");
        assert_eq!(s.favourites(), json!([id("content://a")]));
    }

    #[test]
    fn a_failed_login_leaves_the_session_that_was_open() {
        let dir = folder("bad-login");
        let old = Session::local(&dir, None, false, false).unwrap();
        old.local_scan(vec![scanned("content://a", "Mine")]).unwrap();
        let why = Session::connect("http://127.0.0.1:9", "alice", "pw", &dir, Some(&old), true, false).err().unwrap_or_default();
        assert!(why.contains("\"unreachable\""), "a finding, not the library's error text: {why}");
        assert_eq!(old.counts()["songs"].as_u64(), Some(1));
    }

    #[test]
    fn a_local_cover_is_a_file_never_a_server_address() {
        let dir = folder("cover");
        let s = Session::local(&dir, None, false, false).unwrap();
        assert_eq!(s.cover_url("local-abc", 256), format!("file://{}/localcovers/abc.jpg", dir.display()));
        assert_eq!(s.cover_url("al-1", 256), "");
    }

    #[test]
    fn the_scan_replaces_the_list_and_keeps_favourites() {
        let dir = folder("rescan");
        let s = Session::local(&dir, None, false, false).unwrap();
        let a = || scanned("content://a", "Mine");
        s.local_scan(vec![a()]).unwrap();
        s.storage().library().set_favourite(&id("content://a"), true).unwrap();
        s.local_scan(vec![]).unwrap();
        assert!(s.song_info(&id("content://a"))["id"].is_null());
        s.local_scan(vec![a()]).unwrap();
        assert_eq!(s.favourites(), json!([id("content://a")]));
    }

    #[test]
    fn a_playlist_on_this_phone_is_made_filled_and_emptied() {
        let dir = folder("playlist");
        let s = Session::local(&dir, None, false, false).unwrap();
        s.local_scan(vec![scanned("content://a", "One"), scanned("content://b", "Two")]).unwrap();
        let (a, b) = (id("content://a"), id("content://b"));
        assert!(s.playlist_new(&a, "  ").is_err());
        let list = s.playlist_new(&a, " Mine ").unwrap();
        assert!(list.starts_with("local:p:"));
        assert_eq!((s.playlists()[0]["name"].as_str(), s.playlists()[0]["songCount"].as_u64()), (Some("Mine"), Some(1)));
        assert_eq!(s.playlist_add(&list, &b), Ok(true));
        assert_eq!(s.playlist_add(&list, &b), Ok(false));
        assert_eq!(s.playlists()[0]["songCount"].as_u64(), Some(2));
        s.playlist_remove(&list, &a).unwrap();
        let songs = s.playlist_songs(&list);
        assert_eq!((songs.as_array().unwrap().len(), songs[0]["title"].as_str()), (1, Some("Two")));
        s.playlist_delete(&list).unwrap();
        assert!(s.playlists().as_array().unwrap().is_empty());
        assert!(s.playlist_add(&list, &b).is_err());
    }

    #[test]
    fn a_server_playlist_is_never_edited_here() {
        let dir = folder("server-playlist");
        let s = Session::local(&dir, None, false, false).unwrap();
        let data = serde_json::from_value(json!({ "id": "pl1", "name": "Theirs" })).unwrap();
        s.storage().library().replace_all(&SyncData { playlists: vec![vizamba_storage::model::PlaylistContents { playlist: data, song_ids: vec!["s1".into()] }], ..Default::default() }, 1).unwrap();
        assert!(s.playlist_add("pl1", &id("content://a")).is_err());
        assert!(s.playlist_remove("pl1", "s1").is_err());
        assert!(s.playlist_delete("pl1").is_err());
        assert_eq!(s.storage().library().snapshot().unwrap().playlists[0].song_ids, ["s1"]);
    }

    #[test]
    fn a_device_playlist_survives_forgetting_the_server() {
        let dir = folder("playlist-forget");
        let old = Session::local(&dir, None, false, false).unwrap();
        old.local_scan(vec![scanned("content://a", "Mine")]).unwrap();
        let list = old.playlist_new(&id("content://a"), "Mine").unwrap();
        // A server's song in it is skipped without its server, and stays in the list.
        old.playlist_add(&list, "s1").unwrap();
        let s = Session::local(&dir, Some(&old), true, false).unwrap();
        assert_eq!((s.playlists()[0]["id"].as_str(), s.playlists()[0]["songCount"].as_u64()), (Some(list.as_str()), Some(1)));
        assert_eq!(s.storage().library().local_playlists().unwrap()[0].song_ids.len(), 2);
    }

    #[test]
    fn a_local_file_is_measured_from_the_path_given() {
        let dir = folder("measure");
        let s = Session::local(&dir, None, false, false).unwrap();
        // Three seconds of a tone, as a 16-bit stereo WAV.
        let rate = 44_100u32;
        let mut data = Vec::new();
        for i in 0..rate * 3 {
            let sample = ((i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 10_000.0) as i16;
            data.extend_from_slice(&sample.to_le_bytes());
            data.extend_from_slice(&sample.to_le_bytes());
        }
        let mut wav = b"RIFF".to_vec();
        wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        for (value, wide) in [(16, true), (1, false), (2, false), (rate, true), (rate * 4, true), (4, false), (16, false)] {
            wav.extend_from_slice(&value.to_le_bytes()[..if wide { 4 } else { 2 }]);
        }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data);
        // No ending in the name: the phone hands over an open file.
        let path = dir.join("17");
        std::fs::write(&path, wav).unwrap();
        let song = id("content://a");
        assert!(s.measured(&song).0.is_none());
        s.measure_local(&song, &path);
        let (loudness, edges) = s.measured(&song);
        assert!(loudness.is_some() && edges.is_some());
        // A server's song is not measured from a file handed in.
        s.measure_local("s1", &path);
        assert!(s.measured("s1").0.is_none());
    }

    /// A server that is well and has nothing, as one that is scanning its folders anew may say.
    fn empty_server() -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (mut request, mut chunk) = (Vec::new(), [0u8; 4096]);
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let Ok(n @ 1..) = stream.read(&mut chunk) else { break };
                    request.extend_from_slice(&chunk[..n]);
                }
                let body = r#"{"subsonic-response":{"status":"ok","version":"1.16.1"}}"#;
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        url
    }

    #[test]
    fn a_server_that_sends_no_songs_does_not_empty_the_library() {
        let dir = folder("sync-empty");
        let s = Session::connect(&empty_server(), "alice", "pw", &dir, None, false, true).unwrap();
        // The phone's own music is no reason to refuse: nothing of the server's would be lost.
        s.local_scan(vec![scanned("content://a", "Morning")]).unwrap();
        assert_eq!(s.sync(), Ok(()), "a new server may be empty");
        let song: Song = serde_json::from_value(json!({"id": "one", "title": "One"})).unwrap();
        assert!(s.keep_synced(&SyncData { songs: vec![song], ..Default::default() }).unwrap());
        assert_eq!(s.sync(), Err("The server sent no songs, so the library was kept as it was.".to_string()));
        assert!(s.lib().song("one").is_some(), "the songs are still there");
    }

    #[test]
    fn a_sync_that_ends_after_a_disconnect_brings_nothing_back() {
        let dir = folder("late-sync");
        let data = || SyncData { songs: vec![serde_json::from_value(json!({ "id": "s1", "title": "Server song" })).unwrap()], ..Default::default() };
        let a = Session::connect("http://127.0.0.1:9", "alice", "pw", &dir, None, false, false).unwrap();
        // The same server again: what the earlier session was still reading counts.
        let b = Session::connect("http://127.0.0.1:9", "alice", "pw", &dir, Some(&a), false, false).unwrap();
        assert_eq!(a.keep_synced(&data()), Ok(true));
        // The server's copy is forgotten: whatever was still being read for it is thrown away.
        let c = Session::local(&dir, Some(&b), true, false).unwrap();
        assert_eq!((a.keep_synced(&data()), b.keep_synced(&data())), (Ok(false), Ok(false)));
        c.set_include(true).unwrap();
        assert_eq!(c.counts()["serverSongs"], 0);
        // Another server in its place does the same to the one before.
        let d = Session::connect("http://127.0.0.1:9", "alice", "pw", &dir, Some(&c), false, false).unwrap();
        let e = Session::connect("http://127.0.0.1:8", "alice", "pw", &dir, Some(&d), false, false).unwrap();
        assert_eq!((d.keep_synced(&data()), e.keep_synced(&data())), (Ok(false), Ok(true)));
    }

    #[test]
    fn rules_release_nothing_while_there_is_no_library_of_a_server() {
        let dir = folder("rules-no-server");
        let old = Session::local(&dir, None, false, false).unwrap();
        let record = OfflineAlbum { id: format!("{}favourites", vizamba_storage::auto_offline::AUTO), name: "Favourites".into(), songs: vec![("s1".into(), Some("flac".into()))] };
        old.storage.cache().put_offline_album(&record).unwrap();
        let without = Session::local(&dir, Some(&old), true, false).unwrap();
        without.local_scan(vec![scanned("content://a", "Mine")]).unwrap();
        without.upkeep("rules", &json!({ "favourites": true }));
        assert_eq!(without.kept_records().len(), 1, "without a server");
        let unread = Session::connect("http://127.0.0.1:9", "alice", "pw", &dir, Some(&without), false, false).unwrap();
        unread.upkeep("rules", &json!({ "favourites": true }));
        assert_eq!(unread.kept_records().len(), 1, "before the server's library has been read");
    }

    /// A server that answers nothing but notes every request it was sent.
    fn deaf_server() -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let log = log.clone();
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(100)));
                    let (mut request, mut chunk) = (Vec::new(), [0u8; 4096]);
                    while let Ok(n @ 1..) = stream.read(&mut chunk) {
                        request.extend_from_slice(&chunk[..n]);
                    }
                    let request = String::from_utf8_lossy(&request).into_owned();
                    // The call that opens the way to the server is not one the tests count.
                    if !request.starts_with("GET /rest/ping") {
                        log.lock().unwrap().push(request);
                    }
                    let _ = stream.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                });
            }
        });
        (url, seen)
    }

    #[test]
    fn a_local_favourite_is_kept_here_without_asking_anyone() {
        let dir = folder("localfav");
        let s = Session::local(&dir, None, false, true).unwrap();
        s.local_scan(vec![scanned("content://a", "Morning")]).unwrap();
        s.star(&id("content://a"), true).unwrap();
        assert_eq!(s.favourites(), json!([id("content://a")]));
        s.star(&id("content://a"), false).unwrap();
        assert_eq!(s.favourites(), json!([]));
        assert!(s.star("s1", true).is_err(), "a song of a server needs the server");
    }

    #[test]
    fn favourites_work_while_the_server_cannot_be_reached() {
        let dir = folder("localfav-down");
        let s = Session::connect("http://127.0.0.1:9", "alice", "pw", &dir, None, false, true).unwrap();
        s.local_scan(vec![scanned("content://a", "Morning")]).unwrap();
        s.star(&id("content://a"), true).unwrap();
        assert_eq!(s.favourites(), json!([id("content://a")]));
    }

    #[test]
    fn local_songs_are_never_kept_or_downloaded() {
        let dir = folder("localkeep");
        let s = Session::connect("http://127.0.0.1:9", "alice", "pw", &dir, None, false, true).unwrap();
        let server: Song = serde_json::from_value(json!({ "id": "s1", "title": "Harbour" })).unwrap();
        s.storage.library().replace_all(&SyncData { songs: vec![server], favourites: ["s1".to_string()].into(), ..Default::default() }, 1).unwrap();
        s.local_scan(vec![scanned("content://a", "Morning")]).unwrap();
        s.star(&id("content://a"), true).unwrap();
        assert!(s.keep("song", &id("content://a")).is_err());
        assert!(s.song_path(&id("content://a")).is_err());
        s.upkeep("rules", &json!({ "favourites": true }));
        let kept: Vec<String> = s.offline.lock().unwrap().iter().flat_map(|r| r.songs.iter().map(|(i, _)| i.clone())).collect();
        assert_eq!(kept, ["s1"]);
    }

    #[test]
    fn local_music_is_left_out_of_lyrics_gathering_and_filling() {
        let dir = folder("localfill");
        let s = Session::local(&dir, None, false, true).unwrap();
        s.local_scan(vec![scanned("content://a", "Morning")]).unwrap();
        assert_eq!(s.lyrics_status()["total"], 0);
        let next = s.fill_next(&json!({ "web": false, "policy": 0, "lyrics": true, "byHand": true }));
        assert_eq!((&next["artists"], &next["songs"]), (&json!(0), &json!(0)));
        assert_eq!(s.fill_lacking(), 0);
    }

    #[test]
    fn recently_added_without_a_server_goes_by_file_date() {
        let dir = folder("localrecent");
        let s = Session::local(&dir, None, false, true).unwrap();
        let mut old = scanned("content://a", "Morning");
        old.album = Some("Early".into());
        let mut new = scanned("content://b", "Evening");
        new.album = Some("Late".into());
        new.modified = 99;
        s.local_scan(vec![old, new]).unwrap();
        let albums = s.album_list("newest", 10);
        let names: Vec<&str> = albums.as_array().unwrap().iter().filter_map(|a| a["name"].as_str()).collect();
        assert_eq!(names, ["Late", "Early"]);
        assert_eq!(s.album_list("frequent", 10), json!([]));
    }

    #[test]
    fn no_local_id_ever_reaches_the_server() {
        let dir = folder("localleak");
        let (url, seen) = deaf_server();
        let s = Session::connect(&url, "alice", "pw", &dir, None, false, true).unwrap();
        s.local_scan(vec![scanned("content://a", "Morning")]).unwrap();
        let (song, artist) = (id("content://a"), s.artists(0, 1)[0]["id"].as_str().unwrap().to_string());
        let _ = s.star(&song, true);
        let _ = s.song_path(&song);
        let _ = s.keep("song", &song);
        let _ = s.lyrics(&song, false, false);
        let _ = s.artist_picture(&artist, true);
        let _ = s.artist_lookup(&artist, 1, "en");
        let _ = s.learn_song(&song);
        s.upkeep("rules", &json!({ "favourites": true }));
        s.gather_lyrics();
        let _ = s.lyrics("s-known-to-nobody", false, false);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let seen = seen.lock().unwrap();
        assert!(seen.iter().any(|r| r.contains("s-known-to-nobody")), "the deaf server hears requests");
        let leaked: Vec<&String> = seen.iter().filter(|r| r.contains("local%3A") || r.contains("local:") || r.contains("local-")).collect();
        assert!(leaked.is_empty(), "{leaked:?}");
    }
    /// The hold is one for the process: the tests that set it take turns, and each starts and ends allowed.
    struct Holding(#[allow(dead_code)] std::sync::MutexGuard<'static, ()>);

    impl Holding {
        fn take() -> Holding {
            static TURN: Mutex<()> = Mutex::new(());
            let turn = TURN.lock().unwrap_or_else(|p| p.into_inner());
            crate::cache("hold", 0);
            Holding(turn)
        }
    }

    impl Drop for Holding {
        fn drop(&mut self) {
            crate::cache("hold", 0);
        }
    }

    /// A server that takes a moment over each song and then sends it.
    fn song_server() -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let log = log.clone();
                std::thread::spawn(move || {
                    let (mut request, mut chunk) = (Vec::new(), [0u8; 4096]);
                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                        let Ok(n @ 1..) = stream.read(&mut chunk) else { return };
                        request.extend_from_slice(&chunk[..n]);
                    }
                    let request = String::from_utf8_lossy(&request).into_owned();
                    // The call that opens the way to the server is not one for a song.
                    if request.starts_with("GET /rest/ping") {
                        let _ = stream.write_all(b"HTTP/1.1 500 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                        return;
                    }
                    log.lock().unwrap().push(request);
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: 4\r\nConnection: close\r\n\r\nsong");
                });
            }
        });
        (url, seen)
    }

    /// A session on a library in which `songs` are kept and not on the phone yet, as a run before left it.
    fn with_kept(name: &str, url: &str, songs: &[&str]) -> Session {
        let dir = folder(name);
        {
            let storage = Storage::open(&dir.join("vizamba.redb")).unwrap();
            let songs = songs.iter().map(|id| (id.to_string(), Some("mp3".to_string()))).collect();
            storage.cache().put_offline_album(&OfflineAlbum { id: "playlist:kept".into(), name: "Kept".into(), songs }).unwrap();
        }
        Session::connect(url, "alice", "pw", &dir, None, false, false).unwrap()
    }

    fn within(seconds: u64, done: impl Fn() -> bool) -> bool {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
        while !done() {
            if std::time::Instant::now() > until {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        true
    }

    /// A library sync from the app logs in anew: what was on its way must still arrive, and only once.
    #[test]
    fn a_download_goes_on_when_the_same_server_is_logged_in_again() {
        let _turn = Holding::take();
        let (url, seen) = song_server();
        let first = with_kept("relogin", &url, &["one"]);
        first.resume_offline();
        assert!(within(5, || seen.lock().unwrap().len() == 1));
        let dir = first.data_dir.clone();
        let second = Session::connect(&url, "alice", "pw", &dir, Some(&first), false, false).unwrap();
        first.retire();
        drop(first);
        second.resume_offline();
        let file = download::kept_path(&second.dir(), "one", Some("mp3"));
        assert!(within(5, || file.exists() && second.downloading_now() == 0), "the song arrived");
        assert_eq!(seen.lock().unwrap().len(), 1, "and was asked for once");
    }

    /// The network changes while a smaller copy is arriving: the original is asked for under its own name, not left an
    /// empty file that nobody writes.
    #[test]
    fn a_change_of_quality_during_a_download_fetches_the_new_file() {
        struct Original;
        impl Drop for Original {
            fn drop(&mut self) {
                download::set_quality(0, 0, false);
            }
        }
        let _turn = Holding::take();
        let _quality = Original;
        let (url, seen) = song_server();
        let s = Session::connect(&url, "alice", "pw", &folder("netchange"), None, false, false).unwrap();
        let song = serde_json::from_value(json!({ "id": "netchange", "title": "One", "suffix": "flac" })).unwrap();
        s.storage.library().replace_all(&SyncData { songs: vec![song], ..Default::default() }, 1).unwrap();
        s.reread().unwrap();
        download::set_quality(128, 0, false);
        let small = s.song_path("netchange").unwrap();
        assert!(within(5, || seen.lock().unwrap().len() == 1));
        download::set_quality(0, 0, false);
        let original = s.song_path("netchange").unwrap();
        assert_ne!(small, original);
        assert!(within(5, || std::fs::read(&original).is_ok_and(|b| b == b"song")), "the original arrived");
        assert!(within(5, || s.downloading_now() == 0));
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    /// A server with one playlist of this name already there.
    fn playlist_server(name: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (mut request, mut chunk) = (Vec::new(), [0u8; 4096]);
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let Ok(n @ 1..) = stream.read(&mut chunk) else { break };
                    request.extend_from_slice(&chunk[..n]);
                }
                let request = String::from_utf8_lossy(&request).into_owned();
                let list = json!({ "id": "kept", "name": name, "owner": "Alice" });
                let mut answer = if request.contains("getPlaylists") {
                    json!({ "playlists": { "playlist": [list] } })
                } else {
                    json!({ "playlist": list })
                };
                log.lock().unwrap().push(request);
                answer["status"] = json!("ok");
                let body = json!({ "subsonic-response": answer }).to_string();
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (url, seen)
    }

    #[test]
    fn a_mix_kept_once_today_is_not_copied_again() {
        let (url, seen) = playlist_server("Today 2026-12-23");
        let s = Session::connect(&url, "alice", "pw", &folder("keep-twice"), None, false, false).unwrap();
        let mix = serde_json::from_value(json!({ "id": "mix", "name": "Today", "comment": "vizamba:mix:today" })).unwrap();
        let playlists = vec![PlaylistContents { playlist: mix, song_ids: vec!["one".into()] }];
        s.storage.library().replace_all(&SyncData { playlists, ..Default::default() }, 1).unwrap();
        s.reread().unwrap();
        let told = s.mixes_call("mixesKeep", &json!({ "id": "mix", "name": "Today 2026-12-23" })).unwrap();
        assert_eq!(told, json!({ "playlist": "kept", "already": true }));
        assert!(!seen.lock().unwrap().iter().any(|r| r.contains("createPlaylist")));
        assert!(s.lib().playlists.iter().any(|p| p.playlist.id == "kept"), "and it is in the list");
    }

    #[test]
    fn a_cached_copy_that_is_too_small_is_fetched_again_when_it_is_played() {
        let _turn = Holding::take();
        let (url, seen) = song_server();
        let s = Session::connect(&url, "alice", "pw", &folder("shortcopy"), None, false, false).unwrap();
        let song = serde_json::from_value(json!({ "id": "one", "title": "One", "suffix": "flac", "size": 100 })).unwrap();
        s.storage.library().replace_all(&SyncData { songs: vec![song], ..Default::default() }, 1).unwrap();
        s.reread().unwrap();
        let cached = download::cache_path(&s.dir(), "one", Some("flac"));
        std::fs::create_dir_all(s.dir()).unwrap();
        std::fs::write(&cached, b"fLaC1234").unwrap();
        s.song_path("one").unwrap();
        assert!(within(5, || std::fs::read(&cached).is_ok_and(|b| b == b"song")), "the server's copy took its place");
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_kept_song_the_player_could_not_finish_is_thrown_away_and_fetched_again() {
        let _turn = Holding::take();
        let (url, seen) = song_server();
        let s = with_kept("brokenkept", &url, &["one"]);
        let file = download::kept_path(&s.dir(), "one", Some("mp3"));
        std::fs::create_dir_all(s.dir()).unwrap();
        std::fs::write(&file, b"half").unwrap();
        assert!(s.discard_broken(&file));
        assert!(within(5, || std::fs::read(&file).is_ok_and(|b| b == b"song")), "fetched again without being asked for");
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    /// A copy as large as the server's file is that file: fetched again it would be just as broken.
    #[test]
    fn a_broken_song_that_is_whole_is_not_fetched_again() {
        let _turn = Holding::take();
        let (url, seen) = song_server();
        let s = Session::connect(&url, "alice", "pw", &folder("wholecopy"), None, false, false).unwrap();
        let song = serde_json::from_value(json!({ "id": "one", "title": "One", "suffix": "flac", "size": 8 })).unwrap();
        s.storage.library().replace_all(&SyncData { songs: vec![song], ..Default::default() }, 1).unwrap();
        s.reread().unwrap();
        let cached = download::cache_path(&s.dir(), "one", Some("flac"));
        std::fs::create_dir_all(s.dir()).unwrap();
        std::fs::write(&cached, b"fLaC1234").unwrap();
        assert!(!s.discard_broken(&cached), "nothing to fetch");
        assert!(cached.exists());
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn a_hold_stops_the_songs_still_waiting_their_turn() {
        let _turn = Holding::take();
        let (url, seen) = song_server();
        let s = with_kept("held-queue", &url, &["one", "two", "three"]);
        s.set_at_once(1);
        s.resume_offline();
        assert!(within(5, || seen.lock().unwrap().len() == 1));
        crate::cache("hold", 1);
        // The one on its way arrives; the others are let go, not counted as failed.
        assert!(within(5, || s.downloading_now() == 0));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(seen.lock().unwrap().len(), 1, "a waiting song was fetched while held");
        assert_eq!((s.offline_ids().as_array().unwrap().len(), s.failed()), (1, 0));
        // Allowed again, the rest comes.
        crate::cache("hold", 0);
        s.resume_offline();
        assert!(within(10, || s.offline_ids().as_array().unwrap().len() == 3));
    }

    #[test]
    fn a_song_that_fails_as_the_hold_comes_is_not_tried_again() {
        let _turn = Holding::take();
        let (url, seen) = deaf_server();
        let s = with_kept("held-failing", &url, &["one"]);
        s.resume_offline();
        assert!(within(5, || seen.lock().unwrap().len() == 1));
        crate::cache("hold", 1);
        assert!(within(2, || s.downloading_now() == 0), "still counted as downloading");
        assert_eq!(s.failed(), 0);
    }

    #[test]
    fn a_hold_ends_the_wait_for_another_try() {
        let _turn = Holding::take();
        let (url, seen) = deaf_server();
        let s = with_kept("held-retry", &url, &["one"]);
        s.resume_offline();
        // The first try has failed and the next one is a few seconds off: the connection reports itself late.
        assert!(within(5, || seen.lock().unwrap().len() == 1));
        std::thread::sleep(std::time::Duration::from_millis(500));
        crate::cache("hold", 1);
        assert!(within(2, || s.downloading_now() == 0), "still counted as downloading");
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert_eq!(seen.lock().unwrap().len(), 1, "a held song was tried again");
    }

    #[test]
    fn downloads_at_once_told_before_the_session_is_followed() {
        let _turn = Holding::take();
        let (url, seen) = song_server();
        // The app says what was chosen as it starts, before it has connected.
        crate::cache("atOnce", 1);
        let s = with_kept("one-at-once", &url, &["one", "two", "three"]);
        // The default again for the other tests (this session is not the app's, so it keeps its one).
        crate::cache("atOnce", 2);
        s.resume_offline();
        assert!(within(5, || !seen.lock().unwrap().is_empty()));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(seen.lock().unwrap().len(), 1, "more than the one chosen at a time");
    }

    #[test]
    fn the_cache_limit_told_before_the_session_is_followed() {
        let _turn = Holding::take();
        let (url, _) = song_server();
        let dir = folder("limit");
        let old = dir.join("old.mp3");
        std::fs::write(&old, b"song").unwrap();
        {
            // A song played before: the index says it takes 3 GB.
            let storage = Storage::open(&dir.join("vizamba.redb")).unwrap();
            let entry = CacheEntry { key: song_key("old"), path: old.to_string_lossy().to_string(), size: 3 << 30, last_access_ms: 1, kind: CacheKind::Song };
            storage.cache().record(&entry).unwrap();
        }
        // The app says what was chosen as it starts (5 GB), before there is a session.
        crate::cache("limit", 5 << 30);
        let s = Session::connect(&url, "alice", "pw", &dir, None, false, false).unwrap();
        // The default again for the other tests (this session is not the app's, so it keeps its 5 GB).
        crate::cache("limit", 2 << 30);
        let new = s.dir().join("new.mp3");
        s.ensure_downloaded("new", &new).unwrap();
        assert!(within(5, || new.exists() && s.downloading_now() == 0));
        assert!(old.exists(), "a recently played song was removed although there was room");
    }

    #[test]
    fn a_hold_leaves_a_song_the_player_waits_for() {
        let _turn = Holding::take();
        let (url, seen) = deaf_server();
        let s = with_kept("held-playing", &url, &["one"]);
        s.resume_offline();
        assert!(within(5, || seen.lock().unwrap().len() == 1));
        std::thread::sleep(std::time::Duration::from_millis(500));
        // The player comes to the song while it waits for another try (the next one is opened when this one ends).
        s.ensure_downloaded("one", &download::kept_path(&s.dir(), "one", Some("mp3"))).unwrap();
        crate::cache("hold", 1);
        assert!(within(8, || seen.lock().unwrap().len() == 2), "the song the player waits for was given up");
    }

    #[test]
    fn a_hold_told_before_the_session_keeps_kept_songs_waiting() {
        let _turn = Holding::take();
        let dir = folder("held-start");
        let (url, seen) = deaf_server();
        // As the run before left it: a kept song that is not on the phone yet.
        {
            let storage = Storage::open(&dir.join("vizamba.redb")).unwrap();
            let record = OfflineAlbum { id: "song:kept-one".into(), name: "Kept".into(), songs: vec![("kept-one".into(), Some("mp3".into()))] };
            storage.cache().put_offline_album(&record).unwrap();
        }
        let asked = || seen.lock().unwrap().iter().any(|r| r.contains("kept-one"));
        let wait = || std::thread::sleep(std::time::Duration::from_millis(800));
        // The app says so before it has connected (mobile data with "Wi-Fi only", or "Pause all").
        crate::cache("hold", 1);
        let s = Session::connect(&url, "alice", "pw", &dir, None, false, false).unwrap();
        s.resume_offline();
        wait();
        assert!(!asked(), "a held phone asked for a kept song");
        // Nothing is on its way, so the app shows that it waits.
        assert_eq!(s.offline_list()[0]["busy"], 0);
        // Allowed again, it is fetched.
        crate::cache("hold", 0);
        s.resume_offline();
        wait();
        assert!(asked(), "the kept song was never asked for");
    }

    /// Needs the demo server on 4590 and the Activity service on 4540 (see the Android notes); run with `--ignored`.
    #[test]
    #[ignore]
    fn the_activity_bridge_talks_to_a_real_service() {
        let dir = std::env::temp_dir().join("vizamba-android-test");
        let _ = std::fs::remove_dir_all(&dir);
        let session = Session::connect("http://127.0.0.1:4590", "alice", "pw", &dir, None, true, false).expect("music server");
        session.sync().expect("sync");
        session.activity_connect("http://127.0.0.1:4540").expect("activity login");
        // A suggestion goes to a person the service knows, so there is a second one.
        let friend = Session::connect("http://127.0.0.1:4590", "bob", "pw", &dir.join("bob"), None, true, false).expect("music server");
        friend.activity_connect("http://127.0.0.1:4540").expect("second activity login");
        let ok = |call: &str, args: Value| session.activity_call(call, &args).unwrap_or_else(|e| panic!("{call}: {e}"));
        ok("putPresence", json!({ "songId": "x", "title": "T", "artist": "A", "album": "B", "positionMs": 1000, "durationMs": 5000, "playing": true }));
        let say = ok("suggest", json!({ "body": "hello from the phone", "user": "bob", "songId": "x" }));
        assert_eq!(say["from"], "alice");
        let chat = ok("chat", json!({ "after": 0 }));
        assert!(chat.as_array().unwrap().iter().any(|m| m["body"] == "hello from the phone"));
        assert!(ok("follows", json!({}))["following"].is_array());
        assert!(ok("party", json!({}))["invites"].is_array());
        assert!(ok("blocks", json!({})).is_array());
        // Nobody shared a profile yet: the service says no, and the app shows "nothing shared".
        assert!(session.activity_call("profile", &json!({ "user": "alice" })).is_err());
        assert!(session.activity_call("nonsense", &json!({})).is_err());
    }
}
