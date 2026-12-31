//! Client for Vizamba Activity, the optional service next to the music server that carries live presence
//! (and later follows, reactions, chat). Without it, online activity falls back to the server's own
//! `getNowPlaying`. The service sees a login token and salt (never the password); it keeps nothing of them.

use crate::subsonic::ServiceAuth;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use url::Url;

const MAX_ANSWER: u64 = 256 * 1024;
/// Which party protocol the app speaks. A deployed Activity service reads this header by this name, so it keeps the name
/// from before the rename.
const PARTY_HEADER: &str = "X-SoundEra-Party";
/// The biggest picture read from the service (it keeps them small).
const MAX_PICTURE: u64 = 2 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the activity service address is not valid")]
    BadAddress,
    #[error("the activity service did not accept the login")]
    Refused,
    #[error("sign in again")]
    SessionExpired,
    #[error("the activity service could not be reached ({0})")]
    Network(String),
    #[error("the activity service sent something unexpected")]
    BadResponse,
    /// The id belongs to this device alone: nothing was sent.
    #[error("that is only on this device, so the activity service is not told about it")]
    LocalId,
}

pub type Result<T> = std::result::Result<T, Error>;

/// The last line before the network: an id of this device's own is never sent.
fn shared<'a>(ids: impl IntoIterator<Item = &'a str>) -> Result<()> {
    if ids.into_iter().any(vizamba_storage::is_local) {
        return Err(Error::LocalId);
    }
    Ok(())
}

/// What this computer plays now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Presence {
    pub song_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub state: State,
    pub device: String,
    /// Which of the user's devices this is (so a paused one does not hide a playing one).
    pub device_id: String,
}

/// One song of the user's listening, as the activity service takes it for mixes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Heard {
    pub song: String,
    pub artist: String,
    pub plays: u32,
    pub starred: bool,
}

/// The day's list as the service keeps it, so all of a user's devices agree.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct TodayState {
    /// The day's songs; none until a device has picked them.
    pub songs: Option<Vec<String>>,
    /// What the others' listening suggests.
    pub candidates: Vec<String>,
    /// The songs of the last lists.
    pub recent: Vec<String>,
    /// The recorded playlist, and the date it was last filled.
    pub playlist: Option<String>,
    pub written: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Mixes {
    pub share: bool,
    pub listened: Option<String>,
    pub today: TodayState,
}

/// A long history over a phone line takes longer than the other calls.
const LISTENING_TIMEOUT: Duration = Duration::from_secs(60);

// ---- The user's own devices, and handing the music from one to another. ----

/// The most songs one device hands another.
pub const MAX_HANDOFF_SONGS: usize = 200;
/// Songs before the current one that go along, so Previous still works on the other device.
const HANDOFF_BEHIND: usize = 20;
/// How long a request for a device's inbox waits at the service.
pub const INBOX_WAIT_SECS: u64 = 25;
/// How long one try at confirming a command takes at most: there are two tries, and the sender waits 6 s.
const CONFIRM_TIMEOUT: Duration = Duration::from_millis(2500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceKind {
    Computer,
    Phone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NowOn {
    pub title: String,
    #[serde(default)]
    pub artist: String,
    pub playing: bool,
    /// Can it be handed to another device (a song of the server, not a file of that device)?
    #[serde(default = "movable_unless_said")]
    pub movable: bool,
}

fn movable_unless_said() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// What the user called it; empty: named by its kind.
    #[serde(default)]
    pub name: String,
    pub kind: DeviceKind,
    #[serde(default)]
    pub now: Option<NowOn>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub kind: DeviceKind,
    #[serde(default)]
    pub now: Option<NowOn>,
}

/// A song as one device hands it to another: enough to show and fetch it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSong {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    /// Seconds.
    #[serde(default)]
    pub duration: u32,
    #[serde(default, rename = "cover_art")]
    pub cover_art: Option<String>,
    #[serde(default)]
    pub suffix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum DeviceCommand {
    /// "Play this"; `from` is the sending device's id.
    Play { from: String, songs: Vec<DeviceSong>, index: usize, position_ms: u64, playing: bool },
    /// "Send me what you play."
    Pull { from: String },
}

/// Which part of a queue of `len` songs, playing the one at `index`, is handed over: at most `MAX_HANDOFF_SONGS`, mostly
/// what is still to come.
pub fn handoff_window(len: usize, index: usize) -> std::ops::Range<usize> {
    let start = index.saturating_sub(HANDOFF_BEHIND).min(len);
    let end = len.min(start + MAX_HANDOFF_SONGS);
    end.saturating_sub(MAX_HANDOFF_SONGS).min(start)..end
}

/// A new id for this install, as the service accepts it.
pub fn new_device_id() -> String {
    let mut bytes = [0u8; 12];
    aes_gcm::aead::rand_core::RngCore::fill_bytes(&mut aes_gcm::aead::OsRng, &mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Playing,
    Paused,
}

/// Someone else's presence, as the service sends it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Entry {
    pub user: String,
    pub song_id: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub position_ms: u64,
    #[serde(default)]
    pub duration_ms: u64,
    pub state: State,
    #[serde(default)]
    pub device: String,
    pub updated_at_ms: u64,
}

/// The four reactions the service knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reaction {
    Like,
    Fire,
    Sad,
    Laugh,
}

impl Reaction {
    pub const ALL: [Reaction; 4] = [Reaction::Like, Reaction::Fire, Reaction::Sad, Reaction::Laugh];
}

/// A reaction someone sent to what you were playing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReactionReceived {
    pub from: String,
    pub song_id: String,
    /// A named kind (`fire`) or `emoji:<emoji>`.
    pub kind: String,
    pub created_at_ms: u64,
}

/// The message a chat message replies to; `from` and `body` are `None` when it was deleted.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ReplyRef {
    pub id: i64,
    pub from: Option<String>,
    pub body: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ChatMessage {
    pub id: i64,
    pub from: String,
    pub body: String,
    pub created_at_ms: u64,
    #[serde(default)]
    pub reply: Option<ReplyRef>,
    /// A whisper: only the writer and this person see it.
    #[serde(default)]
    pub to: Option<String>,
    /// A song suggested in this whisper.
    #[serde(default)]
    pub song_id: Option<String>,
    /// The emoji on this message.
    #[serde(default)]
    pub reactions: Vec<MessageReaction>,
}

/// One emoji on a chat message: how many put it there and whether you did.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MessageReaction {
    pub emoji: String,
    pub count: u32,
    pub mine: bool,
}

