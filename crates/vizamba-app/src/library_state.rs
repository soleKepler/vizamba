//! The library on this device: local lists, favourites, ratings, the local scan and loading.

use super::*;

impl App {
    /// The playlists kept on this device, as stored.
    pub(super) fn local_lists(&self) -> Vec<PlaylistContents> {
        self.storage.as_ref().and_then(|s| s.library().local_playlists().ok()).unwrap_or_default()
    }

    pub(super) fn local_list(&self, id: &str) -> Option<PlaylistContents> {
        self.local_lists().into_iter().find(|p| p.playlist.id == id)
    }

    /// A playlist of this device and the songs of it that can be played now.
    pub(super) fn local_page_of(&self, id: &str) -> Option<(Playlist, Vec<Song>)> {
        let list = self.local_list(id)?;
        let songs = self.library.as_ref().map(|l| playlist::songs_of(&list, l)).unwrap_or_default();
        Some((Playlist { song_count: Some(songs.len() as u32), ..list.playlist }, songs))
    }

    /// Keep a playlist on this device (a new one, or one that was changed).
    pub(super) fn save_local_list(&mut self, list: &PlaylistContents) -> bool {
        let saved = self.storage.as_ref().is_some_and(|s| s.library().save_local_playlist(list).is_ok());
        if saved {
            self.local_lists_changed(&list.playlist.id);
        } else {
            self.notify(i18n::tr("Could not save the playlist."));
        }
        saved
    }

    /// A playlist of this device changed or went: everything that shows it follows at once, and the library is read
    /// again for the rest.
    pub(super) fn local_lists_changed(&mut self, id: &str) {
        self.playlists = playlist::merged_playlists(std::mem::take(&mut self.playlists), &self.local_lists(), &self.server_user);
        match self.local_page_of(id) {
            Some((list, songs)) => {
                self.playlist_mosaics.insert(list.id.clone(), mosaic::distinct_covers(songs.iter().map(|s| s.cover_art.as_deref())));
                self.playlist_songs.insert(list.id.clone(), self.local_list(id).map(|l| l.song_ids.into_iter().collect()).unwrap_or_default());
                if self.playlist_page.as_ref().is_some_and(|p| p.playlist.id == id) {
                    self.playlist_page = Some(PlaylistPage { playlist: list, songs });
                }
            }
            None => {
                self.playlist_songs.remove(id);
                if self.playlist_page.as_ref().is_some_and(|p| p.playlist.id == id) {
                    self.playlist_page = None;
                }
            }
        }
        self.request_covers();
        self.load_library();
    }

    /// The favourite songs this copy of the library knows, this device's kept-apart ones among them.
    pub(super) fn favourite_list(&self) -> Vec<Song> {
        self.library.as_ref().map(|l| l.favourite_songs(&self.favourites).into_iter().cloned().collect()).unwrap_or_default()
    }

    /// The server to ask for the favourites: when this copy holds none of the server's (nothing synced yet).
    pub(super) fn favourites_server(&self, here: &[Song]) -> Option<Arc<Client>> {
        self.server.clone().filter(|_| here.iter().all(|s| vizamba_storage::is_local(&s.id)))
    }

    pub(super) fn liked(&self) -> usize {
        liked_count(&self.favourites, self.library.as_deref())
    }

    /// The open Favourites page follows the favourites (a star toggled while it is open).
    pub(super) fn set_favourite_here(&mut self, song: &str, on: bool) {
        if let Some(s) = self.storage.clone() {
            let song = song.to_string();
            db_write(move || {
                let _ = s.library().set_favourite(&song, on);
            });
        }
        if on {
            self.favourites.insert(song.to_string());
        } else {
            self.favourites.remove(song);
        }
        self.refresh_favourites_page();
        self.deal_cards();
        self.request_covers();
    }

    /// Remember a rating here (this session and the library on disk); the server is told apart.
    pub(super) fn set_rating_here(&mut self, song: &str, stars: u8) {
        let id = song.to_string();
        self.write_later("save a rating", move |s| s.library().set_song_rating(&id, (stars > 0).then_some(stars)));
        self.ratings.insert(song.to_string(), stars);
    }

    pub(super) fn refresh_favourites_page(&mut self) {
        let Some(page) = &mut self.playlist_page else { return };
        if page.playlist.id != FAVOURITES_ID {
            return;
        }
        page.songs.retain(|s| self.favourites.contains(&s.id));
        page.playlist.song_count = Some(page.songs.len() as u32);
    }

    /// Look through the local music folder in the background. `asked`: the user asked for it, so it says what it found.
    pub(super) fn start_local_scan(&mut self, asked: bool) {
        let Some(root) = self.local_folder.clone() else { return };
        self.local_scanning = true;
        let tx = self.jobs.clone();
        let cover_dir = self.cover_dir.clone();
        runtime().spawn(async move {
            let found = root.clone();
            let files = tokio::task::spawn_blocking(move || scan_local_folder(&found, &cover_dir)).await.unwrap_or(Err(ScanError::Unreadable));
            let _ = tx.send(Message::LocalScanned(root, asked, files));
        });
    }

