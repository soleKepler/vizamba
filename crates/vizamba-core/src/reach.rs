//! Can the server be reached, and from where? Two small helpers for the setup and the server settings, the same on the
//! computer and the phone:
//!
//! * [`classify`] says what kind of place an address is (this computer, the home network, a VPN, the internet) and whether it is
//!   encrypted, and [`advice`] what to tell the user about reaching it away from home. It only reads the address: nothing is
//!   sent anywhere.
//! * [`find`] turns the answer of a ping into one plain finding, so the Test button can say what it found in words
//!   ([`Finding`] carries no text: each app writes the words, in the user's language).

use crate::subsonic::{Error, Result, ServerInfo};
use std::net::{Ipv4Addr, Ipv6Addr};

/// Where an address is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// This computer or phone itself (`localhost`, `127.0.0.1`).
    ThisDevice,
    /// The home (or office) network: private addresses, `.local` names, a name with no dot.
    HomeNetwork,
    /// A VPN's own addresses (Tailscale's `100.64.0.0/10` and `.ts.net`): reachable from anywhere the VPN runs.
    Vpn,
    /// Anything else: the open internet.
    Internet,
}

/// What kind of address was typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Address {
    pub place: Place,
    /// `https`. A VPN carries its own encryption, so plain http on one is not a worry (see [`advice`]).
    pub secure: bool,
}

/// What to tell the user about an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advice {
    /// Nothing: it can be reached from anywhere, safely.
    None,
    /// The address only works at home (or on this device), over https.
    AwayFromHome,
    /// The address only works at home, and is plain http.
    AwayFromHomeAndPlain,
    /// The address is on the internet, over plain http: the login can be read on the way. (The apps already warn about this
    /// in their own words; the helper's line is for the cases they do not cover.)
    Unencrypted,
}

/// Read what was typed in the address field (without a scheme, `https://` is assumed, as the client does). `None` when it
/// is not an address at all.
pub fn classify(typed: &str) -> Option<Address> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    let url = url::Url::parse(&if typed.contains("://") { typed.to_string() } else { format!("https://{typed}") }).ok()?;
    let secure = match url.scheme() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let place = match url.host()? {
        url::Host::Ipv4(ip) => place_of_v4(ip),
        url::Host::Ipv6(ip) => place_of_v6(ip),
        url::Host::Domain(d) => place_of_name(&d.to_ascii_lowercase()),
    };
    Some(Address { place, secure })
}

fn place_of_v4(ip: Ipv4Addr) -> Place {
    let [a, b, ..] = ip.octets();
    if ip.is_loopback() || ip.is_unspecified() {
        Place::ThisDevice
    } else if a == 100 && (64..128).contains(&b) {
        Place::Vpn
    } else if ip.is_private() || ip.is_link_local() {
        Place::HomeNetwork
    } else {
        Place::Internet
    }
}

fn place_of_v6(ip: Ipv6Addr) -> Place {
    let first = ip.segments()[0];
    if ip.is_loopback() || ip.is_unspecified() {
        Place::ThisDevice
    } else if (first & 0xfe00) == 0xfc00 && first == 0xfd7a {
        // Tailscale's own range (fd7a:115c:a1e0::/48).
        Place::Vpn
    } else if (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80 {
        Place::HomeNetwork
    } else {
        Place::Internet
    }
}

fn place_of_name(name: &str) -> Place {
    let name = name.trim_end_matches('.');
    if name == "localhost" || name.ends_with(".localhost") {
        Place::ThisDevice
    } else if name.ends_with(".ts.net") {
        Place::Vpn
    } else if name.ends_with(".local") || name.ends_with(".lan") || name.ends_with(".home.arpa") || name.ends_with(".internal") || name.ends_with(".home") || !name.contains('.') {
        Place::HomeNetwork
    } else {
        Place::Internet
    }
}

/// What the user should be told about this address.
pub fn advice(a: Address) -> Advice {
    match (a.place, a.secure) {
        (Place::ThisDevice | Place::HomeNetwork, true) => Advice::AwayFromHome,
        (Place::ThisDevice | Place::HomeNetwork, false) => Advice::AwayFromHomeAndPlain,
        (Place::Internet, false) => Advice::Unencrypted,
        (Place::Vpn, _) | (Place::Internet, true) => Advice::None,
    }
}

/// The advice for what is typed in the field; none while it is not an address.
pub fn advice_for(typed: &str) -> Advice {
    classify(typed).map_or(Advice::None, advice)
}

/// What a ping found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Finding {
    /// A Vizamba-compatible server answered and took the login.
    Reached { server: String, version: String, millis: u64 },
    /// A server answered, but did not take the user name or password.
    WrongLogin,
    /// A server answered with another error, in its own words.
    ServerSays(String),
    /// Something answered, but not like a music server (a web page, another program): often a path is missing.
    NotAMusicServer,
    /// The web server answered "not found" (404) or another HTTP error: the address may need a path such as `/navidrome`.
    HttpStatus(u16),
    /// Nothing is listening there, or the name is unknown.
    Unreachable,
    /// It did not answer in time.
    TimedOut,
    /// The certificate of an https address is not trusted (expired, self-signed, the wrong name).
    Certificate,
    /// The address cannot be used as typed, in words.
    BadAddress(String),
    /// Something else went wrong, in words.
    Other(String),
}

