//! The lyrics index, library sync and covers.

use iced::widget::column;

use super::*;

impl App {
    /// Load the lyrics index from the database (folding takes a moment, so it is done in the background).
    pub(super) fn load_lyrics_index(&mut self) {
        let Some(storage) = self.storage.clone() else { return };
        self.spawn(async move {
            let loaded = tokio::task::spawn_blocking(move || {
                let repo = storage.lyrics_index();
                (repo.load().unwrap_or_default(), repo.known().unwrap_or_default())
            })
            .await
            .unwrap_or_default();
            Message::LyricsIndexLoaded(loaded.0, loaded.1)
        });
    }

    /// Ask the server for the lyrics of the next song the index does not have, at most twice a second
    /// and one at a time, so searching lyrics never needs the server and the server is never flooded.
    pub(super) fn lyrics_index_step(&mut self) {
        if !self.lyrics_index_on || !self.lyrics_loaded || self.lyrics_fetching {
            return;
        }
        let (Some(client), Some(lib), Some(storage)) = (self.server.clone(), self.library.clone(), self.storage.clone()) else { return };
        let now = now_ms();
        if now.saturating_sub(self.lyrics_last_ms) < LYRICS_INDEX_STEP_MS {
            return;
        }
        let end = (self.lyrics_cursor + LYRICS_SCAN_PER_TICK).min(lib.songs.len());
        while self.lyrics_cursor < end {
            let id = lib.songs[self.lyrics_cursor].id.clone();
            self.lyrics_cursor += 1;
            // A song the server had no lyrics for is asked again after a week.
            if vizamba_storage::is_local(&id) {
                continue; // lyrics of local songs are found online as they play
            }
            let due = match self.lyrics_known.get(&id) {
                None => true,
                Some((fetched, has)) => !*has && now.saturating_sub(*fetched) > LYRICS_RECHECK_MS,
            };
            if !due || !self.lyrics_asked.insert(id.clone()) {
                continue;
            }
            self.lyrics_fetching = true;
            self.lyrics_last_ms = now;
            self.spawn(async move {
                match client.lyrics(&id).await {
                    Ok(found) => {
                        let row = match found {
                            Some(l) => vizamba_storage::IndexedLyrics { synced: l.synced, lines: l.lines.iter().map(|x| (x.start_ms.unwrap_or(-1), x.text.clone())).collect(), fetched_ms: now },
                            None => vizamba_storage::IndexedLyrics { synced: false, lines: Vec::new(), fetched_ms: now },
                        };
                        let _ = storage.lyrics_index().put(&id, &row);
                        Message::LyricsFetched(id, Some(row))
                    }
                    Err(_) => Message::LyricsFetched(id, None),
                }
            });
            return;
        }
    }

    /// The cards of the Lyrics section for the current search: the songs whose lyrics match, with the
    /// lines around the match and the match marked on the original text.
    pub(super) fn update_lyric_cards(&mut self) {
        use vizamba_storage::textmatch;
        self.lyric_cards.clear();
        let query = textmatch::Query::new(&self.search);
        let (Some(lib), Some(storage)) = (self.library.clone(), self.storage.clone()) else { return };
        if query.is_empty() {
            return;
        }
        for hit in self.lyrics_index.search(&query, LYRIC_CARDS_MAX) {
            let Some(song) = lib.song(&hit.song_id) else { continue };
            if lyricsmarks::removed(&self.online_lyrics_dir, &hit.song_id).server {
                continue;
            }
            if self.avoid_search && self.avoided.song(song) {
                continue;
            }
            let Ok(Some(row)) = storage.lyrics_index().get(&hit.song_id) else { continue };
            let snippet = build_snippet(&row.lines, hit.line, &query, LYRIC_SNIPPET_CHARS, hit.matches);
            let start_ms = row.synced.then(|| row.lines.get(hit.line).map(|(ms, _)| *ms)).flatten().filter(|ms| *ms >= 0);
            self.lyric_cards.push(LyricCard { song: song.clone(), snippet, start_ms });
        }
        // The row goes back to its start only for a new search, not when the index grows under it.
        if self.lyric_query != self.search {
            self.lyric_query = self.search.clone();
            self.carousel_sel[home::Carousel::Lyrics.index()] = 0;
            self.carousel_pos[home::Carousel::Lyrics.index()] = 0.0;
        }
        self.request_covers();
    }