    pub(super) fn nav_shown(&self) -> Vec<Nav> {
        Nav::ALL.into_iter().filter(|n| *n != Nav::Radio || self.can(Feature::InternetRadio)).collect()
    }

    /// May this feature be offered: the server in use can do it (with no server, whatever else decides).
    pub(super) fn can(&self, feature: Feature) -> bool {
        self.server.as_ref().is_none_or(|s| s.supports(feature))
    }

    pub(super) fn has_server(&self) -> bool {
        self.server.is_some() || !self.server_url.is_empty()
    }

    /// With a server and music in the folder: do its songs join the library? Asked once. `used_without_server`: they
    /// were the library until the server came.
    pub(super) fn settle_local(&mut self, used_without_server: bool) {
        match settings::local_after(self.local_included, used_without_server, self.has_server(), self.local_folder.is_some() && !self.local_songs.is_empty()) {
            settings::LocalAfter::Include => self.set_local_included(true),
            settings::LocalAfter::Ask if self.choice.is_none() => self.choice = Some(Choice::IncludeLocal),
            _ => {}
        }
    }

    pub(super) fn set_local_included(&mut self, on: bool) {
        self.local_included = Some(on);
        self.load_library();
    }

    /// Playing something else answers a question about playing, but not those about the music folder or about mixes.
    pub(super) fn close_play_choice(&mut self) {
        self.choice.take_if(|c| !matches!(c, Choice::IncludeLocal | Choice::Mixes | Choice::StopMixes));
    }

    pub(super) fn includes_local(&self) -> bool {
        settings::include_local(self.local_included, self.has_server())
    }

    /// Queue entries whose file is a local song, saved before local songs had ids, get theirs.
    pub(super) fn give_local_ids(&mut self) {
        let local = self.local_songs.iter().map(|f| (local_path(&f.key), (vizamba_storage::local_song_id(&f.key), local_suffix(&f.key)))).collect();
        self.queue.give_local_ids(&local);
    }

    /// What the last scan found, before this one has looked.
    pub(super) fn stored_local_files(&self) -> Vec<LocalFile> {
        if self.local_folder.is_none() {
            return Vec::new();
        }
        let mut files = self.storage.as_ref().and_then(|s| s.library().local_files().ok()).unwrap_or_default();
        sort_local(&mut files);
        files
    }

    /// Play the local songs from `start` (or all of them in a random order). They play from where
    /// they are on the disk: nothing is copied into the cache.
    pub(super) fn play_local(&mut self, start: usize, shuffled: bool) {
        if self.local_songs.is_empty() {
            return;
        }
        let mut order: Vec<usize> = (0..self.local_songs.len()).collect();
        let mut start = start.min(order.len() - 1);
        if shuffled {
            let mut seed = now_ms() | 1;
            for i in (1..order.len()).rev() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                order.swap(i, (seed % (i as u64 + 1)) as usize);
            }
            start = 0;
        }
        self.close_play_choice();
        self.play_source = None;
        self.queue.clear();
        for i in order {
            let s = &self.local_songs[i];
            self.queue.add_song(local_path(&s.key), local_meta(s));
        }
        self.request_covers();
        let entries = self.queue.entries();
        if let Some(first) = entries.get(start).or(entries.first()).map(|t| t.id) {
            self.qscroll = 0.0;
            self.play_entry(first);
        }
    }

    /// Read the library from this computer again, without asking anyone: at a start with no server, after a scan of
    /// the music folder, and when what belongs in the library changes.
    pub(super) fn load_library(&mut self) {
        let Some(storage) = self.storage.clone() else { return };
        let (url, include) = (self.server_url.clone(), self.includes_local());
        let tx = self.jobs.clone();
        runtime().spawn(async move {
            let read = tokio::task::spawn_blocking(move || load_snapshot(&storage, include)).await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = tx.send(Message::LibraryReread(url, read));
        });
    }

    /// Show this library from now on.
    pub(super) fn show_library(&mut self, l: Arc<LibrarySnapshot>) {
        self.lyrics_cursor = 0; // new songs get their lyrics asked for too
        self.library_status = if l.counts.songs == 0 {
            i18n::tr("The library is empty").to_string()
        } else {
            format!("{}, {}, {}", count(l.counts.artists as usize, "artist"), count(l.counts.albums as usize, "album"), count(l.counts.songs as usize, "song"))
        };
        let mut server = std::mem::take(&mut self.playlists);
        if server.iter().all(|p| vizamba_storage::is_local(&p.id)) {
            server = l.playlists.iter().map(|p| p.playlist.clone()).collect();
        }
        self.playlists = playlist::merged_playlists(server, &self.local_lists(), &self.server_user);
        self.library = Some(l);
        self.rebuild_mosaics();
        self.request_covers();
        self.refresh_home();
        self.refresh_newest();
        if let Some(last) = self.return_to.take() {
            self.open_last_page(last);
        }
    }

    /// Is there anything for Home, the library pages and search to show: a server, or a library on this computer?
    pub(super) fn has_pages(&self) -> bool {
        self.server.is_some() || self.library.is_some()
    }
}
