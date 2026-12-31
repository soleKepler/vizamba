//! Google Cast (CASTV2): length-prefixed protobuf frames with JSON inside, over TLS on the device's port (8009).
//!
//! A sender opens a connection, says `CONNECT` to `receiver-0`, asks it to `LAUNCH` the default media receiver, says
//! `CONNECT` to that app's transport, and then sends media commands (`LOAD`, `PLAY`, `PAUSE`, `SEEK`, `STOP`) to the
//! transport and volume to `receiver-0`. A `PING` every few seconds is answered with `PONG` and the other way round.
//!
//! The device's certificate is not checked: it is signed by a certificate authority that only Google's own senders know,
//! and the connection is only ever made to an address found on the local network, to hand it a song's address.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use tokio_rustls::TlsConnector;

use crate::session::{Observed, Raw};
use crate::{err, Error, Media, Result};

pub const SENDER: &str = "sender-0";
pub const RECEIVER: &str = "receiver-0";
pub const NS_CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
pub const NS_HEARTBEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
pub const NS_RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
pub const NS_MEDIA: &str = "urn:x-cast:com.google.cast.media";
/// The default media receiver: plays an address it is given, with no app of its own to install.
pub const DEFAULT_MEDIA_RECEIVER: &str = "CC1AD845";
/// The largest frame the protocol allows.
const FRAME_MAX: usize = 65_536;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(15);
const PING_EVERY: Duration = Duration::from_secs(5);
/// A device silent for this long is taken for gone.
const SILENT_FOR: Duration = Duration::from_secs(20);

/// One message: who from, who to, which conversation, and its JSON text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastMessage {
    pub source: String,
    pub dest: String,
    pub namespace: String,
    pub payload: String,
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_text(out: &mut Vec<u8>, field: u8, text: &str) {
    out.push(field << 3 | 2);
    put_varint(out, text.len() as u64);
    out.extend_from_slice(text.as_bytes());
}

/// The protobuf body of a message: `protocol_version = CASTV2_1_0 (0)`, source, destination, namespace,
/// `payload_type = STRING (0)` and the text.
pub fn encode(m: &CastMessage) -> Vec<u8> {
    let mut out = vec![1 << 3, 0];
    put_text(&mut out, 2, &m.source);
    put_text(&mut out, 3, &m.dest);
    put_text(&mut out, 4, &m.namespace);
    out.extend_from_slice(&[5 << 3, 0]);
    put_text(&mut out, 6, &m.payload);
    out
}

/// The wire frame: four bytes of length (big end first), then the body.
pub fn frame(m: &CastMessage) -> Vec<u8> {
    let body = encode(m);
    let mut out = (body.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&body);
    out
}

