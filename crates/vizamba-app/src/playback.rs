//! Playing the queue: the next song, errors, preloading.

use super::*;

impl App {
    /// Tell the engine about songs measured in earlier sessions, so they are levelled
    /// from their very first sample.
    pub(super) fn apply_known_loudness(&self) {
        let Some(p) = &self.player else { return };
        let Some(storage) = &self.storage else { return };
        let lib = storage.library();
        for t in self.queue.entries() {
            if let Some(song) = self.queue.meta(t.id).and_then(|m| m.id.as_deref()) {
                if let Ok(Some((lufs, peak))) = lib.loudness(song) {
                    p.set_measured_loudness(t.id, lufs, peak);
                }
            }
        }
    }

    pub(super) fn playable(&self, id: u64) -> bool {
        if self.failed_entries.contains(&id) {
            return false; // it could not be opened: only played again by hand
        }
        let Some(track) = self.queue.get(id) else { return false };
        track.path.exists()
            || vizamba_audio::growing::part_path(&track.path).exists()
            || (self.server.is_some() && self.queue.meta(id).is_some_and(|m| m.server_id().is_some()))
    }

    pub(super) fn walk_to_playable(&self, forward: bool) -> Option<u64> {
        let mut at = match self.queue.current() {
            Some(cur) if forward => self.queue.next_after(cur),
            Some(cur) => self.queue.prev_before(cur),
            None => forward.then(|| self.queue.id_at(0)).flatten(),
        };
        for _ in 0..self.queue.len() {
            let id = at?;
            if self.playable(id) {
                return Some(id);
            }
            at = if forward { self.queue.next_after(id) } else { self.queue.prev_before(id) };
        }
        None
    }

    /// Entry `id` stopped before its end: say so, and throw away a broken cached copy so that it is fetched again.
    pub(super) fn cut_short(&mut self, id: u64, path: &std::path::Path, reason: &str) {
        let Some(at) = self.queue.position_of(id) else { return };
        let title = self.queue_entry(at).0;
        log::warn!("“{title}” stopped early: {reason}");
        let song_id = self.queue.meta(id).and_then(|m| m.server_id());
        let size = song_id.and_then(|song_id| self.library.as_ref().and_then(|l| l.song(song_id)).and_then(|s| s.size));
        if !download::is_whole(path, size) && download::discard(&self.cache_dir, path) {
            if let Some(song_id) = self.queue.meta(id).and_then(|m| m.server_id()) {
                self.offline_ready.remove(song_id);
            }
            self.notify(i18n::trf("“{}” stopped early. Its copy was incomplete and will be downloaded again.", &[title]));
        } else {
            self.notify(i18n::trf("“{}” stopped early: its file is damaged or incomplete.", &[title]));
        }
    }

    /// The engine could not open entry `id`: say so, and go on with the next song that can play (right away
    /// when playback stopped because of it, otherwise as the song that follows the one playing).
    pub(super) fn skip_unopenable(&mut self, id: u64, reason: &str) {
        let Some(at) = self.queue.position_of(id) else { return };
        // Passed over from now on (until it is played by hand), so a queue of broken files cannot go round for ever.
        self.failed_entries.insert(id);
        let title = self.queue_entry(at).0;
        let mut next = self.queue.next_after(id);
        for _ in 0..self.queue.len() {
            match next {
                Some(n) if self.playable(n) => break,
                Some(n) => next = self.queue.next_after(n),
                None => break,
            }
        }
        let next = next.filter(|n| self.playable(*n));
        // One notice for a run of skips: a second one while the first is on screen counts it up.
        let run = match (self.skip_notice, &self.notice) {
            (Some((shown, n)), Some((_, at))) if *at == shown => n + 1,
            _ => 1,
        };
        let words = match (run, next.is_some()) {
            (1, true) => i18n::trf("“{}” could not be played, so it was skipped.", &[title.clone()]),
            (1, false) => i18n::trf("“{}” could not be played. Nothing after it can be played now.", &[title.clone()]),
            (n, true) => i18n::trf("{} songs could not be played, so they were skipped.", &[n.to_string()]),
            (n, false) => i18n::trf("{} songs could not be played. Nothing after them can be played now.", &[n.to_string()]),
        };
        if run == 1 {
            self.skip_reasons.clear();
        }
        // The engine's reason, with the home folder shortened (the log is meant to be sent on).
        let home = dirs::home_dir().map(|h| h.to_string_lossy().into_owned()).filter(|h| !h.is_empty());
        let why = match home {
            Some(h) => reason.replace(&h, "~"),
            None => reason.to_string(),
        };
        self.skip_reasons.push(format!("{title}: {why}"));
        self.notify_auto_with_log(words, Some(self.skip_reasons.join("\n")));
        self.skip_notice = self.notice.as_ref().map(|(_, at)| (*at, run));
        let Some(next) = next else { return };
        if self.finished || self.player.as_ref().is_some_and(|p| p.is_finished()) {
            self.queue.set_current(next);
            self.play_entry(next);
        } else {
            self.ensure_cached(next);
            if let Some(p) = &self.player {
                p.queue_next(self.queue.get(next).cloned());
            }
        }
    }

