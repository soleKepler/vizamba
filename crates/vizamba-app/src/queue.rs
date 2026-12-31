//! The play queue: the app's single source of truth for what plays and in which order.
//!
//! The engine only ever plays the track it is told to play and preloads the one
//! it is told comes next; everything else (order, shuffle, repeat, skipping) is
//! decided here, as plain data with no UI or audio, so it is easy to test.

// Some operations (clear, move, play next, remove) wait for the queue UI.
#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use vizamba_audio::Track;
use vizamba_storage::model::{QueueEntry, QueueMeta, QueueSnapshot};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    /// Start over after the last track.
    All,
    /// Keep playing the current track.
    One,
}

impl Repeat {
    pub fn cycle(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Repeat::Off => "REPEAT: OFF",
            Repeat::All => "REPEAT: ALL",
            Repeat::One => "REPEAT: ONE",
        }
    }
}

/// What the app knows about an entry beyond its file (songs from a server).
#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    /// The song's id, if it is a song of the library: the server's (the file is then a cache
    /// file) or this device's own (the file is then the song itself).
    pub id: Option<String>,
    pub suffix: Option<String>,
    /// Cover art id on the server.
    pub cover_art: Option<String>,
}

impl Meta {
    /// The id a server knows the song by; none for a file of this device's own.
    pub fn server_id(&self) -> Option<&str> {
        self.id.as_deref().filter(|id| !vizamba_storage::is_local(id))
    }
}

#[derive(Default)]
pub struct Queue {
    meta: std::collections::HashMap<u64, Meta>,
    /// In display order. `Track::id` is the entry's unique, never reused id.
    entries: Vec<Track>,
    /// Play order (entry ids) while shuffle is on; ignored otherwise.
    shuffled: Vec<u64>,
    current: Option<u64>,
    pub repeat: Repeat,
    shuffle: bool,
    next_id: u64,
}

impl Queue {
    pub fn new() -> Self {
        Self::default()
    }

    // ---- what is the server's and what is this device's ----

    /// The cache keys of the queued server songs: cleaning the cache leaves their files.
    pub fn cache_keys(&self) -> HashSet<String> {
        self.entries.iter().filter_map(|t| self.meta.get(&t.id).and_then(Meta::server_id)).map(vizamba_storage::song_key).collect()
    }

    /// The entries that leave with the server: its songs. Music files on this device stay.
    pub fn server_entries(&self) -> Vec<u64> {
        self.entries.iter().map(|t| t.id).filter(|id| self.meta.get(id).is_some_and(|m| m.server_id().is_some())).collect()
    }

    /// Gives entries saved without an id the id (and file type) of the local song their file is.
    pub fn give_local_ids(&mut self, local: &HashMap<PathBuf, (String, Option<String>)>) {
        for t in &self.entries {
            let (Some(meta), Some((id, suffix))) = (self.meta.get_mut(&t.id), local.get(&t.path)) else { continue };
            if meta.id.is_none() {
                meta.id = Some(id.clone());
                meta.suffix = suffix.clone();
            }
        }
    }

    // ---- saving and restoring ----

