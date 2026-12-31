//! Messages that open pages and work Home.

use super::*;

/// An artist's songs in album order, the oldest album first, like a discography (`albums`: theirs, the newest first).
fn songs_in_order(lib: &LibrarySnapshot, albums: &[Album]) -> Vec<Song> {
    albums.iter().rev().filter_map(|a| lib.album_detail(&a.id)).flat_map(|d| d.songs).collect()
}

impl App {
    pub(super) fn on_pages(&mut self, msg: Message) {
        match msg {
            Message::ShowGenre(genre) => {
                if !(self.nav == Nav::Genres && self.genre_filter == genre && !self.sub_page_open()) {
                    self.remember_page();
                }
                self.album_page = None;
                self.playlist_page = None;
                self.all_page = None;
                self.albums_shown = PAGE_ALBUMS;
                self.genre_filter = genre.clone();
                self.genre_albums = match (&genre, &self.library) {
                    (Some(g), Some(lib)) => lib.albums_in_genre(g).into_iter().cloned().collect(),
                    _ => Vec::new(),
                };
                self.request_covers();
            }
            Message::ShowArtist(id, name) => {
                if !id.is_empty() && self.nav != Nav::Settings && self.artist_page.as_ref().is_some_and(|a| a.id == id) && self.album_page.is_none() && self.playlist_page.is_none() && self.all_page.is_none() {
                    return self.already_here();
                }
                // Whatever is shown now is left, also an album that lies over this artist's page.
                self.remember_page();
                if self.nav == Nav::Settings {
                    self.nav = Nav::Artists; // an artist page is not part of Settings
                }
                self.album_page = None;
                self.playlist_page = None;
                self.all_page = None;
                let missing = id.is_empty() || self.library.as_ref().is_some_and(|lib| !lib.artists.iter().any(|a| a.id == id) && lib.albums_of_artist(&id).is_empty());
                let (albums, songs, cover_art) = match &self.library {
                    Some(lib) if !missing => {
                        let albums: Vec<Album> = lib.albums_of_artist(&id).into_iter().cloned().collect();
                        let songs = songs_in_order(lib, &albums);
                        let cover = lib.artists.iter().find(|a| a.id == id).and_then(|a| a.cover_art.clone());
                        (albums, songs, cover)
                    }
                    _ => (Vec::new(), Vec::new(), None),
                };
                self.load_artist_info(&id);
                let (auto_id, auto_name) = (id.clone(), name.clone());
                self.artist_page = Some(ArtistPage { id, name, cover_art, albums, songs, shown: PAGE_SONGS.min(10), missing });
                if !missing {
                    self.auto_artist_info(auto_id, auto_name);
                    self.load_backdrop();
                }
                self.carousel_sel[home::Carousel::ArtistAlbums.index()] = 0;
                self.carousel_pos[home::Carousel::ArtistAlbums.index()] = 0.0;
                self.carousel_t[home::Carousel::ArtistAlbums.index()] = 1.0;
                self.request_covers();
            }
            Message::PlayArtistFrom(i) => {
                self.song_menu = None;
                if let Some(a) = &self.artist_page {
                    let songs = a.songs.clone();
                    self.next_source = Some(PlaySource { kind: sm::PinKind::Artist, id: a.id.clone(), name: a.name.clone() });
                    self.play_songs_at(songs, i);
                }
            }
            Message::ShuffleArtist => {
                self.next_source = self.artist_page.as_ref().map(|a| PlaySource { kind: sm::PinKind::Artist, id: a.id.clone(), name: a.name.clone() });
                let songs = self.artist_page.as_ref().map(|a| a.songs.clone()).unwrap_or_default();
                self.update_inner(Message::PlayShuffled(self.play_request, Ok(songs)));
            }
            Message::PlaySong(_) if now_ms().saturating_sub(self.song_drag_end_ms) < 200 => {}
            Message::PlaySong(song) => {
                self.close_play_choice();
                self.play_source = None;
                self.queue_history = false;
                let path = song_path(self.library.as_deref(), &song, &self.cache_dir);
                let meta = Meta { title: song.title, artist: song.artist, album: song.album, id: Some(song.id), suffix: song.suffix, cover_art: song.cover_art };
                let before = self.replaced_queue();
                self.queue.clear();
                self.qscroll = 0.0; // the one row must not stay scrolled out of sight
                let id = self.queue.add_song(path, meta);
                self.apply_known_loudness();
                self.request_covers();
                self.play_entry(id);
                self.say_queue_replaced(before);
            }
            Message::OpenAlbum(id) => {
                let name = self.library.as_ref().and_then(|l| l.album(&id)).map(|a| a.name.clone()).unwrap_or_default();
                self.next_source = Some(PlaySource { kind: sm::PinKind::Album, id: id.clone(), name });
                // The local copy first (instant, and works without a network); the server otherwise.
                let local = self.library.as_ref().and_then(|l| l.album_detail(&id)).filter(|d| !d.songs.is_empty());
                // An album made of this device's files is only here.
                match (local, self.server.clone().filter(|_| !vizamba_storage::is_local(&id))) {
                    (Some(detail), _) => self.update_inner(Message::AlbumLoaded(self.play_request, Ok(detail))),
                    (None, Some(client)) => {
                        let request = self.play_request;
                        self.spawn(async move { Message::AlbumLoaded(request, client.album(&id).await.map_err(|e| e.to_string())) })
                    }
                    (None, None) => self.tell(album_gone(&id)),
                }
            }
            Message::OpenAlbumPage(id) => {
                if self.nav != Nav::Settings && self.album_page.as_ref().is_some_and(|d| d.album.id == id) && self.playlist_page.is_none() && self.all_page.is_none() {
                    return self.already_here();
                }
                self.remember_page();
                let local = self.library.as_ref().and_then(|l| l.album_detail(&id)).filter(|d| !d.songs.is_empty());
                // An album made of this device's files is only here.
                match (local, self.server.clone().filter(|_| !vizamba_storage::is_local(&id))) {
                    (Some(detail), _) => self.update_inner(Message::AlbumPageLoaded(self.page_request, Ok(detail))),
                    (None, Some(client)) => {
                        let request = self.page_request;
                        self.spawn(async move { Message::AlbumPageLoaded(request, client.album(&id).await.map_err(|e| e.to_string())) })
                    }
                    (None, None) => self.tell(album_gone(&id)),
                }
            }
            Message::AlbumPageLoaded(request, _) if request != self.page_request => {}
            Message::AlbumPageLoaded(_, result) => match result {
                Ok(detail) => {
                    self.fetch_first(detail.songs.first().map(|s| (s.id.clone(), s.suffix.clone())));
                    if self.nav == Nav::Settings {
                        self.nav = Nav::Home; // an album page is not part of Settings
                    }
                    self.playlist_page = None;
                    self.all_page = None;
                    self.album_filter.clear();
                    self.search_open[SearchBox::AlbumPage.index()] = false;
                    self.album_artist = self.artist_of_album(&detail.album);
                    self.album_page = Some(detail);
                    self.request_covers();
                }
                Err(e) => { let words = i18n::trf("Could not open the album: {}", &[(e).to_string()]); self.tell(words.clone()); self.notice_log = Some(error_log(&words, &e.to_string())); },
            },
            Message::OpenFavouritesPage => {
                let showing = self.playlist_page.as_ref().is_some_and(|p| p.playlist.id == FAVOURITES_ID);
                if !showing || self.nav == Nav::Settings || self.album_page.is_some() || self.all_page.is_some() {
                    self.remember_page();
                }
                self.playlist_filter.clear();
                self.search_open[SearchBox::Playlist.index()] = false;
                let fav = |n: usize| Playlist { id: FAVOURITES_ID.to_string(), name: i18n::tr("Favourites").to_string(), song_count: Some(n as u32), duration: None, owner: None, cover_art: None, comment: None };
                let here = self.favourite_list();
                match self.favourites_server(&here) {
                    Some(client) => {
                        let request = self.page_request;
                        self.spawn(async move {
                            Message::PlaylistPageLoaded(request, with_server_favourites(client.starred().await.map_err(|e| e.to_string()), here).map(|s| (fav(s.len()), s)))
                        })
                    }
                    None => self.update_inner(Message::PlaylistPageLoaded(self.page_request, Ok((fav(here.len()), here)))),
                }
            }
            Message::OpenPlaylistPage(id) if id == FAVOURITES_ID => self.update_inner(Message::OpenFavouritesPage),
            Message::OpenPlaylistPage(id) => {
                if self.nav != Nav::Settings && self.playlist_page.as_ref().is_some_and(|p| p.playlist.id == id) && self.album_page.is_none() && self.all_page.is_none() {
                    return self.already_here();
                }
                self.remember_page();
                self.playlist_filter.clear();
                self.search_open[SearchBox::Playlist.index()] = false;
                // A playlist of this device is only here, also when it is empty; a server's is asked for as well.
                let own = vizamba_storage::is_local(&id);
                let local = if own {
                    self.local_page_of(&id)
                } else {
                    self.library.as_ref().and_then(|l| l.playlists.iter().find(|p| p.playlist.id == id).map(|p| (p.playlist.clone(), playlist::songs_of(p, l)))).filter(|(_, songs)| !songs.is_empty())
                };
                match (local, self.server.clone().filter(|_| !own)) {
                    (Some(found), Some(client)) => {
                        // The local copy at once; the server's current contents a moment later.
                        self.update_inner(Message::PlaylistPageLoaded(self.page_request, Ok(found)));
                        let tx = self.jobs.clone();
                        runtime().spawn(async move {
                            if let Ok((pl, songs)) = client.playlist(&id).await {
                                let _ = tx.send(Message::PlaylistRefreshed(pl, songs));
                            }
                        });
                    }
                    (Some(found), None) => self.update_inner(Message::PlaylistPageLoaded(self.page_request, Ok(found))),
                    (None, Some(client)) => {
                        let request = self.page_request;
                        self.spawn(async move { Message::PlaylistPageLoaded(request, client.playlist(&id).await.map_err(|e| e.to_string())) })
                    }
                    (None, None) => self.tell(i18n::tr("That playlist is not in the local library and there is no server.")),
                }
            }
            Message::PlaylistPageLoaded(request, _) if request != self.page_request => {}
            Message::PlaylistPageLoaded(_, result) => match result {
                Ok((playlist, songs)) => {
                    self.fetch_first(songs.first().map(|s| (s.id.clone(), s.suffix.clone())));
                    if self.nav == Nav::Settings {
                        self.nav = Nav::Home;
                    }
                    let covers = mosaic::distinct_covers(songs.iter().map(|s| s.cover_art.as_deref()));
                    self.playlist_mosaics.insert(playlist.id.clone(), covers);
                    self.playlist_songs.insert(playlist.id.clone(), songs.iter().map(|s| s.id.clone()).collect());
                    self.album_page = None;
                    self.all_page = None;
                    self.playlist_page = Some(PlaylistPage { playlist, songs });
                    self.request_covers();
                }
                Err(e) => { let words = i18n::trf("Could not open the playlist: {}", &[(e).to_string()]); self.tell(words.clone()); self.notice_log = Some(error_log(&words, &e.to_string())); },
            },
            Message::PlaylistFilter(q) => self.playlist_filter = q,
            Message::PlaylistRefreshed(pl, songs) => {
                let covers = mosaic::distinct_covers(songs.iter().map(|s| s.cover_art.as_deref()));
                self.playlist_mosaics.insert(pl.id.clone(), covers);
                self.playlist_songs.insert(pl.id.clone(), songs.iter().map(|s| s.id.clone()).collect());
                if self.playlist_page.as_ref().is_some_and(|p| p.playlist.id == pl.id) {
                    self.playlist_page = Some(PlaylistPage { playlist: pl, songs });
                }
                self.request_covers();
            }
            Message::SearchToggle(b) => {
                let i = b.index();
                self.search_open[i] = !self.search_open[i];
                if self.search_open[i] {
                    self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new(b.id())));
                } else {
                    match b {
                        SearchBox::Library => self.update_inner(Message::SearchInput(String::new())),
                        SearchBox::Playlist => self.playlist_filter.clear(),
                        SearchBox::Albums => self.albums_filter.clear(),
                        SearchBox::AlbumPage => self.album_filter.clear(),
                        SearchBox::Avoided => self.avoided_filter.clear(),
                    }
                }
            }
            Message::SearchClear(b) => {
                let empty = match b {
                    SearchBox::Library => self.search.is_empty(),
                    SearchBox::Playlist => self.playlist_filter.is_empty(),
                    SearchBox::Albums => self.albums_filter.is_empty(),
                    SearchBox::AlbumPage => self.album_filter.is_empty(),
                    SearchBox::Avoided => self.avoided_filter.is_empty(),
                };
                if empty {
                    if !self.search_always_open(b) {
                        self.update_inner(Message::SearchToggle(b)); // nothing to clear: close it
                    }
                } else {
                    match b {
                        SearchBox::Library => self.update_inner(Message::SearchInput(String::new())),
                        SearchBox::Playlist => self.playlist_filter.clear(),
                        SearchBox::Albums => self.albums_filter.clear(),
                        SearchBox::AlbumPage => self.album_filter.clear(),
                        SearchBox::Avoided => self.avoided_filter.clear(),
                    }
                    self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new(b.id())));
                }
            }
            Message::OpenSongInfo => {
                let Some(id) = self.queue.current() else { return };
                let Some(meta) = self.queue.meta(id).cloned() else { return };
                let path = self.queue.entries().iter().find(|t| t.id == id).map(|t| t.path.clone());
                self.show_song_info(meta.title, meta.artist, meta.album, meta.id, meta.suffix, path);
            }
            Message::OpenQueueSongInfo(i) => {
                self.song_menu = None;
                let Some(id) = self.queue.id_at(i) else { return };
                let Some(meta) = self.queue.meta(id).cloned() else { return };
                let path = self.queue.entries().iter().find(|t| t.id == id).map(|t| t.path.clone());
                self.show_song_info(meta.title, meta.artist, meta.album, meta.id, meta.suffix, path);
            }
            Message::OpenSongInfoFor(song) => {
                self.song_menu = None;
                let path = Some(song_path(self.library.as_deref(), &song, &self.cache_dir));
                let song = *song;
                self.show_song_info(song.title, song.artist, song.album, Some(song.id), song.suffix, path);
            }
            Message::SongInfoLoaded(gen, more) => {
                if let (true, Some(Dialog::SongInfo(_, rows))) = (gen == self.song_info_gen, &mut self.dialog) {
                    rows.extend(more);
                }
            }
            Message::AlbumFilter(q) => self.album_filter = q,
            Message::AlbumsFilter(q) => {
                self.albums_filter = q;
                self.albums_shown = PAGE_ALBUMS;
                self.request_covers();
            }
            Message::PageScrolled(y) => self.page_scroll = y,
            Message::PageWheel(y) => self.tasks.push(iced::widget::operation::scroll_by(page_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y })),
            Message::GoBack => self.navigate_back(),
            Message::GoForward => self.navigate_forward(),
            Message::StopAutoscroll => self.autoscroll = None,
            Message::MiddlePress => {
                self.autoscroll = match self.autoscroll {
                    Some(_) => None,
                    None => self.middle_rect().filter(|r| r.contains(self.cursor)).map(|_| self.cursor),
                };
            }
            Message::PlayAlbumFrom(i) => {
                if let Some(d) = &self.album_page {
                    let songs = d.songs.clone();
                    self.next_source = Some(PlaySource { kind: sm::PinKind::Album, id: d.album.id.clone(), name: d.album.name.clone() });
                    self.play_songs_at(songs, i);
                }
            }
            Message::Navigate(n) => {
                self.page_request += 1;
                self.clear_settings_search();
                self.gap_text = gap_words(self.gap_ms);
                let target = PageState {
                    person: None,
                    people: None,
                    nav: n,
                    artist: if n == Nav::Albums { self.artist_filter.clone() } else { None },
                    genre: if n == Nav::Genres { self.genre_filter.clone() } else { None },
                    overlay: None,
                    search: String::new(),
                    scroll: 0.0,
                    albums_shown: 0,
                    artists_shown: 0,
                    settings: (n == Nav::Settings).then(|| self.settings_place()),
                };
                if self.page_state() != target {
                    self.remember_page();
                }
                self.search.clear();
                self.search_results = None;
                self.search_open[SearchBox::Library.index()] = false;
                self.autoscroll = None;
                self.album_page = None;
                self.playlist_page = None;
                self.all_page = None;
                self.artist_page = None;
                self.home_focus = false;
                self.home_menu = None;
                self.viewed_user = None;
                self.people_page = None;
                if n != Nav::Albums {
                    self.artist_filter = None;
                }
                self.albums_shown = PAGE_ALBUMS;
                self.artists_shown = PAGE_ARTISTS;
                if n != Nav::Genres {
                    self.genre_filter = None;
                }
                // A page this kind of server has none of (Radio, remembered from another server) opens Home.
                let n = if n == Nav::Radio && !self.can(Feature::InternetRadio) { Nav::Home } else { n };
                self.nav = n;
                self.request_covers();
                if n == Nav::Radio {
                    self.radio_opened();
                }
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_home(&mut self, msg: Message) {
        match msg {
            Message::OpenPin(_) if now_ms().saturating_sub(self.pin_drag_end_ms) < 200 => {}
            Message::HomeLoaded(generation, data) => {
                // Refreshes can finish out of order; only the newest one is current.
                if generation == self.home_generation {
                    self.home_data = data;
                    self.deal_cards();
                    self.request_covers();
                }
            }
            Message::NewestLoaded(url, result) => {
                // An answer from a server that was left meanwhile is ignored.
                if let (Ok(list), true) = (result, self.server.is_some() && url == self.server_url) {
                    self.albums = list.albums;
                    self.newest_added.extend(list.created);
                    self.request_covers();
                }
            }
            Message::RecentAllLoaded(url, result) => {
                if let (Ok(list), true) = (result, self.server.is_some() && url == self.server_url) {
                    self.recent_all = list.albums;
                    self.newest_added.extend(list.created);
                    self.request_covers();
                }
            }
            Message::FrequentLoaded(url, result) => {
                // (An answer of a server that was left is not this one's.)
                if let (Ok(list), true) = (result, self.server.is_some() && url == self.server_url) {
                    self.frequent = list;
                    self.request_covers();
                }
            }
            Message::PlayCounted => self.refresh_home(),
            Message::HomeView(msg) => self.home_view_update(msg),
            Message::CarouselStep(c, by) => {
                let max = self.carousel_max_sel(c);
                let at = self.carousel_sel[c.index()].min(max);
                self.set_carousel_sel(c, (at as i64 + by as i64).clamp(0, max as i64) as usize);
            }
            Message::CarouselPress(c, open) => {
                // Pressing a tile scrolls the row or opens the tile: it never drags a song.
                self.song_press = None;
                self.hover_song = None;
                self.carousel_press = Some(CarouselPress { which: c, start_x: self.cursor.x, start_pos: self.carousel_pos[c.index()], moved: false, open: *open });
            }
            Message::HomeMenu(s) => {
                // Edit Mode is about positions: there, the page's own menu opens, not a section's.
                if self.edit && !self.home_focus {
                    return self.update_inner(Message::PanelMenu(Item::Middle));
                }
                self.home_menu = Some(s);
                self.home_menu_at = self.cursor;
            }
            Message::CloseHomeMenu => self.home_menu = None,
            Message::HomeFocus => {
                self.home_menu = None;
                self.home_focus = true;
            }
            Message::HomeFocusDone => {
                self.home_focus = false;
                self.home_drag = None;
            }
            Message::HomeReset => {
                self.home_menu = None;
                let before = std::mem::take(&mut self.home_layout);
                if before != self.home_layout {
                    self.notify_undo(i18n::tr("The layout is back to its default."), UndoAction::Home(Box::new(before)));
                }
            }
            Message::HomeDelete(s) => {
                self.home_menu = None;
                let before = self.home_layout.clone();
                self.home_layout.delete(s);
                if before != self.home_layout {
                    self.notify_undo(i18n::trf("Deleted “{}”.", &[s.name().to_string()]), UndoAction::Home(Box::new(before)));
                }
            }
            Message::HomeRestore(s) => self.home_layout.restore(s),
            Message::HomePin(s) => {
                self.home_menu = None;
                self.home_layout.toggle_pin(s);
            }
            Message::HomeGrab(s) => {
                self.home_drag = Some(s);
                self.home_over = self.home_layout.order.iter().position(|x| *x == s);
            }
            Message::HomeOver(i) => self.home_over = Some(i),
            Message::TogglePin(kind, id, name) => {
                let Some(s) = self.storage.clone() else { return };
                let said = name.clone();
                let undo = UndoAction::Pin(kind, id.clone(), name.clone());
                match s.state().toggle_pin(&sm::Pin { kind, id, name }).and_then(|now| s.state().pins().map(|pins| (now, pins))) {
                    Ok((pinned, pins)) => {
                        self.pinned = pins;
                        self.request_covers();
                        self.notify_undo(if pinned { i18n::trf("“{}” is pinned to the sidebar.", &[(said).to_string()]) } else { i18n::trf("“{}” is no longer pinned.", &[(said).to_string()]) }, undo);
                    }
                    Err(e) => { let words = i18n::trf("Could not save the pin: {}", &[(e).to_string()]); self.tell(words.clone()); self.notice_log = Some(error_log(&words, &e.to_string())); },
                }
            }
            Message::OpenPin(pin) => match pin.kind {
                sm::PinKind::Artist => self.update_inner(Message::ShowArtist(pin.id, pin.name)),
                sm::PinKind::Album => self.update_inner(Message::OpenAlbumPage(pin.id)),
                sm::PinKind::Playlist => self.update_inner(Message::OpenPlaylistPage(pin.id)),
            },
            Message::ToggleOffline(id, name) => {
                if let Some(k) = self.offline.iter().position(|a| a.id == id) {
                    // Let it go: the files stay until the cache needs the room.
                    self.offline.remove(k);
                    self.drop_unwanted_downloads();
                    let gone = id.clone();
                    self.write_later("forget a kept album", move |s| s.cache().remove_offline_album(&gone));
                    self.tell(i18n::trf("“{}” is no longer kept offline.", &[(name).to_string()]));
                    if !self.undoing {
                        self.notice_undo = Some(UndoAction::Offline(id.clone(), name.clone()));
                    }
                } else if let Some(client) = self.server.clone() {
                    self.tell(i18n::trf("Keeping “{}” offline…", &[(name).to_string()]));
                    self.spawn(async move { Message::OfflineAlbumLoaded(client.album(&id).await.map_err(|e| e.to_string())) });
                }
            }
            Message::ToggleOfflineSong(song) => {
                self.song_menu = None;
                if vizamba_storage::is_local(&song.id) {
                    return; // it is already on this computer
                }
                let own = format!("song:{}", song.id);
                if self.server.is_none() {
                    self.notify(i18n::tr("Keeping a song offline needs a server."));
                } else if let Some(k) = self.offline.iter().position(|o| o.id == own) {
                    self.offline.remove(k);
                    self.drop_unwanted_downloads();
                    self.write_later("forget a kept song", move |s| s.cache().remove_offline_album(&own));
                    self.notify_undo(i18n::trf("“{}” is no longer kept offline.", &[(song.title).to_string()]), UndoAction::OfflineSong(song.clone()));
                } else if self.offline.iter().any(|o| !o.id.starts_with("song:") && o.songs.iter().any(|(s, _)| *s == song.id)) {
                    self.notify(i18n::tr("It is kept offline with its album: let the album go to change that."));
                } else {
                    self.keep_song(&song);
                    self.notify(i18n::trf("Keeping “{}” offline…", &[(song.title).to_string()]));
                }
            }
            Message::OfflineAlbumLoaded(result) => match result {
                Ok(detail) => {
                    let record = sm::OfflineAlbum {
                        id: detail.album.id.clone(),
                        name: detail.album.name.clone(),
                        songs: detail.songs.iter().map(|s| (s.id.clone(), s.suffix.clone())).collect(),
                    };
                    for (song, suffix) in &record.songs {
                        self.cache_song(song, suffix.as_deref());
                    }
                    let kept = record.clone();
                    self.write_later("save the kept album", move |s| s.cache().put_offline_album(&kept));
                    // (Pressing the button twice before the server answered must not keep it twice.)
                    if !self.offline.iter().any(|o| o.id == record.id) {
                        self.offline.push(record);
                    }
                }
                Err(e) => { let words = i18n::trf("Could not keep the album offline: {}", &[(e).to_string()]); self.tell(words.clone()); self.notice_log = Some(error_log(&words, &e.to_string())); },
            },
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}
