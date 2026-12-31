//! The index of cached files (songs and cover pictures) and the albums kept offline.
//!
//! The files themselves live in the cache folder; this index says what each one is, how big
//! it is and when it was last used, so the least recently used can be deleted first when the
//! cache is over its limit. Writes are durable.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use redb::{Database, Durability, ReadableDatabase, ReadableTable};

use crate::db::{Storage, CACHE_BY_ACCESS, CACHE_ENTRIES, OFFLINE_ALBUMS};
use crate::error::Result;
use crate::model::{CacheEntry, CacheKind, OfflineAlbum};
use crate::stored::{decode, encode, StoredCacheEntry, StoredOfflineAlbum};

/// Index key of a cached song.
pub fn song_key(song_id: &str) -> String {
    // The same name the file has on disk, so the index and the folder always agree.
    format!("song:{}", safe_file_stem(song_id))
}

/// Index key of a cached cover picture.
pub fn cover_key(cover_id: &str) -> String {
    format!("cover:{}", safe_file_stem(cover_id))
}

/// A file name (without its extension) made from text that came from a server: anything but letters, digits,
/// `-` and `_` becomes `_`, so it can never leave its folder, and a name Windows keeps for a device (`CON`, `NUL`,
/// `AUX`, `PRN`, `COM1`…`COM9`, `LPT1`…`LPT9`, also with an extension) gets a `_` in front, so it is a plain file
/// there too. An empty name becomes `_`.
pub fn safe_file_stem(text: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let upper = clean.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT")) && upper.len() == 4 && upper.as_bytes()[3].is_ascii_digit());
    if clean.is_empty() || reserved {
        format!("_{clean}")
    } else {
        clean
    }
}


/// An entry of the index. `None` when its bytes cannot be read: the index is only a copy of what the folder holds, so such an
/// entry counts as missing (the next [`CacheRepo::reconcile`] writes it again) instead of failing everything else.
fn readable(bytes: &[u8]) -> Option<CacheEntry> {
    decode::<StoredCacheEntry>(bytes).ok().map(Into::into)
}

/// Take the place by age of what was stored under `key`. One that cannot be read does not say where that was.
fn unplace(by_access: &mut redb::Table<(u64, &str), ()>, key: &str, old: &[u8]) -> Result<Option<CacheEntry>> {
    let old = readable(old);
    match &old {
        Some(e) => {
            by_access.remove((e.last_access_ms, key))?;
        }
        None => by_access.retain(|(_, k), _| k != key)?,
    }
    Ok(old)
}

fn offline_in(table: &impl ReadableTable<&'static str, &'static [u8]>) -> Result<Vec<OfflineAlbum>> {
    let mut out = Vec::new();
    for row in table.iter()? {
        let (_, v) = row?;
        out.push(decode::<StoredOfflineAlbum>(v.value())?.into());
    }
    Ok(out)
}

pub struct CacheRepo {
    db: Arc<Database>,
}

impl Storage {
    pub fn cache(&self) -> CacheRepo {
        CacheRepo { db: self.db.clone() }
    }
}

