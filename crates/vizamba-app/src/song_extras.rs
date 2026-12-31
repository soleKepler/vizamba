//! What is fetched about a song: artist details, lyrics, play reports.

use super::*;

impl App {
    pub(super) fn online_wanted(&self) -> online::Wanted {
        online::Wanted { server: self.online_server_bio && self.server.is_some() && !self.on_local_artist(), wikipedia: self.online_wikipedia, audiodb: self.online_audiodb }
    }

    /// The open artist page is of someone only this device has: the server has nothing to say about them.
    pub(super) fn on_local_artist(&self) -> bool {
        self.artist_page.as_ref().is_some_and(|p| vizamba_storage::is_local(&p.id))
    }

    pub(super) fn auto_artist_info(&mut self, id: String, name: String) {
        let want = online::Wanted { server: self.online_server_bio && self.server.is_some(), wikipedia: false, audiodb: false };
        if !want.server || vizamba_storage::is_local(&id) || artist_store::load(&self.artist_dir, &id).is_some() || !self.artist_auto_tried.insert(id.clone()) {
            return;
        }
        let (client, langs) = (self.server.clone(), online_cache::user_languages());
        if self.artist_fetching.is_none() {
            self.artist_fetching = Some(id.clone());
        }
        self.spawn(async move {
            let result = online::fetch_artist(client, id.clone(), name.clone(), want, langs, false).await;
            Message::ArtistInfoFetched(id, name, result, true)
        });
    }

    pub(super) fn load_artist_info(&mut self, id: &str) {
        self.artist_info = artist_store::load(&self.artist_dir, id).map(|i| (id.to_string(), i));
        self.artist_image = artist_store::load_picture(&self.artist_dir, id).map(|b| (id.to_string(), iced::widget::image::Handle::from_bytes(b)));
    }