    /// Show what is in the local library now; then sync with the server if it is
    /// empty or old.
    pub(super) fn load_and_maybe_sync(&mut self) {
        let Some(storage) = self.storage.clone() else { return };
        let tx = self.jobs.clone();
        let kind = autosync::CHOICES[autosync::valid(self.library_sync)].kind;
        let url = self.server_url.clone();
        let (include, has_server) = (self.includes_local(), self.has_server());
        runtime().spawn(async move {
            let first = tokio::task::spawn_blocking(move || load_snapshot(&storage, include)).await.unwrap_or_else(|e| Err(e.to_string()));
            let stale = match &first {
                Ok(l) => autosync::due(kind, server_songs(l), l.last_sync, now_secs(), true),
                Err(_) => true,
            };
            let _ = tx.send(Message::LibraryLoadedFor(url, first));
            if autosync::sync_wanted(has_server, stale) {
                let _ = tx.send(Message::SyncLibraryAuto);
            }
        });
    }

    /// While the program is open: sync when the chosen time since the last sync has passed. A try
    /// that fails is not repeated for `SYNC_RETRY_SECS`.
    pub(super) fn auto_sync_check(&mut self) {
        let Some(lib) = &self.library else { return };
        if self.syncing || self.server.is_none() || now_secs() - self.sync_tried_s < SYNC_RETRY_SECS {
            return;
        }
        let kind = autosync::CHOICES[autosync::valid(self.library_sync)].kind;
        if matches!(kind, autosync::Kind::Every(_)) && autosync::due(kind, lib.counts.songs, lib.last_sync, now_secs(), false) {
            self.sync_tried_s = now_secs();
            self.start_sync(false);
        }
    }

    /// Download the whole library from the server into the database, then reload it.
    pub(super) fn start_sync(&mut self, by_user: bool) {
        let (Some(client), Some(storage)) = (self.server.clone(), self.storage.clone()) else { return };
        if self.syncing {
            return;
        }
        self.syncing = true;
        self.sync_gen += 1;
        self.sync_detail = None;
        let (generation, url) = (self.sync_gen, self.server_url.clone());
        let include = self.includes_local();
        self.sync_tried_s = now_secs();
        self.sync_notify = by_user;
        self.library_status = i18n::tr("Syncing…").into();
        self.sync_progress = None;
        let tx = self.jobs.clone();
        runtime().spawn(async move {
            let result = async {
                // What is read is kept page by page in a file of its own, so a sync that is stopped goes on from
                // there next time (no stage file to be had: it is read in one go, as before).
                let stage = match storage.sync_stage() {
                    Ok(s) => s,
                    Err(_) => vizamba_storage::stage::SyncStage::in_memory().map_err(|e| e.to_string())?,
                };
                let progress_tx = tx.clone();
                let fetched = vizamba_core::sync::fetch_all(&client, &stage, &url, now_secs(), move |p| {
                    let _ = progress_tx.send(Message::SyncProgress(p));
                })
                .await
                .map_err(|e| {
                    eprintln!("library sync: {e}");
                    // The error itself is kept for the notice's details; what is shown says it in plain words.
                    let _ = tx.send(Message::SyncDetail(generation, e.to_string()));
                    reach_view::failure_words(e, &url)
                })?;
                // One large write, then the in-memory copy is rebuilt from it.
                tokio::task::spawn_blocking(move || {
                    // Only into the mirror of the server it was fetched from (it may have been left).
                    if storage.library().library_url().ok().flatten().is_some_and(|u| u != url) {
                        stage.finish();
                        return Err(i18n::tr("The server changed while the library was being fetched.").to_string());
                    }
                    // A server that answers with nothing (it may be scanning) must not empty a
                    // library that has songs.
                    if fetched.songs == 0 && storage.library().snapshot().is_ok_and(|l| l.counts.songs > 0) {
                        stage.finish();
                        return Err(i18n::tr("The server sent no songs, so the library was kept as it was.").to_string());
                    }
                    storage.library().replace_from_stage(&stage, &fetched.playlists, &fetched.favourites, now_secs()).map_err(|e| e.to_string())?;
                    stage.finish();
                    load_snapshot(&storage, include)
                })
                .await
                .map_err(|e| e.to_string())?
            }
            .await;
            let _ = tx.send(Message::SyncFinished(generation, result));
        });
    }

