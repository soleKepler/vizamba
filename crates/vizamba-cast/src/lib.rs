pub mod castv2;
pub mod didl;
pub mod lan;
pub mod mdns;
pub mod session;
pub mod ssdp;
pub mod upnp;

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

pub use session::{Session, Status};

/// Which protocol a player speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Upnp,
    Cast,
}

/// Where and how to reach a player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Upnp {
        /// Control URL of the `AVTransport` service.
        transport: String,
        /// Control URL of the `RenderingControl` service, when it has one (volume).
        rendering: Option<String>,
    },
    Cast {
        addr: SocketAddr,
    },
}

/// A player found on the network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renderer {
    /// Stable between scans: the UPnP UDN or the Cast device id.
    pub id: String,
    pub name: String,
    pub model: String,
    pub kind: Kind,
    /// It has a screen (a TV, a Chromecast) rather than only speakers.
    pub screen: bool,
    pub target: Target,
}

impl Renderer {
    /// The address of the player, for choosing the interface the audio is served on.
    pub fn ip(&self) -> Option<IpAddr> {
        match &self.target {
            Target::Cast { addr } => Some(addr.ip()),
            Target::Upnp { transport, .. } => url::Url::parse(transport).ok()?.host_str()?.parse().ok(),
        }
    }
}

/// What to play: everything the player is told about one song.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Media {
    /// Where the player fetches the audio.
    pub url: String,
    /// `audio/mpeg`, `audio/flac`...
    pub mime: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// A cover the player may show.
    pub art_url: Option<String>,
    pub duration_ms: Option<u64>,
}

/// Everything that can go wrong, in words that can be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Error(e.without_url().to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn err<T>(words: impl Into<String>) -> Result<T> {
    Err(Error(words.into()))
}

/// A name a player gave itself, made safe to show: no control characters, no more than 60 characters.
pub fn clean_name(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string()
}

/// How long one scan listens.
pub const SCAN: Duration = Duration::from_secs(3);

/// Looks for players: UPnP and Cast at once. Sends multicast on the local network and nothing anywhere else.
pub async fn discover(listen: Duration) -> Vec<Renderer> {
    let upnp = ssdp::discover(ssdp::MULTICAST, listen);
    let cast = tokio::task::spawn_blocking(move || mdns::discover(listen));
    let (mut found, cast) = (upnp.await, cast.await.unwrap_or_default());
    found.extend(cast);
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    found.dedup_by(|a, b| a.id == b.id);
    found
}

/// The MIME type to tell a player for a song's file suffix.
pub fn mime_for(suffix: &str) -> &'static str {
    match suffix.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/ogg; codecs=opus",
        "m4a" | "mp4" | "aac" => "audio/mp4",
        "wav" => "audio/wav",
        "wma" => "audio/x-ms-wma",
        _ => "audio/mpeg",
    }
}

/// Is this host one that only this computer can reach (so a player on the network never could)?
pub fn is_loopback_host(host: &str) -> bool {
    let h = host.trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    h == "localhost" || h.ends_with(".localhost") || h.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_types_by_suffix() {
        assert_eq!(mime_for("MP3"), "audio/mpeg");
        assert_eq!(mime_for(".flac"), "audio/flac");
        assert_eq!(mime_for("opus"), "audio/ogg; codecs=opus");
        assert_eq!(mime_for("m4a"), "audio/mp4");
        assert_eq!(mime_for("unknown"), "audio/mpeg");
    }

    #[test]
    fn loopback_hosts_are_told_apart() {
        for h in ["localhost", "127.0.0.1", "[::1]", "::1", "0.0.0.0", "music.localhost"] {
            assert!(is_loopback_host(h), "{h}");
        }
        for h in ["192.168.1.20", "music.example.com", "10.0.0.2", "nas.local"] {
            assert!(!is_loopback_host(h), "{h}");
        }
    }

    #[test]
    fn names_lose_control_characters_and_length() {
        assert_eq!(clean_name("  Kitchen\u{7} speaker\n "), "Kitchen speaker");
        assert_eq!(clean_name(&"x".repeat(100)).chars().count(), 60);
    }
}
