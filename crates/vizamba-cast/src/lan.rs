//! A tiny web server for one file of this computer, so that a player on the network can fetch it.
//!
//! It serves exactly one file, at a path made of 128 random bits, on the one interface that faces the player, and it
//! stops when the [`FileServer`] is dropped (the song changed or casting ended). `GET` and `HEAD`, with `Range`.

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::task::JoinHandle;

use crate::{err, Error, Result};

/// The longest request head read.
const HEAD_MAX: usize = 8 * 1024;
const HEAD_TIMEOUT: Duration = Duration::from_secs(10);
const CHUNK: usize = 64 * 1024;
/// Players that read a song in several pieces at once are served, but not without end.
const MAX_CONNECTIONS: usize = 16;

/// The address of this computer that a player at `peer` can reach: the interface the system would send to it from. No
/// packet is sent.
pub async fn local_ip_towards(peer: IpAddr) -> Option<IpAddr> {
    let socket = UdpSocket::bind(if peer.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).await.ok()?;
    socket.connect(SocketAddr::new(peer, 9)).await.ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

pub struct FileServer {
    addr: SocketAddr,
    path: String,
    task: JoinHandle<()>,
}

impl FileServer {
    /// Starts serving `file` as `mime` on `bind` (a port the system picks).
    pub async fn start(file: PathBuf, mime: &str, bind: IpAddr) -> Result<FileServer> {
        let meta = tokio::fs::metadata(&file).await.map_err(|_| Error("The file is not there any more.".into()))?;
        if !meta.is_file() {
            return err("That is not a file.");
        }
        let listener = TcpListener::bind(SocketAddr::new(bind, 0)).await?;
        let addr = listener.local_addr()?;
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| Error("No random numbers to make an address.".into()))?;
        let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
        // The name after the token is only for players that look at the file's ending.
        let ending = file.extension().map(|e| e.to_string_lossy().chars().filter(char::is_ascii_alphanumeric).collect::<String>()).filter(|e| !e.is_empty()).unwrap_or_else(|| "bin".into());
        let path = format!("/{token}/song.{ending}");
        let shared = Arc::new(Served { file, mime: mime.to_string(), token, length: meta.len() });
        let task = tokio::spawn(async move {
            let slots = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
            loop {
                let Ok((stream, _)) = listener.accept().await else { break };
                let Ok(permit) = slots.clone().try_acquire_owned() else { continue };
                let served = shared.clone();
                tokio::spawn(async move {
                    let _ = tokio::time::timeout(Duration::from_secs(6 * 3600), serve(stream, &served)).await;
                    drop(permit);
                });
            }
        });
        Ok(FileServer { addr, path, task })
    }

    /// Where the player fetches the file.
    pub fn url(&self) -> String {
        let host = match self.addr.ip() {
            IpAddr::V6(v6) => format!("[{v6}]"),
            v4 => v4.to_string(),
        };
        format!("http://{host}:{}{}", self.addr.port(), self.path)
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }
}

impl std::fmt::Debug for FileServer {
    /// The address only, not the secret path.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileServer").field("addr", &self.addr).finish_non_exhaustive()
    }
}

impl Drop for FileServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Served {
    file: PathBuf,
    mime: String,
    token: String,
    length: u64,
}

/// What a request asks for.
#[derive(Debug, PartialEq, Eq)]
pub struct Request {
    pub head_only: bool,
    pub path: String,
    pub range: Option<String>,
}

/// Reads a request head. Only `GET` and `HEAD` are understood.
pub fn parse_request(head: &str) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path, version) = (first.next()?, first.next()?, first.next()?);
    if !version.starts_with("HTTP/1.") || !matches!(method, "GET" | "HEAD") {
        return None;
    }
    let range = lines.filter_map(|l| l.split_once(':')).find(|(n, _)| n.trim().eq_ignore_ascii_case("range")).map(|(_, v)| v.trim().to_string());
    Some(Request { head_only: method == "HEAD", path: path.to_string(), range })
}

/// The bytes a `Range` header asks for, as `(first, last)` inclusive: none when it is not a single satisfiable range
/// (then the whole file is sent).
pub fn byte_range(header: &str, length: u64) -> Option<(u64, u64)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || length == 0 {
        return None;
    }
    let (from, to) = spec.split_once('-')?;
    let (first, last) = match (from.trim(), to.trim()) {
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            (length.saturating_sub(n), length - 1)
        }
        (a, "") => (a.parse().ok()?, length - 1),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(length - 1)),
    };
    (first <= last && first < length).then_some((first, last))
}

