//! SSDP: one `M-SEARCH` for MediaRenderers, and reading what answers.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use tokio::net::UdpSocket;

use crate::{upnp, Renderer};

/// The multicast address and port every UPnP device listens on.
pub const MULTICAST: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(239, 255, 255, 250)), 1900);
pub const RENDERER_TARGET: &str = "urn:schemas-upnp-org:device:MediaRenderer:1";
/// The most answers one search takes: each is followed by a fetch, and any device on the network can send them.
const ANSWERS_MAX: usize = 64;
/// The most datagram bytes read (answers are a few hundred).
const DATAGRAM_MAX: usize = 4096;
/// The longest description file read.
const DESCRIPTION_MAX: usize = 256 * 1024;

/// The `M-SEARCH` request for `target`.
pub fn search_request(target: &str, mx: u8) -> String {
    format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: {mx}\r\nST: {target}\r\nUSER-AGENT: Vizamba\r\n\r\n")
}

/// What a device answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub location: String,
    pub target: String,
    pub usn: String,
}

/// Reads an SSDP answer (`HTTP/1.1 200 OK` with headers). Anything else (a request, a notification, noise) gives none.
pub fn parse_answer(datagram: &[u8]) -> Option<Answer> {
    let text = std::str::from_utf8(datagram).ok()?;
    let mut lines = text.split("\r\n");
    let status = lines.next()?;
    if !status.starts_with("HTTP/1.1 200") && !status.starts_with("HTTP/1.0 200") {
        return None;
    }
    let (mut location, mut target, mut usn) = (None, String::new(), String::new());
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "location" => location = Some(value.to_string()),
            "st" => target = value.to_string(),
            "usn" => usn = value.to_string(),
            _ => {}
        }
    }
    Some(Answer { location: location?, target, usn })
}

/// Sends the search to `to` and gathers answers for `listen`. Each is given with the address it came from.
pub async fn search(to: SocketAddr, target: &str, listen: Duration) -> Vec<(IpAddr, Answer)> {
    let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await else { return Vec::new() };
    let _ = socket.set_multicast_ttl_v4(2);
    let request = search_request(target, listen.as_secs().clamp(1, 5) as u8);
    // Datagrams get lost: ask twice.
    let _ = socket.send_to(request.as_bytes(), to).await;
    let deadline = Instant::now() + listen;
    let mut second = Some(Instant::now() + listen / 3);
    let mut found = Vec::new();
    let mut buf = vec![0u8; DATAGRAM_MAX];
    loop {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        if second.is_some_and(|at| now >= at) {
            second = None;
            let _ = socket.send_to(request.as_bytes(), to).await;
        }
        let wait = (deadline - now).min(Duration::from_millis(250));
        if let Ok(Ok((n, from))) = tokio::time::timeout(wait, socket.recv_from(&mut buf)).await {
            if let Some(answer) = parse_answer(&buf[..n]) {
                // Devices answer more than once: a repeat takes no place.
                let new = !found.iter().any(|(ip, a): &(IpAddr, Answer)| *ip == from.ip() && a.location == answer.location);
                if new && found.len() < ANSWERS_MAX {
                    found.push((from.ip(), answer));
                }
            }
        }
    }
    found
}

/// Looks for MediaRenderers: the search, then each answer's description file. A description is only believed when it is
/// on the address the answer came from (a device cannot send us to fetch from somewhere else).
pub async fn discover(to: SocketAddr, listen: Duration) -> Vec<Renderer> {
    let answers = search(to, RENDERER_TARGET, listen).await;
    let Ok(http) = reqwest::Client::builder().timeout(Duration::from_secs(4)).redirect(reqwest::redirect::Policy::none()).build() else { return Vec::new() };
    let mut seen = HashSet::new();
    let mut fetches = Vec::new();
    for (from, answer) in answers {
        if !seen.insert(answer.location.clone()) {
            continue;
        }
        let Ok(url) = url::Url::parse(&answer.location) else { continue };
        if url.scheme() != "http" || url.host_str().and_then(|h| h.parse::<IpAddr>().ok()) != Some(from) {
            continue;
        }
        let http = http.clone();
        fetches.push(tokio::spawn(async move {
            let xml = fetch_limited(&http, url.as_str()).await?;
            upnp::parse_description(&xml, &url)
        }));
    }
    let mut found = Vec::new();
    for f in fetches {
        if let Ok(Some(r)) = f.await {
            found.push(r);
        }
    }
    found
}