/// One name with a count, for the "most played" lists of a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ranked {
    pub name: String,
    pub plays: u32,
}

/// What a person shows on their profile (sent while they share their activity).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileSummary {
    pub plays: u32,
    pub liked: u32,
    pub playlists: u32,
    #[serde(default)]
    pub top_artists: Vec<Ranked>,
    #[serde(default)]
    pub top_genres: Vec<Ranked>,
}

/// Someone else's profile as the service sends it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Profile {
    pub user: String,
    pub summary: ProfileSummary,
    pub updated_at_ms: u64,
    #[serde(default)]
    pub followers: usize,
    #[serde(default)]
    pub following: usize,
    /// Who they are; `None` from a service older than 0.5.0, which only counts them.
    #[serde(default)]
    pub follower_names: Option<Vec<String>>,
    #[serde(default)]
    pub following_names: Option<Vec<String>>,
    #[serde(default)]
    pub you_follow: bool,
    #[serde(default)]
    pub playing_now: bool,
}

/// How long the service keeps an invitation that is not answered.
pub const INVITE_TTL_MS: u64 = 2 * 60_000;

/// A party: a few people and one leader, the DJ, who decides what plays for everyone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Party {
    pub id: u64,
    pub leader: String,
    /// In the order they joined.
    pub members: Vec<String>,
    /// Goes up with every change of the party (service 0.6.0 and up; 0 before).
    #[serde(default)]
    pub revision: u64,
    /// Members whose Vizamba is too old to follow the party's shared state.
    #[serde(default)]
    pub old: Vec<String>,
}

/// The answer to a wait for a party change (service 0.6.0 and up).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PartySync {
    pub revision: u64,
    #[serde(default)]
    pub party: Option<Party>,
    #[serde(default)]
    pub sync: Option<crate::partysync::SyncState>,
}

/// The longest a party wait is asked to last.
pub const PARTY_WAIT_SECS: u64 = 25;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PartyInvite {
    pub party_id: u64,
    pub from: String,
    pub leader: String,
    #[serde(default)]
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct PartyState {
    #[serde(default)]
    pub party: Option<Party>,
    #[serde(default)]
    pub invites: Vec<PartyInvite>,
}

/// Most people a party holds.
pub const PARTY_MAX: usize = 5;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Follows {
    #[serde(default)]
    pub following: Vec<String>,
    #[serde(default)]
    pub followers: Vec<String>,
}

/// One send of the sharing switch: which way, and at which sign-in it was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareTicket {
    pub on: bool,
    sign_in: u64,
}

/// What the service is still to be told about the "Online activity" switch. Off wins: a switch that is off is told at every
/// sign-in and until it arrives. An on is told only when the user switches it on, and only once, so that a device never
/// switches sharing back on by itself after another one switched it off.
#[derive(Debug, Default)]
pub struct ShareTelling {
    owed: Option<bool>,
    on_the_way: bool,
    not_before_ms: u64,
    sign_in: u64,
}

impl ShareTelling {
    /// How long an off that did not arrive waits for its next try.
    pub const RETRY_MS: u64 = 15_000;

    pub fn signed_in(&mut self, on: bool) {
        *self = ShareTelling { owed: (!on).then_some(false), sign_in: self.sign_in + 1, ..Default::default() };
    }

    pub fn switched(&mut self, on: bool) {
        self.owed = Some(on);
        self.not_before_ms = 0;
    }

    /// What to send now, if anything. One at a time, so the service gets them in the order they were switched.
    pub fn next(&mut self, now_ms: u64) -> Option<ShareTicket> {
        if self.on_the_way || now_ms < self.not_before_ms {
            return None;
        }
        let on = self.owed?;
        self.on_the_way = true;
        Some(ShareTicket { on, sign_in: self.sign_in })
    }

    /// The service's answer. `false` when it belongs to an earlier sign-in and settles nothing.
    pub fn answered(&mut self, ticket: ShareTicket, arrived: bool, now_ms: u64) -> bool {
        if ticket.sign_in != self.sign_in {
            return false;
        }
        self.on_the_way = false;
        if self.owed == Some(ticket.on) {
            if arrived || ticket.on {
                self.owed = None;
            } else {
                self.not_before_ms = now_ms.saturating_add(Self::RETRY_MS);
            }
        }
        true
    }
}

#[derive(Deserialize)]
struct LoginAnswer {
    session: String,
    /// The name as the service stores it (not said by a service from before it kept one spelling).
    #[serde(default)]
    user: Option<String>,
}

/// How the service spells the signed-in person's name, which may differ in case from what was typed. Shared by every
/// copy of a client, so it is read without waiting for a call.
#[derive(Clone, Default)]
pub struct OwnName(std::sync::Arc<std::sync::RwLock<Option<String>>>);

impl OwnName {
    /// `None` before the first sign-in, and with a service that does not say.
    pub fn get(&self) -> Option<String> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, name: Option<String>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = name;
    }
}

/// The words the service refuses with when what others would see is sent while sharing is off.
const SHARING_OFF: &str = "sharing is switched off";

/// The service refuses what others would see because Online activity is switched off for the account, and not by this
/// device: it is what a device whose own switch is on has to say. Shared by every copy of a client, like [`OwnName`].
#[derive(Clone, Default)]
pub struct Unshared(std::sync::Arc<Sharing>);

#[derive(Default)]
struct Sharing {
    refused: std::sync::atomic::AtomicBool,
    /// This device's own "on" did not arrive, so a refusal is no other device's doing.
    on_lost: std::sync::atomic::AtomicBool,
}

impl Unshared {
    pub fn get(&self) -> bool {
        self.0.refused.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[derive(Clone)]
pub struct ActivityClient {
    http: reqwest::Client,
    base: Url,
    session: Option<String>,
    name: OwnName,
    unshared: Unshared,
}

impl std::fmt::Debug for ActivityClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActivityClient").field("base", &self.base.as_str()).finish_non_exhaustive()
    }
}

impl ActivityClient {
    /// `address` is the service's address, e.g. `https://activity.example.com` (https is assumed without a scheme).
    pub fn new(address: &str) -> Result<Self> {
        let typed = address.trim();
        if typed.is_empty() {
            return Err(Error::BadAddress);
        }
        let base = Url::parse(&if typed.contains("://") { typed.to_string() } else { format!("https://{typed}") }).map_err(|_| Error::BadAddress)?;
        if !matches!(base.scheme(), "http" | "https") || base.host().is_none() || !base.username().is_empty() || base.password().is_some() || base.query().is_some() {
            return Err(Error::BadAddress);
        }
        let http = reqwest::Client::builder().timeout(Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e| Error::Network(e.without_url().to_string()))?;
        Ok(ActivityClient { http, base, session: None, name: OwnName::default(), unshared: Unshared::default() })
    }

