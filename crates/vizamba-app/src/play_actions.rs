//! Applying sound settings, starting songs and taking them out of the queue.

use super::*;

impl App {
    /// The sound settings as they are for outputs without their own.
    pub(super) fn default_sound(&self) -> settings::Sound {
        settings::Sound { gap_ms: self.gap_ms, crossfade: self.crossfade, smart_fade: self.prefs.smart_fade, smart_most: self.prefs.smart_most, replay_gain: self.replay_gain, preamp_db: self.prefs.preamp_db, eq_on: self.eq_on, eq_gains: self.eq_gains.to_vec() }
    }

    /// The sound settings in force: the output's own, when the one in use has them.
    pub(super) fn sound(&self) -> settings::Sound {
        self.output_id.as_ref().and_then(|id| self.prefs.outputs.get(id)).and_then(|o| o.own.clone()).unwrap_or_else(|| self.default_sound())
    }

    /// Hand the engine every sound setting in force.
    pub(super) fn apply_sound(&mut self) {
        self.apply_transition();
        self.apply_gap();
        self.apply_levelling();
        self.apply_eq();
        self.apply_smart();
    }

    pub(super) fn apply_gap(&self) {
        if let Some(p) = &self.player {
            p.set_gap(Duration::from_millis(self.sound().gap_ms.min(GAP_MAX_MS) as u64));
        }
    }

    /// Hand the engine the loudness levelling and its preamp.
    pub(super) fn apply_levelling(&self) {
        if let Some(player) = &self.player {
            let s = self.sound();
            player.set_replay_gain(REPLAYGAIN_MODES[s.replay_gain.min(REPLAYGAIN_MODES.len() - 1)], self.preamp_db + s.preamp_db as f32);
        }
    }

    /// Tell the downloads what quality is wanted, and fetch kept songs that are not there at theirs.
    pub(super) fn apply_quality(&mut self) {
        let p = &self.prefs;
        download::set_quality(p.stream_kbps, p.kept_kbps, p.converted_mp3);
        self.sync_kept();
        let kept: Vec<(String, Option<String>)> = self.offline.iter().flat_map(|o| o.songs.iter().cloned()).collect();
        self.offline_wanted.clear();
        for (song, suffix) in kept {
            self.cache_song(&song, suffix.as_deref());
        }
    }

    /// The downloads' list of kept songs: whatever quality of them is there plays.
    pub(super) fn sync_kept(&self) {
        download::set_kept(self.offline.iter().flat_map(|o| o.songs.iter().map(|(s, _)| s.clone())));
    }

    /// What the engine gets: the slider's volume, nothing while muted, louder while boosted.
    pub(super) fn engine_volume(&self) -> f32 {
        if self.muted {
            0.0
        } else if self.boost {
            self.volume * BOOST_FACTOR
        } else {
            self.volume
        }
    }

    pub(super) fn apply_volume(&mut self) {
        let v = self.engine_volume();
        if let Some(p) = &self.player {
            p.set_volume(v);
        }
        self.cast_volume();
        // The desktop's media controls see the slider (nothing while muted), not the boost.
        let shown = if self.muted { 0.0 } else { self.volume };
        if let Some(media) = &mut self.media {
            media.set_volume(shown as f64);
        }
    }

    /// Replace the queue with these songs and start the first.
    pub(super) fn play_songs(&mut self, songs: Vec<Song>) {
        self.play_songs_at(songs, 0);
    }

    /// Replace the queue with these songs and start the one at `start`.
    pub(super) fn play_songs_at(&mut self, songs: Vec<Song>, start: usize) {
        let source = self.next_source.take();
        let avoided = if self.avoided.is_empty() { 0 } else { songs.iter().filter(|s| self.avoided.song(s)).count() };
        if avoided == 0 {
            return self.play_songs_now(songs, start, source);
        }
        match self.avoid_play {
            1 => self.play_songs_now(songs, start, source),
            2 => self.play_without_avoided(songs, start, source),
            _ => self.choice = Some(Choice::PlayAvoided { songs, start, avoided, source }),
        }
    }

    pub(super) fn play_without_avoided(&mut self, songs: Vec<Song>, start: usize, source: Option<PlaySource>) {
        let before = songs.iter().take(start).filter(|s| !self.avoided.song(s)).count();
        let kept: Vec<Song> = songs.into_iter().filter(|s| !self.avoided.song(s)).collect();
        if kept.is_empty() {
            self.notify(i18n::tr("Everything in it is avoided, so nothing was played."));
            return;
        }
        self.play_songs_now(kept, before, source);
    }

    pub(super) fn eq_name(&self) -> String {
        equalizer::name_for(&self.eq_gains, &self.eq_profiles, self.eq_chosen.as_deref())
    }