    /// What the running sync says it is doing, in the user's language.
    pub(super) fn sync_words(p: &vizamba_core::sync::Progress) -> String {
        use vizamba_core::sync::Phase;
        let counted = |with_total: &'static str, plain: &'static str| match p.total {
            Some(t) if t >= p.done => i18n::trf(with_total, &[i18n::number(p.done as u64), i18n::number(t as u64)]),
            _ => i18n::trf(plain, &[i18n::number(p.done as u64)]),
        };
        match p.phase {
            Phase::Artists => i18n::tr("Reading artists…").to_string(),
            Phase::Albums => counted("Reading albums… {} of about {}", "Reading albums… {}"),
            Phase::Songs => counted("Reading songs… {} of about {}", "Reading songs… {}"),
            Phase::Rest => i18n::tr("Reading playlists and favourites…").to_string(),
        }
    }

    /// Fetch the pictures for everything on screen that has not been asked for yet.
    /// They come from the disk cache when there, else from the server (a few at a time).
    pub(super) fn request_covers(&mut self) {
        let client = self.server.clone();
        let mut wanted: Vec<String> = Vec::new();
        wanted.extend(self.local_songs.iter().take(self.local_shown).filter_map(|s| s.cover.clone()));
        wanted.extend(self.recent_all.iter().filter_map(|a| a.cover_art.clone()));
        wanted.extend(self.activity.iter().filter_map(|n| n.song.cover_art.clone()));
        wanted.extend(self.seen_users.iter().filter_map(|u| u.song.cover_art.clone()));
        wanted.extend(self.lyric_cards.iter().filter_map(|c| c.song.cover_art.clone()));
        wanted.extend(self.downloaded_songs().iter().take(self.downloaded_shown).filter_map(|s| s.cover_art.clone()));
        wanted.extend(self.albums.iter().filter_map(|a| a.cover_art.clone()));
        let recent_shown = if self.all_page == Some(AllKind::RecentAlbums) { usize::MAX } else { home::CAROUSEL_ITEMS };
        wanted.extend(self.home_data.recent_albums.iter().take(recent_shown).filter_map(|a| a.album.cover_art.clone()));
        wanted.extend(self.album_page.iter().filter_map(|d| d.album.cover_art.clone()));
        wanted.extend(self.album_artist.iter().filter_map(|a| a.cover.clone()));
        if let Some(a) = &self.artist_page {
            wanted.extend(a.cover_art.clone());
            wanted.extend(a.albums.iter().filter_map(|x| x.cover_art.clone()));
            wanted.extend(a.songs.iter().take(a.shown).filter_map(|s| s.cover_art.clone()));
        }
        wanted.extend(self.playlist_mosaics.values().flatten().cloned());
        wanted.extend(self.pinned.iter().filter_map(|p| self.pin_cover_id(p)));
        wanted.extend(self.home_data.albums.iter().chain(&self.frequent).filter_map(|a| a.cover_art.clone()));
        wanted.extend(self.home_data.artists.iter().filter_map(|a| a.cover_art.clone()));
        if self.nav == Nav::Profile {
            wanted.extend(self.profile_artist_covers());
        }
        wanted.extend(self.home_view.cards.iter().flatten().cloned());
        wanted.extend(self.home_data.songs.iter().filter_map(|(s, _)| s.cover_art.clone()));
        wanted.extend(self.queue.entries().iter().filter_map(|t| self.queue.meta(t.id).and_then(|m| m.cover_art.clone())));
        if self.queue_history {
            wanted.extend(self.home_data.recent.iter().filter_map(|s| s.cover_art.clone()));
        }
        if let Some(lib) = &self.library {
            let filter = self.artist_filter.as_ref().map(|(id, _)| id.clone());
            wanted.extend(
                lib.albums
                    .iter()
                    .filter(|a| filter.as_ref().is_none_or(|f| a.artist_id.as_ref() == Some(f)))
                    .take(self.albums_shown)
                    .filter_map(|a| a.cover_art.clone()),
            );
        }
        if let Some(r) = &self.search_results {
            let most = if self.all_page == Some(AllKind::SearchAlbums) { self.found_shown } else { SEARCH_FIRST };
            wanted.extend(r.albums.iter().take(most).filter_map(|a| a.cover_art.clone()));
            let most = if self.all_page.is_some_and(AllKind::is_found) { self.found_shown } else { SEARCH_FIRST };
            wanted.extend(r.artists.iter().take(most).filter_map(|a| a.cover_art.clone()));
            wanted.extend(r.songs.iter().take(most).filter_map(|s| s.cover_art.clone()));
        }
        if let (Some(lib), true) = (&self.library, matches!(self.nav, Nav::Artists | Nav::Songs)) {
            wanted.extend(lib.artists.iter().take(self.artists_shown).filter_map(|a| a.cover_art.clone()).filter(|_| self.nav == Nav::Artists));
            wanted.extend(lib.songs.iter().take(self.songs_shown).filter_map(|s| s.cover_art.clone()).filter(|_| self.nav == Nav::Songs));
        }
        if let (Some(lib), Nav::Genres, None) = (&self.library, self.nav, &self.genre_filter) {
            wanted.extend(lib.genres.iter().take(self.albums_shown).filter_map(|g| self.home_data.genre_covers.get(&g.name)).flatten().cloned());
        }
        wanted.extend(self.genre_albums.iter().take(self.albums_shown).filter_map(|a| a.cover_art.clone()));
        let kept = match self.settings_sub.filter(|_| self.nav == Nav::Settings) {
            Some(prefs_view::Sub::OfflineFiles) => KEPT_SHOWN,
            Some(prefs_view::Sub::KeptList) => usize::MAX,
            _ => 0,
        };
        wanted.extend(self.offline.iter().take(kept).filter_map(|o| self.kept_cover(o).map(str::to_string)));
        let dir = self.cover_dir.clone();
        let storage = self.storage.clone();
        let cover_size = if self.prefs.full_covers { COVER_SIZE_FULL } else { COVER_SIZE };
        for id in wanted {
            if (client.is_none() && !id.starts_with("local-")) || !self.cover_requested.insert(id.clone()) {
                continue;
            }
            let (client, dir, storage) = (client.clone(), dir.clone(), storage.clone());
            // An artist's cover: the server's silhouette is no picture, and a fetched one stands in.
            let artist = self.artist_of_cover(&id).map(|a| (a, self.artist_dir.clone()));
            self.spawn(async move {
                let loaded = async move {
                // At most a few downloads at once, so a page of covers does not flood the server.
                static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(6);
                let _permit = LIMIT.acquire().await;
                let file = dir.join(format!("{}.img", download::safe_file_stem(&id))); // same name as `cover_file`
                if let Ok(bytes) = std::fs::read(&file) {
                    return Message::CoverLoaded(id, Some(bytes));
                }
                let Some(client) = client else { return Message::CoverLoaded(id, None) };
                match client.cover_art(&id, cover_size).await {
                    Ok(bytes) => {
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = write_whole(&file, &bytes);
                        if let Some(s) = &storage {
                            let entry = sm::CacheEntry {
                                key: vizamba_storage::cover_key(&id),
                                path: file.to_string_lossy().into_owned(),
                                size: bytes.len() as u64,
                                last_access_ms: now_ms(),
                                kind: sm::CacheKind::Cover,
                            };
                            let _ = s.cache().record(&entry);
                        }
                        Message::CoverLoaded(id, Some(bytes))
                    }
                    Err(_) => Message::CoverLoaded(id, None),
                }
                }
                .await;
                match (loaded, artist) {
                    (Message::CoverLoaded(id, bytes), Some((artist, artists))) => match artist_store::best_picture(bytes, &artists, &artist) {
                        Some((bytes, true)) => Message::CoverLoaded(id, Some(bytes)),
                        Some((bytes, false)) => Message::CoverLoaded(id, vizamba_core::pictures::square(&bytes, COVER_SIZE)),
                        None => Message::NoArtistPicture(id),
                    },
                    (other, _) => other,
                }
            });
        }
    }