impl Finding {
    /// Did something answer at this address (even if it was not a music server or did not take the login)?
    pub fn answered(&self) -> bool {
        matches!(self, Finding::Reached { .. } | Finding::WrongLogin | Finding::ServerSays(_) | Finding::NotAMusicServer | Finding::HttpStatus(_) | Finding::Certificate)
    }

    /// A short, stable name, for the phone's bridge.
    pub fn code(&self) -> &'static str {
        match self {
            Finding::Reached { .. } => "reached",
            Finding::WrongLogin => "wrong-login",
            Finding::ServerSays(_) => "server-says",
            Finding::NotAMusicServer => "not-a-music-server",
            Finding::HttpStatus(_) => "http-status",
            Finding::Unreachable => "unreachable",
            Finding::TimedOut => "timed-out",
            Finding::Certificate => "certificate",
            Finding::BadAddress(_) => "bad-address",
            Finding::Other(_) => "other",
        }
    }
}

/// Sort what a network error says, from its flags and its words. Kept apart from [`find`] so it can be tested without a network.
pub fn find_network(is_timeout: bool, is_connect: bool, status: Option<u16>, words: &str) -> Finding {
    let lower = words.to_ascii_lowercase();
    if lower.contains("certificate") || lower.contains("invalid peer") || lower.contains("unknownissuer") || lower.contains("notvalidforname") || lower.contains("expired") {
        Finding::Certificate
    } else if let Some(code) = status {
        Finding::HttpStatus(code)
    } else if is_timeout {
        Finding::TimedOut
    } else if is_connect {
        Finding::Unreachable
    } else {
        Finding::Other(words.to_string())
    }
}

/// What a ping's answer means. `millis` is how long it took.
pub fn find(result: &Result<ServerInfo>, millis: u64) -> Finding {
    match result {
        Ok(info) => Finding::Reached { server: info.server_type.clone().unwrap_or_else(|| "Subsonic".into()), version: info.server_version.clone().unwrap_or_default(), millis },
        // Subsonic's own codes: 40 wrong user name or password, 41 token authentication not supported for LDAP users.
        Err(Error::Api { code: 40 | 41, .. }) => Finding::WrongLogin,
        Err(Error::Api { message, .. }) => Finding::ServerSays(message.clone()),
        Err(Error::BadResponse(_)) => Finding::NotAMusicServer,
        Err(Error::Storage(words)) => Finding::Other(words.clone()),
        Err(Error::BadAddress(words)) => Finding::BadAddress(words.clone()),
        Err(Error::LocalId) => Finding::Other("that is only on this device".into()),
        Err(Error::Unsupported) => Finding::Other("this server does not offer that".into()),
        Err(Error::Http(e)) => {
            // The address is already stripped of the login by the client; the chain of causes holds the TLS reason.
            let mut words = e.to_string();
            let mut source = std::error::Error::source(e);
            while let Some(cause) = source {
                words.push(' ');
                words.push_str(&cause.to_string());
                source = cause.source();
            }
            find_network(e.is_timeout(), e.is_connect(), e.status().map(|s| s.as_u16()), &words)
        }
    }
}

