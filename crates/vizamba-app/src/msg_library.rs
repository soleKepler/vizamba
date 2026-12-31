//! Messages about the library: sync, covers, local music, search and signing in.

use super::*;
use vizamba_core::reach::Finding;

impl App {
    /// Look for the typed words: the first of each kind for the search page, every match for a SHOW ALL page.
    pub(super) fn search_now(&mut self) {
        let Some(lib) = self.library.clone().filter(|_| !self.search.trim().is_empty()) else { return };
        let text = self.search.clone();
        let every = self.all_page.is_some_and(AllKind::is_found);
        let most = if every { usize::MAX } else { SEARCH_FIRST };
        self.spawn(async move {
            let q = text.clone();
            let found = tokio::task::spawn_blocking(move || lib.search(&q, most)).await.map_err(|e| e.to_string());
            Message::SearchResults(text, every, found)
        });
    }

    pub(super) fn on_library(&mut self, msg: Message) {
        match msg {
            Message::ServerReady(result) => match result {
                Ok((status, albums)) => {
                    self.welcomed = true;
                    self.server_status = i18n::trf("Connected: {}", &[status.to_string()]);
                    self.albums = albums.albums;
                    self.newest_added.extend(albums.created);
                    self.request_covers();
                    if let Some(client) = self.server.clone() {
                        let url = self.server_url.clone();
                        self.spawn(async move {
                            Message::FrequentLoaded(url, client.album_list(AlbumListKind::Frequent, home::CAROUSEL_ITEMS as u32, 0).await.map_err(|e| e.to_string()))
                        });
                    }
                }
                Err(words) => self.server_status = words,
            },
            Message::LibraryLoadedFor(url, result) => {
                if url == self.server_url {
                    self.update_inner(Message::LibraryLoaded(result));
                }
            }
            Message::LibraryReread(url, result) => {
                if url == self.server_url {
                    match result {
                        // A reading from before the last sync that arrives late must not undo it.
                        Ok(l) if self.library.as_ref().is_none_or(|shown| l.last_sync >= shown.last_sync) => {
                            if self.library.is_none() {
                                self.favourites = l.favourites.clone();
                            }
                            self.show_library(l);
                        }
                        Ok(_) => {}
                        Err(e) => eprintln!("library: {e}"),
                    }
                }
            }
            Message::LibraryLoaded(result) => match result {
                Ok(l) => {
                    // What the mirror knows about favourites and playlists is the starting point
                    // (it works offline); the server's own answer replaces it when it arrives.
                    self.favourites = l.favourites.clone();
                    self.show_library(l);
                    if self.syncing {
                        self.sync_fail_told = false;
                    }
                    if self.syncing && self.sync_notify {
                        self.notify(i18n::trf("Library synced: {}.", &[(self.library_status.to_lowercase()).to_string()]));
                    }
                    self.syncing = false;
                }
                Err(e) => {
                    eprintln!("library: {e}");
                    let retries = matches!(autosync::CHOICES[autosync::valid(self.library_sync)].kind, autosync::Kind::Every(_));
                    self.library_status = if retries && !self.sync_notify { i18n::trf("Library error: {}. Will try again in a few minutes.", &[e.trim_end_matches(['.', '。', '।']).to_string()]) } else { i18n::trf("Library error: {}", &[(e).to_string()]) };
                    // The ones the user asked for always say so; a failing automatic one says so once.
                    if self.syncing && (self.sync_notify || !self.sync_fail_told) {
                        let detail = self.sync_detail.take().unwrap_or_else(|| e.clone());
                        self.notify_error(i18n::trf("The library could not be synced, so your saved library is shown: {}", &[(e).to_string()]), detail);
                    }
                    if self.syncing {
                        self.sync_fail_told = true;
                    }
                    self.syncing = false;
                }
            },
            Message::SyncForSuggestion => {
                if let Some(ask) = &mut self.notice_sync {
                    ask.running = true;
                }
                if let Some((words, at)) = &mut self.notice {
                    *words = i18n::tr("Syncing your library…").to_string();
                    *at = now_ms();
                }
                self.start_sync(false);
                if !self.syncing {
                    // No server to sync with.
                    self.notice_sync = None;
                    self.notify(i18n::tr("The library can't be synced without a server."));
                }
            }
            Message::SuggestedSong(id, answer) => {
                match answer {
                    Ok(found) => {
                        let gone = found.is_none();
                        self.suggested_songs.insert(id.clone(), found.clone());
                        // The notice about it gets its play buttons now, or says that the server does not have it.
                        if self.notice_sync.as_ref().is_some_and(|s| s.song_id == id && !s.running) {
                            if gone {
                                let title = self.notice_sync.take().map(|s| s.title).unwrap_or_default();
                                if let Some((words, _)) = &mut self.notice {
                                    *words = i18n::trf("“{}” isn't on your server.", &[title]);
                                }
                            } else {
                                self.notice_song = found;
                            }
                        }
                    }
                    // The server could not be asked: SYNC LIBRARY stays, and says why if it fails too.
                    Err(e) => eprintln!("the suggested song could not be asked for: {e}"),
                }
            }
            Message::SyncProgress(p) => {
                if self.syncing {
                    let mut words = Self::sync_words(&p);
                    if p.resumed {
                        words = i18n::trf("{} (going on where it stopped)", &[words]);
                    }
                    if let (Some(ask), Some((notice, _))) = (&self.notice_sync, &mut self.notice) {
                        if ask.running {
                            *notice = i18n::trf("Syncing your library… {}", &[words.clone()]);
                        }
                    }
                    self.library_status = words;
                    self.sync_progress = Some(p);
                }
            }
            Message::SyncDetail(generation, detail) => {
                if generation == self.sync_gen {
                    self.sync_detail = Some(detail);
                }
            }
            Message::SyncFinished(generation, result) => {
                if generation == self.sync_gen {
                    let fetched = result.is_ok();
                    let failed = result.as_ref().err().cloned();
                    self.update_inner(Message::LibraryLoaded(result));
                    self.sync_for_suggestion_ended(failed);
                    if fetched {
                        self.fill_synced();
                    }
                }
                // What the rules keep is read from the library, so from the new one.
                self.apply_rules();
            }
            Message::CoverLoaded(id, bytes) => {
                if let Some(bytes) = bytes {
                    // Only a picture of a sane size is kept and shown (the cache file of a refused one is removed).
                    match accent::decode_limited(&bytes) {
                        Some(img) => {
                            if let Some(c) = accent::from_image(&img) {
                                self.cover_accents.insert(id.clone(), c);
                            }
                            self.covers.insert(id, iced::widget::image::Handle::from_bytes(bytes));
                        }
                        None => {
                            let _ = std::fs::remove_file(self.cover_file(&id));
                            self.cover_failed.insert(id);
                        }
                    }
                } else {
                    self.cover_failed.insert(id);
                }
            }
            Message::NoArtistPicture(id) => {
                self.cover_failed.insert(id.clone());
                self.artist_no_picture.insert(id);
            }
            Message::BackdropLoaded(artist, found) => {
                if self.artist_page.as_ref().is_some_and(|p| p.id == artist) {
                    if found.is_some() {
                        self.backdrop_none.remove(&artist);
                    } else {
                        self.backdrop_none.insert(artist.clone());
                    }
                    self.backdrop = found.map(|(bytes, width, height, sides)| {
                        let colour = |c: [u8; 3]| Color::from_rgb8(c[0], c[1], c[2]);
                        let sides = sides.map_or((pal().bg_base, pal().bg_base), |(l, r)| (colour(l), colour(r)));
                        Backdrop { artist, handle: iced::widget::image::Handle::from_bytes(bytes), width, height, sides }
                    });
                }
            }
            Message::FullCover(id, picture) => {
                if let Some((_, slot)) = self.full_cover.as_mut().filter(|(asked, _)| *asked == id) {
                    *slot = Some(picture);
                }
            }
            Message::SyncLibrary => self.start_sync(true),
            Message::SyncLibraryAuto => self.start_sync(false),
            Message::SetLanguage(language) => {
                self.language = language;
                i18n::set(language);
            }
            Message::SetLibrarySync(choice) => {
                self.library_sync = autosync::valid(choice);
                self.sync_tried_s = 0; // a shorter time may be due at once
            }
            Message::MoreArtists => {
                self.artists_shown += PAGE_ARTISTS;
                self.request_covers();
            }
            Message::MoreAlbums => {
                self.albums_shown += PAGE_ALBUMS;
                self.request_covers();
            }
            Message::MoreFound => {
                self.found_shown += self.all_page.map_or(0, AllKind::found_page);
                self.request_covers();
            }
            Message::MoreSongs => {
                self.songs_shown += PAGE_SONGS;
                self.request_covers();
            }
            Message::Collections(result) => match result {
                Ok((starred, playlists)) => {
                    self.favourites = merged_favourites(starred.into_iter().map(|s| s.id).collect(), &self.favourites);
                    self.playlists = playlist::merged_playlists(playlists, &self.local_lists(), &self.server_user);
                    self.deal_cards();
                    self.request_covers();
                }
                Err(words) => self.server_status = words,
            },
            Message::Downloaded(song_id, result) => {
                let path = self.downloading.remove(&song_id);
                self.pump_downloads();
                match result {
                    Ok(()) => {
                        if let Some(path) = path {
                            self.index_cache_file(vizamba_storage::song_key(&song_id), path, sm::CacheKind::Song);
                        }
                        self.offline_ready.insert(song_id);
                    }
                    Err(e) => {
                        if let Some(kept) = self.offline.iter().flat_map(|o| o.songs.iter()).find(|(s, _)| *s == song_id).cloned() {
                            self.failed_downloads.retain(|(s, _)| *s != kept.0);
                            self.failed_downloads.push(kept);
                        }
                        let words = i18n::trf("Download failed: {}", &[(e).to_string()]);
                        self.tell(words.clone());
                        self.notice_log = Some(error_log(&words, &e.to_string()));
                    }
                }
                self.prune_caches();
            }
            // An answer of a login that was left: its plays are nobody else's business.
            Message::ScrobbleFailed(from, ..) | Message::ScrobbleSent(from, ..) if !self.server.as_ref().is_some_and(|s| s.same_login(&from)) => {}
            Message::ScrobbleFailed(_, id, at, why) => {
                if !self.scrobble_retry.contains(&(id.clone(), at)) {
                    let play = sm::PendingScrobble { song_id: id.clone(), started_ms: at.max(0) as u64 };
                    self.write_later("save an unsent play", move |s| s.state().add_scrobble(&play));
                    self.scrobble_retry.push((id, at));
                }
                self.scrobble_note = i18n::trf("Scrobble failed, will retry: {}", &[(why).to_string()]);
            }
            Message::ScrobbleSent(_, id, at) => {
                if self.scrobble_retry.contains(&(id.clone(), at)) {
                    self.scrobble_retry.retain(|p| *p != (id.clone(), at));
                    // On the same thread as its adding, so it can never be taken off before it is put there.
                    let play = sm::PendingScrobble { song_id: id.clone(), started_ms: at.max(0) as u64 };
                    self.write_later("drop a sent play", move |s| s.state().remove_scrobble(&play));
                }
                // Settings > Server says only what went wrong, until every waiting play has been taken.
                if self.scrobble_retry.is_empty() {
                    self.scrobble_note.clear();
                }
            }
            // A play that waits to be sent again is the more important thing to say.
            Message::ScrobbleInfo(failed) if self.scrobble_retry.is_empty() => {
                self.scrobble_note = failed.map_or_else(String::new, |why| i18n::trf("Now playing failed: {}", &[why]));
            }
            Message::ScrobbleInfo(_) => {}
            Message::ToggleLyricsIndex => self.lyrics_index_on = !self.lyrics_index_on,
            Message::FocusSearch => {
                if self.nav == Nav::Settings {
                    self.update_inner(Message::SettingsSearchOpen);
                } else if self.search_available() {
                    self.search_open[SearchBox::Library.index()] = true;
                    self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new(SearchBox::Library.id())));
                }
            }
            Message::OpenAll(kind) => {
                self.remember_page();
                self.all_page = Some(kind);
                if kind.is_found() {
                    self.found_shown = kind.found_page();
                    self.search_now();
                }
                if kind == AllKind::RecentAlbums {
                    if let Some(client) = self.server.clone() {
                        let url = self.server_url.clone();
                        self.spawn(async move { Message::RecentAllLoaded(url, client.album_page(AlbumListKind::Newest, RECENT_ALL_MAX, 0).await.map_err(|e| e.to_string())) });
                    }
                }
                self.tasks.push(iced::widget::operation::scroll_to(page_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y: 0.0 }));
                self.request_covers();
            }
            Message::ToggleChangelog => {
                self.changelog_open = !self.changelog_open;
                self.changelog_shut = (!self.changelog_open && self.animations).then(|| (None, Instant::now()));
            }
            Message::LyricsIndexLoaded(index, known) => {
                self.lyrics_index = index;
                self.lyrics_known = known.into_iter().map(|(id, ms, has)| (id, (ms, has))).collect();
                self.lyrics_loaded = true;
                self.update_lyric_cards();
            }
            Message::LyricsFetched(id, found) => {
                self.lyrics_fetching = false;
                if found.is_none() {
                    // The server did not answer: ask for this song again later, after a pause.
                    let fails = self.lyrics_fails.entry(id.clone()).or_insert(0);
                    *fails += 1;
                    if *fails < LYRICS_FAILS_MAX {
                        self.lyrics_asked.remove(&id);
                        self.lyrics_cursor = 0;
                    }
                    self.lyrics_last_ms = now_ms() + LYRICS_BACKOFF_MS;
                }
                if let Some(row) = found {
                    self.lyrics_known.insert(id.clone(), (row.fetched_ms, !row.lines.is_empty()));
                    if !row.lines.is_empty() {
                        self.lyrics_index.add(&id, row.lines.iter().map(|(_, t)| t.as_str()));
                        if !self.search.trim().is_empty() {
                            self.update_lyric_cards();
                        }
                    }
                }
            }
            Message::PlayLyricHit(song, start_ms) => {
                // The same as clicking the song in a list; the jump to the matching line waits until the
                // song really plays (a streamed song may still be arriving).
                self.update_inner(Message::PlaySong(song));
                if let (Some(ms), Some(id)) = (start_ms, self.queue.current()) {
                    self.pending_seek = Some((id, (ms - ui::theme::lyrics::LEAD_MS).max(0), now_ms()));
                }
            }
            Message::ChooseLocalFolder => {
                self.tasks.push(Task::perform(
                    async { rfd::AsyncFileDialog::new().set_title(i18n::tr("Choose the folder with your music")).pick_folder().await.map(|f| f.path().to_path_buf()) },
                    Message::LocalFolderPicked,
                ));
            }
            Message::LocalFolderPicked(path) => {
                if let Some(path) = path {
                    // On the connect screen, choosing a folder is the way in without a server.
                    let from_connect = self.needs_setup();
                    if from_connect {
                        self.update_inner(Message::SetupLater);
                    }
                    self.home_after_scan = !self.has_server() && (from_connect || self.local_folder.is_none());
                    // The old list stays until the new folder has been read.
                    self.local_folder = Some(path);
                    self.local_unreadable = false;
                    self.local_shown = PAGE_SONGS;
                    self.start_local_scan(true);
                }
            }
            Message::RescanLocal => self.start_local_scan(true),
            Message::LocalScanned(root, asked, found) => {
                if self.local_folder.as_ref() == Some(&root) {
                    self.local_scanning = false;
                    self.local_unreadable = found.is_err();
                    match found {
                        Err(ScanError::Unreadable) => self.notify(i18n::tr("This folder cannot be read.")),
                        Ok(mut files) => {
                            leave_out_cache(&mut files, &self.cache_dir);
                            let refused = LOCAL_REFUSED.load(std::sync::atomic::Ordering::Relaxed);
                            if scan_says(asked, self.local_songs.len(), files.len()) || (asked && refused > 0) {
                                let found = if files.is_empty() { i18n::trf("No music files were found in {}.", &[root.display().to_string()]) } else { i18n::trf("Found {} in this folder.", &[count(files.len(), "song")]) };
                                // Files that are called music but are something else inside are never read or played.
                                let said = if refused > 0 { format!("{found} {}", i18n::trf("{} files named like music were skipped: they are not music inside.", &[refused.to_string()])) } else { found };
                                self.notify(said);
                            }
                            if let Some(Err(e)) = self.storage.as_ref().map(|s| s.library().set_local_files(&files)) {
                                eprintln!("vizamba: the list of local music could not be saved: {e}");
                            }
                            self.local_songs = files;
                            self.give_local_ids();
                            self.load_library();
                            self.request_covers();
                            if std::mem::take(&mut self.home_after_scan) && !self.local_songs.is_empty() && self.nav == Nav::Local {
                                self.update_inner(Message::Navigate(Nav::Home));
                            }
                            self.settle_local(false);
                        }
                    }
                }
            }
            Message::MoreLocal => {
                self.local_shown += PAGE_SONGS;
                self.request_covers();
            }
            Message::MoreDownloaded => {
                self.downloaded_shown += PAGE_SONGS;
                self.request_covers();
            }
            Message::PlayLocal(start) => self.play_local(start, false),
            Message::ShuffleLocal => self.play_local(0, true),
            Message::SetupLater => {
                self.setup_later = true;
                self.welcomed = true;
                self.nav = Nav::Local;
            }
            Message::ToggleChangelogVersion(i) => {
                if !self.changelog_versions.remove(&i) {
                    self.changelog_versions.insert(i);
                    self.changelog_shut = None;
                } else if self.animations {
                    self.changelog_shut = Some((Some(i), Instant::now()));
                }
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_connect(&mut self, msg: Message) {
        match msg {
            Message::SearchInput(text) => {
                // Typing again: a scroll position kept for the old results no longer applies.
                self.pending_scroll = None;
                if !text.trim().is_empty() {
                    self.page_request += 1;
                    // Searching leaves an album, playlist or artist page: the results are shown.
                    self.album_page = None;
                    self.playlist_page = None;
                    self.all_page = None;
                    self.artist_page = None;
                }
                self.search = text.clone();
                self.update_lyric_cards();
                if text.trim().is_empty() {
                    self.search_results = None;
                } else {
                    self.search_now();
                }
            }
            Message::SearchResults(text, every, result) => {
                // An answer with only the first of each, coming late, must not take the place of the whole list.
                if text == self.search && (every || !self.all_page.is_some_and(AllKind::is_found)) {
                    self.search_results = result.ok();
                    self.request_covers();
                    if let Some(y) = self.pending_scroll.take() {
                        self.tasks.push(iced::widget::operation::scroll_to(page_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y }));
                    }
                }
            }
            Message::FormUrl(s) => {
                // A kind found or chosen for another address must not stick to a new one.
                if !self.server_url.is_empty() && s.trim() != self.server_url.trim() { self.form.kind = KindChoice::Auto; }
                self.form.url = s;
            }
            Message::FormKind(k) => self.form.kind = k,
            Message::FormUser(s) => self.form.user = s,
            Message::FormPass(s) => self.form.pass = s,
            // Enter in a field while the first try still runs.
            Message::Connect if self.connecting => {}
            Message::Connect => {
                self.reach_forget();
                let mut f = self.form.clone();
                // A space that came along with a pasted name is not part of it (the password is left as typed).
                f.user = f.user.trim().to_string();
                // RECONNECT: the field is emptied after a login, and the saved password stands for it.
                f.pass = password_for(f.pass, (&f.url, &f.user), (&self.server_url, &self.server_user), credentials::load);
                if let Some(empty) = settings_pages::first_empty(&f.url, &f.user, &f.pass) {
                    self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new(empty.id())));
                } else {
                    if vizamba_core::net::is_exposed_plain_http(&f.url) {
                        self.notify(i18n::tr("This address is not encrypted (http): use https if the server is not on your own network."));
                    }
                    // The kind is chosen, or found out first (a Jellyfin server says so at /System/Info/Public).
                    match Client::new(&f.url, &f.user, &f.pass) {
                        Err(e) => self.reach_failed(f.url.trim(), Finding::BadAddress(e.to_string())),
                        Ok(_) => {
                            self.server_status = i18n::tr("Connecting…").into();
                            self.connecting = true;
                            self.spawn(async move {
                                let address = f.url.trim().to_string();
                                let kind = match f.kind.chosen() {
                                    Some(k) => k,
                                    None => Client::detect_kind(&f.url).await,
                                };
                                let client = match Client::with_kind(kind, &f.url, &f.user, &f.pass) {
                                    Ok(c) => Arc::new(c),
                                    Err(e) => return Message::Connected(Err((address, Finding::BadAddress(e.to_string())))),
                                };
                                let result = client
                                    .ping()
                                    .await
                                    .map(|i| format!("{} {}", i.server_type.as_deref().unwrap_or("server"), i.server_version.as_deref().unwrap_or("")))
                                    .map_err(|e| (address.clone(), vizamba_core::reach::find(&Err(e), 0)));
                                Message::Connected(result.map(|s| (s, client, address, f.user.trim().to_string(), credentials::Secret(f.pass))))
                            });
                        }
                    }
                }
            }
            Message::Connected(result) => {
                self.connecting = false;
                self.connect_failed = result.is_err();
                match result {
                    Ok((_info, client, url, user, pass)) => {
                        let (saved_url, saved_user, saved_pass) = (url.clone(), user.clone(), pass.0.clone());
                        self.spawn(async move {
                            let result = tokio::task::spawn_blocking(move || credentials::save(&saved_url, &saved_user, &saved_pass)).await.map_err(|e| e.to_string()).and_then(|r| r);
                            Message::KeyringSaved(result)
                        });
                        // Music used without a server stays in the library when the first one arrives.
                        let used_without_server = self.setup_later && !self.has_server();
                        // Another server or another user: nothing of the old login is shown or sent to the new one.
                        let other_login = (!self.server_url.is_empty() || !self.server_user.is_empty()) && (self.server_url != url || self.server_user != user);
                        if other_login {
                            self.forget_unsent_plays();
                            if let Some(storage) = self.storage.as_ref().filter(|_| self.server_url == url) {
                                // The same server under another name: the session below starts from an empty library, as for a new server.
                                storage.discard_sync_stage();
                                let _ = storage.library().set_library_url("");
                            }
                        }
                        self.server_kind = client.kind();
                        self.server = Some(client);
                        if self.nav == Nav::Radio && !self.can(Feature::InternetRadio) {
                            self.nav = Nav::Home;
                        }
                        self.env_login_active = false;
                        self.ignore_env_login = true;
                        if self.server_url.is_empty() {
                            (self.fill_later, self.fill_held) = (true, true);
                        }
                        self.server_url = url;
                        self.server_user = user;
                        self.form.pass.clear();
                        self.settle_local(used_without_server);
                        self.start_server_session();
                        // A login that came from the phone brings the Activity service's address too.
                        if let Some(address) = self.pending_activity.take() {
                            self.activity_input = address;
                            self.tasks.push(Task::done(Message::ApplyActivityService));
                        }
                    }
                    Err((address, found)) => {
                        // A failed login keeps nothing a phone brought: a later, other login must not take its Activity address.
                        self.pending_activity = None;
                        self.reach_failed(&address, found);
                    }
                }
            }
            Message::KeyringSaved(result) => {
                if let Err(e) = result {
                    self.notify_error(i18n::trf("The password could not be kept in the system keyring ({}). You will be asked for it again next time.", &[(e).to_string()]), &e);
                }
            }
            Message::AskDisconnect => {
                self.disconnect_keep = true;
                self.dialog = Some(Dialog::ConfirmDisconnect);
            }
            Message::ToggleDisconnectKeep => self.disconnect_keep = !self.disconnect_keep,
            Message::Disconnect => {
                if matches!(self.dialog, Some(Dialog::ConfirmDisconnect)) {
                    self.dialog = None;
                }
                // What the old server still owes is not wanted.
                self.play_request += 1;
                self.page_request += 1;
                // The party is left while the service still knows who this is.
                if self.party.is_some() {
                    self.update_inner(Message::PartyLeaveNow);
                }
                // Playback from that server stops: its songs leave the queue (music files on this computer stay).
                let from_server = self.queue.server_entries();
                if self.queue.current().is_some_and(|c| from_server.contains(&c)) {
                    self.player = None;
                    self.paused = true;
                    self.finished = true;
                    self.waiting = None;
                }
                for id in &from_server {
                    self.queue.remove(*id);
                    self.tracks.remove(id);
                    self.lyrics.remove(id);
                }
                self.forget_unsent_plays();
                // This computer's copy of the library goes; the songs kept offline only when asked.
                if let Some(storage) = &self.storage {
                    storage.discard_sync_stage();
                    let _ = storage.library().clear();
                }
                if !self.disconnect_keep {
                    self.remove_all_offline();
                }
                // This computer leaves the list of devices while it can still say so.
                self.leave_devices();
                let (url, user) = (self.server_url.clone(), self.server_user.clone());
                runtime().spawn_blocking(move || credentials::forget(&url, &user));
                if self.env_login_active {
                    // The environment variables keep the login alive otherwise: stop honouring them.
                    self.ignore_env_login = true;
                    self.env_login_active = false;
                }
                self.setup_later = false;
                self.server = None;
                self.smart_forget();
                self.server_url.clear();
                self.server_user.clear();
                self.server_kind = ServerKind::Subsonic;
                self.form = ServerForm::default();
                self.albums.clear();
                self.recent_all.clear();
                self.frequent.clear();
                self.newest_added.clear();
                self.library = None;
                // A sync still running was for the server left behind.
                self.sync_gen += 1;
                self.syncing = false;
                self.playlists.clear();
                self.favourites.clear();
                self.offline_wanted.clear();
                self.home_data = home::HomeData::default();
                self.album_page = None;
                self.playlist_page = None;
                self.all_page = None;
                self.artist_page = None;
                self.activity.clear();
                self.activity_heard = false;
                // Another server: a queue kept from before a party belonged to the old one.
                self.party_engine.saved_queue = None;
                self.rebuild_activity_client();
                self.seen_users.clear();
                self.fill_leave();
                self.avatar = None;
                self.avatar_asked = false;
                self.server_status = i18n::tr("Disconnected.").into();
                self.connect_failed = false;
                // The local music stays, and is the library again.
                self.load_library();
                // What was to follow may have been one of the server's songs.
                if self.player.is_some() && !self.finished {
                    self.preload_next();
                }
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}

