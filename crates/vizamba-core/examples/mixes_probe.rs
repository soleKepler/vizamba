//! Checks the things mixes rest on against a real Navidrome. Makes one playlist and deletes it again.
//!
//! The login comes from environment variables, so it never lands in a file:
//!   VIZAMBA_URL=https://music.example.com VIZAMBA_USER=me VIZAMBA_PASSWORD=... \
//!     cargo run -p vizamba-core --example mixes_probe
use vizamba_core::subsonic::{Client, Result};

const MARK: &str = "vizamba:mix:probe";

fn say(ok: bool, what: &str) -> bool {
    println!("{} {what}", if ok { "ok  " } else { "FAIL" });
    ok
}

/// The playlist checks; the playlist is deleted by the caller, whatever happens here.
async fn playlist_checks(client: &Client, id: &str, wanted: &[String]) -> Result<bool> {
    client.replace_playlist(id, wanted).await?;
    let held: Vec<String> = client.playlist(id).await?.1.into_iter().map(|s| s.id).collect();
    let mut good = say(held == wanted, "replacing a playlist leaves exactly the new songs, in order");
    client.hide_playlist(id, MARK).await?;
    let (public, comment) = client.playlist_visibility(id).await?;
    println!("     public = {public:?}");
    good &= say(public == Some(false) && comment.as_deref() == Some(MARK), "a hidden playlist reads back private, with its comment");
    let listed = client.playlists().await?.into_iter().find(|p| p.id == id).and_then(|p| p.comment);
    good &= say(listed.as_deref() == Some(MARK), "the list of playlists carries the comment");
    Ok(good)
}

#[tokio::main]
async fn main() {
    let get = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let (Some(url), Some(user), Some(password)) = (get("VIZAMBA_URL"), get("VIZAMBA_USER"), get("VIZAMBA_PASSWORD")) else {
        return println!("set VIZAMBA_URL, VIZAMBA_USER and VIZAMBA_PASSWORD");
    };
    let client = match Client::new(&url, &user, &password) {
        Ok(c) => c,
        Err(e) => return println!("FAIL the address: {e}"),
    };
    let server = match client.ping().await {
        Ok(i) => i,
        Err(e) => return println!("FAIL signing in: {e}"),
    };
    let mut good = say(server.server_type.as_deref() == Some("navidrome"), "the server is Navidrome");
    good &= match client.listening().await {
        Ok(heard) => {
            let played = heard.iter().filter(|h| h.plays > 0).count();
            println!("     {played} songs with plays, {} starred", heard.iter().filter(|h| h.starred).count());
            say(played > 0, "reading the library brings play counts (play one song to its end first, if you never have)")
        }
        Err(e) => say(false, &format!("reading the listening: {e}")),
    };
    let songs: Vec<String> = match client.songs_page(0, 4).await {
        Ok(songs) if songs.len() == 4 => songs.into_iter().map(|s| s.id).collect(),
        Ok(_) => return println!("FAIL the library needs at least four songs for this check"),
        Err(e) => return println!("FAIL reading songs: {e}"),
    };
    match client.create_playlist_id("Vizamba check (safe to delete)", &songs[..2]).await {
        Ok(id) => {
            good &= say(!id.is_empty(), "a new playlist's id comes back");
            good &= match playlist_checks(&client, &id, &songs[2..]).await {
                Ok(all) => all,
                Err(e) => say(false, &format!("the playlist calls: {e}")),
            };
            if let Err(e) = client.delete_playlist(&id).await {
                println!("     the playlist \"Vizamba check\" could not be deleted ({e}): delete it yourself");
            }
        }
        Err(e) => good = say(false, &format!("making a playlist: {e}")),
    }
    println!("{}", if good { "All good." } else { "Something failed: send these lines back." });
}