async fn serve(mut stream: TcpStream, s: &Served) -> std::io::Result<()> {
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    let read = async {
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            if head.len() > HEAD_MAX {
                return false;
            }
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return false,
                Ok(n) => head.extend_from_slice(&chunk[..n]),
            }
        }
        true
    };
    if !matches!(tokio::time::timeout(HEAD_TIMEOUT, read).await, Ok(true)) {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let Some(req) = parse_request(&text) else { return plain(&mut stream, "405 Method Not Allowed").await };
    // Only the one path made for this song; everything else is not found (it does not say that a server is here).
    let wanted = req.path.split('?').next().unwrap_or("").strip_prefix('/').and_then(|p| p.split('/').next()).unwrap_or("");
    if wanted != s.token {
        return plain(&mut stream, "404 Not Found").await;
    }
    let (status, first, last) = match req.range.as_deref().map(|r| (r, byte_range(r, s.length))) {
        Some((_, Some((a, b)))) => ("206 Partial Content", a, b),
        Some((r, None)) if byte_range_unsatisfiable(r, s.length) => {
            return plain_with(&mut stream, "416 Range Not Satisfiable", &format!("Content-Range: bytes */{}\r\n", s.length)).await;
        }
        _ => ("200 OK", 0, s.length.saturating_sub(1)),
    };
    let size = if s.length == 0 { 0 } else { last - first + 1 };
    let mut out = format!("HTTP/1.1 {status}\r\nContent-Type: {}\r\nContent-Length: {size}\r\nAccept-Ranges: bytes\r\nConnection: close\r\ncontentFeatures.dlna.org: DLNA.ORG_OP=01;DLNA.ORG_CI=0\r\ntransferMode.dlna.org: Streaming\r\n", s.mime);
    if status.starts_with("206") {
        out.push_str(&format!("Content-Range: bytes {first}-{last}/{}\r\n", s.length));
    }
    out.push_str("\r\n");
    stream.write_all(out.as_bytes()).await?;
    if req.head_only || size == 0 {
        return stream.shutdown().await;
    }
    let mut file = tokio::fs::File::open(&s.file).await?;
    file.seek(std::io::SeekFrom::Start(first)).await?;
    let mut left = size;
    let mut buf = vec![0u8; CHUNK];
    while left > 0 {
        let want = left.min(CHUNK as u64) as usize;
        let n = file.read(&mut buf[..want]).await?;
        if n == 0 {
            break;
        }
        stream.write_all(&buf[..n]).await?;
        left -= n as u64;
    }
    stream.shutdown().await
}

/// A range that starts after the end of the file.
fn byte_range_unsatisfiable(header: &str, length: u64) -> bool {
    header.trim().strip_prefix("bytes=").and_then(|s| s.split_once('-')).and_then(|(a, _)| a.trim().parse::<u64>().ok()).is_some_and(|a| a >= length)
}

async fn plain(stream: &mut TcpStream, status: &str) -> std::io::Result<()> {
    plain_with(stream, status, "").await
}

async fn plain_with(stream: &mut TcpStream, status: &str, extra: &str) -> std::io::Result<()> {
    stream.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n{extra}\r\n").as_bytes()).await?;
    stream.shutdown().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_read() {
        let r = parse_request("GET /abc/song.mp3 HTTP/1.1\r\nHost: x\r\nRange: bytes=10-\r\n\r\n").unwrap();
        assert_eq!((r.head_only, r.path.as_str(), r.range.as_deref()), (false, "/abc/song.mp3", Some("bytes=10-")));
        assert!(parse_request("HEAD /a HTTP/1.0\r\n\r\n").unwrap().head_only);
        assert!(parse_request("POST /a HTTP/1.1\r\n\r\n").is_none());
        assert!(parse_request("GET /a\r\n\r\n").is_none());
    }

    #[test]
    fn ranges_are_worked_out() {
        assert_eq!(byte_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(byte_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(byte_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(byte_range("bytes=500-5000", 1000), Some((500, 999)), "an end past the file is cut");
        assert_eq!(byte_range("bytes=1000-", 1000), None);
        assert_eq!(byte_range("bytes=0-1,5-6", 1000), None, "several ranges: the whole file");
        assert_eq!(byte_range("lines=1-2", 1000), None);
        assert_eq!(byte_range("bytes=9-3", 1000), None);
    }
}