    /// Whose picture a cover id is, if it is an artist's.
    pub(super) fn artist_of_cover(&self, cover: &str) -> Option<String> {
        self.library.as_ref()?.artists.iter().find(|a| a.cover_art.as_deref() == Some(cover)).map(|a| a.id.clone())
    }

    /// An artist's picture changed (one was fetched): everything that shows it asks again.
    pub(super) fn forget_artist_picture(&mut self, artist: &str) {
        let Some(cover) = self.library.as_ref().and_then(|l| l.artists.iter().find(|a| a.id == artist)).and_then(|a| a.cover_art.clone()) else { return };
        self.covers.remove(&cover);
        self.cover_requested.remove(&cover);
        self.cover_failed.remove(&cover);
        self.artist_no_picture.remove(&cover);
        self.backdrop_none.remove(artist);
        self.request_covers();
        if self.artist_page.as_ref().is_some_and(|p| p.id == artist) {
            self.backdrop = None;
            self.load_backdrop();
        }
    }

    /// Fetch the large picture that lies behind the open artist page: the server's, else the fetched one, if it is wide enough
    /// not to blur.
    pub(super) fn load_backdrop(&mut self) {
        let Some(page) = self.artist_page.as_ref().filter(|p| !p.missing) else { return };
        if self.backdrop.as_ref().is_some_and(|b| b.artist == page.id) {
            return;
        }
        self.backdrop = None;
        let (id, cover, client) = (page.id.clone(), page.cover_art.clone(), self.server.clone());
        let (covers, artists) = (self.cover_dir.clone(), self.artist_dir.clone());
        self.spawn(async move {
            let mut server = None;
            if let Some(cover) = cover {
                let file = covers.join(format!("{}@large.img", download::safe_file_stem(&cover)));
                server = std::fs::read(&file).ok();
                if server.is_none() {
                    if let Some(client) = client {
                        if let Ok(bytes) = client.cover_art(&cover, COVER_SIZE_FULL).await {
                            let _ = std::fs::create_dir_all(&covers);
                            let _ = write_whole(&file, &bytes);
                            server = Some(bytes);
                        }
                    }
                }
            }
            let found = tokio::task::spawn_blocking(move || {
                let wide = |bytes: Vec<u8>| vizamba_core::pictures::size_of(&bytes).filter(|(w, _)| *w >= size::BACKDROP_MIN_PX).map(|(w, h)| (bytes, w, h));
                let server = server.filter(|b| !vizamba_core::pictures::is_silhouette(b)).and_then(wide);
                let found = server.or_else(|| artist_store::load_picture(&artists, &id).and_then(wide));
                found.map(|(bytes, w, h)| { let sides = vizamba_core::pictures::edge_colours(&bytes); (id.clone(), (bytes, w, h, sides)) }).ok_or(id)
            })
            .await;
            match found {
                Ok(Ok((id, found))) => Message::BackdropLoaded(id, Some(found)),
                Ok(Err(id)) => Message::BackdropLoaded(id, None),
                Err(_) => Message::Noop,
            }
        });
    }

