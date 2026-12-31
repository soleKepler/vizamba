//! The song cache, downloads and analysis.

use super::*;

impl App {
    /// Trim the song and cover caches to their limits (least recently used first), keeping
    /// everything in the queue and everything in albums kept offline.
    pub(super) fn refresh_cache_size(&self) {
        let Some(storage) = self.storage.clone() else { return };
        self.spawn(async move {
            let bytes = tokio::task::spawn_blocking(move || {
                let cache = storage.cache();
                let kept = cache.offline_keys().unwrap_or_default();
                cache.entries(sm::CacheKind::Song).map(|all| all.iter().filter(|e| !kept.contains(&e.key)).map(|e| e.size).sum()).unwrap_or(0)
            })
            .await
            .unwrap_or(0);
            Message::CacheSize(bytes)
        });
    }

    pub(super) fn prune_caches(&self) {
        let Some(prune) = self.pruning() else { return };
        runtime().spawn_blocking(prune);
    }

    /// The same after the room was made smaller: a notice tells how much music was deleted.
    pub(super) fn prune_caches_saying(&self) {
        let Some(prune) = self.pruning() else { return };
        self.spawn(async move { Message::Upkeep(upkeep_view::Msg::Dropped(tokio::task::spawn_blocking(prune).await.unwrap_or(0))) });
    }