    pub(super) fn after_avoiding(&mut self, name: &str) {
        let ids: Vec<u64> = self
            .queue
            .entries()
            .iter()
            .map(|t| t.id)
            .filter(|id| {
                self.queue
                    .meta(*id)
                    .and_then(|m| m.id.as_deref())
                    .and_then(|sid| self.library.as_ref().and_then(|l| l.song(sid)))
                    .is_some_and(|s| self.avoided.song(s))
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        match self.avoid_remove {
            1 => self.remove_from_queue(ids),
            2 => {}
            _ => self.choice = Some(Choice::RemoveAvoided { name: name.to_string(), ids }),
        }
    }

    pub(super) fn remove_from_queue(&mut self, ids: Vec<u64>) {
        let n = ids.len();
        let mut nothing_left = false;
        let playing_goes = self.queue.current().is_some_and(|c| ids.contains(&c));
        let before = self.session_snapshot();
        let playing_before = !self.paused && !self.finished;
        let here: HashSet<u64> = self.queue.order().into_iter().collect();
        let present = ids.iter().filter(|id| here.contains(id)).count();
        // All of it (Clear queue) goes at once: taking a long queue out song by song searches it once for every song.
        let all = present == here.len() && n == here.len();
        if all {
            self.queue.clear();
        }
        for id in &ids {
            if !all {
                self.queue.remove(*id);
            }
            // What was worked out for that entry goes with it.
            self.levels.remove(id);
            self.vocals.remove(id);
            self.lyrics.remove(id);
            self.lyrics_requested.remove(id);
            self.analysing.remove(id);
            self.tracks.remove(id);
            self.aligned.remove(id);
            self.failed_entries.remove(id);
        }
        self.qscroll = self.qscroll.clamp(0.0, self.queue_max_scroll());
        if playing_goes {
            // The song after the removed one plays, or the first after it that can play now (one that is not on this
            // computer and cannot be fetched is passed over), so the queue never shows a song other than the one heard.
            let target = self.queue.current().and_then(|next| if self.playable(next) { Some(next) } else { self.walk_to_playable(true) });
            nothing_left = target.is_none() && self.queue.len() > 0;
            let was_paused = self.paused;
            match target {
                Some(next) => {
                    self.queue.set_current(next);
                    self.play_entry(next);
                    // Removing the song while paused leaves the next one paused at its start.
                    if was_paused {
                        if let Some(p) = &self.player {
                            p.set_paused(true);
                        }
                        self.paused = true;
                    }
                }
                None => {
                    if let Some(p) = &self.player {
                        p.set_paused(true);
                    }
                    self.finished = true;
                }
            }
        }
        // With nothing left, the engine must not keep the song it had: a seek would play it again.
        if self.queue.len() == 0 {
            self.player = None;
        }
        self.preload_next();
        let mut words = i18n::trf("Removed {} from the queue.", &[(count(n, "song")).to_string()]);
        if nothing_left {
            words = format!("{words} {}", i18n::tr("Nothing after it can be played now."));
        }
        if present == n && !self.undoing {
            self.notify_undo(words, UndoAction::Queue(Box::new((before, playing_goes, playing_before))));
        } else {
            self.notify(words);
        }
    }

    /// The queue a click is about to replace, as one to bring back: only one of more than a song (one song is no loss),
    /// and not when another device's music is being taken (that has its own Undo).
    pub(super) fn replaced_queue(&self) -> Option<Box<(vizamba_storage::model::QueueSnapshot, bool)>> {
        (self.start_at.is_none() && self.queue.entries().len() > 1).then(|| Box::new((self.session_snapshot(), self.shows_pause())))
    }

    pub(super) fn say_queue_replaced(&mut self, before: Option<Box<(vizamba_storage::model::QueueSnapshot, bool)>>) {
        // Starting the song may have raised a problem notice of its own (not on this computer): that one stays.
        let problem_shown = self.notice.as_ref().is_some_and(|(_, at)| now_ms().saturating_sub(*at) < 500);
        if let (Some(before), false) = (before, problem_shown) {
            self.notify_undo(i18n::tr("The queue was replaced."), UndoAction::Handover(before));
        }
    }

    pub(super) fn play_songs_now(&mut self, songs: Vec<Song>, start: usize, source: Option<PlaySource>) {
        self.close_play_choice();
        self.play_source = source;
        let before = self.replaced_queue();
        self.queue.clear();
        for s in songs {
            let path = song_path(self.library.as_deref(), &s, &self.cache_dir);
            self.queue.add_song(
                path,
                Meta { title: s.title, artist: s.artist, album: s.album, id: Some(s.id), suffix: s.suffix, cover_art: s.cover_art },
            );
        }
        self.apply_known_loudness();
        self.request_covers();
        let entries = self.queue.entries();
        if let Some(first) = entries.get(start).or(entries.first()).map(|t| t.id) {
            self.qscroll = 0.0;
            self.play_entry(first);
        }
        self.say_queue_replaced(before);
    }

    /// The songs downloaded from the server that are ready to play without it.
    pub(super) fn downloaded_songs(&self) -> Vec<&Song> {
        let Some(lib) = &self.library else { return Vec::new() };
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for o in &self.offline {
            for (id, _) in &o.songs {
                if self.offline_ready.contains(id) && seen.insert(id.clone()) {
                    if let Some(song) = lib.song(id) {
                        out.push(song);
                    }
                }
            }
        }
        out
    }
}