    /// A cover picture if it has loaded, else the plain colour tile.
    pub(super) fn art(&self, id: Option<&str>, size: f32) -> Element<'_, Message> {
        self.art_with(id, size, 1.0)
    }

    pub(super) fn art_with(&self, id: Option<&str>, size: f32, opacity: f32) -> Element<'_, Message> {
        self.art_cut(id, size, opacity, cover_radius(size).into())
    }

    pub(super) fn album_picture(&self, id: Option<&str>, size: Size, corners: iced::border::Radius) -> Element<'_, Message> {
        self.picture_of(id, self.anim_cover_handle(id).or_else(|| id.and_then(|i| self.covers.get(i))), size, corners)
    }

    /// A still cover cut to `size`.
    pub(super) fn picture_cut(&self, id: Option<&str>, size: Size, corners: iced::border::Radius) -> Element<'_, Message> {
        self.picture_of(id, id.and_then(|i| self.covers.get(i)), size, corners)
    }

    fn picture_of(&self, id: Option<&str>, handle: Option<&iced::widget::image::Handle>, size: Size, corners: iced::border::Radius) -> Element<'_, Message> {
        match handle {
            Some(h) => iced::widget::image(h.clone())
                .width(Length::Fixed(size.width))
                .height(Length::Fixed(size.height))
                .content_fit(iced::ContentFit::Cover)
                .border_radius(image_corners(corners))
                .into(),
            None if id.is_some_and(|i| self.cover_requested.contains(i) && !self.cover_failed.contains(i)) => shimmer::shimmer(size.width, size.height, self.motion && self.animations).corners(corners).into(),
            None => self.placeholder_of(size, ph::MUSIC_NOTES, corners),
        }
    }

    /// A cover with the corners given: the theme's for a cover of its own, only the outer ones for a part of a mosaic.
    pub(super) fn art_cut(&self, id: Option<&str>, size: f32, opacity: f32, corners: iced::border::Radius) -> Element<'_, Message> {
        match id.and_then(|i| self.covers.get(i)) {
            Some(h) => iced::widget::image(h.clone())
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .content_fit(iced::ContentFit::Cover)
                .opacity(opacity)
                .border_radius(image_corners(corners))
                .into(),
            // On its way: the loading tile. None, or none to be had: the grey tile with the notes.
            None if id.is_some_and(|i| self.cover_requested.contains(i) && !self.cover_failed.contains(i)) => shimmer::shimmer(size, size, self.motion && self.animations).corners(corners).into(),
            None if id.is_some_and(|i| self.artist_no_picture.contains(i)) => self.placeholder_cut(size, ph::USER, corners),
            None => self.placeholder_cut(size, ph::MUSIC_NOTES, corners),
        }
    }

    /// Rows that stand where a list is still loading.
    pub(super) fn loading_rows<'a>(&self, rows: usize) -> Element<'a, Message> {
        let bar = |part: f32| shimmer::shimmer(Length::Fixed((self.page_content_width() * part).max(size::SONG_COVER)), ty::CAPTION, self.motion && self.animations);
        use size::LOADING_BARS as BARS;
        let mut list = column![].spacing(space::XS);
        for i in 0..rows {
            let short = i % 2 == 1;
            let (title, line) = BARS[short as usize];
            let words = column![bar(title), bar(line)].spacing(space::XS);
            let row = row![shimmer::shimmer(size::SONG_COVER, size::SONG_COVER, self.motion && self.animations), words].spacing(space::S).align_y(Alignment::Center);
            // As high as a song's card, so nothing moves when the list arrives.
            list = list.push(container(row).height(Length::Fixed(size::SONG_CARD_H)).padding([0.0, space::XS]).align_y(Alignment::Center));
        }
        list.into()
    }
}
