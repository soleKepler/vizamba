//! Finding Google Cast devices: DNS-SD browsing for `_googlecast._tcp`, and reading what a device says about itself.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};

use crate::{clean_name, Kind, Renderer, Target};

pub const SERVICE: &str = "_googlecast._tcp.local.";
/// The capability bit for "can show video" in the `ca` record.
const VIDEO_OUT: u32 = 1;
/// The capability bit for "can play audio" in the `ca` record.
const AUDIO_OUT: u32 = 4;

/// A device from what it published: its address and port, and the text records (`id`, `fn` friendly name, `md` model,
/// `ca` capabilities). A device that cannot play audio is not offered.
pub fn renderer_from_records(ip: Ipv4Addr, port: u16, record: impl Fn(&str) -> Option<String>) -> Option<Renderer> {
    let id = record("id").filter(|i| !i.is_empty())?;
    let capabilities = record("ca").and_then(|c| c.trim().parse::<u32>().ok());
    if capabilities.is_some_and(|c| c & AUDIO_OUT == 0) {
        return None;
    }
    let model = record("md").map(|m| clean_name(&m)).unwrap_or_default();
    let name = record("fn").map(|n| clean_name(&n)).filter(|n| !n.is_empty()).unwrap_or_else(|| if model.is_empty() { "Chromecast".to_string() } else { model.clone() });
    Some(Renderer {
        id,
        name,
        model,
        kind: Kind::Cast,
        screen: capabilities.is_some_and(|c| c & VIDEO_OUT != 0),
        target: Target::Cast { addr: SocketAddr::new(IpAddr::V4(ip), if port == 0 { 8009 } else { port }) },
    })
}

/// Browses for `listen` and gives every Cast device that answered. Blocks (run it with `spawn_blocking`).
pub fn discover(listen: Duration) -> Vec<Renderer> {
    let Ok(daemon) = ServiceDaemon::new() else { return Vec::new() };
    let Ok(events) = daemon.browse(SERVICE) else {
        let _ = daemon.shutdown();
        return Vec::new();
    };
    let deadline = Instant::now() + listen;
    let mut found: Vec<Renderer> = Vec::new();
    while let Some(wait) = deadline.checked_duration_since(Instant::now()) {
        match events.recv_timeout(wait) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let Some(ip) = info.get_addresses_v4().into_iter().next() else { continue };
                let record = |key: &str| info.get_property_val_str(key).map(str::to_string);
                if let Some(r) = renderer_from_records(ip, info.get_port(), record) {
                    if !found.iter().any(|f| f.id == r.id) {
                        found.push(r);
                    }
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = daemon.shutdown();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string())
    }

    #[test]
    fn a_chromecast_is_read_from_its_records() {
        let pairs = [("id", "0123456789abcdef0123456789abcdef"), ("fn", "Living Room TV"), ("md", "Chromecast"), ("ca", "201221"), ("ve", "05")];
        let r = renderer_from_records(Ipv4Addr::new(192, 168, 1, 50), 8009, records(&pairs)).expect("device");
        assert_eq!(r.name, "Living Room TV");
        assert_eq!(r.model, "Chromecast");
        assert_eq!(r.kind, Kind::Cast);
        assert!(r.screen, "bit 0 of ca is video out");
        assert_eq!(r.target, Target::Cast { addr: "192.168.1.50:8009".parse().unwrap() });
    }

    #[test]
    fn an_audio_only_device_has_no_screen_and_a_port_comes_from_the_record() {
        let pairs = [("id", "abc"), ("fn", "Kitchen speaker"), ("md", "Google Home Mini"), ("ca", "199172")];
        let r = renderer_from_records(Ipv4Addr::new(10, 0, 0, 7), 8010, records(&pairs)).expect("device");
        assert!(!r.screen);
        assert_eq!(r.target, Target::Cast { addr: "10.0.0.7:8010".parse().unwrap() });
    }

    #[test]
    fn devices_without_audio_or_an_id_are_left_out_and_names_fall_back() {
        assert!(renderer_from_records(Ipv4Addr::LOCALHOST, 8009, records(&[("id", "x"), ("ca", "2")])).is_none(), "ca without the audio bit");
        assert!(renderer_from_records(Ipv4Addr::LOCALHOST, 8009, records(&[("fn", "No id")])).is_none());
        let r = renderer_from_records(Ipv4Addr::LOCALHOST, 0, records(&[("id", "x"), ("md", "Nest Audio")])).unwrap();
        assert_eq!((r.name.as_str(), r.target), ("Nest Audio", Target::Cast { addr: "127.0.0.1:8009".parse().unwrap() }));
    }
}