    pub(super) fn sync_desktop(&self) {
        if !cfg!(target_os = "linux") || std::env::var_os("APPIMAGE").is_none() {
            return;
        }
        let wanted = self.desktop_entry;
        let tx = self.jobs.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Message::DesktopSynced(wanted, desktop::sync(wanted)));
        });
    }

    pub(super) fn apply_eq(&self) {
        if let Some(p) = &self.player {
            let s = self.sound();
            let mut gains = [0.0; vizamba_audio::eq::BANDS];
            gains.iter_mut().zip(&s.eq_gains).for_each(|(g, v)| *g = *v);
            p.set_equalizer(s.eq_on, &gains);
        }
    }

    /// Run network work in the background; its resulting message arrives through `Tick`.
    pub(super) fn spawn(&self, work: impl std::future::Future<Output = Message> + Send + 'static) {
        let tx = self.jobs.clone();
        runtime().spawn(async move {
            let _ = tx.send(work.await);
        });
    }

    /// Send what the scrobbler decided to the server.
    pub(super) fn report(&mut self, actions: Vec<Scrobble>) {
        let Some(client) = self.server.clone() else { return };
        for a in scrobble::for_server(actions) {
            let client = client.clone();
            match a {
                // "Now playing" is only worth sending right away; no retry.
                Scrobble::NowPlaying(_) if !self.share_activity => {}
                Scrobble::NowPlaying(id) => self.spawn(async move {
                    Message::ScrobbleInfo(client.scrobble(&id, None, false).await.err().map(|e| e.to_string()))
                }),
                Scrobble::Submit(id, at) => self.spawn(async move {
                    match client.scrobble(&id, Some(at), true).await {
                        // (Code 70: the server no longer has the song, so it will never take this play.)
                        Ok(()) | Err(vizamba_core::subsonic::Error::Api { code: 70, .. }) => Message::ScrobbleSent(client, id, at),
                        Err(e) => Message::ScrobbleFailed(client, id, at, e.to_string()),
                    }
                }),
            }
        }
    }

    /// A song started: tell the scrobbler. Every song of the library counts here; only the server's are reported
    /// (`scrobble::for_server`).
    pub(super) fn song_started(&mut self, id: u64) {
        let song_id = self.queue.meta(id).and_then(|m| m.id.clone());
        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        let actions = self.scrobbler.started(song_id.as_deref(), now_ms);
        self.record_plays(&actions);
        self.report(actions);
        self.lyric_follow = true;
        self.queue_follow = true;
        self.fq_detached = false;
        self.follow_full_queue(false);
        self.lyric_picked = None;
        self.request_lyrics(id);
    }

    /// Ask the server for a song's lyrics, once. Called when a song starts, and again from the
    /// clock for the current song if that could not be done then (a restored queue, a server
    /// that was still connecting).
    pub(super) fn request_lyrics(&mut self, id: u64) {
        // A station has no lyrics, and its name is not sent to any lookup.
        if self.is_radio_entry(id) {
            self.lyrics.insert(id, None);
            return;
        }
        let Some(song) = self.queue.meta(id).and_then(|m| m.server_id().map(str::to_string)) else {
            if self.lyrics_requested.insert(id) && !self.start_online_lyrics(id) {
                self.lyrics.insert(id, None);
            }
            return;
        };
        // Saved ahead: shown at once, also without the server.
        if let Some(saved) = vizamba_core::lyricscache::load_lyrics(&self.server_lyrics_dir, &song).filter(|_| self.lyrics_ahead) {
            if self.lyrics_requested.insert(id) {
                self.finish_server_lyrics(id, Some(saved));
            }
            return;
        }
        let Some(client) = self.server.clone() else { return };
        if self.lyrics_requested.insert(id) {
            self.spawn(async move { Message::LyricsLoaded(id, client.lyrics(&song).await.map_err(|e| e.to_string())) });
        }
    }

    pub(super) fn finish_server_lyrics(&mut self, id: u64, found: Option<vizamba_core::subsonic::Lyrics>) {
        // Lyrics the user took away from this song count as none.
        let found = found.filter(|_| !self.lyrics_key_of(id).is_some_and(|k| lyricsmarks::removed(&self.online_lyrics_dir, &k).server));
        let usable = found.as_ref().is_some_and(|l| l.lines.iter().any(|x| !x.text.trim().is_empty()));
        let plain = usable && found.as_ref().is_some_and(|l| !l.synced);
        if !usable && self.start_online_lyrics(id) {
            return;
        }
        self.lyrics.insert(id, found);
        self.ensure_track(id);
        self.ensure_alignment(id);
        // Lyrics without times are shown at once; Vizamba's own finder looks for a version with
        // times meanwhile (when it is switched on) and replaces them only if it finds one.
        if plain {
            self.start_online_lyrics(id);
        }
    }

    /// The name a queue entry's lyrics are kept under.
    pub(super) fn lyrics_key_of(&self, id: u64) -> Option<String> {
        let meta = self.queue.meta(id)?;
        lyrics_key(meta.server_id(), meta.artist.as_deref(), &meta.title, meta.album.as_deref())
    }

    /// What Song info says about a song's lyrics, worked out once (it reads the disk).
    pub(super) fn song_lyrics(&self, key: String) -> SongLyrics {
        SongLyrics { there: self.lyrics_to_remove(&key), removed: lyricsmarks::removed(&self.online_lyrics_dir, &key).any(), key }
    }

    /// Which lyrics a song has to take away: the kind that is shown, or would be if it were playing.
    pub(super) fn lyrics_to_remove(&self, key: &str) -> Option<lyricsmarks::Kind> {
        use lyricsmarks::Kind;
        let removed = lyricsmarks::removed(&self.online_lyrics_dir, key);
        for t in self.queue.entries() {
            if self.lyrics_key_of(t.id).as_deref() == Some(key) {
                if let Some(Some(l)) = self.lyrics.get(&t.id) {
                    if l.lines.iter().any(|x| !x.text.trim().is_empty()) {
                        return Some(if self.lyrics_source.contains_key(&t.id) { Kind::Online } else { Kind::Server });
                    }
                }
            }
        }
        let online = online_cache::load_lyrics(&self.online_lyrics_dir, key).filter(|_| !removed.online);
        let server = self.storage.as_ref().filter(|_| !removed.server).and_then(|s| s.lyrics_index().get(key).ok().flatten()).filter(|row| row.lines.iter().any(|(_, t)| !t.trim().is_empty()));
        match (server, online) {
            (Some(server), Some(online)) => Some(if online.synced && !server.synced { Kind::Online } else { Kind::Server }),
            (Some(_), None) => Some(Kind::Server),
            (None, Some(_)) => Some(Kind::Online),
            (None, None) => None,
        }
    }

    /// Ask for a song's lyrics afresh wherever it is queued (after some were taken away or brought back).
    pub(super) fn reload_lyrics(&mut self, key: &str) {
        let ids: Vec<u64> = self.queue.entries().iter().map(|t| t.id).filter(|id| self.lyrics_key_of(*id).as_deref() == Some(key)).collect();
        let current = self.queue.current();
        for id in &ids {
            self.lyrics.remove(id);
            self.lyrics_requested.remove(id);
            self.lyrics_source.remove(id);
            self.lyrics_online.remove(id);
            self.lyrics_online_failed.remove(id);
            self.lyrics_tries.remove(id);
            self.aligned.remove(id);
        }
        if let Some(id) = current.filter(|id| ids.contains(id)) {
            self.lyric_picked = None;
            self.lyric_follow = true;
            self.request_lyrics(id);
        }
        self.update_lyric_cards();
        self.song_info_lyrics = self.song_info_lyrics.take().map(|l| self.song_lyrics(l.key));
    }

    /// Does this song show lyrics without times (so a version with times is worth looking for)?
    pub(super) fn has_plain_lyrics(&self, id: u64) -> bool {
        matches!(self.lyrics.get(&id), Some(Some(l)) if !l.synced && l.lines.iter().any(|x| !x.text.trim().is_empty()))
    }

    pub(super) fn start_online_lyrics(&mut self, id: u64) -> bool {
        if self.lyrics_online.contains(&id) {
            return false;
        }
        let Some(meta) = self.queue.meta(id) else { return false };
        let Some(artist) = meta.artist.clone().filter(|a| !a.trim().is_empty()) else { return false };
        let (title, album, song_id) = (meta.title.clone(), meta.album.clone(), meta.server_id().map(str::to_string));
        let library_id = meta.id.clone();
        let Some(key) = lyrics_key(song_id.as_deref(), Some(&artist), &title, album.as_deref()) else { return false };
        match lrclib_lookup(&self.online_lyrics_dir, &key, self.online_lrclib, now_ms() as i64) {
            Lookup::Nothing => return false,
            Lookup::Saved(found) => {
                if self.has_plain_lyrics(id) && !found.synced {
                    return false; // nothing better than what is shown
                }
                self.lyrics.insert(id, Some(found));
                self.lyrics_source.insert(id, i18n::tr("LRCLIB"));
                self.ensure_track(id);
                self.ensure_alignment(id);
                return true;
            }
            Lookup::Ask => {}
        }
        let duration = library_id.as_deref().and_then(|s| self.library.as_ref().and_then(|l| l.song(s))).and_then(|s| s.duration);
        self.lyrics_online.insert(id);
        self.lyrics_online_failed.remove(&id);
        self.spawn(async move {
            let result = vizamba_core::lrclib::lookup(&artist, &title, album.as_deref(), duration).await.map_err(|e| e.to_string());
            Message::OnlineLyrics(id, key, result)
        });
        true
    }
}

