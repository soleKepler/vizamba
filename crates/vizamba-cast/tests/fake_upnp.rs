//! A pretend UPnP MediaRenderer on this computer (never a real device): it answers an SSDP search, serves its
//! description, and keeps the state of a transport, so the whole path from discovery to the end of a song is exercised.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vizamba_cast::{didl, ssdp, Kind, Media, Session, Target};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket};

#[derive(Default)]
struct Device {
    uri: String,
    metadata: String,
    state: String,
    position_ms: u64,
    volume: u32,
    /// Every SOAP action received, in order.
    actions: Vec<String>,
    /// Every argument of the last call of each action.
    args: HashMap<String, HashMap<String, String>>,
    /// The web server's task: ending it makes the speaker unreachable.
    web: Option<tokio::task::JoinHandle<()>>,
}

type Shared = Arc<Mutex<Device>>;

const DESCRIPTION: &str = r#"<?xml version="1.0"?><root xmlns="urn:schemas-upnp-org:device-1-0"><device><deviceType>urn:schemas-upnp-org:device:MediaRenderer:1</deviceType><friendlyName>Test speaker</friendlyName><modelName>Fake</modelName><UDN>uuid:fake-1</UDN><serviceList><service><serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType><controlURL>/rc</controlURL></service><service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>/avt</controlURL></service></serviceList></device></root>"#;

fn arg(body: &str, name: &str) -> String {
    let doc = roxmltree::Document::parse(body).unwrap();
    doc.descendants().find(|n| n.is_element() && n.tag_name().name() == name).and_then(|n| n.text()).unwrap_or("").to_string()
}

fn reply(action: &str, service: &str, fields: &[(&str, String)]) -> String {
    let inner: String = fields.iter().map(|(k, v)| format!("<{k}>{}</{k}>", didl::escape(v))).collect();
    format!("<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Body><u:{action}Response xmlns:u=\"{service}\">{inner}</u:{action}Response></s:Body></s:Envelope>")
}

async fn http(listener: TcpListener, dev: Shared) {
    loop {
        let Ok((mut s, _)) = listener.accept().await else { return };
        let dev = dev.clone();
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let (head_end, length) = loop {
                let n = s.read(&mut chunk).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                buf.extend_from_slice(&chunk[..n]);
                if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..p]).to_ascii_lowercase();
                    let length = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(0);
                    break (p + 4, length);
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
                DESCRIPTION.to_string()
            } else if head.starts_with("GET /test/finish") {
                let mut d = dev.lock().unwrap();
                d.state = "STOPPED".into();
                String::new()
            } else {
                let action_line = head.lines().find(|l| l.to_ascii_lowercase().starts_with("soapaction:")).unwrap_or("").to_string();
                let action = action_line.rsplit('#').next().unwrap_or("").trim_end_matches('"').to_string();
                let service = action_line.split('"').nth(1).and_then(|s| s.split('#').next()).unwrap_or("").to_string();
                let mut d = dev.lock().unwrap();
                d.actions.push(action.clone());
                let doc = roxmltree::Document::parse(&body).unwrap();
                let args: HashMap<String, String> = doc.descendants().find(|n| n.is_element() && n.tag_name().name() == action).map(|n| n.children().filter(|c| c.is_element()).map(|c| (c.tag_name().name().to_string(), c.text().unwrap_or("").to_string())).collect()).unwrap_or_default();
                d.args.insert(action.clone(), args);
                match action.as_str() {
                    "SetAVTransportURI" => {
                        d.uri = arg(&body, "CurrentURI");
                        d.metadata = arg(&body, "CurrentURIMetaData");
                        d.state = "STOPPED".into();
                        d.position_ms = 0;
                        reply(&action, &service, &[])
                    }
                    "Play" => {
                        d.state = "PLAYING".into();
                        reply(&action, &service, &[])
                    }
                    "Pause" => {
                        d.state = "PAUSED_PLAYBACK".into();
                        reply(&action, &service, &[])
                    }
                    "Stop" => {
                        d.state = "STOPPED".into();
                        reply(&action, &service, &[])
                    }
                    "Seek" => {
                        d.position_ms = didl::parse_hms(&arg(&body, "Target")).unwrap_or(0);
                        reply(&action, &service, &[])
                    }
                    "SetVolume" => {
                        d.volume = arg(&body, "DesiredVolume").parse().unwrap_or(0);
                        reply(&action, &service, &[])
                    }
                    "GetVolume" => reply(&action, &service, &[("CurrentVolume", d.volume.to_string())]),
                    "GetMute" => reply(&action, &service, &[("CurrentMute", "0".into())]),
                    "GetTransportInfo" => reply(&action, &service, &[("CurrentTransportState", d.state.clone()), ("CurrentTransportStatus", "OK".into()), ("CurrentSpeed", "1".into())]),
                    "GetPositionInfo" => reply(&action, &service, &[("RelTime", didl::hms(d.position_ms)), ("TrackDuration", "0:03:00".into())]),
                    _ => String::new(),
                }
            };
            let status = if answer.is_empty() && !head.starts_with("GET /test") { "500 Internal Server Error" } else { "200 OK" };
            let _ = s.write_all(format!("HTTP/1.1 {status}\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).as_bytes()).await;
            let _ = s.shutdown().await;
        });
    }
}