    pub fn own_name(&self) -> OwnName {
        self.name.clone()
    }

    pub fn has_session(&self) -> bool {
        self.session.is_some()
    }

    fn url(&self, path: &str) -> Url {
        let mut url = self.base.clone();
        url.set_path(&format!("{}/activity/v1/{path}", self.base.path().trim_end_matches('/')));
        url
    }

    /// Sign in with the music server's token and salt (see `subsonic::Client::auth_for_service`).
    pub async fn login(&mut self, auth: &ServiceAuth) -> Result<()> {
        let body = serde_json::json!({ "user": auth.user, "token": auth.token, "salt": auth.salt });
        let r = self.http.post(self.url("login")).json(&body).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        match r.status().as_u16() {
            200 => {}
            401 | 429 => return Err(Error::Refused),
            _ => return Err(Error::BadResponse),
        }
        let answer: LoginAnswer = serde_json::from_slice(&crate::net::read_capped(r, MAX_ANSWER).await.map_err(|_| Error::BadResponse)?).map_err(|_| Error::BadResponse)?;
        self.session = Some(answer.session);
        self.name.set(answer.user);
        Ok(())
    }

    fn token(&self) -> Result<&str> {
        self.session.as_deref().ok_or(Error::SessionExpired)
    }

    fn check(status: reqwest::StatusCode) -> Result<()> {
        match status.as_u16() {
            200 | 204 => Ok(()),
            401 => Err(Error::SessionExpired),
            403 => Err(Error::Refused),
            _ => Err(Error::BadResponse),
        }
    }

    /// Something others would see is refused (403) while sharing is switched off, which may have happened on another device:
    /// nothing was kept, which is what the switch asks for, so it is no error. That refusal is noted in [`Unshared`].
    async fn check_shown(&self, r: reqwest::Response) -> Result<()> {
        use std::sync::atomic::Ordering::Relaxed;
        let status = r.status();
        if status.as_u16() != 403 {
            let answer = Self::check(status);
            if answer.is_ok() {
                self.unshared.0.refused.store(false, Relaxed);
            }
            return answer;
        }
        let body = crate::net::read_capped(r, MAX_ANSWER).await.ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
        if body.is_some_and(|b| b["error"] == SHARING_OFF) && !self.unshared.0.on_lost.load(Relaxed) {
            self.unshared.0.refused.store(true, Relaxed);
        }
        Ok(())
    }

    /// Whether the service says this account's sharing is off though this device did not switch it off.
    pub fn unshared(&self) -> Unshared {
        self.unshared.clone()
    }

    /// Tell the service the "Online activity" switch. Off ends what it shows of you and removes your profile.
    pub async fn set_sharing(&self, on: bool) -> Result<()> {
        let body = serde_json::json!({ "share_presence": on });
        use std::sync::atomic::Ordering::Relaxed;
        let answer = self.send(self.http.put(self.url("me/settings")).json(&body)).await.map(|_| ());
        self.unshared.0.on_lost.store(on && answer.is_err(), Relaxed);
        if answer.is_ok() || !on {
            self.unshared.0.refused.store(false, Relaxed);
        }
        answer
    }

    /// Does the service carry sealed logins from one device to another (version 0.3.1 and up)?
    pub async fn supports_pairing(&self) -> Result<bool> {
        Ok(self.version().await?.as_slice() >= [0, 3, 1].as_slice())
    }

    /// Does the service keep what mixes are made from (version 0.7.0 and up)?
    pub async fn supports_mixes(&self) -> Result<bool> {
        Ok(self.version().await?.as_slice() >= [0, 7, 0].as_slice())
    }

    /// Where this user's mixes stand on `date` (their own `YYYY-MM-DD`).
    pub async fn mixes(&self, date: &str) -> Result<Mixes> {
        let mut url = self.url("mixes");
        url.query_pairs_mut().append_pair("date", date);
        Self::read(self.send(self.http.get(url)).await?).await
    }