fn read_varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..70).step_by(7) {
        let byte = *b.get(*at)?;
        *at += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Reads a protobuf body. Binary payloads (`payload_type` 1) and unknown fields are skipped; none for damaged data.
pub fn decode(b: &[u8]) -> Option<CastMessage> {
    let (mut source, mut dest, mut namespace, mut payload) = (None, None, None, None);
    let mut at = 0;
    while at < b.len() {
        let tag = read_varint(b, &mut at)?;
        let (field, wire) = (tag >> 3, tag & 7);
        match wire {
            0 => {
                read_varint(b, &mut at)?;
            }
            1 => at = at.checked_add(8).filter(|e| *e <= b.len())?,
            5 => at = at.checked_add(4).filter(|e| *e <= b.len())?,
            2 => {
                let len = usize::try_from(read_varint(b, &mut at)?).ok()?;
                let end = at.checked_add(len).filter(|e| *e <= b.len())?;
                let piece = &b[at..end];
                at = end;
                let text = || std::str::from_utf8(piece).ok().map(str::to_string);
                match field {
                    2 => source = text(),
                    3 => dest = text(),
                    4 => namespace = text(),
                    6 => payload = text(),
                    _ => {}
                }
            }
            _ => return None,
        }
    }
    Some(CastMessage { source: source?, dest: dest?, namespace: namespace?, payload: payload.unwrap_or_default() })
}

/// Splits complete frames off the front of `buf`; the rest waits for more bytes. `Err` when a frame is too large.
pub fn take_frames(buf: &mut Vec<u8>) -> Result<Vec<CastMessage>> {
    let mut out = Vec::new();
    while let Some(len) = buf.get(..4).map(|h| u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize) {
        if len > FRAME_MAX {
            return err("The device sent something that is not Cast.");
        }
        if buf.len() < 4 + len {
            break;
        }
        let body: Vec<u8> = buf.drain(..4 + len).skip(4).collect();
        if let Some(m) = decode(&body) {
            out.push(m);
        }
    }
    Ok(out)
}

fn message(dest: &str, namespace: &str, payload: Value) -> CastMessage {
    CastMessage { source: SENDER.into(), dest: dest.into(), namespace: namespace.into(), payload: payload.to_string() }
}

/// The `LOAD` request for a song. `request_id` and `session_id` come from the conversation.
pub fn load_payload(request_id: u32, session_id: &str, media: &Media, start_ms: u64, autoplay: bool) -> Value {
    let mut metadata = json!({ "metadataType": 3, "title": media.title });
    if !media.artist.is_empty() {
        metadata["artist"] = json!(media.artist);
    }
    if !media.album.is_empty() {
        metadata["albumName"] = json!(media.album);
    }
    if let Some(art) = &media.art_url {
        metadata["images"] = json!([{ "url": art }]);
    }
    let mut item = json!({ "contentId": media.url, "contentType": media.mime, "streamType": "BUFFERED", "metadata": metadata });
    if let Some(ms) = media.duration_ms {
        item["duration"] = json!(ms as f64 / 1000.0);
    }
    json!({ "type": "LOAD", "requestId": request_id, "sessionId": session_id, "media": item, "autoplay": autoplay, "currentTime": start_ms as f64 / 1000.0 })
}

/// What the device said about the media, from a `MEDIA_STATUS` payload: the entry, if there is one.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaStatus {
    pub media_session_id: i64,
    pub state: Option<Raw>,
    /// A finished song, or one that failed.
    pub failed: bool,
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    pub volume: Option<f32>,
    pub muted: Option<bool>,
}

pub fn parse_media_status(payload: &Value) -> Option<MediaStatus> {
    let s = payload.get("status")?.as_array()?.first()?;
    let msid = s.get("mediaSessionId")?.as_i64()?;
    let (mut state, mut failed) = (None, false);
    match s.get("playerState").and_then(Value::as_str) {
        Some("PLAYING") => state = Some(Raw::Playing),
        Some("PAUSED") => state = Some(Raw::Paused),
        Some("BUFFERING" | "LOADING") => state = Some(Raw::Loading),
        Some("IDLE") => match s.get("idleReason").and_then(Value::as_str) {
            Some("FINISHED") => state = Some(Raw::Stopped),
            Some("ERROR") => (state, failed) = (Some(Raw::Stopped), true),
            // Cancelled or interrupted: another load took its place. Idle with no reason says nothing.
            _ => {}
        },
        _ => {}
    }
    let ms = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|f| f.is_finite() && *f >= 0.0).map(|f| (f * 1000.0).round() as u64);
    Some(MediaStatus {
        media_session_id: msid,
        state,
        failed,
        position_ms: ms(s.get("currentTime")),
        duration_ms: ms(s.get("media").and_then(|m| m.get("duration"))),
        volume: s.get("volume").and_then(volume_level),
        muted: s.get("volume").and_then(|v| v.get("muted")).and_then(Value::as_bool),
    })
}

/// The level a `volume` object names, on the scale of 0 to 1 whatever the device says.
fn volume_level(volume: &Value) -> Option<f32> {
    volume.get("level").and_then(Value::as_f64).filter(|l| l.is_finite()).map(|l| l.clamp(0.0, 1.0) as f32)
}

