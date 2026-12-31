//! Messages about lyrics.

use super::lyrics_pages::LyricNote;
use super::*;

impl App {
    pub(super) fn on_lyrics(&mut self, msg: Message) {
        match msg {
            Message::LyricsLoaded(id, result) => match result {
                Ok(found) => self.finish_server_lyrics(id, found),
                Err(_) => {
                    // A flaky connection: ask again a little later, three times in all. A server
                    // without lyrics support answers with an error too: then it is just no lyrics.
                    let tries = self.lyrics_tries.get(&id).map_or(1, |(_, n)| n + 1);
                    if tries >= 3 {
                        // What was saved earlier stands in for a server that cannot be asked.
                        let saved = self.queue.meta(id).and_then(|m| m.server_id().map(str::to_string)).and_then(|s| vizamba_core::lyricscache::load_lyrics(&self.server_lyrics_dir, &s));
                        self.finish_server_lyrics(id, saved);
                    } else {
                        self.lyrics_requested.remove(&id);
                        self.lyrics_tries.insert(id, (now_ms() + 15_000, tries));
                    }
                }
            },
            Message::Aligned(id, lines, p, fps, hash) => {
                self.aligning.remove(&id);
                if self.queue.get(id).is_some() {
                    if self.queue.current() == Some(id) {
                        self.aligned_from.insert(id, (self.live_position() * 1000.0) as i64);
                    }
                    self.aligned.insert(id, Aligned { hash, lines, p, fps });
                }
                if self.aligned.len() > 12 {
                    let keep: Vec<u64> = self.queue.entries().iter().map(|t| t.id).collect();
                    self.aligned.retain(|k, _| keep.contains(k));
                    self.aligned_from.retain(|k, _| keep.contains(k));
                }
            }
            Message::ToggleVizambaKaraoke => {
                self.karaoke_dsp = !self.karaoke_dsp;
                if self.karaoke_dsp {
                    if let Some(id) = self.queue.current() {
                        self.ensure_track(id);
                    }
                }
            }
            Message::TrackReady(id, track) => self.take_track(id, track),
            Message::Analysed(id, levels, lufs, peak, vocals, track, tracked, edges) => {
                if let Some(edges) = edges {
                    self.edges.insert(id, edges);
                    if let (Some(song), Some(storage)) = (self.queue.meta(id).and_then(|m| m.id.clone()), self.storage.clone()) {
                        db_write(move || {
                            if let Err(e) = storage.library().set_edges(&song, smart::VERSION, edges.numbers()) {
                                eprintln!("could not save a song's fade measure: {e}");
                            }
                        });
                    }
                    self.apply_smart();
                }
                self.levels.insert(id, levels);
                if tracked {
                    self.take_track(id, track);
                }
                if let Some((spans, tuned)) = vocals {
                    if !tuned {
                        if let (Some(song), Some(storage)) = (self.queue.meta(id).and_then(|m| m.id.clone()), self.storage.clone()) {
                            let spans = spans.clone();
                            db_write(move || {
                                if let Err(e) = storage.library().set_vocals(&song, vizamba_audio::vocals::ALGORITHM, &spans) {
                                    eprintln!("could not save the vocal timeline: {e}");
                                }
                            });
                        }
                    }
                    if !self.vocals.contains_key(&id) && self.queue.current() == Some(id) {
                        self.vocals_from.insert(id, (self.live_position() * 1000.0) as i64);
                    }
                    self.vocals.insert(id, spans);
                }
                // Files without ReplayGain tags are levelled by their measured loudness,
                // which is also kept so that the next play needs no measuring.
                if let (Some(lufs), Some(p)) = (lufs, &self.player) {
                    p.set_measured_loudness(id, lufs, peak);
                    if let (Some(song), Some(storage)) = (self.queue.meta(id).and_then(|m| m.id.clone()), self.storage.clone()) {
                        db_write(move || {
                            if let Err(e) = storage.library().set_loudness(&song, lufs, peak) {
                                eprintln!("could not save a measured loudness: {e}");
                            }
                        });
                    }
                }
            }
            Message::ToggleLyrics => {
                self.lyric_menu = None;
                let open = self.lyrics_open();
                if open {
                    self.lyrics_stack = Some(self.layout.stack_of(Item::Lyrics).map(|s| if s.host == Item::Lyrics { (s.other, !s.other_on_top, s.split) } else { (s.host, s.other_on_top, s.split) }));
                }
                let remembered = if open { None } else { self.lyrics_stack.take() };
                self.change_layout(Item::Lyrics, |l| {
                    if open {
                        return l.remove(Item::Lyrics);
                    }
                    let added = l.add(Item::Lyrics);
                    if let Some(was) = remembered {
                        l.unstack(Item::Lyrics);
                        if let Some((partner, on_top, split)) = was {
                            if l.stack(Item::Lyrics, partner, on_top) {
                                l.set_split(Item::Lyrics, split);
                            }
                        }
                    }
                    added
                });
                if open {
                    self.lyrics_full = false;
                }
            }
            Message::ToggleLyricsFull => {
                self.lyric_menu = None;
                self.lyrics_full = !self.lyrics_full;
                self.fq_detached = false;
                self.fq_scroll = 0.0;
                self.fq_cmd = 0.0;
                self.follow_full_queue(true);
            }
            Message::LyricsWheel(dy) => {
                let (top, max) = self.lyric_seen.get();
                // Nothing to scroll (a status line, a short text): following goes on, and no sync button appears.
                if max <= 0.0 {
                    return;
                }
                if self.lyric_follow {
                    self.lyric_scroll = top;
                    self.lyric_follow = false;
                }
                self.lyric_scroll = (self.lyric_scroll - dy).clamp(0.0, max);
            }
            Message::LyricsSync => {
                self.lyric_blend = 0.0;
                self.lyric_follow = true;
            }
            Message::LyricHover(i, on) => {
                if on {
                    self.lyric_hover = Some(i);
                } else if self.lyric_hover == Some(i) {
                    self.lyric_hover = None;
                }
            }
            Message::LyricsOptions(full) => {
                self.lyric_menu = Some(full);
                self.sample_t = 0.0;
            }
            Message::CloseLyricsOptions => self.lyric_menu = None,
            Message::ToggleBarMore => {
                self.bar_more = if self.bar_more.is_some() { None } else { Some(self.cursor) };
            }
            Message::CloseBarMore => self.bar_more = None,
            Message::SetLyricSize(i) => self.lyric_size = i.min(ui::theme::lyrics::SIZES.len() - 1),
            Message::SetLyricGap(i) => self.lyric_gap = i.min(ui::theme::lyrics::GAPS.len() - 1),
            Message::SetLyricLineHeight(i) => self.lyric_line_height = i.min(ui::theme::lyrics::LINE_HEIGHTS.len() - 1),
            Message::ToggleLyricBold => self.lyric_bold = !self.lyric_bold,
            Message::ToggleLyricJumpPlays => self.lyric_jump_plays = !self.lyric_jump_plays,
            Message::ToggleLyricKaraoke => {
                self.lyric_karaoke = !self.lyric_karaoke;
                if self.lyric_karaoke {
                    if let Some(id) = self.queue.current() {
                        self.ensure_track(id);
                    }
                }
            }
            Message::ClearOnlineLyrics => {
                online_cache::forget_all(&self.online_lyrics_dir);
                let current = self.queue.current();
                let ids: Vec<u64> = self.lyrics_source.keys().copied().filter(|id| Some(*id) != current).collect();
                for id in ids {
                    self.lyrics.remove(&id);
                    self.lyrics_requested.remove(&id);
                }
                self.lyrics_source.retain(|id, _| Some(*id) == current);
                self.notify(if self.online_lrclib { i18n::tr("Removed the lyrics kept from LRCLIB. They are looked up again as songs play while the switch is on.") } else { i18n::tr("Removed the lyrics kept from LRCLIB.") });
            }
            Message::OnlineLyrics(id, key, result) => {
                self.lyrics_online.remove(&id);
                if self.queue.get(id).is_none() {
                    return;
                }
                // Lyrics from the server that are already shown (without times) stay unless the
                // found ones have times.
                let shown = matches!(self.lyrics.get(&id), Some(Some(l)) if l.lines.iter().any(|x| !x.text.trim().is_empty()));
                match result {
                    Ok(Some(found)) if self.online_lrclib => {
                        if let Err(e) = online_cache::save_lyrics(&self.online_lyrics_dir, &key, &found) {
                            eprintln!("could not keep the lyrics: {e}");
                        }
                        if !shown || found.synced {
                            if shown {
                                self.lyric_picked = None;
                                self.notify(i18n::tr("Found a version of these lyrics with times (from LRCLIB)."));
                            }
                            self.lyrics.insert(id, Some(found));
                            self.lyrics_source.insert(id, i18n::tr("LRCLIB"));
                            self.ensure_track(id);
                            self.ensure_alignment(id);
                        }
                    }
                    Ok(None) => {
                        online_cache::mark_none(&self.online_lyrics_dir, &key, now_ms() as i64);
                        if !shown {
                            self.lyrics.insert(id, None);
                        }
                    }
                    Err(_) => {
                        if !shown {
                            self.lyrics_online_failed.insert(id);
                            self.lyrics.insert(id, None);
                        }
                        let tries = self.lyrics_tries.get(&id).map_or(1, |(_, n)| n + 1);
                        if tries < 3 && !shown {
                            self.lyrics_requested.remove(&id);
                            self.lyrics_tries.insert(id, (now_ms() + 30_000, tries));
                        }
                    }
                    _ => {
                        if !shown {
                            self.lyrics.insert(id, None);
                        }
                    }
                }
            }
            Message::LyricSeek(i) => {
                // A note in place of lyrics: what it offers is done.
                match self.lyric_note() {
                    Some((id, LyricNote::Retry)) => {
                        self.start_online_lyrics(id);
                        return;
                    }
                    Some((_, LyricNote::Settings)) => {
                        self.reveal_main();
                        self.open_settings(SettingsCategory::Online, Some(prefs_view::Sub::Lookups));
                        return;
                    }
                    None => {}
                }
                let start = self
                    .queue
                    .current()
                    .and_then(|id| self.lyrics.get(&id))
                    .and_then(|l| l.as_ref())
                    .and_then(|l| l.lines.get(i))
                    .and_then(|line| line.start_ms);
                if let (Some(ms), true) = (start, self.cast_active()) {
                    self.cast_seek(ms.max(0) as f64 / 1000.0);
                    if self.lyric_jump_plays {
                        self.cast_toggle_to_play();
                    }
                } else if let (Some(ms), Some(p)) = (start, &self.player) {
                    p.seek(Duration::from_millis(ms.max(0) as u64));
                    if self.lyric_jump_plays {
                        p.set_paused(false);
                        self.paused = false;
                    }
                    self.seeked();
                    if self.lyric_jump_plays {
                        self.finished = false;
                    }
                    self.position = ms.max(0) as f64 / 1000.0;
                    self.media_dirty = 3;
                    if !self.lyric_follow {
                        self.lyric_blend = 0.0;
                    }
                    self.lyric_follow = true;
                    self.lyric_picked = Some(i);
                }
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}