    /// A seek after the queue ended plays that song again: the program says so.
    pub(super) fn seeked(&mut self) {
        if self.finished && self.player.as_ref().is_some_and(|p| p.current_id().is_some()) {
            self.finished = false;
            self.preload_next();
        }
    }

    /// Automatic actions before Next or Previous: whether a pause is kept, and what becomes of Repeat One.
    pub(super) fn before_skip(&mut self) {
        if self.queue.repeat == Repeat::One && self.prefs.repeat_one_skip == 1 {
            self.queue.repeat = Repeat::All;
        }
        // Only for this skip: one that found no song to go to must not pause a later start.
        self.start_at = (self.prefs.skip_keeps_pause && self.paused && !self.finished && self.waiting.is_none()).then_some((0, false));
    }

    /// Ask the system now and then where the sound goes (in the background: it is another program's answer).
    pub(super) fn look_for_output(&mut self) {
        let now = now_ms();
        if now.saturating_sub(self.output_asked_ms) < OUTPUT_ASK_MS {
            return;
        }
        self.output_asked_ms = now;
        self.spawn(async { Message::OutputsSeen(tokio::task::spawn_blocking(vizamba_audio::outputs).await.unwrap_or_default()) });
    }

    /// Start entry `id` and preload whatever the queue says comes after it.
    pub(super) fn play_entry(&mut self, id: u64) {
        self.stop_after = false;
        self.failed_entries.remove(&id);
        self.aligned_from.remove(&id);
        self.vocals_from.remove(&id);
        self.unstarted = None;
        if self.cast_active() {
            // The song is sent to the speaker or screen instead of being played here.
            return self.cast_play_entry(id);
        }
        let (at, playing) = self.start_at.take().unwrap_or((0, true));
        self.ensure_player();
        self.ensure_cached(id);
        let Some(track) = self.queue.get(id).cloned() else { return };
        if !track.path.exists() && !vizamba_audio::growing::part_path(&track.path).exists() && !vizamba_audio::live::is_live(&track.path) {
            let title = self.queue_entry(self.queue.position_of(id).unwrap_or(0)).0;
            self.notify(i18n::trf("“{}” is not on this computer, and it cannot be fetched now.", &[(title).to_string()]));
            return;
        }
        let Some(p) = &self.player else { return };
        p.set_paused(!playing);
        if at > 0 {
            p.play_from(track, Duration::from_millis(at));
        } else {
            p.play(track);
        }
        self.waiting = None;
        self.queue.set_current(id);
        self.song_started(id);
        self.finished = false;
        self.preload_next();
        self.position = at as f64 / 1000.0;
        self.paused = !playing;
    }

    /// Tell the engine which track follows the current one (call after any
    /// change to the queue order, shuffle or repeat) and start fetching it if needed.
    pub(super) fn preload_next(&mut self) {
        let next_id = self.queue.peek_next(true);
        if let Some(id) = next_id.filter(|_| self.prefs.next_songs > 0) {
            self.ensure_cached(id);
        }
        self.load_ahead(next_id);
        if let Some(p) = &self.player {
            // (After the queue ended the engine gets nothing: Repeat or Shuffle pressed then would start the music by itself.)
            p.queue_next(next_id.and_then(|id| self.queue.get(id)).cloned().filter(|_| !self.stop_after && !self.finished));
        }
        self.apply_smart();
    }

    /// The songs after the next one, as many as chosen, while they fit in the room for playback.
    pub(super) fn load_ahead(&mut self, next: Option<u64>) {
        let (Some(current), Some(next)) = (self.queue.current_index(), next) else { return };
        let room = u64::from(self.prefs.playback_mb) * 1_048_576;
        let size = |app: &Self, id: u64| app.queue.get(id).and_then(|t| std::fs::metadata(&t.path).ok()).map_or(0, |m| m.len());
        let mut used = self.queue.id_at(current).map_or(0, |id| size(self, id)) + size(self, next);
        let ahead: Vec<u64> = (current + 1..).map_while(|i| self.queue.id_at(i)).filter(|id| *id != next).take(self.prefs.next_songs.saturating_sub(1) as usize).collect();
        for id in ahead {
            if used >= room {
                break;
            }
            self.ensure_cached(id);
            used += size(self, id);
        }
    }