    /// A cheap fingerprint of everything that is saved except the playback position:
    /// when it changes, the queue needs saving again.
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        // (Looked at ten times a second: nothing is collected for it.)
        self.entries.len().hash(&mut h);
        for t in &self.entries {
            t.id.hash(&mut h);
        }
        self.shuffled.hash(&mut h);
        (self.current, self.shuffle, self.repeat as u8, self.next_id).hash(&mut h);
        h.finish()
    }

    pub fn to_snapshot(&self, position_ms: u64) -> QueueSnapshot {
        // A station on the air is not a file: it cannot be played again after a restart, so it is not kept.
        let files: std::collections::HashSet<u64> = self.entries.iter().filter(|t| !vizamba_audio::live::is_live(&t.path)).map(|t| t.id).collect();
        let kept = |id: u64| files.contains(&id);
        QueueSnapshot {
            entries: self
                .entries
                .iter()
                .filter(|t| !vizamba_audio::live::is_live(&t.path))
                .map(|t| QueueEntry {
                    id: t.id,
                    // A name that is not text is written as the local library writes it (its bytes), in the same string:
                    // the saved form stays, and an older Vizamba sees only that one file as missing.
                    path: super::kept_path(&t.path),
                    meta: self.meta.get(&t.id).map(|m| QueueMeta {
                        title: m.title.clone(),
                        artist: m.artist.clone(),
                        album: m.album.clone(),
                        song_id: m.id.clone(),
                        suffix: m.suffix.clone(),
                        cover_art: m.cover_art.clone(),
                    }),
                })
                .collect(),
            current: self.current.filter(|c| kept(*c)),
            position_ms,
            shuffle: self.shuffle,
            shuffled: self.shuffled.iter().copied().filter(|id| kept(*id)).collect(),
            repeat: self.repeat as u8,
            next_id: self.next_id,
        }
    }

    /// Never gives an id `before` has given out: what was worked out for an entry is kept by its id, and an earlier queue
    /// brought back must not count over the ids used since.
    pub fn keep_ids_after(&mut self, before: &Queue) {
        self.next_id = self.next_id.max(before.next_id);
    }

    pub fn from_snapshot(s: &QueueSnapshot) -> Queue {
        let mut q = Queue::new();
        for e in &s.entries {
            q.entries.push(Track { id: e.id, path: super::local_path(&e.path) });
            if let Some(m) = &e.meta {
                q.meta.insert(
                    e.id,
                    Meta {
                        title: m.title.clone(),
                        artist: m.artist.clone(),
                        album: m.album.clone(),
                        id: m.song_id.clone(),
                        suffix: m.suffix.clone(),
                        cover_art: m.cover_art.clone(),
                    },
                );
            }
        }
        // Keep only what still makes sense (a damaged save must not break the queue).
        q.current = s.current.filter(|id| q.entries.iter().any(|t| t.id == *id));
        q.shuffle = s.shuffle && s.shuffled.len() == q.entries.len();
        q.shuffled = if q.shuffle { s.shuffled.clone() } else { Vec::new() };
        q.repeat = match s.repeat {
            1 => Repeat::All,
            2 => Repeat::One,
            _ => Repeat::Off,
        };
        q.next_id = s.next_id.max(q.entries.iter().map(|t| t.id + 1).max().unwrap_or(0));
        q
    }

    // ---- reading ----

    pub fn entries(&self) -> &[Track] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn get(&self, id: u64) -> Option<&Track> {
        self.entries.iter().find(|t| t.id == id)
    }

    /// The entry's song is in another file now.
    /// Point the saved files that have moved to where they are now.
    pub fn repoint(&mut self, moved: impl Fn(&std::path::Path) -> Option<std::path::PathBuf>) {
        for t in &mut self.entries {
            if let Some(path) = moved(&t.path) {
                t.path = path;
            }
        }
    }

    pub fn set_path(&mut self, id: u64, path: std::path::PathBuf) {
        if let Some(t) = self.entries.iter_mut().find(|t| t.id == id) {
            t.path = path;
        }
    }

    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.entries.iter().position(|t| t.id == id)
    }

    pub fn id_at(&self, i: usize) -> Option<u64> {
        if self.shuffle {
            self.shuffled.get(i).copied()
        } else {
            self.entries.get(i).map(|t| t.id)
        }
    }

    pub fn position_of(&self, id: u64) -> Option<usize> {
        if self.shuffle {
            self.shuffled.iter().position(|x| *x == id)
        } else {
            self.index_of(id)
        }
    }

    pub fn current(&self) -> Option<u64> {
        self.current
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current.and_then(|id| self.position_of(id))
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// Entry ids in the order they will play.
    pub fn order(&self) -> Vec<u64> {
        if self.shuffle { self.shuffled.clone() } else { self.entries.iter().map(|t| t.id).collect() }
    }

    /// What plays after the current track. `auto` is true when a track ended on
    /// its own (repeat-one repeats then) and false when the user pressed Next.
    pub fn peek_next(&self, auto: bool) -> Option<u64> {
        let Some(cur) = self.current else { return self.order().first().copied() };
        if auto && self.repeat == Repeat::One {
            return Some(cur);
        }
        self.next_after(cur)
    }

    /// What plays before the current track.
    pub fn peek_prev(&self) -> Option<u64> {
        self.prev_before(self.current?)
    }

    pub fn next_after(&self, id: u64) -> Option<u64> {
        let order = self.order();
        let pos = order.iter().position(|x| *x == id)?;
        order.get(pos + 1).copied().or_else(|| (self.repeat != Repeat::Off).then(|| order.first().copied()).flatten())
    }

    pub fn prev_before(&self, id: u64) -> Option<u64> {
        let order = self.order();
        let pos = order.iter().position(|x| *x == id)?;
        if pos > 0 {
            Some(order[pos - 1])
        } else if self.repeat == Repeat::All {
            order.last().copied()
        } else {
            None
        }
    }

    // ---- changing ----

    fn make_entry(&mut self, path: PathBuf) -> Track {
        let t = Track { id: self.next_id, path };
        self.next_id += 1;
        t
    }

    /// Append to the end. Returns the new entry's id.
    pub fn add(&mut self, path: PathBuf) -> u64 {
        let t = self.make_entry(path);
        let id = t.id;
        self.entries.push(t);
        if self.shuffle {
            self.shuffled.push(id);
        }
        id
    }

    /// Append a song with its details.
    pub fn add_song(&mut self, path: PathBuf, meta: Meta) -> u64 {
        let id = self.add(path);
        self.meta.insert(id, meta);
        id
    }

    pub fn meta(&self, id: u64) -> Option<&Meta> {
        self.meta.get(&id)
    }

    /// Change what is shown of an entry (a station's title line changes as its songs do).
    pub fn meta_mut(&mut self, id: u64) -> Option<&mut Meta> {
        self.meta.get_mut(&id)
    }

    /// Insert right after the current track ("play next").
    pub fn play_next(&mut self, path: PathBuf) -> u64 {
        let t = self.make_entry(path);
        let id = t.id;
        let at = self.current.and_then(|id| self.index_of(id)).map_or(0, |i| i + 1);
        self.entries.insert(at, t);
        if self.shuffle {
            let at = self.shuffled.iter().position(|x| Some(*x) == self.current).map_or(0, |i| i + 1);
            self.shuffled.insert(at, id);
        }
        id
    }

    /// "Play next" for a song with its details.
    pub fn play_next_song(&mut self, path: PathBuf, meta: Meta) -> u64 {
        let id = self.play_next(path);
        self.meta.insert(id, meta);
        id
    }

    /// Remove an entry. If it was playing, the current track becomes whatever
    /// would have come next.
    pub fn remove(&mut self, id: u64) {
        let successor = if self.current == Some(id) { self.peek_next(false).filter(|n| *n != id) } else { self.current };
        self.entries.retain(|t| t.id != id);
        self.meta.remove(&id);
        self.shuffled.retain(|x| *x != id);
        self.current = successor;
    }

    /// Move the entry in row `from` of the play order so that it ends up in row `to`.
    pub fn move_entry(&mut self, from: usize, to: usize) {
        if from >= self.len() || to >= self.len() {
            return;
        }
        if self.shuffle {
            let id = self.shuffled.remove(from);
            self.shuffled.insert(to, id);
        } else {
            let t = self.entries.remove(from);
            self.entries.insert(to, t);
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.meta.clear();
        self.shuffled.clear();
        self.current = None;
    }

    pub fn set_current(&mut self, id: u64) {
        if self.index_of(id).is_some() {
            self.current = Some(id);
        }
    }

    /// Turn shuffle on or off. On: the current track stays first, the rest is
    /// permuted using `seed`. Off: back to display order (the current track keeps playing).
    pub fn set_shuffle(&mut self, on: bool, seed: u64) {
        self.shuffle = on;
        self.shuffled.clear();
        if !on {
            return;
        }
        let mut rest: Vec<u64> = self.entries.iter().map(|t| t.id).filter(|id| Some(*id) != self.current).collect();
        let mut x = seed | 1;
        for i in (1..rest.len()).rev() {
            // xorshift64: plenty random for a shuffle, and needs no dependency.
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            rest.swap(i, (x % (i as u64 + 1)) as usize);
        }
        self.shuffled = self.current.into_iter().chain(rest).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(n: usize) -> Queue {
        let mut q = Queue::new();
        for i in 0..n {
            q.add(format!("/music/{i}.flac").into());
        }
        q
    }

    #[test]
    fn clearing_empties_the_queue_keeps_its_modes_and_never_reuses_an_id() {
        let mut q = queue(3);
        q.set_shuffle(true, 7);
        let old = q.order();
        q.set_current(old[1]);
        q.clear();
        assert_eq!((q.len(), q.current(), q.order().len(), q.shuffle()), (0, None, 0, true));
        q.add("/music/new.flac".into());
        assert!(!old.contains(&q.order()[0]), "an id of a cleared song is not given out again");
    }

    #[test]
    fn saving_a_long_shuffled_queue_does_not_search_it_once_for_every_song() {
        // Searched per song this takes seconds; it is done on the window's thread after every change to the queue.
        let mut q = queue(100_000);
        q.set_shuffle(true, 7);
        let started = std::time::Instant::now();
        let snap = q.to_snapshot(0);
        assert_eq!((snap.entries.len(), snap.shuffled.len()), (100_000, 100_000));
        assert!(started.elapsed() < std::time::Duration::from_millis(500), "{:?}", started.elapsed());
    }

    fn walk(q: &mut Queue, steps: usize) -> Vec<u64> {
        let mut out = vec![q.current().unwrap()];
        for _ in 0..steps {
            match q.peek_next(true) {
                Some(n) => {
                    q.set_current(n);
                    out.push(n);
                }
                None => break,
            }
        }
        out
    }

    #[test]
    fn play_next_goes_right_after_the_current_song_and_keeps_its_details() {
        let meta = |t: &str| Meta { title: t.to_string(), artist: None, album: None, id: Some(t.to_string()), suffix: None, cover_art: None };
        let mut q = queue(3);
        q.set_current(1);
        let id = q.play_next_song("/music/new.flac".into(), meta("new"));
        assert_eq!(q.meta(id).map(|m| m.title.as_str()), Some("new"));
        assert_eq!(q.peek_next(false), Some(id));
        // In shuffle order too: it is the very next song.
        q.set_shuffle(true, 7);
        let other = q.play_next_song("/music/other.flac".into(), meta("other"));
        assert_eq!(q.peek_next(false), Some(other));
    }

    #[test]
    fn plays_in_order_and_stops_at_the_end() {
        let mut q = queue(3);
        q.set_current(0);
        assert_eq!(walk(&mut q, 10), vec![0, 1, 2]);
        assert_eq!(q.peek_next(false), None);
        assert_eq!(q.peek_prev(), Some(1));
    }

    #[test]
    fn repeat_modes() {
        let mut q = queue(3);
        q.set_current(2);
        q.repeat = Repeat::All;
        assert_eq!(q.peek_next(true), Some(0)); // wraps
        q.set_current(0);
        assert_eq!(q.peek_prev(), Some(2)); // and wraps backwards
        q.repeat = Repeat::One;
        assert_eq!(q.peek_next(true), Some(0)); // track ended on its own: again
        assert_eq!(q.peek_next(false), Some(1)); // user pressed Next: move on
        assert_eq!(Repeat::Off.cycle().cycle().cycle(), Repeat::Off);
    }

    #[test]
    fn a_queue_round_trips_through_a_snapshot() {
        let mut q = queue(5);
        let id = q.add_song(
            "/cache/s.flac".into(),
            Meta { title: "T".into(), artist: Some("A".into()), album: None, id: Some("s".into()), suffix: Some("flac".into()), cover_art: None },
        );
        q.set_current(2);
        q.repeat = Repeat::All;
        q.set_shuffle(true, 7);
        let snap = q.to_snapshot(12_345);
        assert_eq!(snap.position_ms, 12_345);
        let back = Queue::from_snapshot(&snap);
        assert_eq!(back.entries().iter().map(|t| t.id).collect::<Vec<_>>(), q.entries().iter().map(|t| t.id).collect::<Vec<_>>());
        assert_eq!((back.current(), back.shuffle(), back.repeat), (Some(2), true, Repeat::All));
        assert_eq!(back.meta(id), q.meta(id));
        assert_eq!(back.peek_next(true), q.peek_next(true)); // same shuffled order
        assert_eq!(back.fingerprint(), q.fingerprint());
        // New entries never reuse an id.
        let mut back = back;
        assert!(back.add("/x".into()) > id);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_whose_name_is_not_text_is_still_in_the_saved_queue() {
        use std::os::unix::ffi::OsStringExt;
        let path = PathBuf::from(std::ffi::OsString::from_vec(b"/music/caf\xe9.mp3".to_vec()));
        let mut q = Queue::new();
        q.add(path.clone());
        q.add(PathBuf::from("/music/caf\u{e9}.mp3"));
        let dir = std::env::temp_dir().join(format!("sg-queue-names-{}", std::process::id()));
        let storage = vizamba_storage::Storage::open(&dir.join("db.redb")).unwrap();
        storage.queue().save(&q.to_snapshot(0)).unwrap();
        let saved = storage.queue().load().unwrap().unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let back = Queue::from_snapshot(&saved);
        assert_eq!(back.entries()[0].path, path);
        assert_eq!(back.entries()[1].path, PathBuf::from("/music/caf\u{e9}.mp3"), "a name that is text is kept as it is");
        assert_eq!(saved.entries[1].path, "/music/caf\u{e9}.mp3");
        // An older Vizamba takes the saved words as a path and writes them back: they must come through that unchanged.
        let older: Vec<String> = saved.entries.iter().map(|e| PathBuf::from(e.path.clone()).to_string_lossy().into_owned()).collect();
        assert_eq!(older, saved.entries.iter().map(|e| e.path.clone()).collect::<Vec<_>>());
    }

    fn song(id: Option<&str>) -> Meta {
        Meta { title: "T".into(), artist: None, album: None, id: id.map(Into::into), suffix: None, cover_art: None }
    }

    #[test]
    fn a_saved_queue_without_ids_gets_them() {
        let mut q = Queue::new();
        let mine = q.add_song("/music/one.flac".into(), song(None));
        let theirs = q.add_song("/cache/s1.flac".into(), song(Some("s1")));
        let elsewhere = q.add_song("/music/else.flac".into(), song(None));
        let plain = q.add("/music/one.flac".into());
        let local = std::collections::HashMap::from([(PathBuf::from("/music/one.flac"), ("local:s:x".to_string(), Some("flac".to_string())))]);
        q.give_local_ids(&local);
        assert_eq!(q.meta(mine).map(|m| (m.id.as_deref(), m.suffix.as_deref())), Some((Some("local:s:x"), Some("flac"))));
        assert_eq!(q.meta(theirs).and_then(|m| m.id.as_deref()), Some("s1"));
        assert_eq!(q.meta(elsewhere).and_then(|m| m.id.as_deref()), None);
        assert_eq!(q.meta(plain), None);
    }

    #[test]
    fn only_server_songs_are_the_caches_and_leave_with_the_server() {
        let mut q = Queue::new();
        let mine = q.add_song("/music/one.flac".into(), song(Some("local:s:x")));
        let theirs = q.add_song("/cache/s1.flac".into(), song(Some("s1")));
        q.add("/music/two.flac".into());
        assert_eq!(q.cache_keys(), std::collections::HashSet::from([vizamba_storage::song_key("s1")]));
        assert_eq!(q.server_entries(), vec![theirs]);
        assert!(q.meta(mine).is_some());
    }

    #[test]
    fn a_damaged_snapshot_still_gives_a_usable_queue() {
        let mut snap = queue(3).to_snapshot(0);
        snap.current = Some(99); // not in the queue
        snap.shuffle = true;
        snap.shuffled = vec![1]; // wrong length
        snap.next_id = 0; // would reuse ids
        let q = Queue::from_snapshot(&snap);
        assert_eq!((q.current(), q.shuffle()), (None, false));
        let mut q = q;
        assert_eq!(q.add("/new".into()), 3);
    }

    #[test]
    fn songs_keep_their_details_until_removed() {
        let mut q = Queue::new();
        let meta = Meta { title: "Night Drive".into(), artist: Some("Aurora".into()), album: None, id: Some("abc".into()), suffix: Some("flac".into()), cover_art: None };
        let id = q.add_song("/cache/abc.flac".into(), meta.clone());
        assert_eq!(q.meta(id), Some(&meta));
        let plain = q.add("/music/x.flac".into());
        assert_eq!(q.meta(plain), None);
        q.remove(id);
        assert_eq!(q.meta(id), None);
        q.clear();
        assert_eq!(q.len(), 0);
    }

    #[test]
    fn ids_are_unique_and_never_reused() {
        let mut q = queue(2);
        q.remove(1);
        let id = q.add("/music/x.flac".into());
        assert_eq!(id, 2);
        assert_eq!(q.entries().iter().map(|t| t.id).collect::<Vec<_>>(), vec![0, 2]);
    }

    #[test]
    fn play_next_goes_right_after_the_current_track() {
        let mut q = queue(3);
        q.set_current(1);
        let id = q.play_next("/music/next.flac".into());
        assert_eq!(q.entries().iter().map(|t| t.id).collect::<Vec<_>>(), vec![0, 1, id, 2]);
        assert_eq!(q.peek_next(false), Some(id));
    }

    #[test]
    fn removing_the_playing_track_hands_over_to_the_next() {
        let mut q = queue(3);
        q.set_current(1);
        q.remove(1);
        assert_eq!(q.current(), Some(2));
        q.remove(2);
        assert_eq!(q.current(), None); // nothing left after it (repeat off)
        let mut single = queue(1);
        single.set_current(0);
        single.remove(0);
        assert_eq!(single.current(), None);
    }

    #[test]
    fn moving_entries_changes_the_order() {
        let mut q = queue(4);
        q.set_current(0);
        q.move_entry(3, 1);
        assert_eq!(q.entries().iter().map(|t| t.id).collect::<Vec<_>>(), vec![0, 3, 1, 2]);
        assert_eq!(q.peek_next(false), Some(3));
    }

    #[test]
    fn rows_and_drags_follow_the_play_order() {
        let mut q = queue(4);
        q.set_current(0);
        q.set_shuffle(true, 999);
        let shuffled = q.order();
        assert_eq!(q.id_at(0), Some(0)); // the current track is the first row
        for (i, id) in shuffled.iter().enumerate() {
            assert_eq!(q.id_at(i), Some(*id));
            assert_eq!(q.position_of(*id), Some(i));
        }
        q.move_entry(3, 1);
        let want = [shuffled[0], shuffled[3], shuffled[1], shuffled[2]];
        assert_eq!(q.order(), want);
        assert_eq!(q.peek_next(true), Some(want[1]));
        assert_eq!(q.entries().iter().map(|t| t.id).collect::<Vec<_>>(), vec![0, 1, 2, 3], "the list itself is untouched");
    }

    #[test]
    fn shuffle_keeps_the_current_track_first_and_plays_everything_once() {
        let mut q = queue(20);
        q.set_current(7);
        q.set_shuffle(true, 12345);
        let played = walk(&mut q, 50);
        assert_eq!(played[0], 7);
        assert_eq!(played.len(), 20);
        let mut sorted = played.clone();
        sorted.sort();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
        assert_ne!(played, (0..20).collect::<Vec<_>>()); // actually shuffled
        // Tracks added while shuffled join the end of the shuffled order.
        let id = q.add("/music/late.flac".into());
        q.set_current(*played.last().unwrap());
        assert_eq!(q.peek_next(true), Some(id));
        q.set_shuffle(false, 0);
        assert!(!q.shuffle());
    }
}
