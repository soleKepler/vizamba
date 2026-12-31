//! A pretend Cast receiver on this computer (never a real device): TLS with a certificate made on the spot, CASTV2
//! frames, the default media receiver, and the awkward habit real receivers have of reporting the old song's end when a
//! new one is loaded.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustls::pki_types::PrivatePkcs8KeyDer;
use serde_json::{json, Value};
use vizamba_cast::castv2::{frame, take_frames, CastMessage, NS_CONNECTION, NS_HEARTBEAT, NS_MEDIA, NS_RECEIVER};
use vizamba_cast::session::State;
use vizamba_cast::{Kind, Media, Renderer, Session, Target};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;

#[derive(Default)]
struct Receiver {
    /// Everything received: namespace and payload.
    log: Vec<(String, Value)>,
    msid: i64,
    state: String,
    position: f64,
    volume: f64,
    connections: usize,
}

type Shared = Arc<Mutex<Receiver>>;

fn say(namespace: &str, payload: Value) -> Vec<u8> {
    frame(&CastMessage { source: "receiver-0".into(), dest: "sender-0".into(), namespace: namespace.into(), payload: payload.to_string() })
}

fn media_status(r: &Receiver, msid: i64, state: &str, reason: Option<&str>) -> Vec<u8> {
    let mut s = json!({ "mediaSessionId": msid, "playerState": state, "currentTime": r.position, "media": { "duration": 180.0 }, "volume": { "level": r.volume, "muted": false } });
    if let Some(reason) = reason {
        s["idleReason"] = json!(reason);
    }
    say(NS_MEDIA, json!({ "type": "MEDIA_STATUS", "requestId": 0, "status": [s] }))
}

fn receiver_status(r: &Receiver) -> Vec<u8> {
    say(NS_RECEIVER, json!({ "type": "RECEIVER_STATUS", "requestId": 1, "status": { "applications": [{ "appId": "CC1AD845", "transportId": "tr-1", "sessionId": "se-1", "displayName": "Default Media Receiver" }], "volume": { "level": r.volume, "muted": false } } }))
}

async fn start() -> (Shared, SocketAddr, mpsc::UnboundedSender<()>) {
    let key = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![key.cert.der().clone()], PrivatePkcs8KeyDer::from(key.signing_key.serialize_der()).into())
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state: Shared = Arc::new(Mutex::new(Receiver { state: "IDLE".into(), volume: 0.5, ..Default::default() }));
    let (finish_tx, mut finish_rx) = mpsc::unbounded_channel::<()>();
    let shared = state.clone();
    tokio::spawn(async move {
        let Ok((tcp, _)) = listener.accept().await else { return };
        shared.lock().unwrap().connections += 1;
        let Ok(mut tls) = acceptor.accept(tcp).await else { return };
        let (mut buf, mut chunk) = (Vec::new(), vec![0u8; 8192]);
        loop {
            let mut out: Vec<Vec<u8>> = Vec::new();
            tokio::select! {
                n = tls.read(&mut chunk) => {
                    let Ok(n) = n else { return };
                    if n == 0 { return }
                    buf.extend_from_slice(&chunk[..n]);
                    for m in take_frames(&mut buf).unwrap() {
                        let p: Value = serde_json::from_str(&m.payload).unwrap();
                        let kind = p["type"].as_str().unwrap_or("").to_string();
                        let mut r = shared.lock().unwrap();
                        r.log.push((format!("{}>{}", m.dest, m.namespace), p.clone()));
                        match (m.namespace.as_str(), kind.as_str()) {
                            (NS_HEARTBEAT, "PING") => out.push(say(NS_HEARTBEAT, json!({ "type": "PONG" }))),
                            (NS_RECEIVER, "LAUNCH") => out.push(receiver_status(&r)),
                            (NS_RECEIVER, "SET_VOLUME") => {
                                if let Some(l) = p["volume"]["level"].as_f64() { r.volume = l; }
                                out.push(receiver_status(&r));
                            }
                            (NS_MEDIA, "LOAD") => {
                                let old = r.msid;
                                r.msid += 1;
                                r.position = p["currentTime"].as_f64().unwrap_or(0.0);
                                r.state = if p["autoplay"].as_bool() == Some(true) { "PLAYING".into() } else { "PAUSED".into() };
                                if old > 0 {
                                    // The old song is reported finished after the new one was asked for.
                                    out.push(media_status(&r, old, "IDLE", Some("FINISHED")));
                                }
                                out.push(media_status(&r, r.msid, "BUFFERING", None));
                                let (msid, state) = (r.msid, r.state.clone());
                                out.push(media_status(&r, msid, &state, None));
                            }
                            (NS_MEDIA, "PAUSE") => { r.state = "PAUSED".into(); let msid = r.msid; out.push(media_status(&r, msid, "PAUSED", None)); }
                            (NS_MEDIA, "PLAY") => { r.state = "PLAYING".into(); let msid = r.msid; out.push(media_status(&r, msid, "PLAYING", None)); }
                            (NS_MEDIA, "SEEK") => { r.position = p["currentTime"].as_f64().unwrap_or(0.0); let (msid, state) = (r.msid, r.state.clone()); out.push(media_status(&r, msid, &state, None)); }
                            (NS_MEDIA, "STOP") => { r.state = "IDLE".into(); let msid = r.msid; out.push(media_status(&r, msid, "IDLE", Some("CANCELLED"))); }
                            (NS_MEDIA, "GET_STATUS") if r.msid > 0 => { let (msid, state) = (r.msid, r.state.clone()); out.push(media_status(&r, msid, &state, None)); }
                            _ => {}
                        }
                    }
                }
                Some(()) = finish_rx.recv() => {
                    let mut r = shared.lock().unwrap();
                    r.state = "IDLE".into();
                    out.push(media_status(&r, r.msid, "IDLE", Some("FINISHED")));
                }
            }
            for bytes in out {
                if tls.write_all(&bytes).await.is_err() {
                    return;
                }
            }
        }
    });
    (state, addr, finish_tx)
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(12);
    while !ok() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn renderer(addr: SocketAddr) -> Renderer {
    Renderer { id: "cast-1".into(), name: "Test Chromecast".into(), model: "Fake".into(), kind: Kind::Cast, screen: false, target: Target::Cast { addr } }
}