    /// Switch sharing for mixes on or off; off gives the playlists that were made, to be deleted.
    pub async fn mix_share(&self, on: bool) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Answer {
            playlists: Vec<String>,
        }
        let answer: Answer = Self::read(self.send(self.http.put(self.url("mixes/share")).json(&serde_json::json!({ "on": on }))).await?).await?;
        Ok(answer.playlists)
    }

    pub async fn put_listening(&self, date: &str, songs: &[Heard]) -> Result<()> {
        shared(songs.iter().flat_map(|h| [h.song.as_str(), h.artist.as_str()]))?;
        let body = serde_json::json!({ "date": date, "songs": songs });
        self.send(self.http.put(self.url("mixes/listening")).timeout(LISTENING_TIMEOUT).json(&body)).await.map(|_| ())
    }

    /// Offer the day's list; the answer is the one that stands (another device may have been first).
    pub async fn put_today(&self, date: &str, songs: &[String]) -> Result<Vec<String>> {
        shared(songs.iter().map(String::as_str))?;
        #[derive(Deserialize)]
        struct Answer {
            songs: Vec<String>,
        }
        let body = serde_json::json!({ "date": date, "songs": songs });
        let answer: Answer = Self::read(self.send(self.http.put(self.url("mixes/today")).json(&body)).await?).await?;
        Ok(answer.songs)
    }

    /// Record the playlist of today's songs; the answer is the one that stands.
    pub async fn put_mix_playlist(&self, id: &str, replaces: Option<&str>) -> Result<String> {
        shared([id])?;
        #[derive(Deserialize)]
        struct Answer {
            playlist: String,
        }
        let body = serde_json::json!({ "mix": "today", "playlist": id, "replaces": replaces });
        let answer: Answer = Self::read(self.send(self.http.put(self.url("mixes/playlist")).json(&body)).await?).await?;
        Ok(answer.playlist)
    }

    /// The recorded playlist now holds the list of `date`.
    pub async fn put_mix_written(&self, date: &str) -> Result<()> {
        let body = serde_json::json!({ "mix": "today", "date": date });
        self.send(self.http.put(self.url("mixes/written")).json(&body)).await.map(|_| ())
    }

    /// Does the service know the user's devices (version 0.4.0 and up)?
    pub async fn supports_devices(&self) -> Result<bool> {
        Ok(self.version().await?.as_slice() >= [0, 4, 0].as_slice())
    }

    /// Tells the service about this device, or that it is still there.
    pub async fn put_device(&self, id: &str, info: &DeviceInfo) -> Result<()> {
        let r = self.http.put(self.url_with("devices", id)).bearer_auth(self.token()?).json(info).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        Self::check(r.status())
    }

    pub async fn remove_device(&self, id: &str) -> Result<()> {
        let r = self.http.delete(self.url_with("devices", id)).bearer_auth(self.token()?).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        Self::check(r.status())
    }

    /// The user's devices that are there now (this one too).
    pub async fn devices(&self) -> Result<Vec<Device>> {
        let r = self.http.get(self.url("devices")).bearer_auth(self.token()?).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        Self::check(r.status())?;
        serde_json::from_slice(&crate::net::read_capped(r, MAX_ANSWER).await.map_err(|_| Error::BadResponse)?).map_err(|_| Error::BadResponse)
    }

    /// Waits (up to `wait` seconds) for what another device leaves for this one. What comes back has been confirmed to
    /// the service, so its sender hears that it arrived; what could not be confirmed in time is not given out.
    pub async fn inbox(&self, id: &str, wait: u64) -> Result<Option<DeviceCommand>> {
        #[derive(Deserialize)]
        struct Inbox {
            command: Option<DeviceCommand>,
            /// What to confirm the command with.
            #[serde(default)]
            ticket: Option<u64>,
        }
        let mut url = self.url_with("devices", id);
        if let Ok(mut parts) = url.path_segments_mut() {
            parts.push("inbox");
        }
        url.set_query(Some(&format!("wait={wait}&confirm=true")));
        let r = self.http.get(url).timeout(Duration::from_secs(wait + 10)).bearer_auth(self.token()?).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        Self::check(r.status())?;
        let inbox: Inbox = serde_json::from_slice(&crate::net::read_capped(r, MAX_ANSWER).await.map_err(|_| Error::BadResponse)?).map_err(|_| Error::BadResponse)?;
        if let (Some(_), Some(ticket)) = (&inbox.command, inbox.ticket) {
            if !self.confirm(id, ticket).await? {
                return Ok(None);
            }
        }
        Ok(inbox.command)
    }

    /// Tells the service this device has what it was given under `ticket`. False when it is too late: the sender has been
    /// told it did not arrive. A dropped connection is tried once more (saying it twice changes nothing).
    async fn confirm(&self, id: &str, ticket: u64) -> Result<bool> {
        let mut url = self.url_with("devices", id);
        if let Ok(mut parts) = url.path_segments_mut() {
            parts.push("inbox").push(&ticket.to_string());
        }
        let mut again = true;
        loop {
            match self.http.post(url.clone()).timeout(CONFIRM_TIMEOUT).bearer_auth(self.token()?).send().await {
                Ok(r) => {
                    return match r.status().as_u16() {
                        404 | 410 => Ok(false),
                        _ => Self::check(r.status()).map(|_| true),
                    }
                }
                Err(_) if again => again = false,
                Err(e) => return Err(Error::Network(e.without_url().to_string())),
            }
        }
    }

    /// Leaves `command` for the device `to`. False when that device is not there any more.
    pub async fn send_command(&self, to: &str, command: &DeviceCommand) -> Result<bool> {
        if let DeviceCommand::Play { songs, .. } = command {
            shared(songs.iter().flat_map(|s| [Some(s.id.as_str()), s.cover_art.as_deref()]).flatten())?;
        }
        let mut url = self.url_with("devices", to);
        if let Ok(mut parts) = url.path_segments_mut() {
            parts.push("inbox");
        }
        let r = self.http.post(url).bearer_auth(self.token()?).json(command).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        match r.status().as_u16() {
            404 => Ok(false),
            _ => Self::check(r.status()).map(|_| true),
        }
    }

    async fn version(&self) -> Result<Vec<u32>> {
        let r = self.http.get(self.url("health")).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        if r.status().as_u16() != 200 {
            return Err(Error::BadResponse);
        }
        let body: serde_json::Value = serde_json::from_slice(&crate::net::read_capped(r, MAX_ANSWER).await.map_err(|_| Error::BadResponse)?).map_err(|_| Error::BadResponse)?;
        let version = body.get("version").and_then(|v| v.as_str()).ok_or(Error::BadResponse)?;
        let parts: Vec<u32> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
        Ok(parts)
    }

    /// Leaves a sealed login for the device that wants it (no sign-in needed; see `pairing`).
    pub async fn pair_put(&self, id: &str, sealed: Vec<u8>) -> Result<()> {
        let r = self.http.put(self.url(&format!("pair/{id}"))).body(sealed).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        match r.status().as_u16() {
            200 | 204 => Ok(()),
            429 | 503 => Err(Error::Refused),
            _ => Err(Error::BadResponse),
        }
    }

    /// Asks for what was left under `id`: `None` until it is there. It is handed over once.
    pub async fn pair_get(&self, id: &str) -> Result<Option<Vec<u8>>> {
        let r = self.http.get(self.url(&format!("pair/{id}"))).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        match r.status().as_u16() {
            200 => Ok(Some(crate::net::read_capped(r, 4096).await.map_err(|_| Error::BadResponse)?)),
            404 => Ok(None),
            _ => Err(Error::BadResponse),
        }
    }

    pub async fn put_presence(&self, presence: &Presence) -> Result<()> {
        shared([presence.song_id.as_str()])?;
        let r = self.http.put(self.url("presence")).bearer_auth(self.token()?).json(presence).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        self.check_shown(r).await
    }

    pub async fn clear_presence(&self, device_id: &str) -> Result<()> {
        let mut url = self.url("presence");
        url.set_query(Some(&format!("device_id={device_id}")));
        let r = self.http.delete(url).bearer_auth(self.token()?).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        Self::check(r.status())
    }

    /// What everyone else plays now.
    pub async fn presence(&self) -> Result<Vec<Entry>> {
        let r = self.http.get(self.url("presence")).bearer_auth(self.token()?).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        Self::check(r.status())?;
        serde_json::from_slice(&crate::net::read_capped(r, MAX_ANSWER).await.map_err(|_| Error::BadResponse)?).map_err(|_| Error::BadResponse)
    }

    async fn send(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let request = request.header(PARTY_HEADER, crate::partysync::PROTOCOL.to_string());
        let r = request.bearer_auth(self.token()?).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        match r.status().as_u16() {
            200 | 204 => Ok(r),
            401 => Err(Error::SessionExpired),
            403 | 404 | 409 | 429 => Err(Error::Refused),
            _ => Err(Error::BadResponse),
        }
    }

    async fn read<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> Result<T> {
        serde_json::from_slice(&crate::net::read_capped(r, MAX_ANSWER).await.map_err(|_| Error::BadResponse)?).map_err(|_| Error::BadResponse)
    }

    pub async fn follows(&self) -> Result<Follows> {
        Self::read(self.send(self.http.get(self.url("follows"))).await?).await
    }

    pub async fn follow(&self, user: &str, on: bool) -> Result<()> {
        let url = self.url_with("follows", user);
        self.send(if on { self.http.put(url) } else { self.http.delete(url) }).await.map(|_| ())
    }

    pub async fn party(&self) -> Result<PartyState> {
        Self::read(self.send(self.http.get(self.url("party"))).await?).await
    }

    /// Does the service keep a party's shared state (version 0.6.0 and up)?
    pub async fn keeps_party_sync(&self) -> Result<bool> {
        Ok(self.version().await?.as_slice() >= [0, 6, 0].as_slice())
    }

    /// The party and its state: at once when its revision is not `after`, otherwise once it changes (or after `wait` s).
    pub async fn party_sync(&self, after: u64, wait: u64) -> Result<PartySync> {
        let mut url = self.url("party/sync");
        url.set_query(Some(&format!("after={after}&wait={}", wait.min(PARTY_WAIT_SECS))));
        Self::read(self.send(self.http.get(url).timeout(Duration::from_secs(wait.min(PARTY_WAIT_SECS) + 10))).await?).await
    }

    /// The DJ writes the party's state.
    pub async fn put_party_sync(&self, state: &crate::partysync::SyncState) -> Result<()> {
        let songs = state.now.iter().map(|a| &a.song).chain(&state.next).chain(state.suggestions.iter().map(|s| &s.song)).chain(state.answers.iter().map(|a| &a.song));
        shared(songs.map(|s| s.id.as_str()))?;
        self.send(self.http.put(self.url("party/sync")).json(state)).await.map(|_| ())
    }

    /// One measurement of the service's clock: (this app's monotonic ms when asked, the service's time, when answered).
    pub async fn service_time(&self, local_ms: impl Fn() -> i64) -> Result<crate::partysync::Sample> {
        let sent = local_ms();
        let r = self.send(self.http.get(self.url("time"))).await?;
        let received = local_ms();
        let body: serde_json::Value = Self::read(r).await?;
        let service = body.get("now_ms").and_then(|v| v.as_i64()).ok_or(Error::BadResponse)?;
        Ok(crate::partysync::Sample { sent, service, received })
    }

    /// Invite someone you follow (this starts your party when you have none; you are its DJ).
    pub async fn party_invite(&self, user: &str) -> Result<()> {
        let url = self.url_with("party/invite", user);
        self.send(self.http.put(url)).await.map(|_| ())
    }

    pub async fn party_accept(&self, id: u64) -> Result<()> {
        self.send(self.http.put(self.url(&format!("party/accept/{id}")))).await.map(|_| ())
    }

    pub async fn party_decline(&self, id: u64) -> Result<()> {
        self.send(self.http.delete(self.url(&format!("party/invites/{id}")))).await.map(|_| ())
    }

    pub async fn party_leave(&self) -> Result<()> {
        self.send(self.http.delete(self.url("party"))).await.map(|_| ())
    }

    /// The DJ passes the lead on.
    pub async fn party_make_dj(&self, user: &str) -> Result<()> {
        let url = self.url_with("party/leader", user);
        self.send(self.http.put(url)).await.map(|_| ())
    }

    /// The DJ removes a member.
    pub async fn party_remove(&self, user: &str) -> Result<()> {
        let url = self.url_with("party/members", user);
        self.send(self.http.delete(url)).await.map(|_| ())
    }

    pub async fn blocks(&self) -> Result<Vec<String>> {
        Self::read(self.send(self.http.get(self.url("blocks"))).await?).await
    }

    pub async fn block(&self, user: &str, on: bool) -> Result<()> {
        let url = self.url_with("blocks", user);
        self.send(if on { self.http.put(url) } else { self.http.delete(url) }).await.map(|_| ())
    }

    /// React to what `to` is playing now (`song_id` must be that song).
    pub async fn react(&self, to: &str, song_id: &str, kind: Reaction) -> Result<()> {
        shared([song_id])?;
        let body = serde_json::json!({ "to": to, "song_id": song_id, "kind": kind });
        self.send(self.http.post(self.url("reactions")).json(&body)).await.map(|_| ())
    }

    /// Reactions received in the last days, newest first.
    pub async fn reactions(&self) -> Result<Vec<ReactionReceived>> {
        Self::read(self.send(self.http.get(self.url("reactions"))).await?).await
    }

    /// Chat messages after id `after` (0 = the latest ones), oldest first.
    pub async fn chat(&self, after: i64) -> Result<Vec<ChatMessage>> {
        let mut url = self.url("chat");
        url.query_pairs_mut().append_pair("after", &after.to_string());
        Self::read(self.send(self.http.get(url)).await?).await
    }

    /// Suggest a song to `to` (a whisper that carries the song's id; `body` says what it is).
    pub async fn suggest(&self, body: &str, to: &str, song_id: &str) -> Result<ChatMessage> {
        shared([song_id])?;
        Self::read(self.send(self.http.post(self.url("chat")).json(&serde_json::json!({ "body": body, "to": to, "song_id": song_id }))).await?).await
    }

    /// React to what `to` is playing now with any single emoji.
    pub async fn react_emoji(&self, to: &str, song_id: &str, emoji: &str) -> Result<()> {
        shared([song_id])?;
        let body = serde_json::json!({ "to": to, "song_id": song_id, "kind": format!("emoji:{emoji}") });
        self.send(self.http.post(self.url("reactions")).json(&body)).await.map(|_| ())
    }

    /// Send your own profile summary (while you share your activity).
    pub async fn put_profile(&self, summary: &ProfileSummary) -> Result<()> {
        // Not through `send`, which reads a 403 as a refused login; the party header goes along as on its calls.
        let request = self.http.put(self.url("profile")).header(PARTY_HEADER, crate::partysync::PROTOCOL.to_string());
        let r = request.bearer_auth(self.token()?).json(summary).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        self.check_shown(r).await
    }

    /// Someone's profile, if they share one.
    pub async fn profile(&self, user: &str) -> Result<Profile> {
        Self::read(self.send(self.http.get(self.url_with("profile", user))).await?).await
    }

    /// Someone's picture as the service keeps it (a small square PNG); `None` when they have none.
    pub async fn avatar(&self, user: &str) -> Result<Option<Vec<u8>>> {
        let r = self.http.get(self.url_with("avatar", user)).bearer_auth(self.token()?).send().await.map_err(|e| Error::Network(e.without_url().to_string()))?;
        match r.status().as_u16() {
            200 => crate::net::read_capped(r, MAX_PICTURE).await.map(Some).map_err(|_| Error::BadResponse),
            404 => Ok(None),
            401 => Err(Error::SessionExpired),
            _ => Err(Error::BadResponse),
        }
    }

    /// Set your own picture (the bytes of a PNG or JPEG; the service makes it a small square).
    pub async fn put_avatar(&self, bytes: Vec<u8>) -> Result<()> {
        self.send(self.http.put(self.url("avatar")).body(bytes)).await.map(|_| ())
    }

    pub async fn delete_avatar(&self) -> Result<()> {
        self.send(self.http.delete(self.url("avatar"))).await.map(|_| ())
    }

    /// `path/segment` with the segment escaped as one path piece (a user name may hold any character).
    fn url_with(&self, path: &str, segment: &str) -> Url {
        let mut url = self.url(path);
        if let Ok(mut parts) = url.path_segments_mut() {
            parts.push(segment);
        }
        url
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_from_an_older_service_has_counts_but_no_names() {
        let p: Profile = serde_json::from_str(r#"{"user":"bob","summary":{"plays":1,"liked":0,"playlists":0,"top_artists":[],"top_genres":[]},"updated_at_ms":1,"followers":2,"following":1}"#).unwrap();
        assert_eq!((p.followers, p.follower_names, p.following_names), (2, None, None));
    }

    #[test]
    fn addresses_are_checked() {
        assert!(ActivityClient::new("https://activity.example.com").is_ok());
        assert!(ActivityClient::new("activity.example.com:4540").is_ok());
        assert!(ActivityClient::new("http://127.0.0.1:4540/").is_ok());
        for bad in ["", "  ", "ftp://x.example.com", "https://user:pw@x.example.com", "https://x.example.com/?t=1", "https://"] {
            assert!(ActivityClient::new(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_handoff_takes_a_window_around_the_current_song() {
        assert_eq!(handoff_window(3, 1), 0..3);
        assert_eq!(handoff_window(1000, 500), 480..680);
        assert_eq!(handoff_window(1000, 990), 800..1000);
        assert_eq!(handoff_window(1000, 0), 0..200);
        assert_eq!(handoff_window(0, 0), 0..0);
        assert_eq!(new_device_id().len(), 24);
    }

    #[test]
    fn a_device_command_is_read() {
        let c: DeviceCommand = serde_json::from_str(r#"{"kind":"play","from":"abc","songs":[{"id":"s1","title":"One"}],"index":0,"position_ms":5,"playing":true}"#).unwrap();
        assert!(matches!(c, DeviceCommand::Play { index: 0, playing: true, .. }));
        assert_eq!(serde_json::to_value(DeviceCommand::Pull { from: "abc".into() }).unwrap(), serde_json::json!({"kind": "pull", "from": "abc"}));
    }

    #[test]
    fn urls_sit_under_the_versioned_path_even_behind_a_prefix() {
        assert_eq!(ActivityClient::new("https://x.example.com").unwrap().url("presence").as_str(), "https://x.example.com/activity/v1/presence");
        assert_eq!(ActivityClient::new("https://x.example.com/social/").unwrap().url("login").as_str(), "https://x.example.com/social/activity/v1/login");
    }

    #[test]
    fn a_user_name_is_one_escaped_path_piece() {
        let c = ActivityClient::new("https://x.example.com").unwrap();
        assert_eq!(c.url_with("follows", "a b/c?d").as_str(), "https://x.example.com/activity/v1/follows/a%20b%2Fc%3Fd");
        assert_eq!(c.url_with("chat", "12").as_str(), "https://x.example.com/activity/v1/chat/12");
    }

    #[test]
    fn the_other_answers_are_read() {
        let r: ReactionReceived = serde_json::from_str(r#"{"from":"bob","song_id":"s1","kind":"fire","created_at_ms":5}"#).unwrap();
        assert_eq!((r.from.as_str(), r.kind.as_str()), ("bob", "fire"));
        let m: ChatMessage = serde_json::from_str(r#"{"id":3,"from":"alice","body":"hi","created_at_ms":9}"#).unwrap();
        assert_eq!((m.id, m.body.as_str(), m.reply), (3, "hi", None));
        let m: ChatMessage = serde_json::from_str(r#"{"id":4,"from":"bob","body":"yes","created_at_ms":9,"reply":{"id":3,"from":null,"body":null}}"#).unwrap();
        assert_eq!(m.reply, Some(ReplyRef { id: 3, from: None, body: None }));
        let p: Profile = serde_json::from_str(r#"{"user":"bob","summary":{"plays":5,"liked":1,"playlists":2,"top_artists":[{"name":"Fictional Band","plays":3}]},"updated_at_ms":1,"followers":2,"you_follow":true}"#).unwrap();
        assert_eq!((p.summary.plays, p.summary.top_artists[0].plays, p.followers, p.you_follow, p.playing_now), (5, 3, 2, true, false));
        let f: Follows = serde_json::from_str(r#"{"following":["bob"],"followers":[]}"#).unwrap();
        assert_eq!(f.following, ["bob"]);
        let r: ReactionReceived = serde_json::from_str(r#"{"from":"b","song_id":"s","kind":"emoji:🎉","created_at_ms":1}"#).unwrap();
        assert_eq!(r.kind, "emoji:🎉");
        let w: ChatMessage = serde_json::from_str(r#"{"id":5,"from":"a","body":"psst","created_at_ms":1,"to":"bob"}"#).unwrap();
        assert_eq!(w.to.as_deref(), Some("bob"));
    }

    #[test]
    fn an_entry_reads_the_services_answer() {
        let e: Entry = serde_json::from_str(r#"{"user":"bob","song_id":"s1","title":"Two","artist":"Fictional Band","album":"","position_ms":5,"duration_ms":200000,"state":"paused","device":"Phone","updated_at_ms":42}"#).unwrap();
        assert_eq!((e.user.as_str(), e.state, e.position_ms, e.updated_at_ms), ("bob", State::Paused, 5, 42));
        assert!(serde_json::from_str::<Entry>(r#"{"user":"bob"}"#).is_err());
    }

    #[tokio::test]
    async fn the_login_says_how_the_service_spells_the_name() {
        let auth = ServiceAuth { server: "music.example.com".into(), user: "Bob".into(), token: "t".into(), salt: "s".into() };
        // A newer service says it; one from before does not, and nothing is guessed.
        for (answer, stored) in [(r#"{"session":"s","expires_at":1,"user":"bob"}"#, Some("bob")), (r#"{"session":"s","expires_at":1}"#, None)] {
            let (mut client, seen) = stand_in_with_bodies(vec![(200, answer)]);
            let name = client.own_name();
            client.login(&auth).await.unwrap();
            seen.join().unwrap();
            assert_eq!(name.get().as_deref(), stored);
            // A copy made before or after the login reads the same.
            assert_eq!(client.clone().own_name().get().as_deref(), stored);
        }
    }

    #[tokio::test]
    async fn the_sharing_switch_is_told_to_the_service() {
        let (c, seen) = stand_in_with_bodies(vec![(204, ""), (204, "")]);
        c.set_sharing(false).await.unwrap();
        c.set_sharing(true).await.unwrap();
        let at = "PUT /activity/v1/me/settings";
        assert_eq!(seen.join().unwrap(), [(at.to_string(), r#"{"share_presence":false}"#.to_string()), (at.to_string(), r#"{"share_presence":true}"#.to_string())]);
    }

    /// Sharing may have been switched off on another device: the refusal that follows is no error.
    #[tokio::test]
    async fn what_is_refused_because_sharing_is_off_is_no_error() {
        const OFF: &str = r#"{"error":"sharing is switched off"}"#;
        let presence = Presence { song_id: "s1".into(), title: "t".into(), artist: String::new(), album: String::new(), position_ms: 0, duration_ms: 1, state: State::Playing, device: "d".into(), device_id: "d".into() };
        let (c, seen) = stand_in(vec![(403, OFF), (403, OFF), (500, ""), (401, ""), (403, "")]);
        c.put_presence(&presence).await.unwrap();
        c.put_profile(&ProfileSummary::default()).await.unwrap();
        assert!(matches!(c.put_presence(&presence).await, Err(Error::BadResponse)));
        assert!(matches!(c.put_profile(&ProfileSummary::default()).await, Err(Error::SessionExpired)));
        // The other calls still say so.
        assert!(matches!(c.follows().await, Err(Error::Refused)));
        seen.join().unwrap();
    }

    /// A device whose own switch is on can say why it is not seen: sharing was switched off for the account elsewhere.
    #[tokio::test]
    async fn a_refusal_because_sharing_is_off_is_told_apart_from_the_others() {
        const OFF: &str = r#"{"error":"sharing is switched off"}"#;
        let presence = Presence { song_id: "s1".into(), title: "t".into(), artist: String::new(), album: String::new(), position_ms: 0, duration_ms: 1, state: State::Playing, device: "d".into(), device_id: "d".into() };
        let (c, seen) = stand_in(vec![(403, r#"{"error":"something else"}"#), (403, OFF), (204, ""), (403, OFF), (204, ""), (500, ""), (403, OFF), (204, ""), (403, OFF)]);
        let unshared = c.unshared();
        c.put_presence(&presence).await.unwrap();
        assert!(!unshared.get(), "another refusal says nothing about sharing");
        c.put_presence(&presence).await.unwrap();
        assert!(unshared.get());
        c.put_presence(&presence).await.unwrap();
        assert!(!unshared.get(), "taken again");
        c.put_profile(&ProfileSummary::default()).await.unwrap();
        assert!(unshared.get());
        c.set_sharing(true).await.unwrap();
        assert!(!unshared.get(), "switched on again here");
        // This device's own "on" got lost: the refusal that follows is not another device's doing.
        assert!(c.set_sharing(true).await.is_err());
        c.put_presence(&presence).await.unwrap();
        assert!(!unshared.get());
        c.set_sharing(true).await.unwrap();
        c.put_presence(&presence).await.unwrap();
        assert!(unshared.get());
        seen.join().unwrap();
    }

    #[test]
    fn off_wins_an_off_is_owed_at_every_sign_in_and_an_on_only_when_switched() {
        let mut t = ShareTelling::default();
        // A sign-in with the switch on says nothing: it does not switch sharing back on.
        t.signed_in(true);
        assert_eq!(t.next(0), None);
        // With the switch off, off is sent, one at a time.
        t.signed_in(false);
        let ticket = t.next(0).unwrap();
        assert!(!ticket.on);
        assert_eq!(t.next(0), None);
        // It did not arrive: tried again, after a while.
        assert!(t.answered(ticket, false, 100));
        assert_eq!(t.next(100), None);
        let ticket = t.next(100 + ShareTelling::RETRY_MS).unwrap();
        assert!(t.answered(ticket, true, 0));
        assert_eq!(t.next(u64::MAX), None);
    }

    #[test]
    fn an_on_that_did_not_arrive_is_not_sent_again_later() {
        let mut t = ShareTelling::default();
        t.switched(true);
        let ticket = t.next(0).unwrap();
        assert!(ticket.on);
        assert!(t.answered(ticket, false, 0));
        // By then another device may have switched sharing off.
        assert_eq!(t.next(u64::MAX), None);
    }

    #[test]
    fn a_switch_while_one_is_on_the_way_is_sent_after_it() {
        let mut t = ShareTelling::default();
        t.switched(true);
        let on = t.next(0).unwrap();
        t.switched(false);
        assert_eq!(t.next(0), None);
        assert!(t.answered(on, true, 0));
        let off = t.next(0).unwrap();
        assert!(!off.on);
        // The answer to a call of an earlier sign-in settles nothing.
        t.signed_in(false);
        assert!(!t.answered(off, true, 0));
        assert!(t.next(0).is_some_and(|t| !t.on));
    }

    /// A stand-in service: answers each connection with the next `(status, body)` (status 0: hangs up without answering)
    /// and tells which requests came.
    fn stand_in(answers: Vec<(u16, &'static str)>) -> (ActivityClient, std::thread::JoinHandle<Vec<String>>) {
        let (client, seen) = stand_in_with_bodies(answers);
        (client, std::thread::spawn(move || seen.join().unwrap().into_iter().map(|(line, _)| line).collect()))
    }

    /// The same, telling each request's body too.
    fn stand_in_with_bodies(answers: Vec<(u16, &'static str)>) -> (ActivityClient, std::thread::JoinHandle<Vec<(String, String)>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = ActivityClient::new(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        client.session = Some("t".into());
        listener.set_nonblocking(true).unwrap();
        let seen = std::thread::spawn(move || {
            answers
                .into_iter()
                .map(|(status, body)| {
                    // A request that never comes fails the test instead of holding it.
                    let since = std::time::Instant::now();
                    let mut stream = loop {
                        match listener.accept() {
                            Ok((stream, _)) => break stream,
                            Err(_) if since.elapsed() < Duration::from_secs(5) => std::thread::sleep(Duration::from_millis(10)),
                            Err(e) => panic!("the next request did not come: {e}"),
                        }
                    };
                    stream.set_nonblocking(false).unwrap();
                    let mut head = Vec::new();
                    let mut byte = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                        head.push(byte[0]);
                    }
                    let head = String::from_utf8_lossy(&head).to_string();
                    let length = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|n| n.trim().parse().ok())).unwrap_or(0usize);
                    let mut sent = vec![0u8; length];
                    let _ = stream.read_exact(&mut sent);
                    if status != 0 {
                        let _ = write!(stream, "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                    }
                    (head.lines().next().unwrap_or_default().trim_end_matches(" HTTP/1.1").to_string(), String::from_utf8_lossy(&sent).to_string())
                })
                .collect()
        });
        (client, seen)
    }

    const LEFT: &str = r#"{"command":{"kind":"pull","from":"desk-0001"},"ticket":7}"#;
    const ASK: &str = "GET /activity/v1/devices/phone-001/inbox?wait=0&confirm=true";
    const SAY: &str = "POST /activity/v1/devices/phone-001/inbox/7";

    #[tokio::test]
    async fn what_is_left_for_a_device_is_confirmed_before_it_is_used() {
        let pull = Some(DeviceCommand::Pull { from: "desk-0001".into() });
        let (c, seen) = stand_in(vec![(200, LEFT), (204, "")]);
        assert_eq!(c.inbox("phone-001", 0).await.unwrap(), pull);
        assert_eq!(seen.join().unwrap(), [ASK, SAY]);
        // Too late: the sender was told it did not arrive, so it is left alone.
        let (c, seen) = stand_in(vec![(200, LEFT), (410, "")]);
        assert_eq!(c.inbox("phone-001", 0).await.unwrap(), None);
        seen.join().unwrap();
        // A dropped connection is tried once more; after that the command is not used.
        let (c, seen) = stand_in(vec![(200, LEFT), (0, ""), (204, "")]);
        assert_eq!(c.inbox("phone-001", 0).await.unwrap(), pull);
        assert_eq!(seen.join().unwrap(), [ASK, SAY, SAY]);
        let (c, seen) = stand_in(vec![(200, LEFT), (0, ""), (0, "")]);
        assert!(c.inbox("phone-001", 0).await.is_err());
        seen.join().unwrap();
        let (c, seen) = stand_in(vec![(200, LEFT), (500, "")]);
        assert!(c.inbox("phone-001", 0).await.is_err());
        seen.join().unwrap();
        // A service that gives no ticket asks for no confirmation.
        let (c, seen) = stand_in(vec![(200, r#"{"command":{"kind":"pull","from":"desk-0001"}}"#)]);
        assert_eq!(c.inbox("phone-001", 0).await.unwrap(), pull);
        assert_eq!(seen.join().unwrap(), [ASK]);
    }

    #[tokio::test]
    async fn no_local_id_leaves_for_the_activity_service() {
        use crate::partysync::{Anchor, Answer, PartySong, Suggestion, SyncState};
        // Not signed in and nothing listening: only the refusal for the id itself can answer first.
        let c = ActivityClient::new("http://127.0.0.1:9").unwrap();
        let id = "local:s:x";
        let song = |id: &str| PartySong { id: id.into(), ..Default::default() };
        let presence = Presence { song_id: id.into(), title: "t".into(), artist: String::new(), album: String::new(), position_ms: 0, duration_ms: 1, state: State::Playing, device: "d".into(), device_id: "d".into() };
        let handed = |id: &str, cover: Option<&str>| DeviceCommand::Play {
            from: "a".into(),
            songs: vec![DeviceSong { id: id.into(), title: "t".into(), artist: String::new(), album: String::new(), duration: 1, cover_art: cover.map(Into::into), suffix: None }],
            index: 0,
            position_ms: 0,
            playing: true,
        };
        let state = [
            SyncState { now: Some(Anchor { song: song(id), ..Default::default() }), ..Default::default() },
            SyncState { next: vec![song("s1"), song(id)], ..Default::default() },
            SyncState { suggestions: vec![Suggestion { song: song(id), by: vec!["bob".into()] }], ..Default::default() },
            SyncState { answers: vec![Answer { song: song(id), by: vec!["bob".into()], taken: true }], ..Default::default() },
        ];
        let mut refused = vec![
            c.put_presence(&presence).await.err(),
            c.react("bob", id, Reaction::Like).await.err(),
            c.react_emoji("bob", id, "🎉").await.err(),
            c.suggest("this", "bob", id).await.err(),
            c.suggest("this", "bob", "album:local:b:x").await.err(),
            c.suggest("add", "bob", "add:local:s:x").await.err(),
            c.send_command("phone", &handed(id, None)).await.err(),
            c.send_command("phone", &handed("s1", Some("local-9f3a"))).await.err(),
        ];
        for s in &state {
            refused.push(c.put_party_sync(s).await.err());
        }
        for (i, e) in refused.iter().enumerate() {
            assert!(matches!(e, Some(Error::LocalId)), "call {i}: {e:?}");
        }
        // A server song gets as far as the missing login.
        assert!(matches!(c.suggest("this", "bob", "s1").await, Err(Error::SessionExpired)));
    }

    #[test]
    fn the_mixes_answer_is_read() {
        let m: Mixes = serde_json::from_str(r#"{"share":true,"listened":null,"today":{"songs":null,"candidates":["a"],"recent":[],"playlist":null,"written":null}}"#).unwrap();
        assert!(m.share && m.listened.is_none());
        assert_eq!(m.today, TodayState { candidates: vec!["a".into()], ..Default::default() });
    }
}