/// Starts the fake: its web address and its SSDP responder.
async fn start() -> (Shared, SocketAddr, SocketAddr) {
    let dev: Shared = Arc::new(Mutex::new(Device { state: "NO_MEDIA_PRESENT".into(), volume: 40, ..Default::default() }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let web = listener.local_addr().unwrap();
    let web_task = tokio::spawn(http(listener, dev.clone()));
    dev.lock().unwrap().web = Some(web_task);
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let ssdp_addr = udp.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        while let Ok((n, from)) = udp.recv_from(&mut buf).await {
            if String::from_utf8_lossy(&buf[..n]).starts_with("M-SEARCH") {
                let answer = format!("HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nLOCATION: http://{web}/description.xml\r\nST: {}\r\nUSN: uuid:fake-1::{}\r\n\r\n", ssdp::RENDERER_TARGET, ssdp::RENDERER_TARGET);
                // A device that answers from another address than the description's must not be believed: that one is
                // made by the second test below.
                let _ = udp.send_to(answer.as_bytes(), from).await;
            }
        }
    });
    (dev, web, ssdp_addr)
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(12);
    while !ok() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn song(url: &str) -> Media {
    Media { url: url.into(), mime: "audio/mpeg".into(), title: "Song & more".into(), artist: "Ana".into(), album: "Album".into(), art_url: None, duration_ms: Some(180_000) }
}

#[tokio::test]
async fn a_search_finds_the_renderer_and_its_controls() {
    let (_dev, web, ssdp_addr) = start().await;
    let found = ssdp::discover(ssdp_addr, Duration::from_millis(900)).await;
    assert_eq!(found.len(), 1, "{found:?}");
    let r = &found[0];
    assert_eq!((r.name.as_str(), r.id.as_str(), r.kind), ("Test speaker", "fake-1", Kind::Upnp));
    assert_eq!(r.target, Target::Upnp { transport: format!("http://{web}/avt"), rendering: Some(format!("http://{web}/rc")) });
}

#[tokio::test]
async fn a_description_from_another_address_than_the_answer_is_not_believed() {
    let (_dev, web, _) = start().await;
    // An impostor answers for the fake's description but from its own socket on another loopback port: same IP here, so
    // the check on the host is exercised with a fake that names a different host.
    let impostor = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let at = impostor.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        if let Ok((_, from)) = impostor.recv_from(&mut buf).await {
            let answer = format!("HTTP/1.1 200 OK\r\nLOCATION: http://10.255.255.1:{}/description.xml\r\nST: x\r\n\r\n", web.port());
            let _ = impostor.send_to(answer.as_bytes(), from).await;
        }
    });
    assert!(ssdp::discover(at, Duration::from_millis(700)).await.is_empty());
}