fn song(url: &str) -> Media {
    Media { url: url.into(), mime: "audio/flac".into(), title: "Song".into(), artist: "Ana".into(), album: "Album".into(), art_url: Some("http://nas/cover".into()), duration_ms: Some(180_000) }
}

#[tokio::test]
async fn casting_a_queue_of_two_songs_ends_each_once() {
    let (rx, addr, finish) = start().await;
    let session = Session::connect(&renderer(addr)).await.expect("connect and launch");
    // (The last frame of the handshake may still be on its way.)
    until("the app's transport to be connected", || rx.lock().unwrap().log.iter().any(|(k, _)| k == &format!("tr-1>{NS_CONNECTION}"))).await;
    {
        let r = rx.lock().unwrap();
        let kinds: Vec<_> = r.log.iter().map(|(k, p)| format!("{k}:{}", p["type"].as_str().unwrap_or(""))).collect();
        assert_eq!(kinds[0], format!("receiver-0>{NS_CONNECTION}:CONNECT"));
        assert!(kinds.contains(&format!("receiver-0>{NS_RECEIVER}:LAUNCH")));
        assert_eq!(r.log.iter().find(|(_, p)| p["type"] == "LAUNCH").unwrap().1["appId"], "CC1AD845");
        assert!(kinds.contains(&format!("tr-1>{NS_CONNECTION}:CONNECT")), "the app's transport is connected too: {kinds:?}");
        assert_eq!(r.connections, 1);
    }
    let url_a = "http://192.168.1.5:4533/rest/stream?id=a&u=me&t=tok&s=salt";
    session.load(song(url_a), 0, true);
    until("the song to play", || session.status().state == State::Playing).await;
    {
        let r = rx.lock().unwrap();
        let load = &r.log.iter().find(|(_, p)| p["type"] == "LOAD").unwrap().1;
        assert_eq!(load["media"]["contentId"], url_a);
        assert_eq!(load["media"]["contentType"], "audio/flac");
        assert_eq!(load["sessionId"], "se-1");
        assert_eq!(load["media"]["metadata"]["title"], "Song");
        assert!(r.log.iter().any(|(k, _)| k == &format!("tr-1>{NS_MEDIA}")), "media commands go to the app's transport");
    }
    assert_eq!(session.status().duration_ms, Some(180_000));
    // Pause, seek and play are sent to the app, with its media session.
    session.pause();
    until("pause", || rx.lock().unwrap().state == "PAUSED").await;
    session.seek(95_500);
    until("seek", || rx.lock().unwrap().position == 95.5).await;
    session.play();
    until("play", || rx.lock().unwrap().state == "PLAYING").await;
    {
        let r = rx.lock().unwrap();
        let seek = &r.log.iter().find(|(_, p)| p["type"] == "SEEK").unwrap().1;
        assert_eq!(seek["mediaSessionId"], 1);
    }
    // The volume belongs to the device and is read back.
    session.set_volume(0.8);
    until("volume", || (rx.lock().unwrap().volume - 0.8).abs() < 1e-6).await;
    until("the volume to be read back", || session.status().volume.is_some_and(|v| (v - 0.8).abs() < 1e-3)).await;
    // The first song ends: told once.
    tokio::time::sleep(Duration::from_millis(3200)).await;
    finish.send(()).unwrap();
    until("the end", || session.take_ended()).await;
    assert!(!session.take_ended());
    // The second song: the device reports the first one finished again right after the new load. That must not end it.
    session.load(song("http://192.168.1.5:4533/rest/stream?id=b"), 0, true);
    until("the second song to play", || session.status().state == State::Playing).await;
    tokio::time::sleep(Duration::from_millis(4200)).await;
    assert!(!session.take_ended(), "the old song's end is not the new song's");
    assert_eq!(session.status().state, State::Playing);
    finish.send(()).unwrap();
    until("the second end", || session.take_ended()).await;
    assert!(!session.take_ended());
    // Stopping tells the app to close.
    drop(session);
    until("the app to be closed", || rx.lock().unwrap().log.iter().any(|(k, p)| k == &format!("receiver-0>{NS_RECEIVER}") && p["type"] == "STOP")).await;
}

#[tokio::test]
async fn a_device_that_is_not_there_gives_words_not_a_hang() {
    // A port nobody listens on.
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    drop(l);
    let started = Instant::now();
    let Err(e) = Session::connect(&renderer(addr)).await else { panic!("connected to nothing") };
    assert!(e.0.contains("could not be reached") || e.0.contains("did not answer"), "{e}");
    assert!(started.elapsed() < Duration::from_secs(8));
}