impl App {
    /// Plays that wait to be sent belong to the login that is left.
    fn forget_unsent_plays(&mut self) {
        self.scrobble_retry.clear();
        self.scrobble_note.clear();
        self.write_later("forget the unsent plays", |s| s.state().clear_scrobbles());
    }
}

/// The password to sign in with: what was typed, else the one the keyring holds, but only for the very login already in
/// use (an address or user that was changed needs its password typed).
pub(super) fn password_for(typed: String, (url, user): (&str, &str), (saved_url, saved_user): (&str, &str), load: impl Fn(&str, &str) -> Option<String>) -> String {
    let plain = |u: &str| u.trim().trim_end_matches('/').to_string();
    if !typed.is_empty() || saved_url.is_empty() || user != saved_user || plain(url) != plain(saved_url) {
        return typed;
    }
    load(saved_url, saved_user).unwrap_or(typed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_password_reconnects_with_the_saved_one_only_for_the_login_in_use() {
        let load = |_: &str, _: &str| Some("kept".to_string());
        let saved = ("https://a.example", "ann");
        assert_eq!(password_for(String::new(), ("https://a.example/", "ann"), saved, load), "kept");
        assert_eq!(password_for("typed".into(), saved, saved, load), "typed");
        assert_eq!(password_for(String::new(), ("https://b.example", "ann"), saved, load), "");
        assert_eq!(password_for(String::new(), ("https://a.example", "bob"), saved, load), "");
        assert_eq!(password_for(String::new(), ("", ""), ("", ""), load), "");
    }
}