/// Reads a `RECEIVER_STATUS`: the running default media receiver's transport and session ids, and the volume.
pub fn parse_receiver_status(payload: &Value) -> (Option<(String, String)>, Option<f32>, Option<bool>) {
    let status = payload.get("status");
    let app = status
        .and_then(|s| s.get("applications"))
        .and_then(Value::as_array)
        .and_then(|apps| apps.iter().find(|a| a.get("appId").and_then(Value::as_str) == Some(DEFAULT_MEDIA_RECEIVER)))
        .and_then(|a| Some((a.get("transportId")?.as_str()?.to_string(), a.get("sessionId")?.as_str()?.to_string())));
    let volume = status.and_then(|s| s.get("volume"));
    (app, volume.and_then(volume_level), volume.and_then(|v| v.get("muted")).and_then(Value::as_bool))
}

#[derive(Debug)]
struct AcceptAny(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for AcceptAny {
    fn verify_server_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> std::result::Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn connector() -> Result<TlsConnector> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| Error(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AcceptAny(provider)))
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(config)))
}

/// The most messages waiting to be read: past it the device waits instead of filling the memory.
const WAITING_MAX: usize = 64;
/// The longest one look reads messages.
const LOOK_MOST: Duration = Duration::from_secs(1);

/// One connection to a Cast device, driven by [`crate::Session`].
pub struct CastDriver {
    write: WriteHalf<tokio_rustls::client::TlsStream<TcpStream>>,
    incoming: mpsc::Receiver<Option<CastMessage>>,
    reader: tokio::task::JoinHandle<()>,
    request_id: u32,
    transport_id: String,
    session_id: String,
    /// The media session of the song loaded now.
    media_session: Option<i64>,
    /// The one before: what it still says is not about this song.
    stale_media_session: Option<i64>,
    awaiting_new: bool,
    volume: Option<f32>,
    muted: Option<bool>,
    last_ping: Instant,
    last_heard: Instant,
    closed: bool,
}