/// Ping the server of `client` and say what was found.
pub async fn test(client: &crate::subsonic::Client) -> Finding {
    let (took, result) = client.ping_timed().await;
    find(&result, took.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(typed: &str) -> Place {
        classify(typed).unwrap_or_else(|| panic!("{typed} is an address")).place
    }

    #[test]
    fn this_device_the_home_network_a_vpn_and_the_internet_are_told_apart() {
        assert_eq!(place("localhost:4533"), Place::ThisDevice);
        assert_eq!(place("http://127.0.0.1:4533"), Place::ThisDevice);
        assert_eq!(place("http://[::1]:4533"), Place::ThisDevice);
        assert_eq!(place("http://192.168.1.20:4533"), Place::HomeNetwork);
        assert_eq!(place("10.0.0.5"), Place::HomeNetwork);
        assert_eq!(place("172.16.4.2"), Place::HomeNetwork);
        assert_eq!(place("172.32.4.2"), Place::Internet, "172.32 is not private");
        assert_eq!(place("169.254.1.1"), Place::HomeNetwork);
        assert_eq!(place("http://nas"), Place::HomeNetwork, "a name with no dot is a name on the home network");
        assert_eq!(place("http://nas.local:4533"), Place::HomeNetwork);
        assert_eq!(place("music.lan"), Place::HomeNetwork);
        assert_eq!(place("http://[fd12:3456::1]:4533"), Place::HomeNetwork);
        assert_eq!(place("http://100.101.102.103:4533"), Place::Vpn, "Tailscale's range");
        assert_eq!(place("http://100.63.0.1"), Place::Internet, "just below Tailscale's range");
        assert_eq!(place("http://100.128.0.1"), Place::Internet, "just above it");
        assert_eq!(place("https://box.tail1234.ts.net"), Place::Vpn);
        assert_eq!(place("http://[fd7a:115c:a1e0::1]"), Place::Vpn);
        assert_eq!(place("https://music.example.com"), Place::Internet);
        assert_eq!(place("http://93.184.216.34"), Place::Internet);
    }

    #[test]
    fn a_missing_scheme_means_https_and_other_schemes_are_not_addresses() {
        assert_eq!(classify("music.example.com"), Some(Address { place: Place::Internet, secure: true }));
        assert_eq!(classify("  http://nas:4533  "), Some(Address { place: Place::HomeNetwork, secure: false }));
        assert_eq!(classify("ftp://nas"), None);
        assert_eq!(classify(""), None);
        assert_eq!(classify("   "), None);
        assert_eq!(classify("http://"), None);
    }

    #[test]
    fn the_advice_follows_where_the_address_is_and_whether_it_is_encrypted() {
        assert_eq!(advice_for("http://192.168.1.20:4533"), Advice::AwayFromHomeAndPlain);
        assert_eq!(advice_for("https://nas.local"), Advice::AwayFromHome);
        assert_eq!(advice_for("localhost:4533"), Advice::AwayFromHome);
        assert_eq!(advice_for("http://93.184.216.34:4533"), Advice::Unencrypted);
        assert_eq!(advice_for("https://music.example.com"), Advice::None);
        assert_eq!(advice_for("http://100.101.102.103:4533"), Advice::None, "a VPN is already the way in from away, and encrypts");
        assert_eq!(advice_for("music.example.com"), Advice::None);
        assert_eq!(advice_for(""), Advice::None);
        assert_eq!(advice_for("not an address"), Advice::None);
    }

    #[test]
    fn the_advice_for_plain_http_on_the_internet_agrees_with_the_existing_warning() {
        for typed in ["http://music.example.com", "http://93.184.216.34:4533", "http://192.168.1.20", "http://nas", "https://x.example"] {
            assert_eq!(advice_for(typed) == Advice::Unencrypted, crate::net::is_exposed_plain_http(typed), "{typed}");
        }
    }

    fn info() -> ServerInfo {
        ServerInfo { api_version: "1.16.1".into(), server_type: Some("navidrome".into()), server_version: Some("0.60.0".into()), open_subsonic: true }
    }

    #[test]
    fn a_ping_that_worked_says_what_server_it_was() {
        assert_eq!(find(&Ok(info()), 120), Finding::Reached { server: "navidrome".into(), version: "0.60.0".into(), millis: 120 });
        let bare = ServerInfo { api_version: "1.16.1".into(), server_type: None, server_version: None, open_subsonic: false };
        assert_eq!(find(&Ok(bare), 5), Finding::Reached { server: "Subsonic".into(), version: String::new(), millis: 5 });
    }

    #[test]
    fn what_the_server_says_is_sorted() {
        let api = |code: i64, message: &str| Err(Error::Api { code, message: message.into() });
        assert_eq!(find(&api(40, "Wrong username or password"), 1), Finding::WrongLogin);
        assert_eq!(find(&api(41, "Token authentication not supported"), 1), Finding::WrongLogin);
        assert_eq!(find(&api(20, "Incompatible Subsonic REST protocol version"), 1), Finding::ServerSays("Incompatible Subsonic REST protocol version".into()));
        assert_eq!(find(&Err(Error::BadResponse("not a JSON object".into())), 1), Finding::NotAMusicServer);
        assert!(matches!(find(&Err(Error::BadAddress("no".into())), 1), Finding::BadAddress(_)));
        assert!(find(&api(40, "x"), 1).answered());
        assert!(find(&Err(Error::BadResponse("x".into())), 1).answered());
    }

    #[test]
    fn network_trouble_is_sorted_by_its_flags_and_words() {
        assert_eq!(find_network(true, false, None, "operation timed out"), Finding::TimedOut);
        assert_eq!(find_network(false, true, None, "tcp connect error: Connection refused"), Finding::Unreachable);
        assert_eq!(find_network(false, false, Some(404), "HTTP status client error (404 Not Found)"), Finding::HttpStatus(404));
        assert_eq!(find_network(false, true, None, "invalid peer certificate: UnknownIssuer"), Finding::Certificate);
        assert_eq!(find_network(false, false, None, "invalid peer certificate: Expired"), Finding::Certificate);
        assert_eq!(find_network(false, false, None, "something odd"), Finding::Other("something odd".into()));
        assert!(Finding::Certificate.answered() && Finding::HttpStatus(502).answered());
        assert!(!Finding::Unreachable.answered() && !Finding::TimedOut.answered());
    }

    #[tokio::test]
    async fn nothing_listening_is_found_unreachable() {
        // Port 1 on this machine: refused at once.
        let client = crate::subsonic::Client::new("http://127.0.0.1:1", "u", "p").unwrap();
        let found = test(&client).await;
        assert_eq!(found, Finding::Unreachable, "{found:?}");
        assert_eq!(found.code(), "unreachable");
    }
}
