//! Try the client against a real server.
//!
//! The login comes from environment variables, so it never lands in a file:
//!   VIZAMBA_URL=https://music.example.com VIZAMBA_USER=me VIZAMBA_PASS=... \
//!     cargo run --release -p vizamba-core --example servercheck
use vizamba_core::subsonic::{AlbumListKind, Client};

#[tokio::main]
async fn main() {
    let get = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("set {k}"));
    let client = Client::new(&get("VIZAMBA_URL"), &get("VIZAMBA_USER"), &get("VIZAMBA_PASS")).expect("address");

    match client.ping().await {
        Ok(i) => println!(
            "connected: {} {} (API {}, OpenSubsonic: {})",
            i.server_type.as_deref().unwrap_or("server"),
            i.server_version.as_deref().unwrap_or("?"),
            i.api_version,
            i.open_subsonic
        ),
        Err(e) => return println!("ping failed: {e}"),
    }
    let artists = client.artists().await.map(|a| a.len());
    println!("artists: {artists:?}");
    let albums = match client.album_list(AlbumListKind::Newest, 5, 0).await {
        Ok(a) => a,
        Err(e) => return println!("album list failed: {e}"),
    };
    for a in &albums {
        println!("  album: {} - {} ({:?} songs)", a.artist.as_deref().unwrap_or("?"), a.name, a.song_count);
    }
    if let Some(first) = albums.first() {
        match client.album(&first.id).await {
            Ok(d) => {
                for s in d.songs.iter().take(3) {
                    // Never print the URL itself: it contains the login token.
                    println!("    song: {} [{} {} kbit/s] replaygain: {:?}", s.title, s.suffix.as_deref().unwrap_or("?"), s.bit_rate.unwrap_or(0), s.replay_gain);
                }
                if let Some(s) = d.songs.first() {
                    println!("    stream url built for song id {} (host {})", s.id, client.stream_url(&s.id, 0).host_str().unwrap_or("?"));
                }
            }
            Err(e) => println!("album failed: {e}"),
        }
    }
}
