//! Settings > Music sources > Offline files and Advanced: what is kept by rule, the clean-up, and what everything takes
//! (the desktop's `upkeep_view`).

use std::collections::HashSet;
use std::path::Path;

use serde_json::{json, Value};
use vizamba_core::download;
use vizamba_storage::auto_offline::{self, AUTO};
use vizamba_storage::model::{CacheKind, OfflineAlbum};
use vizamba_storage::song_key;

use crate::session::Session;

const MONTH_MS: u64 = 30 * 24 * 3600 * 1000;

fn walk(dir: &Path, which: &dyn Fn(&str) -> bool, remove: bool) -> u64 {
    let mut total = 0;
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        let Ok(meta) = f.metadata() else { continue };
        if meta.is_file() && which(&name) && (!remove || std::fs::remove_file(f.path()).is_ok()) {
            total += meta.len();
        }
    }
    total
}

fn begins(set: &HashSet<String>, name: &str) -> bool {
    name.split_once('.').is_some_and(|(stem, _)| set.contains(stem))
}

fn stems(records: &[OfflineAlbum], automatic: bool) -> HashSet<String> {
    records.iter().filter(|o| o.id.starts_with(AUTO) == automatic).flat_map(|o| o.songs.iter().map(|(s, _)| download::safe_file_stem(s))).collect()
}

impl Session {
    /// One of the upkeep calls; `args` is JSON. Blocks.
    pub fn upkeep(&self, call: &str, args: &Value) -> Value {
        let records = self.kept_records();
        let (kept, automatic) = (stems(&records, false), stems(&records, true));
        let referred: HashSet<String> = self.storage().cache().entries(CacheKind::Song).unwrap_or_default().iter().filter_map(|e| Path::new(&e.path).file_name()?.to_str()?.split_once('.').map(|(s, _)| s.to_string())).collect();
        let dir = self.dir();
        // (A file that is still arriving is not unused; what a closed app left goes at the next start.)
        let unused = |n: &str| !begins(&kept, n) && !begins(&automatic, n) && !begins(&referred, n) && !n.ends_with(".part") && !n.ends_with(".len");
        match call {
            "sizes" => json!({
                "kept": walk(&dir, &|n| begins(&kept, n), false),
                "automatic": walk(&dir, &|n| !begins(&kept, n) && begins(&automatic, n), false),
                "recent": walk(&dir, &|n| !begins(&kept, n) && !begins(&automatic, n), false),
                "unused": walk(&dir, &unused, false),
                "downloading": self.downloading_now(),
                "failed": self.failed(),
                "playlists": self.library_playlists(),
            }),
            "removeUnused" => json!(walk(&dir, &unused, true)),
            "removeAll" => {
                records.iter().for_each(|r| {
                    let _ = self.release(&r.id);
                });
                let freed = walk(&dir, &|n| begins(&kept, n) || begins(&automatic, n), true);
                // A file that is gone no longer counts as room taken.
                let cache = self.storage().cache();
                for e in cache.entries(CacheKind::Song).unwrap_or_default() {
                    if !Path::new(&e.path).exists() {
                        let _ = cache.remove(&e.key);
                    }
                }
                json!(freed)
            }
            "unplayed" => {
                let months = args.get("months").and_then(Value::as_u64).unwrap_or(0);
                if months > 0 {
                    let keep: HashSet<String> = records.iter().flat_map(|o| o.songs.iter().map(|(s, _)| song_key(s))).collect();
                    let before = crate::session::now_ms().saturating_sub(months * MONTH_MS);
                    let cache = self.storage().cache();
                    for e in cache.entries(CacheKind::Song).unwrap_or_default() {
                        if e.last_access_ms < before && !keep.contains(&e.key) && std::fs::remove_file(&e.path).is_ok() {
                            let _ = cache.remove(&e.key);
                        }
                    }
                }
                Value::Null
            }
            "rules" => {
                self.apply_rules(args);
                Value::Null
            }
            "retry" => {
                self.forget_failed();
                self.resume_offline();
                Value::Null
            }
            _ => Value::Null,
        }
    }

    /// `{favourites, playlists: [ids], newest, mostMb}`: work out what the rules keep and make the records so.
    fn apply_rules(&self, args: &Value) {
        let library = self.library_now();
        // The rules are worked out from the server's library. Without one that has been read, every rule would come out
        // empty and release what it keeps; a change of rules then waits for the next sync.
        if !self.has_server() || library.last_sync.is_none() {
            return;
        }
        // The phone's own files are never copied into the cache.
        let song = |id: &str| library.song(id).filter(|s| !vizamba_storage::is_local(&s.id)).map(|s| (s.id.clone(), s.suffix.clone(), s.size.unwrap_or(0)));
        let mut wanted = Vec::new();
        if args.get("favourites").and_then(Value::as_bool).unwrap_or(false) {
            let ids = self.favourite_ids();
            wanted.push(auto_offline::Wanted { id: "favourites".into(), name: args.get("favouritesName").and_then(Value::as_str).unwrap_or("Favourites").into(), songs: ids.iter().filter_map(|i| song(i)).collect() });
        }
        for id in args.get("playlists").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if let Some(list) = library.playlists.iter().find(|l| l.playlist.id == id) {
                wanted.push(auto_offline::Wanted { id: format!("playlist:{id}"), name: list.playlist.name.clone(), songs: list.song_ids.iter().filter_map(|i| song(i)).collect() });
            }
        }
        let newest = args.get("newest").and_then(Value::as_u64).unwrap_or(0) as u32;
        if newest > 0 {
            // A server that cannot be asked changes nothing: what is kept as newest stays.
            let albums = self.newest_albums(newest).unwrap_or_else(|| auto_offline::newest_kept(&self.kept_records()));
            for album in albums {
                if let Some(d) = library.album_detail(&album) {
                    wanted.push(auto_offline::Wanted { id: format!("newest:{album}"), name: d.album.name.clone(), songs: d.songs.iter().filter_map(|s| song(&s.id)).collect() });
                }
            }
        }
        let most = args.get("mostMb").and_then(Value::as_u64).unwrap_or(0) * 1_048_576;
        self.set_rule_records(auto_offline::records(wanted, most));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizamba_storage::model::CacheEntry;

    #[test]
    fn removing_every_kept_file_also_takes_it_out_of_the_cache_list() {
        let dir = std::env::temp_dir().join(format!("se-android-remove-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let s = Session::local(&dir, None, false, false).unwrap();
        std::fs::create_dir_all(s.dir()).unwrap();
        let path = s.dir().join(format!("{}.mp3", download::safe_file_stem("k")));
        std::fs::write(&path, [0u8; 300]).unwrap();
        let entry = CacheEntry { key: song_key("k"), path: path.to_string_lossy().into(), size: 300, last_access_ms: 1, kind: CacheKind::Song };
        s.storage().cache().record(&entry).unwrap();
        s.keep_for_test(OfflineAlbum { id: "album:a".into(), name: "A".into(), songs: vec![("k".into(), None)] });
        assert_eq!(s.upkeep("removeAll", &Value::Null), json!(300));
        assert!(!path.exists());
        assert_eq!(s.cache_size(), 0, "a file that is gone takes no room");
    }
}