    /// The cleaning itself, which answers how many bytes of songs it deleted.
    fn pruning(&self) -> Option<impl FnOnce() -> u64 + Send + 'static> {
        let storage = self.storage.clone()?;
        let song_limit = self.cache_limit_mb as u64 * 1024 * 1024;
        let keep = self.queue.cache_keys();
        let local_covers = self.local_cover_keys();
        Some(move || {
            let cache = storage.cache();
            let kept = cache.offline_keys().unwrap_or_default();
            let kept_bytes: u64 = cache.entries(sm::CacheKind::Song).map(|all| all.iter().filter(|e| kept.contains(&e.key)).map(|e| e.size).sum()).unwrap_or(0);
            let freed = evict_files(&storage, sm::CacheKind::Song, song_limit + kept_bytes, &keep);
            evict_files(&storage, sm::CacheKind::Cover, COVER_CACHE_LIMIT, &local_covers);
            freed
        })
    }

    /// The pictures read out of local music: no server can send them again, so cleaning leaves them.
    pub(super) fn local_cover_keys(&self) -> HashSet<String> {
        self.local_songs.iter().filter_map(|s| s.cover.as_deref()).map(vizamba_storage::cover_key).collect()
    }

    /// Write to the database on the writer thread: a library sync may hold the database for seconds, and the window
    /// must not stand still until it lets go. Writes made this way happen in the order they were asked for.
    pub(super) fn write_later<T>(&self, what: &'static str, job: impl FnOnce(&Storage) -> vizamba_storage::Result<T> + Send + 'static) {
        let Some(storage) = self.storage.clone() else { return };
        db_write(move || {
            if let Err(e) = job(&storage) {
                eprintln!("could not {what}: {e}");
            }
        });
    }

    /// Put a finished cache file into the index (so the cleaning knows about it).
    pub(super) fn index_cache_file(&self, key: String, path: std::path::PathBuf, kind: sm::CacheKind) {
        let Some(storage) = self.storage.clone() else { return };
        runtime().spawn_blocking(move || {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            let entry = sm::CacheEntry { key, path: path.to_string_lossy().into_owned(), size, last_access_ms: now_ms(), kind };
            if let Err(e) = storage.cache().record(&entry) {
                eprintln!("could not index a cache file: {e}");
            }
        });
    }

    /// Played again: keep it longer.
    pub(super) fn touch_cache(&self, key: String) {
        let Some(storage) = self.storage.clone() else { return };
        runtime().spawn_blocking(move || {
            let _ = storage.cache().touch(&key, now_ms());
        });
    }

    /// Match the index to the files really in the cache folders (new files are added with their
    /// modification time, vanished ones forgotten). Run at start-up.
    pub(super) fn reconcile_cache(&self) {
        let Some(storage) = self.storage.clone() else { return };
        let (songs, covers) = (self.cache_dir.clone(), self.cover_dir.clone());
        runtime().spawn_blocking(move || {
            for (dir, kind, prefix) in [(songs, sm::CacheKind::Song, "song"), (covers, sm::CacheKind::Cover, "cover")] {
                let found: Vec<sm::CacheEntry> = std::fs::read_dir(&dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter_map(|f| {
                        let path = f.path();
                        let ext = path.extension()?.to_str()?;
                        if ext == "part" || ext == "len" || ext == "tmp" {
                            return None;
                        }
                        let meta = f.metadata().ok().filter(|m| m.is_file())?;
                        // A song's key is its name up to the first dot (`id.q128.opus`); covers keep theirs.
                        let stem = path.file_stem()?.to_str()?;
                        let stem = if kind == sm::CacheKind::Song { stem.split('.').next()? } else { stem }.to_string();
                        let at = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64;
                        Some(sm::CacheEntry { key: format!("{prefix}:{stem}"), path: path.to_string_lossy().into_owned(), size: meta.len(), last_access_ms: at, kind })
                    })
                    .collect();
                match storage.cache().reconcile(kind, &found) {
                    // An older copy of a file that has a newer one beside it (the same key) goes.
                    Ok(stale) => {
                        for path in stale {
                            let _ = std::fs::remove_file(path);
                        }
                    }
                    Err(e) => eprintln!("could not check the cache: {e}"),
                }
            }
        });
    }

    /// Keep a song in the cache (an album or song kept offline): it waits its turn, and gets
    /// no file before its turn comes.
    pub(super) fn cache_song(&mut self, song_id: &str, suffix: Option<&str>) {
        if vizamba_storage::is_local(song_id) {
            return;
        }
        download::keep_one(song_id);
        if download::cache_path(&self.cache_dir, song_id, suffix).exists() {
            self.offline_ready.insert(song_id.to_string());
        }
        if download::kept_path(&self.cache_dir, song_id, suffix).exists() {
            return;
        }
        if self.downloading.contains_key(song_id) || self.offline_wanted.iter().any(|(id, _)| id == song_id) {
            return;
        }
        self.offline_wanted.push_back((song_id.to_string(), suffix.map(str::to_string)));
        self.pump_downloads();
    }

    pub(super) fn drop_unwanted_downloads(&mut self) {
        let wanted: HashSet<&str> = self.offline.iter().flat_map(|o| o.songs.iter().map(|(s, _)| s.as_str())).collect();
        self.offline_wanted.retain(|(song, _)| wanted.contains(song.as_str()));
        self.sync_kept();
    }

    pub(super) fn pump_downloads(&mut self) {
        while !self.downloads_paused && self.downloading.len() < self.prefs.downloads_at_once as usize {
            let Some(client) = self.server.clone() else { return };
            let Some((song_id, suffix)) = self.offline_wanted.pop_front() else { return };
            if vizamba_storage::is_local(&song_id) {
                continue;
            }
            let path = download::kept_path(&self.cache_dir, &song_id, suffix.as_deref());
            if path.exists() {
                self.offline_ready.insert(song_id);
                continue;
            }
            if self.downloading.contains_key(&song_id) || download::prepare(&path).is_err() {
                continue;
            }
            self.downloading.insert(song_id.clone(), path.clone());
            self.spawn(async move {
                let result = download::download(&client, &song_id, &path).await.map_err(|e| e.to_string());
                Message::Downloaded(song_id, result)
            });
        }
    }

    /// Make sure a server song's file is (being) downloaded into the cache, so the
    /// player can open it. Local files and cached songs need nothing.
    pub(super) fn ensure_cached(&mut self, id: u64) {
        let (Some(client), Some(track), Some(meta)) = (self.server.clone(), self.queue.get(id), self.queue.meta(id)) else { return };
        let Some(song_id) = meta.server_id().map(str::to_string) else { return };
        let mut path = track.path.clone();
        // Its file may have been replaced by another quality since it was queued.
        if !path.exists() && !vizamba_audio::growing::part_path(&path).exists() {
            let now = download::cache_path(&self.cache_dir, &song_id, meta.suffix.as_deref());
            if now != path {
                self.queue.set_path(id, now.clone());
                path = now;
            }
        }
        // A copy that stopped downloading early is fetched again.
        if download::is_short(&path, self.library.as_ref().and_then(|l| l.song(&song_id)).and_then(|s| s.size)) {
            download::discard(&self.cache_dir, &path);
        }
        let part = vizamba_audio::growing::part_path(&path);
        if path.exists() || part.exists() || self.downloading.contains_key(&song_id) {
            self.touch_cache(vizamba_storage::song_key(&song_id));
            self.ensure_analysis(id);
            self.ensure_track(id);
            return;
        }
        if let Err(e) = download::prepare(&path) {
            self.error = Some(format!("cache: {e}"));
            return;
        }
        self.downloading.insert(song_id.clone(), path.clone());
        self.spawn(async move {
            let result = download::download(&client, &song_id, &path).await.map_err(|e| e.to_string());
            Message::Downloaded(song_id, result)
        });
        self.ensure_analysis(id);
        self.ensure_track(id);
    }

    /// Measure an entry once (waveform and loudness). It can start while the song is
    /// still downloading: the analysis reads the file as it arrives.
    pub(super) fn ensure_analysis(&mut self, id: u64) {
        // A stream that never ends cannot be measured.
        if self.is_radio_entry(id) {
            return;
        }
        if self.levels.contains_key(&id) || self.analysing.contains(&id) {
            return;
        }
        let Some(path) = self.queue.get(id).map(|t| t.path.clone()) else { return };
        self.analysing.insert(id);
        if !vizamba_audio::vocals::Params::from_env().1 && !self.vocals.contains_key(&id) {
            let known = self
                .queue
                .meta(id)
                .and_then(|m| m.id.clone())
                .zip(self.storage.as_ref())
                .and_then(|(song, storage)| storage.library().vocals(&song, vizamba_audio::vocals::ALGORITHM).ok().flatten());
            if let Some(spans) = known {
                self.vocals.insert(id, spans);
            }
        }
        let want_track = self.karaoke_dsp && self.lyric_karaoke && !self.track_pending.contains(&id) && !self.track_failed.contains(&id) && !self.tracks.contains_key(&id) && !self.load_cached_track(id);
        if want_track {
            self.track_pending.insert(id);
        }
        self.spawn(async move {
            match analyse_in_background(path, want_track).await {
                Ok(a) => {
                    let track = (a.complete && want_track).then(|| Box::new(a.track));
                    { let edges = a.complete.then(|| smart::edges(&a.levels)); Message::Analysed(id, a.levels, a.lufs, a.peak, Some((a.vocals, a.vocals_tuned || !a.complete)), track, want_track, edges) }
                }
                Err(e) => {
                    eprintln!("analysis failed: {e}");
                    Message::Analysed(id, Vec::new(), None, 0.0, None, None, want_track, None)
                }
            }
        });
    }

    pub(super) fn take_track(&mut self, id: u64, track: Option<Box<vizamba_audio::track::VocalTrack>>) {
        self.track_pending.remove(&id);
        let usable = track.as_ref().is_some_and(|t| t.feats.len() >= 16);
        if !usable {
            self.track_failed.insert(id);
            return;
        }
        let Some(track) = track else { return };
        if self.queue.get(id).is_none() {
            return;
        }
        let compact = track.to_compact();
        if let (Some(song), Some(storage)) = (self.queue.meta(id).and_then(|m| m.id.clone()), self.storage.clone()) {
            let compact = compact.clone();
            db_write(move || {
                if let Err(e) = storage.library().set_vocal_track(&song, &compact) {
                    eprintln!("could not save the vocal track: {e}");
                }
            });
        }
        if let Some(back) = vizamba_audio::track::VocalTrack::from_compact(&compact) {
            self.tracks.insert(id, Arc::new(back));
            if self.tracks.len() > 12 {
                let keep: Vec<u64> = self.queue.entries().iter().map(|t| t.id).collect();
                self.tracks.retain(|k, _| keep.contains(k));
            }
            self.ensure_alignment(id);
        }
    }

    pub(super) fn needs_alignment(lyrics: &vizamba_core::subsonic::Lyrics) -> bool {
        lyrics.synced && lyrics.lines.iter().filter(|l| l.text.chars().any(|c| c.is_alphanumeric())).any(|l| l.words.is_empty())
    }

    pub(super) fn load_cached_track(&mut self, id: u64) -> bool {
        let Some(song) = self.queue.meta(id).and_then(|m| m.id.clone()) else { return false };
        let Some(storage) = &self.storage else { return false };
        let Some(track) = storage.library().vocal_track(&song).ok().flatten().and_then(|b| vizamba_audio::track::VocalTrack::from_compact(&b)) else { return false };
        self.tracks.insert(id, Arc::new(track));
        if let Some(storage) = self.storage.clone() {
            db_write(move || {
                let _ = storage.library().touch_vocal_track(&song);
            });
        }
        self.ensure_alignment(id);
        true
    }

    pub(super) fn ensure_track(&mut self, id: u64) {
        if self.is_radio_entry(id) {
            return;
        }
        if !self.karaoke_dsp || !self.lyric_karaoke || self.track_pending.contains(&id) || self.track_failed.contains(&id) {
            return;
        }
        if self.tracks.contains_key(&id) {
            self.ensure_alignment(id);
            return;
        }
        if self.load_cached_track(id) {
            return;
        }
        let Some(path) = self.queue.get(id).map(|t| t.path.clone()) else { return };
        self.track_pending.insert(id);
        self.spawn(async move {
            match analyse_in_background(path, true).await {
                Ok(a) => Message::TrackReady(id, a.complete.then(|| Box::new(a.track))),
                Err(e) => {
                    eprintln!("analysis failed: {e}");
                    Message::TrackReady(id, None)
                }
            }
        });
    }

    pub(super) fn ensure_alignment(&mut self, id: u64) {
        if !self.karaoke_dsp || !self.lyric_karaoke || self.aligning.contains(&id) {
            return;
        }
        let Some(track) = self.tracks.get(&id).cloned() else { return };
        let Some(Some(lyrics)) = self.lyrics.get(&id) else { return };
        if !Self::needs_alignment(lyrics) {
            return;
        }
        let hash = lyrics_hash(lyrics);
        if self.aligned.get(&id).is_some_and(|a| a.hash == hash) {
            return;
        }
        let lines: Vec<vizamba_audio::align::LineIn> = lyrics.lines.iter().map(|l| vizamba_audio::align::LineIn { start_ms: l.start_ms.unwrap_or(0) as f64, text: l.text.clone() }).collect();
        let all_text: String = lyrics.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join(" ");
        let turkish = vizamba_audio::syllables::is_turkish(&all_text);
        let keep_scores = self.debug_vocals;
        self.aligning.insert(id);
        self.spawn(async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            let _ = std::thread::Builder::new().name("karaoke".into()).spawn(move || {
                vizamba_audio::lower_priority();
                let params = vizamba_audio::align::Params::default();
                let (out, scores) = vizamba_audio::align::align_full(&track, &lines, turkish, &params);
                let _ = tx.send((out, if keep_scores { scores.p } else { Vec::new() }, scores.fps));
            });
            match rx.await {
                Ok((out, p, fps)) => Message::Aligned(id, out, p, fps, hash),
                Err(_) => Message::Aligned(id, Vec::new(), Vec::new(), 0.0, hash),
            }
        });
    }
}
