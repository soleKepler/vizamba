//! The web server for one local file, asked the way players ask.

use std::time::Duration;

use vizamba_cast::lan::{local_ip_towards, FileServer};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn ask(url: &str, request: &str) -> (String, Vec<u8>) {
    let addr = url.trim_start_matches("http://").split('/').next().unwrap().to_string();
    let mut s = TcpStream::connect(&addr).await.unwrap();
    s.write_all(request.as_bytes()).await.unwrap();
    let mut all = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut all)).await;
    let split = all.windows(4).position(|w| w == b"\r\n\r\n").map_or(all.len(), |p| p + 4);
    (String::from_utf8_lossy(&all[..split]).to_string(), all[split..].to_vec())
}

fn path_of(url: &str) -> String {
    format!("/{}", url.trim_start_matches("http://").split_once('/').unwrap().1)
}

#[tokio::test]
async fn one_file_is_served_with_ranges_and_nothing_else() {
    let dir = std::env::temp_dir().join(format!("vizamba-cast-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("song.flac");
    let bytes: Vec<u8> = (0..=255u8).cycle().take(10_000).collect();
    std::fs::write(&file, &bytes).unwrap();
    std::fs::write(dir.join("secret.txt"), b"not for the speaker").unwrap();

    let ip = local_ip_towards("127.0.0.1".parse().unwrap()).await.expect("an interface towards the loopback");
    assert!(ip.is_loopback());
    let server = FileServer::start(file.clone(), "audio/flac", ip).await.unwrap();
    let url = server.url();
    let path = path_of(&url);
    assert!(path.ends_with("/song.flac") && path.len() > 40, "{path}");

    let (head, body) = ask(&url, &format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n")).await;
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
    assert!(head.contains("Content-Type: audio/flac") && head.contains("Content-Length: 10000") && head.contains("Accept-Ranges: bytes"));
    assert_eq!(body, bytes);

    let (head, body) = ask(&url, &format!("GET {path} HTTP/1.1\r\nRange: bytes=100-199\r\n\r\n")).await;
    assert!(head.starts_with("HTTP/1.1 206") && head.contains("Content-Range: bytes 100-199/10000"), "{head}");
    assert_eq!(body, bytes[100..200]);

    let (head, body) = ask(&url, &format!("GET {path} HTTP/1.1\r\nRange: bytes=-50\r\n\r\n")).await;
    assert!(head.starts_with("HTTP/1.1 206"));
    assert_eq!(body, bytes[9950..]);

    let (head, body) = ask(&url, &format!("GET {path} HTTP/1.1\r\nRange: bytes=20000-\r\n\r\n")).await;
    assert!(head.starts_with("HTTP/1.1 416") && head.contains("bytes */10000") && body.is_empty(), "{head}");

    let (head, body) = ask(&url, &format!("HEAD {path} HTTP/1.1\r\n\r\n")).await;
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Content-Length: 10000") && body.is_empty());

    // Any other path, the folder's other files and other methods get nothing.
    for bad in ["/", "/secret.txt", "/../secret.txt", "/0000/song.flac"] {
        let (head, body) = ask(&url, &format!("GET {bad} HTTP/1.1\r\n\r\n")).await;
        assert!(head.starts_with("HTTP/1.1 404") && body.is_empty(), "{bad}: {head}");
    }
    let (head, _) = ask(&url, &format!("POST {path} HTTP/1.1\r\nContent-Length: 0\r\n\r\n")).await;
    assert!(head.starts_with("HTTP/1.1 405"), "{head}");

    // When casting ends the server is gone.
    let addr = server.addr();
    drop(server);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(TcpStream::connect(addr).await.is_err(), "the port is closed after the server is dropped");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_missing_file_is_refused_at_the_start() {
    let r = FileServer::start("/nonexistent/none.mp3".into(), "audio/mpeg", "127.0.0.1".parse().unwrap()).await;
    assert!(r.is_err());
}
