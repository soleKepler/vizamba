//! A pretend UPnP speaker for trying the app without a real one: `cargo run -p vizamba-cast --example fake_renderer`.
//! It listens on this computer only (127.0.0.1), prints the address to give the app in `VIZAMBA_DEBUG_CAST_SSDP`
//! (a debug build then asks that address instead of the network), plays nothing, keeps time like a player would and
//! says on its standard error what it was asked and which address it was told to fetch.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket};

/// Each song "lasts" this long on the pretend speaker, so a queue can be seen moving on.
const SONG_SECS: u64 = 20;

struct Player {
    state: &'static str,
    uri: String,
    /// Where it was when it last changed state, and when.
    base_ms: u64,
    since: Instant,
    volume: u32,
}

impl Player {
    fn position_ms(&self) -> u64 {
        match self.state {
            "PLAYING" => (self.base_ms + self.since.elapsed().as_millis() as u64).min(SONG_SECS * 1000),
            _ => self.base_ms,
        }
    }
    fn settle(&mut self) {
        if self.state == "PLAYING" && self.position_ms() >= SONG_SECS * 1000 {
            (self.state, self.base_ms) = ("STOPPED", SONG_SECS * 1000);
        }
    }
    fn set(&mut self, state: &'static str, base_ms: u64) {
        (self.state, self.base_ms, self.since) = (state, base_ms, Instant::now());
    }
}

fn hms(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

fn parse_hms(t: &str) -> u64 {
    let p: Vec<u64> = t.split(':').filter_map(|x| x.split('.').next()?.parse().ok()).collect();
    if let [h, m, s] = p[..] { (h * 3600 + m * 60 + s) * 1000 } else { 0 }
}

fn arg(body: &str, name: &str) -> String {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    body.split_once(&open).and_then(|(_, r)| r.split_once(&close)).map(|(v, _)| v.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")).unwrap_or_default()
}

#[tokio::main]
async fn main() {
    let player = Arc::new(Mutex::new(Player { state: "NO_MEDIA_PRESENT", uri: String::new(), base_ms: 0, since: Instant::now(), volume: 30 }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let web = listener.local_addr().unwrap();
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    println!("VIZAMBA_DEBUG_CAST_SSDP={}", udp.local_addr().unwrap());
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        while let Ok((n, from)) = udp.recv_from(&mut buf).await {
            if String::from_utf8_lossy(&buf[..n]).starts_with("M-SEARCH") {
                let answer = format!("HTTP/1.1 200 OK\r\nLOCATION: http://{web}/description.xml\r\nST: urn:schemas-upnp-org:device:MediaRenderer:1\r\nUSN: uuid:fake-desk::urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n");
                let _ = udp.send_to(answer.as_bytes(), from).await;
            }
        }
    });
    loop {
        let Ok((mut s, _)) = listener.accept().await else { continue };
        let player = player.clone();
        tokio::spawn(async move {
            let (mut buf, mut chunk) = (Vec::new(), [0u8; 4096]);
            let (head_end, length) = loop {
                let n = s.read(&mut chunk).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..p]).to_ascii_lowercase();
                    break (p + 4, head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0));
                }
            };
            while buf.len() < head_end + length {
                let n = s.read(&mut chunk).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                buf.extend_from_slice(&chunk[..n]);
            }
            let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
            let body = String::from_utf8_lossy(&buf[head_end..]).to_string();
            let answer = if head.starts_with("GET /description.xml") {
                "<?xml version=\"1.0\"?><root xmlns=\"urn:schemas-upnp-org:device-1-0\"><device><deviceType>urn:schemas-upnp-org:device:MediaRenderer:1</deviceType><friendlyName>Pretend speaker</friendlyName><modelName>Fake renderer</modelName><UDN>uuid:fake-desk</UDN><serviceList><service><serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType><controlURL>/rc</controlURL></service><service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/avt</controlURL></service></serviceList></device></root>".to_string()
            } else {
                let line = head.lines().find(|l| l.to_ascii_lowercase().starts_with("soapaction:")).unwrap_or("").to_string();
                let action = line.rsplit('#').next().unwrap_or("").trim_end_matches('"').to_string();
                let service = line.split('"').nth(1).and_then(|s| s.split('#').next()).unwrap_or("").to_string();
                let mut p = player.lock().unwrap();
                p.settle();
                let mut out = String::new();
                let mut field = |k: &str, v: String| out.push_str(&format!("<{k}>{v}</{k}>"));
                match action.as_str() {
                    "SetAVTransportURI" => {
                        p.uri = arg(&body, "CurrentURI");
                        p.set("STOPPED", 0);
                        eprintln!("told to fetch: {}", p.uri);
                    }
                    "Play" => {
                        let at = p.base_ms;
                        p.set("PLAYING", if at >= SONG_SECS * 1000 { 0 } else { at });
                    }
                    "Pause" => {
                        let at = p.position_ms();
                        p.set("PAUSED_PLAYBACK", at);
                    }
                    "Stop" => p.set("STOPPED", 0),
                    "Seek" => {
                        let (to, state) = (parse_hms(&arg(&body, "Target")), p.state);
                        p.set(state, to);
                    }
                    "SetVolume" => p.volume = arg(&body, "DesiredVolume").parse().unwrap_or(0),
                    "GetVolume" => field("CurrentVolume", p.volume.to_string()),
                    "GetMute" => field("CurrentMute", "0".into()),
                    "GetTransportInfo" => field("CurrentTransportState", p.state.to_string()),
                    "GetPositionInfo" => {
                        field("RelTime", hms(p.position_ms()));
                        field("TrackDuration", hms(SONG_SECS * 1000));
                    }
                    _ => {}
                }
                if !matches!(action.as_str(), "GetTransportInfo" | "GetPositionInfo" | "GetVolume" | "GetMute") {
                    eprintln!("{action}");
                }
                format!("<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><u:{action}Response xmlns:u=\"{service}\">{out}</u:{action}Response></s:Body></s:Envelope>")
            };
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).as_bytes()).await;
            let _ = s.shutdown().await;
        });
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}