impl CastDriver {
    /// Connects, launches the default media receiver and connects to it. `addr` is the device's address and Cast port.
    pub async fn connect(addr: std::net::SocketAddr) -> Result<CastDriver> {
        let tcp = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(addr)).await.map_err(|_| Error("The device did not answer.".into()))?.map_err(|_| Error("The device could not be reached.".into()))?;
        let _ = tcp.set_nodelay(true);
        let name = ServerName::IpAddress(addr.ip().into());
        let tls = tokio::time::timeout(CONNECT_TIMEOUT, connector()?.connect(name, tcp)).await.map_err(|_| Error("The device did not answer.".into()))?.map_err(|_| Error("The device refused the connection.".into()))?;
        let (mut read, write) = tokio::io::split(tls);
        let (tx, incoming) = mpsc::channel(WAITING_MAX);
        let reader = tokio::spawn(async move {
            let (mut buf, mut chunk) = (Vec::new(), vec![0u8; 8192]);
            loop {
                match read.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        match take_frames(&mut buf) {
                            Ok(frames) => {
                                for f in frames {
                                    if tx.send(Some(f)).await.is_err() {
                                        return;
                                    }
                                }
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
            let _ = tx.send(None).await;
        });
        let mut d = CastDriver {
            write,
            incoming,
            reader,
            request_id: 0,
            transport_id: String::new(),
            session_id: String::new(),
            media_session: None,
            stale_media_session: None,
            awaiting_new: false,
            volume: None,
            muted: None,
            last_ping: Instant::now(),
            last_heard: Instant::now(),
            closed: false,
        };
        d.say(RECEIVER, NS_CONNECTION, json!({ "type": "CONNECT" })).await?;
        let id = d.next_id();
        d.say(RECEIVER, NS_RECEIVER, json!({ "type": "LAUNCH", "appId": DEFAULT_MEDIA_RECEIVER, "requestId": id })).await?;
        let deadline = Instant::now() + LAUNCH_TIMEOUT;
        loop {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else { return err("The device did not start its player.") };
            match tokio::time::timeout(left, d.incoming.recv()).await {
                Err(_) => return err("The device did not start its player."),
                Ok(None | Some(None)) => return err("The device closed the connection."),
                Ok(Some(Some(m))) => {
                    if let Some((transport, session)) = d.housekeeping(&m).await? {
                        (d.transport_id, d.session_id) = (transport, session);
                        break;
                    }
                }
            }
        }
        let transport = d.transport_id.clone();
        d.say(&transport, NS_CONNECTION, json!({ "type": "CONNECT" })).await?;
        Ok(d)
    }

    fn next_id(&mut self) -> u32 {
        self.request_id += 1;
        self.request_id
    }

    async fn say(&mut self, dest: &str, namespace: &str, payload: Value) -> Result<()> {
        let bytes = frame(&message(dest, namespace, payload));
        self.write.write_all(&bytes).await.map_err(|_| Error("The device stopped answering.".into()))?;
        self.write.flush().await.map_err(|_| Error("The device stopped answering.".into()))
    }

    /// Answers pings, notes the volume, and gives the app's ids when a receiver status names the running player.
    async fn housekeeping(&mut self, m: &CastMessage) -> Result<Option<(String, String)>> {
        self.last_heard = Instant::now();
        let payload: Value = serde_json::from_str(&m.payload).unwrap_or(Value::Null);
        match (m.namespace.as_str(), payload.get("type").and_then(Value::as_str)) {
            (NS_HEARTBEAT, Some("PING")) => {
                self.say(&m.source, NS_HEARTBEAT, json!({ "type": "PONG" })).await?;
            }
            (NS_RECEIVER, Some("RECEIVER_STATUS")) => {
                let (app, volume, muted) = parse_receiver_status(&payload);
                self.volume = volume.or(self.volume);
                self.muted = muted.or(self.muted);
                if app.is_some() {
                    return Ok(app);
                }
            }
            (NS_RECEIVER, Some("LAUNCH_ERROR")) => return err("The device could not start its player."),
            _ => {}
        }
        Ok(None)
    }

    async fn media_command(&mut self, kind: &str, extra: Value) -> Result<()> {
        let Some(msid) = self.media_session else { return err("The device is still starting the song.") };
        let id = self.next_id();
        let mut payload = json!({ "type": kind, "requestId": id, "mediaSessionId": msid });
        if let (Some(p), Some(e)) = (payload.as_object_mut(), extra.as_object()) {
            p.extend(e.clone());
        }
        let transport = self.transport_id.clone();
        self.say(&transport, NS_MEDIA, payload).await
    }

    pub async fn load(&mut self, media: &Media, start_ms: u64, autoplay: bool) -> Result<()> {
        let id = self.next_id();
        let payload = load_payload(id, &self.session_id, media, start_ms, autoplay);
        // What the device says of the old song from now on is not about this one.
        self.stale_media_session = self.media_session.or(self.stale_media_session);
        (self.media_session, self.awaiting_new) = (None, true);
        let transport = self.transport_id.clone();
        self.say(&transport, NS_MEDIA, payload).await
    }

    pub async fn play(&mut self) -> Result<()> {
        self.media_command("PLAY", json!({})).await
    }

    pub async fn pause(&mut self) -> Result<()> {
        self.media_command("PAUSE", json!({})).await
    }

    pub async fn seek(&mut self, ms: u64) -> Result<()> {
        self.media_command("SEEK", json!({ "currentTime": ms as f64 / 1000.0 })).await
    }

    pub async fn stop(&mut self) -> Result<()> {
        if self.media_session.is_none() || self.closed {
            return Ok(());
        }
        self.media_command("STOP", json!({})).await
    }

    pub async fn set_volume(&mut self, level: f32) -> Result<()> {
        let id = self.next_id();
        self.say(RECEIVER, NS_RECEIVER, json!({ "type": "SET_VOLUME", "requestId": id, "volume": { "level": level.clamp(0.0, 1.0) } })).await
    }

    pub async fn set_muted(&mut self, muted: bool) -> Result<()> {
        let id = self.next_id();
        self.say(RECEIVER, NS_RECEIVER, json!({ "type": "SET_VOLUME", "requestId": id, "volume": { "muted": muted } })).await
    }

    /// Asks for the media's state, then reads what the device has sent since the last look.
    pub async fn look(&mut self) -> Observed {
        let mut seen = Observed::default();
        if self.closed || self.last_heard.elapsed() > SILENT_FOR {
            seen.failed = true;
            return seen;
        }
        if self.last_ping.elapsed() >= PING_EVERY {
            self.last_ping = Instant::now();
            if self.say(RECEIVER, NS_HEARTBEAT, json!({ "type": "PING" })).await.is_err() {
                self.closed = true;
                seen.failed = true;
                return seen;
            }
        }
        if !self.transport_id.is_empty() {
            let id = self.next_id();
            let transport = self.transport_id.clone();
            let _ = self.say(&transport, NS_MEDIA, json!({ "type": "GET_STATUS", "requestId": id })).await;
        }
        // The reply to the question above is usually quick; whatever else came in is read with it.
        let mut wait = Duration::from_millis(300);
        let mut states: Vec<Raw> = Vec::new();
        // A device that never stops talking does not hold the look (and the buttons that wait for it).
        let until = Instant::now() + LOOK_MOST;
        while Instant::now() < until {
            match tokio::time::timeout(wait, self.incoming.recv()).await {
                Err(_) => break,
                Ok(None | Some(None)) => {
                    self.closed = true;
                    seen.failed = true;
                    break;
                }
                Ok(Some(Some(m))) => {
                    wait = Duration::from_millis(5);
                    if self.take(&m, &mut seen, &mut states).await.is_err() {
                        self.closed = true;
                        seen.failed = true;
                        break;
                    }
                }
            }
        }
        // `state` is the latest; the ones before it are kept for the end of a short song.
        seen.state = states.pop();
        seen.earlier = states;
        if seen.volume.is_none() {
            seen.volume = self.volume;
        }
        if seen.muted.is_none() {
            seen.muted = self.muted;
        }
        seen
    }

    async fn take(&mut self, m: &CastMessage, seen: &mut Observed, states: &mut Vec<Raw>) -> Result<()> {
        let payload: Value = serde_json::from_str(&m.payload).unwrap_or(Value::Null);
        let kind = payload.get("type").and_then(Value::as_str).unwrap_or("");
        match (m.namespace.as_str(), kind) {
            (NS_MEDIA, "MEDIA_STATUS") => {
                let Some(s) = parse_media_status(&payload) else { return Ok(()) };
                if self.awaiting_new {
                    if Some(s.media_session_id) == self.stale_media_session {
                        return Ok(());
                    }
                    (self.media_session, self.awaiting_new) = (Some(s.media_session_id), false);
                } else if Some(s.media_session_id) != self.media_session {
                    return Ok(());
                }
                if let Some(r) = s.state {
                    states.push(r);
                }
                if s.failed {
                    seen.error = Some("The device could not play the song.".into());
                }
                (seen.position_ms, seen.duration_ms) = (s.position_ms.or(seen.position_ms), s.duration_ms.or(seen.duration_ms));
                if let Some(v) = s.volume {
                    self.volume = Some(v);
                }
                if let Some(v) = s.muted {
                    self.muted = Some(v);
                }
            }
            (NS_MEDIA, "LOAD_FAILED" | "INVALID_REQUEST") => {
                self.awaiting_new = false;
                states.push(Raw::Stopped);
                seen.error = Some("The device could not play the song.".into());
            }
            (NS_CONNECTION, "CLOSE") => {
                // Someone else took the device, or the player was closed.
                self.closed = true;
                seen.failed = true;
            }
            (NS_RECEIVER, "RECEIVER_STATUS") => {
                // A status that no longer lists our player: someone started something else on the device.
                if parse_receiver_status(&payload).0.is_none() {
                    self.closed = true;
                    seen.failed = true;
                }
                self.housekeeping(m).await?;
            }
            _ => {
                self.housekeeping(m).await?;
            }
        }
        Ok(())
    }

    /// Closes the device's player and lets go of it.
    pub async fn close(&mut self) {
        if !self.closed {
            let id = self.next_id();
            let session = self.session_id.clone();
            let _ = self.say(RECEIVER, NS_RECEIVER, json!({ "type": "STOP", "requestId": id, "sessionId": session })).await;
            let _ = self.write.shutdown().await;
        }
        self.closed = true;
        self.reader.abort();
    }
}

impl Drop for CastDriver {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CastMessage {
        CastMessage { source: "sender-0".into(), dest: "receiver-0".into(), namespace: NS_CONNECTION.into(), payload: "{\"type\":\"CONNECT\"}".into() }
    }

    #[test]
    fn a_message_is_framed_as_the_protocol_has_it() {
        // Known bytes of a CONNECT: version 0, the three names, string payload, the text.
        let f = frame(&sample());
        let body = &f[4..];
        assert_eq!(u32::from_be_bytes([f[0], f[1], f[2], f[3]]) as usize, body.len());
        assert_eq!(&body[..2], &[0x08, 0x00], "protocol_version = CASTV2_1_0");
        assert_eq!(&body[2..4], &[0x12, 0x08], "source_id, 8 bytes");
        assert_eq!(&body[4..12], b"sender-0");
        assert_eq!(body[12], 0x1a, "destination_id");
        assert!(body.windows(2).any(|w| w == [0x28, 0x00]), "payload_type = STRING");
        assert!(body.ends_with(b"{\"type\":\"CONNECT\"}"));
        assert_eq!(decode(body), Some(sample()));
    }

    #[test]
    fn long_payloads_use_a_multi_byte_length() {
        let mut m = sample();
        m.payload = "x".repeat(300);
        assert_eq!(decode(&encode(&m)), Some(m));
    }

    #[test]
    fn frames_are_split_from_a_stream_in_pieces() {
        let mut bytes = frame(&sample());
        let mut second = sample();
        second.namespace = NS_HEARTBEAT.into();
        bytes.extend_from_slice(&frame(&second));
        let (head, tail) = bytes.split_at(bytes.len() - 5);
        let mut buf = head.to_vec();
        assert_eq!(take_frames(&mut buf).unwrap(), vec![sample()], "the second frame is not complete yet");
        buf.extend_from_slice(tail);
        assert_eq!(take_frames(&mut buf).unwrap(), vec![second]);
        assert!(buf.is_empty());
    }

    #[test]
    fn damaged_and_oversized_frames_are_refused() {
        assert!(decode(&[0x12, 0xff, 0x01]).is_none(), "a string that runs past the end");
        assert!(decode(&[0x0f]).is_none(), "an unknown wire type");
        let mut big = ((FRAME_MAX + 1) as u32).to_be_bytes().to_vec();
        big.extend_from_slice(&[0; 8]);
        assert!(take_frames(&mut big).is_err());
        // Binary payloads and unknown fields are skipped, not misread as text.
        let mut body = encode(&sample());
        body.extend_from_slice(&[0x3a, 0x02, 0xde, 0xad]); // field 7, payload_binary
        assert_eq!(decode(&body), Some(sample()));
    }

    #[test]
    fn the_load_request_carries_the_song() {
        let media = Media { url: "http://nas/rest/stream?id=1&t=a&s=b".into(), mime: "audio/flac".into(), title: "Song".into(), artist: "Ana".into(), album: "Album".into(), art_url: Some("http://nas/cover".into()), duration_ms: Some(180_500) };
        let p = load_payload(7, "sess-1", &media, 12_250, true);
        assert_eq!(p["type"], "LOAD");
        assert_eq!(p["requestId"], 7);
        assert_eq!(p["sessionId"], "sess-1");
        assert_eq!(p["autoplay"], true);
        assert_eq!(p["currentTime"], 12.25);
        assert_eq!(p["media"]["contentId"], "http://nas/rest/stream?id=1&t=a&s=b");
        assert_eq!(p["media"]["contentType"], "audio/flac");
        assert_eq!(p["media"]["streamType"], "BUFFERED");
        assert_eq!(p["media"]["metadata"]["metadataType"], 3);
        assert_eq!(p["media"]["metadata"]["artist"], "Ana");
        assert_eq!(p["media"]["metadata"]["albumName"], "Album");
        assert_eq!(p["media"]["metadata"]["images"][0]["url"], "http://nas/cover");
        assert_eq!(p["media"]["duration"], 180.5);
    }

    #[test]
    fn media_status_is_read() {
        let playing: Value = serde_json::from_str(r#"{"type":"MEDIA_STATUS","requestId":0,"status":[{"mediaSessionId":3,"playerState":"PLAYING","currentTime":41.5,"media":{"duration":200.0},"volume":{"level":0.4,"muted":false}}]}"#).unwrap();
        let s = parse_media_status(&playing).unwrap();
        assert_eq!((s.media_session_id, s.state, s.position_ms, s.duration_ms, s.muted), (3, Some(Raw::Playing), Some(41_500), Some(200_000), Some(false)));
        let done: Value = serde_json::from_str(r#"{"status":[{"mediaSessionId":3,"playerState":"IDLE","idleReason":"FINISHED","currentTime":200}]}"#).unwrap();
        assert_eq!(parse_media_status(&done).unwrap().state, Some(Raw::Stopped));
        let replaced: Value = serde_json::from_str(r#"{"status":[{"mediaSessionId":3,"playerState":"IDLE","idleReason":"INTERRUPTED"}]}"#).unwrap();
        assert_eq!(parse_media_status(&replaced).unwrap().state, None, "a replaced song is not an end");
        let failed: Value = serde_json::from_str(r#"{"status":[{"mediaSessionId":4,"playerState":"IDLE","idleReason":"ERROR"}]}"#).unwrap();
        assert!(parse_media_status(&failed).unwrap().failed);
        assert!(parse_media_status(&serde_json::json!({"status": []})).is_none());
    }

    #[test]
    fn a_volume_that_makes_no_sense_is_held_to_the_scale() {
        for (sent, read) in [("50.0", 1.0), ("-3", 0.0), ("1e300", 1.0)] {
            let v: Value = serde_json::from_str(&format!(r#"{{"status":{{"volume":{{"level":{sent}}}}}}}"#)).unwrap();
            assert_eq!(parse_receiver_status(&v).1, Some(read), "{sent}");
            let v: Value = serde_json::from_str(&format!(r#"{{"status":[{{"mediaSessionId":1,"playerState":"PLAYING","volume":{{"level":{sent}}}}}]}}"#)).unwrap();
            assert_eq!(parse_media_status(&v).unwrap().volume, Some(read), "{sent}");
        }
    }

    #[test]
    fn receiver_status_names_the_player_and_the_volume() {
        let v: Value = serde_json::from_str(r#"{"type":"RECEIVER_STATUS","requestId":1,"status":{"applications":[{"appId":"CC1AD845","transportId":"tr-1","sessionId":"se-1","displayName":"Default Media Receiver"}],"volume":{"level":0.25,"muted":true}}}"#).unwrap();
        let (app, level, muted) = parse_receiver_status(&v);
        assert_eq!(app, Some(("tr-1".to_string(), "se-1".to_string())));
        assert_eq!((level, muted), (Some(0.25), Some(true)));
        let other: Value = serde_json::from_str(r#"{"status":{"applications":[{"appId":"233637DE","transportId":"x","sessionId":"y"}],"volume":{"level":1.0}}}"#).unwrap();
        assert!(parse_receiver_status(&other).0.is_none(), "another app is not ours");
    }
}