#[tokio::test]
async fn a_song_is_sent_played_followed_and_its_end_is_seen_once() {
    let (dev, _web, ssdp_addr) = start().await;
    let renderer = ssdp::discover(ssdp_addr, Duration::from_millis(900)).await.remove(0);
    let session = Session::connect(&renderer).await.expect("connect");
    let url = "http://192.168.1.5:4533/rest/stream?id=a&u=me&t=tok&s=salt";
    session.load(song(url), 0, true);
    until("the speaker to play", || dev.lock().unwrap().state == "PLAYING").await;
    {
        let d = dev.lock().unwrap();
        assert_eq!(d.uri, url, "the address arrives with its ampersands");
        assert_eq!(&d.actions[..2], ["SetAVTransportURI", "Play"]);
        assert!(d.metadata.contains("Song &amp; more") && d.metadata.contains("<upnp:artist>Ana</upnp:artist>"), "{}", d.metadata);
    }
    until("the status to say playing", || session.status().state == vizamba_cast::session::State::Playing).await;
    // The position and duration follow the speaker.
    dev.lock().unwrap().position_ms = 42_000;
    until("the position", || session.status().position_ms >= 42_000).await;
    assert_eq!(session.status().duration_ms, Some(180_000));
    // Volume goes to the speaker, and what it reports is read back.
    session.set_volume(0.75);
    until("the volume", || dev.lock().unwrap().volume == 75).await;
    // Pause and play drive it; seeking sends the time.
    session.pause();
    until("pause", || dev.lock().unwrap().state == "PAUSED_PLAYBACK").await;
    session.seek(90_000);
    until("seek", || dev.lock().unwrap().position_ms == 90_000).await;
    session.play();
    until("play again", || dev.lock().unwrap().state == "PLAYING").await;
    assert!(!session.take_ended(), "nothing has ended yet");
    // The song ends by itself on the speaker.
    {
        let mut d = dev.lock().unwrap();
        d.state = "STOPPED".into();
    }
    until("the end", || session.take_ended()).await;
    assert!(!session.take_ended(), "an end is told once");
    assert_eq!(session.status().state, vizamba_cast::session::State::Stopped);
    // The next song: the speaker still says STOPPED until it starts it, which must not count as an end.
    session.load(song("http://192.168.1.5:4533/rest/stream?id=b"), 0, true);
    until("the second song to play", || dev.lock().unwrap().uri.ends_with("id=b") && dev.lock().unwrap().state == "PLAYING").await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!session.take_ended());
    // Stopping from here is not an end either.
    session.stop();
    until("stop", || dev.lock().unwrap().state == "STOPPED").await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!session.take_ended());
}

#[tokio::test]
async fn a_speaker_that_goes_quiet_is_reported_lost_and_a_refusal_is_said() {
    let (dev, _web, ssdp_addr) = start().await;
    let renderer = ssdp::discover(ssdp_addr, Duration::from_millis(900)).await.remove(0);
    let session = Session::connect(&renderer).await.unwrap();
    session.load(song("http://192.168.1.5/x"), 0, true);
    until("the song", || dev.lock().unwrap().state == "PLAYING").await;
    assert!(!session.status().lost);
    // An action the fake does not know is refused with status 500: the program says so in words, once.
    session.set_muted(true);
    until("the refusal", || session.status().error.is_some()).await;
    let words = session.take_error().unwrap();
    assert!(words.contains("speaker"), "{words}");
    assert!(session.take_error().is_none());
    // The speaker goes away.
    dev.lock().unwrap().web.take().unwrap().abort();
    until("the speaker to be taken for gone", || session.status().lost).await;
}