/// What there is to do about one song's lyrics from LRCLIB.
#[derive(Debug, PartialEq)]
enum Lookup {
    /// Kept from an earlier look: shown without asking anyone.
    Saved(vizamba_core::subsonic::Lyrics),
    Ask,
    Nothing,
}

/// The switch only stops asking LRCLIB: lyrics saved earlier stay, and are shown.
fn lrclib_lookup(dir: &std::path::Path, key: &str, may_ask: bool, now_ms: i64) -> Lookup {
    if lyricsmarks::removed(dir, key).online {
        return Lookup::Nothing;
    }
    if let Some(found) = online_cache::load_lyrics(dir, key) {
        return Lookup::Saved(found);
    }
    if !may_ask || online_cache::recently_none(dir, key, now_ms) {
        return Lookup::Nothing;
    }
    Lookup::Ask
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizamba_core::subsonic::{LyricLine, Lyrics};

    #[test]
    fn lyrics_saved_earlier_are_shown_with_the_lrclib_switch_off() {
        let dir = std::env::temp_dir().join(format!("vizamba-lrclib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(lrclib_lookup(&dir, "new", false, 0), Lookup::Nothing, "off: nobody is asked");
        assert_eq!(lrclib_lookup(&dir, "new", true, 0), Lookup::Ask);
        let kept = Lyrics { synced: true, lines: vec![LyricLine { start_ms: Some(1000), text: "a line".into(), words: Vec::new() }] };
        online_cache::save_lyrics(&dir, "kept", &kept).unwrap();
        assert_eq!(lrclib_lookup(&dir, "kept", false, 0), Lookup::Saved(kept.clone()), "off stops new lookups only");
        assert_eq!(lrclib_lookup(&dir, "kept", true, 0), Lookup::Saved(kept));
        online_cache::mark_none(&dir, "none", 0);
        assert_eq!(lrclib_lookup(&dir, "none", true, 1), Lookup::Nothing);
        lyricsmarks::remove(&dir, "kept", lyricsmarks::Kind::Online).unwrap();
        assert_eq!(lrclib_lookup(&dir, "kept", false, 0), Lookup::Nothing, "taken off by hand stays off");
        std::fs::remove_dir_all(&dir).ok();
    }
}