/// A text file, at most `DESCRIPTION_MAX` bytes.
pub(crate) async fn fetch_limited(http: &reqwest::Client, url: &str) -> Option<String> {
    let mut resp = http.get(url).send().await.ok()?.error_for_status().ok()?;
    let mut body = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > DESCRIPTION_MAX {
            return None;
        }
    }
    String::from_utf8(body).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nEXT:\r\nLOCATION: http://192.168.1.30:49152/description.xml\r\nSERVER: Linux/5.4 UPnP/1.0 gmrender/0.1\r\nST: urn:schemas-upnp-org:device:MediaRenderer:1\r\nUSN: uuid:5f9ec1b3-ed59-1900-4530-00a0deb0b777::urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n";

    #[test]
    fn the_request_asks_for_media_renderers() {
        let r = search_request(RENDERER_TARGET, 2);
        assert!(r.starts_with("M-SEARCH * HTTP/1.1\r\n"));
        assert!(r.contains("MAN: \"ssdp:discover\"\r\n"));
        assert!(r.contains("ST: urn:schemas-upnp-org:device:MediaRenderer:1\r\n"));
        assert!(r.ends_with("\r\n\r\n"));
    }

    #[test]
    fn an_answer_is_read_with_any_header_case() {
        let a = parse_answer(ANSWER.as_bytes()).expect("answer");
        assert_eq!(a.location, "http://192.168.1.30:49152/description.xml");
        assert_eq!(a.target, RENDERER_TARGET);
        assert!(a.usn.starts_with("uuid:5f9ec1b3"));
        let lower = ANSWER.replace("LOCATION", "location").replace("ST:", "st:");
        assert_eq!(parse_answer(lower.as_bytes()).unwrap().location, a.location);
    }

    #[test]
    fn requests_notifications_and_noise_are_not_answers() {
        assert!(parse_answer(search_request(RENDERER_TARGET, 2).as_bytes()).is_none());
        assert!(parse_answer(b"NOTIFY * HTTP/1.1\r\nLOCATION: http://x/\r\n\r\n").is_none());
        assert!(parse_answer(&[0xff, 0xfe, 0x00]).is_none());
        assert!(parse_answer(b"HTTP/1.1 200 OK\r\nST: x\r\n\r\n").is_none(), "no location");
    }

    #[tokio::test]
    async fn a_device_that_floods_the_search_is_not_followed_without_end() {
        let device = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let to = device.local_addr().unwrap();
        let flood = tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            let Ok((_, from)) = device.recv_from(&mut buf).await else { return };
            for i in 0..ANSWERS_MAX * 3 {
                let answer = format!("HTTP/1.1 200 OK\r\nLOCATION: http://127.0.0.1:1/{i}.xml\r\nST: x\r\n\r\n");
                // Devices repeat themselves: each answer three times, and it must count once.
                for _ in 0..3 {
                    let _ = device.send_to(answer.as_bytes(), from).await;
                }
                if i % 8 == 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
                }
            }
        });
        let found = search(to, RENDERER_TARGET, std::time::Duration::from_millis(600)).await;
        let _ = flood.await;
        assert_eq!(found.len(), ANSWERS_MAX);
        let distinct: std::collections::HashSet<&str> = found.iter().map(|(_, a)| a.location.as_str()).collect();
        assert_eq!(distinct.len(), ANSWERS_MAX, "a repeated answer took a place");
    }
}