impl CacheRepo {
    /// Add a file to the index (or update it).
    pub fn record(&self, e: &CacheEntry) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            let mut entries = write.open_table(CACHE_ENTRIES)?;
            let mut by_access = write.open_table(CACHE_BY_ACCESS)?;
            let old = entries.get(e.key.as_str())?.map(|v| v.value().to_vec());
            if let Some(bytes) = old {
                unplace(&mut by_access, &e.key, &bytes)?;
            }
            entries.insert(e.key.as_str(), encode(&StoredCacheEntry::from(e))?.as_slice())?;
            by_access.insert((e.last_access_ms, e.key.as_str()), ())?;
        }
        write.commit()?;
        Ok(())
    }

    pub fn get(&self, key: &str) -> Result<Option<CacheEntry>> {
        let read = self.db.begin_read()?;
        let entries = read.open_table(CACHE_ENTRIES)?;
        let Some(v) = entries.get(key)? else { return Ok(None) };
        let stored: StoredCacheEntry = decode(v.value())?;
        Ok(Some(stored.into()))
    }

    /// Mark a file as used just now. Returns false if it is not in the index.
    /// Read and written in one transaction: between two, an entry removed meanwhile would come back.
    pub fn touch(&self, key: &str, now_ms: u64) -> Result<bool> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        let found = {
            let mut entries = write.open_table(CACHE_ENTRIES)?;
            let mut by_access = write.open_table(CACHE_BY_ACCESS)?;
            let old = entries.get(key)?.and_then(|v| readable(v.value()));
            match old {
                Some(mut e) => {
                    by_access.remove((e.last_access_ms, key))?;
                    e.last_access_ms = now_ms;
                    entries.insert(key, encode(&StoredCacheEntry::from(&e))?.as_slice())?;
                    by_access.insert((now_ms, key), ())?;
                    true
                }
                None => false,
            }
        };
        write.commit()?;
        Ok(found)
    }

    /// Take a file out of the index (the caller deletes the file). The entry and its place by age go together, both read
    /// and removed in one transaction.
    pub fn remove(&self, key: &str) -> Result<bool> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        let found = {
            let mut entries = write.open_table(CACHE_ENTRIES)?;
            let old = entries.remove(key)?.map(|v| v.value().to_vec());
            match old {
                Some(bytes) => {
                    unplace(&mut write.open_table(CACHE_BY_ACCESS)?, key, &bytes)?;
                    true
                }
                None => false,
            }
        };
        write.commit()?;
        Ok(found)
    }

    /// Everything of one kind, in no particular order.
    pub fn entries(&self, kind: CacheKind) -> Result<Vec<CacheEntry>> {
        let read = self.db.begin_read()?;
        let table = read.open_table(CACHE_ENTRIES)?;
        let mut out = Vec::new();
        for row in table.iter()? {
            let (_, v) = row?;
            out.extend(readable(v.value()).filter(|e| e.kind == kind));
        }
        Ok(out)
    }

    pub fn offline_keys(&self) -> Result<HashSet<String>> {
        let mut keys = HashSet::new();
        for album in self.offline_albums()? {
            keys.extend(album.songs.iter().map(|(id, _)| song_key(id)));
        }
        Ok(keys)
    }

    pub fn total_size(&self, kind: CacheKind) -> Result<u64> {
        Ok(self.entries(kind)?.iter().fold(0, |sum, e| sum.saturating_add(e.size)))
    }

    /// Remove the least recently used files of `kind` from the index until the rest fit in
    /// `max_bytes`. Files in `keep`, songs of albums kept offline, and other kinds are never
    /// touched. Returns what was removed, so the caller can delete those files.
    pub fn evict(&self, kind: CacheKind, max_bytes: u64, keep: &HashSet<String>) -> Result<Vec<CacheEntry>> {
        let mut protected = keep.clone();
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        // Read in the same transaction, so an album kept a moment ago is seen. One that cannot be read stops the clean-up:
        // taken for nothing, its songs would be deleted.
        for album in offline_in(&write.open_table(OFFLINE_ALBUMS)?)? {
            protected.extend(album.songs.iter().map(|(id, _)| song_key(id)));
        }
        let mut removed = Vec::new();
        {
            let mut entries = write.open_table(CACHE_ENTRIES)?;
            let mut by_access = write.open_table(CACHE_BY_ACCESS)?;
            // Oldest first.
            let mut order: Vec<(u64, String)> = Vec::new();
            for row in by_access.iter()? {
                let (k, _) = row?;
                let (at, key) = k.value();
                order.push((at, key.to_string()));
            }
            let mut sizes = std::collections::HashMap::new();
            let mut total = 0u64;
            for (_, key) in &order {
                if let Some(e) = entries.get(key.as_str())?.and_then(|v| readable(v.value())).filter(|e| e.kind == kind) {
                    total = total.saturating_add(e.size);
                    sizes.insert(key.clone(), e);
                }
            }
            for (at, key) in order {
                if total <= max_bytes {
                    break;
                }
                let Some(e) = sizes.remove(&key) else { continue };
                if protected.contains(&key) {
                    continue;
                }
                entries.remove(key.as_str())?;
                by_access.remove((at, key.as_str()))?;
                total = total.saturating_sub(e.size);
                removed.push(e);
            }
        }
        write.commit()?;
        Ok(removed)
    }

    /// Bring the index in line with what is really on disk for one kind: files that are not
    /// indexed yet are added (with the access time given), rows whose file is gone are removed, and a
    /// row whose file moved or changed size is corrected. Two files for one key (a song whose file type
    /// changed on the server) keep the newer one; the paths of the others are given back, to be deleted.
    pub fn reconcile(&self, kind: CacheKind, on_disk: &[CacheEntry]) -> Result<Vec<String>> {
        let mut disk: HashMap<&str, &CacheEntry> = HashMap::new();
        let mut stale = Vec::new();
        for e in on_disk {
            match disk.get(e.key.as_str()) {
                Some(kept) if kept.last_access_ms >= e.last_access_ms => stale.push(e.path.clone()),
                Some(kept) => {
                    stale.push(kept.path.clone());
                    disk.insert(e.key.as_str(), e);
                }
                None => {
                    disk.insert(e.key.as_str(), e);
                }
            }
        }
        let known = self.entries(kind)?;
        let known_keys: HashSet<&str> = known.iter().map(|e| e.key.as_str()).collect();
        for old in &known {
            match disk.get(old.key.as_str()) {
                None => {
                    self.remove(&old.key)?;
                }
                Some(now) if now.path != old.path || now.size != old.size => self.record(&CacheEntry { path: now.path.clone(), size: now.size, ..old.clone() })?,
                Some(_) => {}
            }
        }
        for new in disk.values().filter(|e| !known_keys.contains(e.key.as_str())) {
            self.record(new)?;
        }
        Ok(stale)
    }

    // ---- albums kept offline ----

    pub fn put_offline_album(&self, a: &OfflineAlbum) -> Result<()> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        {
            write.open_table(OFFLINE_ALBUMS)?.insert(a.id.as_str(), encode(&StoredOfflineAlbum::from(a))?.as_slice())?;
        }
        write.commit()?;
        Ok(())
    }

    pub fn remove_offline_album(&self, id: &str) -> Result<bool> {
        let mut write = self.db.begin_write()?;
        write.set_durability(Durability::Immediate)?;
        let existed = {
            let mut t = write.open_table(OFFLINE_ALBUMS)?;
            let had = t.remove(id)?.is_some();
            had
        };
        write.commit()?;
        Ok(existed)
    }

    pub fn offline_albums(&self) -> Result<Vec<OfflineAlbum>> {
        let read = self.db.begin_read()?;
        let mut out = offline_in(&read.open_table(OFFLINE_ALBUMS)?)?;
        out.sort_by(|a: &OfflineAlbum, b| a.name.cmp(&b.name));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, size: u64, at: u64) -> CacheEntry {
        CacheEntry { key: song_key(id), path: format!("/cache/{id}.flac"), size, last_access_ms: at, kind: CacheKind::Song }
    }

    fn keys(v: &[CacheEntry]) -> Vec<String> {
        let mut k: Vec<String> = v.iter().map(|e| e.key.clone()).collect();
        k.sort();
        k
    }

    #[test]
    fn entries_round_trip() {
        let s = Storage::in_memory().unwrap();
        let e = entry("a", 100, 5);
        s.cache().record(&e).unwrap();
        assert_eq!(s.cache().get(&e.key).unwrap(), Some(e.clone()));
        assert_eq!(s.cache().get("song:none").unwrap(), None);
        let cover = CacheEntry { key: cover_key("c"), path: "/c/c.img".into(), size: 7, last_access_ms: 1, kind: CacheKind::Cover };
        s.cache().record(&cover).unwrap();
        assert_eq!(s.cache().get(&cover.key).unwrap(), Some(cover));
        assert_eq!(s.cache().total_size(CacheKind::Song).unwrap(), 100);
        assert_eq!(s.cache().total_size(CacheKind::Cover).unwrap(), 7);
    }

    #[test]
    fn the_least_recently_used_go_first_and_the_cache_ends_under_its_cap() {
        let s = Storage::in_memory().unwrap();
        for (id, at) in [("old", 10), ("mid", 20), ("new", 30)] {
            s.cache().record(&entry(id, 100, at)).unwrap();
        }
        let removed = s.cache().evict(CacheKind::Song, 250, &HashSet::new()).unwrap();
        assert_eq!(keys(&removed), ["song:old"]); // 300 -> 200, under the cap of 250
        assert!(s.cache().total_size(CacheKind::Song).unwrap() <= 250);
        // Playing "mid" makes it the newest: now "new" is the oldest.
        assert!(s.cache().touch("song:mid", 99).unwrap());
        let removed = s.cache().evict(CacheKind::Song, 150, &HashSet::new()).unwrap();
        assert_eq!(keys(&removed), ["song:new"]);
        assert_eq!(keys(&s.cache().entries(CacheKind::Song).unwrap()), ["song:mid"]);
        assert!(!s.cache().touch("song:gone", 1).unwrap());
    }

    /// An entry whose bytes cannot be read (damaged, or written by a newer version).
    fn spoil(s: &Storage, key: &str) {
        let write = s.db.begin_write().unwrap();
        write.open_table(CACHE_ENTRIES).unwrap().insert(key, [0xFF; 9].as_slice()).unwrap();
        write.commit().unwrap();
    }

    #[test]
    fn one_unreadable_entry_does_not_stop_the_cache_from_being_kept_small() {
        let s = Storage::in_memory().unwrap();
        for (id, at) in [("bad", 1), ("old", 2), ("new", 3)] {
            s.cache().record(&entry(id, 100, at)).unwrap();
        }
        spoil(&s, "song:bad");
        assert_eq!(keys(&s.cache().entries(CacheKind::Song).unwrap()), ["song:new", "song:old"]);
        assert_eq!(keys(&s.cache().evict(CacheKind::Song, 150, &HashSet::new()).unwrap()), ["song:old"]);
        // The next look at the folder puts it right, and it counts once.
        s.cache().reconcile(CacheKind::Song, &[entry("bad", 100, 9), entry("new", 100, 3)]).unwrap();
        assert_eq!(s.cache().get("song:bad").unwrap(), Some(entry("bad", 100, 9)));
        assert!(s.cache().evict(CacheKind::Song, 200, &HashSet::new()).unwrap().is_empty());
        spoil(&s, "song:bad");
        assert!(!s.cache().touch("song:bad", 20).unwrap());
        assert!(s.cache().remove("song:bad").unwrap());
    }

    #[test]
    fn protected_files_and_other_kinds_are_never_evicted() {
        let s = Storage::in_memory().unwrap();
        for (id, at) in [("queued", 1), ("kept", 2), ("plain", 3)] {
            s.cache().record(&entry(id, 100, at)).unwrap();
        }
        let cover = CacheEntry { key: cover_key("c"), path: "/c".into(), size: 500, last_access_ms: 0, kind: CacheKind::Cover };
        s.cache().record(&cover).unwrap();
        s.cache()
            .put_offline_album(&OfflineAlbum { id: "al".into(), name: "Kept".into(), songs: vec![("kept".into(), Some("flac".into()))] })
            .unwrap();
        let keep: HashSet<String> = [song_key("queued")].into();
        // Even a cap of zero leaves the queue's song, the kept album's song and the cover alone.
        let removed = s.cache().evict(CacheKind::Song, 0, &keep).unwrap();
        assert_eq!(keys(&removed), ["song:plain"]);
        assert!(s.cache().get(&cover.key).unwrap().is_some());
        // Letting the album go makes its song evictable again.
        assert!(s.cache().remove_offline_album("al").unwrap());
        let removed = s.cache().evict(CacheKind::Song, 0, &keep).unwrap();
        assert_eq!(keys(&removed), ["song:kept"]);
    }

    #[test]
    fn the_access_index_stays_consistent_through_updates_and_removals() {
        let s = Storage::in_memory().unwrap();
        s.cache().record(&entry("a", 10, 1)).unwrap();
        s.cache().record(&entry("a", 20, 2)).unwrap(); // updated: one row, not two
        s.cache().record(&entry("b", 10, 3)).unwrap();
        assert_eq!(s.cache().entries(CacheKind::Song).unwrap().len(), 2);
        assert!(s.cache().remove("song:b").unwrap());
        assert!(!s.cache().remove("song:b").unwrap());
        // Evicting everything must find exactly the one remaining row (a stale index row
        // would show up as an extra or missing result).
        let removed = s.cache().evict(CacheKind::Song, 0, &HashSet::new()).unwrap();
        assert_eq!(keys(&removed), ["song:a"]);
        assert_eq!(removed[0].size, 20);
    }

    #[test]
    fn reconcile_adds_unknown_files_and_forgets_missing_ones() {
        let s = Storage::in_memory().unwrap();
        s.cache().record(&entry("gone", 10, 1)).unwrap();
        s.cache().record(&entry("stays", 10, 2)).unwrap();
        s.cache().reconcile(CacheKind::Song, &[entry("stays", 10, 99), entry("fresh", 30, 5)]).unwrap();
        assert_eq!(keys(&s.cache().entries(CacheKind::Song).unwrap()), ["song:fresh", "song:stays"]);
        // A file already known keeps the access time it has (it is not reset by a scan).
        assert_eq!(s.cache().get("song:stays").unwrap().unwrap().last_access_ms, 2);
    }

    #[test]
    fn reconcile_keeps_the_newer_of_two_files_for_one_song_and_corrects_sizes() {
        let s = Storage::in_memory().unwrap();
        s.cache().record(&entry("zero", 0, 1)).unwrap(); // indexed when its size could not be read
        let old = CacheEntry { path: "/cache/dup.audio".into(), ..entry("dup", 5, 10) };
        let new = CacheEntry { path: "/cache/dup.flac".into(), ..entry("dup", 50, 20) };
        let stale = s.cache().reconcile(CacheKind::Song, &[old, new, entry("zero", 40, 1)]).unwrap();
        assert_eq!(stale, vec!["/cache/dup.audio".to_string()], "the older copy is given back to be deleted");
        let dup = s.cache().get(&song_key("dup")).unwrap().unwrap();
        assert_eq!((dup.path.as_str(), dup.size), ("/cache/dup.flac", 50));
        assert_eq!(s.cache().get(&song_key("zero")).unwrap().unwrap().size, 40, "a size of 0 is corrected");
    }

    #[test]
    fn index_keys_are_the_names_the_files_have_on_disk() {
        assert_eq!(song_key("a/b"), "song:a_b");
        assert_eq!(song_key("NUL"), "song:_NUL");
        assert_eq!(cover_key("al-1"), "cover:al-1");
    }

    #[test]
    fn kept_albums_round_trip() {
        let s = Storage::in_memory().unwrap();
        let a = OfflineAlbum { id: "al1".into(), name: "Neon Hours".into(), songs: vec![("s1".into(), Some("flac".into())), ("s2".into(), None)] };
        s.cache().put_offline_album(&a).unwrap();
        assert_eq!(s.cache().offline_albums().unwrap(), vec![a]);
    }

    #[test]
    fn removing_while_recording_leaves_no_stray_age_row() {
        let s = Storage::in_memory().unwrap();
        let cache = s.cache();
        for round in 0..200u64 {
            cache.record(&entry("a", 1, round * 2)).unwrap();
            std::thread::scope(|scope| {
                scope.spawn(|| cache.record(&entry("a", 1, round * 2 + 1)).unwrap());
                scope.spawn(|| cache.remove(&song_key("a")).unwrap());
            });
            let read = s.db.begin_read().unwrap();
            let entries = read.open_table(CACHE_ENTRIES).unwrap().iter().unwrap().count();
            let ages = read.open_table(CACHE_BY_ACCESS).unwrap().iter().unwrap().count();
            assert_eq!(ages, entries, "round {round}");
        }
    }
}
