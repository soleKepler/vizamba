//! Rules for playlists that do not need the server or the UI, so they are tested on their own.

use vizamba_core::mixes::{is_mix, shown};
use vizamba_storage::model::{Playlist, PlaylistContents, Song};
use vizamba_storage::{is_local, LibrarySnapshot};

/// Can this playlist hold this song? A mix is filled by Vizamba alone, and a playlist of the server cannot hold a
/// file of this device.
pub fn playlist_takes(playlist: &Playlist, song_id: &str) -> bool {
    !is_mix(playlist) && (is_local(&playlist.id) || !is_local(song_id))
}

/// The playlists there are: the server's as it lists them, then this device's as they are stored. Another
/// person's mix is not one of them for `me`.
pub fn merged_playlists(server: Vec<Playlist>, local: &[PlaylistContents], me: &str) -> Vec<Playlist> {
    let mut all: Vec<Playlist> = server.into_iter().filter(|p| !is_local(&p.id) && shown(p, me)).collect();
    all.extend(local.iter().map(|p| Playlist { song_count: Some(p.song_ids.len() as u32), ..p.playlist.clone() }));
    all
}

/// The songs of a playlist kept on this device that can be played now, in its order. One that is not here (a file
/// that left, a server's song without its server) is skipped and keeps its place in the list.
pub fn songs_of(list: &PlaylistContents, library: &LibrarySnapshot) -> Vec<Song> {
    list.song_ids.iter().filter_map(|id| library.song(id).cloned()).collect()
}

/// Where in the stored list the `shown`-th of those songs is.
pub fn stored_position(list: &PlaylistContents, library: &LibrarySnapshot, shown: usize) -> Option<usize> {
    list.song_ids.iter().enumerate().filter(|(_, id)| library.song(id).is_some()).nth(shown).map(|(at, _)| at)
}

/// Positions (ascending) of the songs that repeat an earlier song in the list: removing exactly
/// these leaves every song once, in its first place.
pub fn duplicate_positions<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<usize> {
    let mut seen: Vec<&str> = Vec::new();
    let mut repeats = Vec::new();
    for (i, id) in ids.into_iter().enumerate() {
        if seen.contains(&id) {
            repeats.push(i);
        } else {
            seen.push(id);
        }
    }
    repeats
}

/// The items in a random order (Fisher-Yates with a small xorshift generator): the same seed
/// always gives the same order, so it can be tested.
pub fn shuffled<T>(mut items: Vec<T>, seed: u64) -> Vec<T> {
    let mut state = seed | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for i in (1..items.len()).rev() {
        let j = (next() % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
    items
}

/// A seed that differs every time it is asked for.
pub fn fresh_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffling_keeps_every_item_and_follows_its_seed() {
        let items: Vec<u32> = (0..50).collect();
        let a = shuffled(items.clone(), 7);
        let mut sorted = a.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, items, "nothing lost or doubled");
        assert_ne!(a, items, "the order changed");
        assert_eq!(a, shuffled(items.clone(), 7), "the same seed gives the same order");
        assert_ne!(a, shuffled(items, 8), "another seed another order");
        assert!(shuffled(Vec::<u32>::new(), 1).is_empty());
    }

    fn list(id: &str, name: &str, songs: &[&str]) -> PlaylistContents {
        let playlist = serde_json::from_value(serde_json::json!({"id": id, "name": name})).unwrap();
        PlaylistContents { playlist, song_ids: songs.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn a_server_playlist_takes_no_local_song() {
        let of = |id: &str| list(id, id, &[]).playlist;
        assert!(!playlist_takes(&of("p1"), "local:s:x"));
        assert!(playlist_takes(&of("p1"), "s1") && playlist_takes(&of("local:p:1"), "local:s:x") && playlist_takes(&of("local:p:1"), "s1"));
    }

    #[test]
    fn the_servers_playlists_do_not_drop_local_ones() {
        let server = vec![list("p1", "Road", &[]).playlist, list("local:p:old", "Gone", &[]).playlist];
        let merged = merged_playlists(server, &[list("local:p:1", "Mine", &["local:s:x", "s1"])], "alice");
        assert_eq!(merged.iter().map(|p| (p.id.as_str(), p.song_count)).collect::<Vec<_>>(), [("p1", None), ("local:p:1", Some(2))], "this device's list is the stored one");
    }

    #[test]
    fn a_local_playlist_survives_a_sync_with_its_order() {
        let dir = std::env::temp_dir().join(format!("vizamba-lists-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let storage = vizamba_storage::Storage::open(&dir.join("db.redb")).unwrap();
        let lib = storage.library();
        let file = |key: &str, title: &str| vizamba_storage::LocalFile { key: key.into(), title: title.into(), ..Default::default() };
        lib.set_local_files(&[file("/m/a.flac", "A"), file("/m/b.flac", "B")]).unwrap();
        let (a, b) = (vizamba_storage::local_song_id("/m/a.flac"), vizamba_storage::local_song_id("/m/b.flac"));
        // A server song that is not here now stands first: it is skipped, and keeps its place.
        lib.save_local_playlist(&list("local:p:1", "Mine", &["s9", &b, &a, &b])).unwrap();
        lib.replace_all(&Default::default(), 5).unwrap();
        let mine = lib.local_playlists().unwrap().remove(0);
        let snapshot = lib.snapshot_with(false).unwrap();
        assert_eq!(songs_of(&mine, &snapshot).iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["B", "A", "B"]);
        assert_eq!((stored_position(&mine, &snapshot, 0), stored_position(&mine, &snapshot, 2), stored_position(&mine, &snapshot, 3)), (Some(1), Some(3), None));
        drop(storage);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn only_later_repeats_are_duplicates() {
        assert!(duplicate_positions(["a", "b", "c"]).is_empty());
        assert_eq!(duplicate_positions(["a", "b", "a", "c", "b", "a"]), [2, 4, 5]);
        assert!(duplicate_positions(std::iter::empty::<&str>()).is_empty());
    }

    #[test]
    fn mixes_take_no_songs_and_another_persons_is_not_listed() {
        let list = |id: &str, owner: &str, comment: Option<&str>| Playlist { id: id.into(), name: id.into(), song_count: None, duration: None, owner: Some(owner.into()), cover_art: None, comment: comment.map(Into::into) };
        let mix = Some(vizamba_core::mixes::MARK_TODAY);
        assert!(!playlist_takes(&list("t", "alice", mix), "s1"));
        assert!(playlist_takes(&list("p", "alice", None), "s1"));
        assert!(!playlist_takes(&list("p", "alice", None), "local:s:x"));
        let server = vec![list("t", "alice", mix), list("b", "bob", mix), list("r", "bob", None)];
        let listed: Vec<String> = merged_playlists(server, &[], "alice").into_iter().map(|p| p.id).collect();
        assert_eq!(listed, ["t", "r"]);
    }
}