    /// Fetch every cover anew (another size is wanted).
    pub(super) fn refetch_covers(&mut self) {
        clear_folder(&self.cover_dir);
        self.covers.clear();
        self.cover_requested.clear();
        self.cover_failed.clear();
        self.artist_no_picture.clear();
        self.backdrop = None;
        self.backdrop_none.clear();
    }

    /// "First song of a list you open": fetch it before play is pressed.
    pub(super) fn fetch_first(&mut self, song: Option<(String, Option<String>)>) {
        let song = song.filter(|(id, _)| !vizamba_storage::is_local(id));
        let (Some(client), Some((id, suffix)), true) = (self.server.clone(), song, self.prefs.first_of_list) else { return };
        let path = download::cache_path(&self.cache_dir, &id, suffix.as_deref());
        if path.exists() || self.downloading.contains_key(&id) || download::prepare(&path).is_err() {
            return;
        }
        self.downloading.insert(id.clone(), path.clone());
        self.spawn(async move {
            let result = download::download(&client, &id, &path).await.map_err(|e| e.to_string());
            Message::Downloaded(id, result)
        });
    }

    /// Move the downloaded songs to `to`: all of them, or only the kept ones (the rest are fetched again when wanted).
    pub(super) fn move_cache(&mut self, to: std::path::PathBuf, only_kept: bool) {
        let from = self.cache_dir.clone();
        let kept: HashSet<String> = self.offline.iter().flat_map(|o| o.songs.iter().map(|(s, _)| format!("{}.", download::safe_file_stem(s)))).collect();
        self.notify(i18n::tr("Moving the songs…"));
        self.spawn(async move {
            let target = to.clone();
            let result = tokio::task::spawn_blocking(move || download::move_songs(&from, &target, only_kept.then_some(&kept))).await.map_err(|e| e.to_string()).and_then(|r| r.map_err(|e| e.to_string()));
            Message::CacheMoved(to, result)
        });
    }

    /// Smart fade's measure of a queue entry: from this session, else from an earlier one.
    pub(super) fn song_edges(&mut self, id: u64) -> Option<smart::Edges> {
        if let Some(e) = self.edges.get(&id) {
            return Some(*e);
        }
        let song = self.queue.meta(id)?.id.clone()?;
        let e = smart::Edges::from_numbers(self.storage.as_ref()?.library().edges(&song, smart::VERSION).ok()??);
        self.edges.insert(id, e);
        Some(e)
    }

    /// Hand the engine smart fade's join of the playing song into the one after it, or take it back.
    pub(super) fn apply_smart(&mut self) {
        let Some(current) = self.queue.current() else { return };
        let sound = self.sound();
        let on = sound.smart_fade && sound.gap_ms == 0 && CROSSFADE_OPTIONS[sound.crossfade.min(CROSSFADE_OPTIONS.len() - 1)].0 == CrossfadeMode::Overlap && self.queue.repeat != Repeat::One;
        let join = match self.queue.peek_next(true) {
            Some(next) if on && next != current => match (self.song_edges(current), self.song_edges(next)) {
                // A pair that runs on is joined as it is: no overlap, whatever the Overlap setting says.
                (Some(out), Some(inc)) => Some(smart::blend(out, inc, sound.smart_most * 1000, self.run_on(current, next)).unwrap_or(smart::Blend { fade_ms: 0, cut_ms: 0 })),
                _ => None,
            },
            _ => None,
        };
        if let Some(p) = &self.player {
            p.set_blend(current, join);
        }
    }

    /// Do two queue entries follow each other on one album?
    pub(super) fn run_on(&self, first: u64, second: u64) -> bool {
        let song = |id: u64| {
            let id = self.queue.meta(id)?.id.clone()?;
            self.library.as_ref()?.song(&id).map(|s| (s.album_id.clone(), s.disc_number, s.track))
        };
        match (song(first), song(second)) {
            (Some((a, da, Some(ta))), Some((b, db, Some(tb)))) => a.is_some() && a == b && da == db && tb == ta + 1,
            _ => false,
        }
    }
}
