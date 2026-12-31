//! Try the Jellyfin client against a Jellyfin server: the made-up one (`cargo run -p vizamba-app --example demo_jellyfin`) or a
//! server of your own (it makes and removes one playlist of its own, and nothing else is changed).
//!
//! VIZAMBA_URL=http://127.0.0.1:8096 VIZAMBA_USER=me VIZAMBA_PASS=x cargo run -p vizamba-core --example jellyfin_check
use vizamba_core::subsonic::{AlbumListKind, Client, ServerKind};

#[tokio::main]
async fn main() {
    let get = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("set {k}"));
    let (url, user, pass) = (get("VIZAMBA_URL"), get("VIZAMBA_USER"), get("VIZAMBA_PASS"));
    let mut failed = 0;
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("{} {name}: {detail}", if ok { "ok  " } else { "FAIL" });
        failed += usize::from(!ok);
    };
    let kind = Client::detect_kind(&url).await;
    check("detect", kind == ServerKind::Jellyfin, format!("{kind:?}"));
    let client = Client::with_kind(kind, &url, &user, &pass).expect("address");
    let info = client.ping().await;
    check("ping", info.is_ok(), format!("{:?}", info.as_ref().map(|i| (i.server_type.clone(), i.server_version.clone())).map_err(|e| e.to_string())));

    let artists = client.artists().await;
    check("artists", artists.as_ref().is_ok_and(|a| !a.is_empty()), format!("{:?}", artists.as_ref().map(Vec::len).map_err(|e| e.to_string())));
    let page = client.album_page(AlbumListKind::Newest, 5, 0).await;
    check("newest albums", page.as_ref().is_ok_and(|p| !p.albums.is_empty() && !p.created.is_empty()), format!("{:?}", page.as_ref().map(|p| p.albums.len()).map_err(|e| e.to_string())));
    let songs = client.songs_page(0, 20).await;
    check("songs", songs.as_ref().is_ok_and(|s| !s.is_empty()), format!("{:?}", songs.as_ref().map(Vec::len).map_err(|e| e.to_string())));
    let (Ok(page), Ok(songs)) = (page, songs) else { std::process::exit(1) };
    let album = client.album(&page.albums[0].id).await;
    check("album", album.as_ref().is_ok_and(|a| !a.songs.is_empty()), format!("{:?}", album.as_ref().map(|a| a.songs.len()).map_err(|e| e.to_string())));
    let artist = client.artist(page.albums[0].artist_id.as_deref().unwrap_or("")).await;
    check("artist", artist.as_ref().is_ok_and(|a| !a.albums.is_empty()), format!("{:?}", artist.as_ref().map(|a| (a.artist.name.clone(), a.albums.len())).map_err(|e| e.to_string())));
    let song = &songs[0];
    if let Some(c) = &song.cover_art {
        let cover = client.cover_art(c, 64).await;
        check("cover", cover.as_ref().is_ok_and(|b| b.starts_with(&[0x89, b'P', b'N', b'G'])), format!("{:?} bytes", cover.as_ref().map(Vec::len).map_err(|e| e.to_string())));
    }
    let stream = client.open_stream(&song.id).await;
    let bytes = match stream {
        Ok(r) => r.bytes().await.map(|b| b.len()).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    check("stream", bytes.as_ref().is_ok_and(|n| *n > 1000), format!("{bytes:?} bytes"));
    let lyrics = client.lyrics(&song.id).await;
    check("lyrics", lyrics.is_ok(), format!("{:?}", lyrics.as_ref().map(|l| l.as_ref().map(|l| (l.synced, l.lines.len()))).map_err(|e| e.to_string())));
    let bio = client.artist_info(song.artist_id.as_deref().unwrap_or("")).await;
    check("biography", bio.is_ok(), format!("{:?}", bio.as_ref().map(|b| b.text.len()).map_err(|e| e.to_string())));

    let before = client.starred().await.map(|s| s.len()).unwrap_or(0);
    let _ = client.set_starred(&song.id, true).await;
    let now = client.starred().await.map(|s| s.iter().any(|x| x.id == song.id)).unwrap_or(false);
    check("favourite", now, format!("{before} before"));
    let _ = client.set_starred(&song.id, false).await;

    let ids: Vec<String> = songs.iter().take(3).map(|s| s.id.clone()).collect();
    match client.create_playlist_id("Vizamba check", &ids[..2]).await {
        Ok(id) => {
            let added = client.add_to_playlist(&id, &ids[2..]).await;
            let (p, entries) = client.playlist(&id).await.unwrap_or_else(|e| panic!("playlist: {e}"));
            check("playlist made", entries.len() == 3 && added.is_ok(), format!("{} with {} songs", p.name, entries.len()));
            let removed = client.remove_from_playlist(&id, 1).await;
            let after = client.playlist(&id).await.map(|(_, e)| e.iter().map(|s| s.id.clone()).collect::<Vec<_>>()).unwrap_or_default();
            check("playlist remove", removed.is_ok() && after == [ids[0].clone(), ids[2].clone()], format!("{after:?}"));
            check("playlist listed", client.playlists().await.is_ok_and(|l| l.iter().any(|p| p.id == id)), String::new());
            check("playlist deleted", client.delete_playlist(&id).await.is_ok(), String::new());
        }
        Err(e) => check("playlist made", false, e.to_string()),
    }
    check("now playing", client.scrobble(&song.id, None, false).await.is_ok(), String::new());
    check("counted play", client.scrobble(&song.id, Some(1_781_778_030_000), true).await.is_ok(), String::new());
    check("refused: rating", client.set_rating(&song.id, 3).await.is_err(), String::new());
    if failed > 0 {
        println!("{failed} failed");
        std::process::exit(1);
    }
    println!("all passed");
}
