//! Messages about playlists, song menus, sharing to a phone and favourites.

use super::*;

impl App {
    pub(super) fn on_playlists(&mut self, msg: Message) {
        match msg {
            Message::PlayPlaylistFrom(i) => {
                self.song_menu = None;
                if let Some(p) = &self.playlist_page {
                    let songs = p.songs.clone();
                    self.next_source = Some(PlaySource { kind: sm::PinKind::Playlist, id: p.playlist.id.clone(), name: p.playlist.name.clone() });
                    self.play_songs_at(songs, i);
                }
            }
            Message::OpenPlaylistImage(id, _) if self.is_mix(&id) => {}
            Message::OpenPlaylistImage(id, name) => {
                self.image_choice = None;
                self.image_to_server = self.server.is_some() && !vizamba_storage::is_local(&id);
                self.dialog = Some(Dialog::PlaylistImage(id, name));
            }
            Message::PickImage => {
                self.tasks.push(Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .set_title(i18n::tr("Choose a playlist picture"))
                            .add_filter(i18n::tr("Pictures"), &["png", "jpg", "jpeg", "gif", "webp"])
                            .pick_file()
                            .await
                            .map(|f| f.path().to_path_buf())
                    },
                    Message::ImagePicked,
                ));
            }
            Message::ImagePicked(path) => {
                if path.is_some() {
                    self.image_choice = path;
                }
            }
            Message::UploadToggle(on) => self.image_to_server = on,
            Message::ApplyImage => {
                let (Some(path), Some(Dialog::PlaylistImage(id, _))) = (self.image_choice.clone(), self.dialog.take()) else { return };
                let (upload, client, file) = (self.image_to_server, self.server.clone(), self.playlist_file(&id));
                self.spawn(async move {
                    // Only a real picture of a sane size is read (`safefile`): not a program with a picture's name, not a device.
                    let read = { let path = path.clone(); tokio::task::spawn_blocking(move || vizamba_core::safefile::read_image(&path)).await };
                    let bytes = match read {
                        Ok(Ok(b)) => match square_png(b).await {
                            Some(png) => png,
                            None => return Message::PlaylistImageApplied(id, Err(i18n::tr("that file is not a picture the program can read").into()), None),
                        },
                        Ok(Err(why)) => return Message::PlaylistImageApplied(id, Err(avatar_edit::refused_words(why)), None),
                        Err(e) => return Message::PlaylistImageApplied(id, Err(e.to_string()), None),
                    };
                    if let Some(dir) = file.parent() {
                        let _ = tokio::fs::create_dir_all(dir).await;
                    }
                    if let Err(e) = write_whole(&file, &bytes) {
                        return Message::PlaylistImageApplied(id, Err(i18n::trf("could not keep the picture: {}", &[(e).to_string()])), None);
                    }
                    let sent = match (upload, client) {
                        (true, Some(client)) => {
                            // (Only a picture that was read and re-saved as PNG is ever sent.)
                            Some(client.upload_playlist_image(&id, bytes.clone(), "cover.png", "image/png").await.map_err(|e| e.to_string()))
                        }
                        _ => None,
                    };
                    Message::PlaylistImageApplied(id, Ok(bytes), sent)
                });
            }
            Message::PlaylistImageApplied(id, saved, sent) => match saved {
                Ok(bytes) => {
                    self.playlist_images.insert(download::safe_file_stem(&id), iced::widget::image::Handle::from_bytes(bytes));
                    if matches!(sent, Some(Ok(()))) {
                        // Noted, so removing the picture takes it off the server as well.
                        let _ = std::fs::write(self.playlist_file(&id).with_extension("sent"), []);
                    }
                    let said = match sent {
                        Some(Ok(())) => i18n::tr("Playlist picture saved and sent to the server. Your phone shows it after its next library sync.").to_string(),
                        Some(Err(e)) => i18n::trf("Playlist picture saved here; the server did not take it: {}", &[(e).to_string()]),
                        None => i18n::tr("Playlist picture saved on this computer.").to_string(),
                    };
                    self.tell(said);
                }
                Err(e) => { let words = i18n::trf("Could not use that picture: {}", &[(e).to_string()]); self.tell(words.clone()); self.notice_log = Some(error_log(&words, &e.to_string())); },
            },
            Message::RemoveImage(id) => {
                self.dialog = None;
                self.playlist_images.remove(&download::safe_file_stem(&id));
                let file = self.playlist_file(&id);
                let _ = std::fs::remove_file(&file);
                // A picture this computer sent is taken off the server too; one it never sent is left alone there.
                match self.server.clone().filter(|_| file.with_extension("sent").exists()) {
                    Some(client) => self.spawn(async move {
                        let gone = client.delete_playlist_image(&id).await.map_err(|e| e.to_string());
                        Message::PlaylistImageRemoved(id, gone)
                    }),
                    None => self.tell(i18n::tr("Your picture was removed from this computer (a copy sent to the server stays there)").to_string()),
                }
            }
            Message::PlaylistImageRemoved(id, gone) => match gone {
                Ok(()) => {
                    let _ = std::fs::remove_file(self.playlist_file(&id).with_extension("sent"));
                    self.tell(i18n::tr("Your picture was removed from this computer and from your server.").to_string());
                }
                Err(e) => {
                    let words = i18n::trf("Removed here; the server kept its copy: {}", &[e.clone()]);
                    self.tell(words.clone());
                    self.notice_log = Some(error_log(&words, &e));
                }
            },
            Message::OpenAddToPlaylist(song, title) => {
                self.song_menu = None;
                self.dialog = Some(Dialog::AddToPlaylist(song, title));
            }
            Message::SongMenu(r) => {
                self.link_menu = None;
                self.menu_user = None;
                self.song_menu = Some((r, self.cursor));
            }
            Message::CloseSongMenu => self.song_menu = None,
            Message::LinkMenu(entries) => self.link_menu = Some((entries, self.cursor)),
            Message::CloseLinkMenu => self.link_menu = None,
            Message::RemoveFromPlaylist(i) if self.playlist_page.as_ref().is_some_and(|p| vizamba_storage::is_local(&p.playlist.id)) => {
                self.song_menu = None;
                let Some(page) = &self.playlist_page else { return };
                let (pid, name, expected) = (page.playlist.id.clone(), page.playlist.name.clone(), page.songs.get(i).map(|s| s.id.clone()));
                let (Some(expected), Some(mut list), Some(lib)) = (expected, self.local_list(&pid), self.library.clone()) else { return };
                match playlist::stored_position(&list, &lib, i).filter(|&at| list.song_ids[at] == expected) {
                    Some(at) => {
                        list.song_ids.remove(at);
                        if self.save_local_list(&list) {
                            self.notify_undo(i18n::trf("Removed from “{}”.", &[name.clone()]), UndoAction::PlaylistSong(pid, expected, name));
                        }
                    }
                    None => self.notify(i18n::tr("the playlist has changed meanwhile; open it again")),
                }
            }
            Message::RemoveFromPlaylist(i) => {
                self.song_menu = None;
                let (Some(client), Some(page)) = (self.server.clone(), &self.playlist_page) else { return };
                if vizamba_core::mixes::is_mix(&page.playlist) || self.is_smart(&page.playlist.id) {
                    return;
                }
                let (pid, name, expected) = (page.playlist.id.clone(), page.playlist.name.clone(), page.songs.get(i).map(|s| s.id.clone()));
                let Some(expected) = expected else { return };
                let tx = self.jobs.clone();
                self.spawn(async move {
                    let done = async {
                        // The server numbers the songs itself: make sure position `i` is still this song.
                        let (_, now) = client.playlist(&pid).await.map_err(|e| e.to_string())?;
                        if now.get(i).map(|s| s.id.as_str()) != Some(expected.as_str()) {
                            return Err(i18n::tr("the playlist has changed meanwhile; open it again").to_string());
                        }
                        client.remove_from_playlist(&pid, i).await.map_err(|e| e.to_string())?;
                        let fresh = client.playlist(&pid).await.map_err(|e| e.to_string())?;
                        let lists = client.playlists().await.map_err(|e| e.to_string())?;
                        Ok::<_, String>((lists, fresh))
                    }
                    .await;
                    match done {
                        Ok((lists, (pl, songs))) => {
                            let _ = tx.send(Message::PlaylistRefreshed(pl, songs));
                            Message::PlaylistsChangedUndo(lists, i18n::trf("Removed from “{}”.", &[(name).to_string()]), Box::new(UndoAction::PlaylistSong(pid, expected, name)))
                        }
                        Err(e) => Message::PlaylistsChanged(Err(e), i18n::tr("Could not remove the song.").to_string()),
                    }
                });
            }
            Message::RemoveDuplicates if self.playlist_page.as_ref().is_some_and(|p| vizamba_storage::is_local(&p.playlist.id)) => {
                let Some(page) = &self.playlist_page else { return };
                let (pid, name) = (page.playlist.id.clone(), page.playlist.name.clone());
                let Some(mut list) = self.local_list(&pid) else { return };
                let repeats = playlist::duplicate_positions(list.song_ids.iter().map(String::as_str));
                for &at in repeats.iter().rev() {
                    list.song_ids.remove(at);
                }
                if self.save_local_list(&list) {
                    self.notify(match repeats.len() {
                        0 => i18n::trf("“{}” has no duplicates.", &[name]),
                        n => i18n::trf("Removed {} from “{}”.", &[count(n, "duplicate song"), name]),
                    });
                }
            }
            Message::RemoveDuplicates => {
                let (Some(client), Some(page)) = (self.server.clone(), &self.playlist_page) else { return };
                if vizamba_core::mixes::is_mix(&page.playlist) || self.is_smart(&page.playlist.id) {
                    return;
                }
                let (pid, name) = (page.playlist.id.clone(), page.playlist.name.clone());
                let tx = self.jobs.clone();
                self.spawn(async move {
                    let done = async {
                        // Work from what the server has now. Removing from the end keeps the
                        // positions still to be removed valid.
                        let (_, now) = client.playlist(&pid).await.map_err(|e| e.to_string())?;
                        let repeats = playlist::duplicate_positions(now.iter().map(|s| s.id.as_str()));
                        for &at in repeats.iter().rev() {
                            client.remove_from_playlist(&pid, at).await.map_err(|e| e.to_string())?;
                        }
                        let fresh = client.playlist(&pid).await.map_err(|e| e.to_string())?;
                        let lists = client.playlists().await.map_err(|e| e.to_string())?;
                        Ok::<_, String>((repeats.len(), lists, fresh))
                    }
                    .await;
                    match done {
                        Ok((removed, lists, (pl, songs))) => {
                            let _ = tx.send(Message::PlaylistRefreshed(pl, songs));
                            let note = if removed == 0 { i18n::trf("“{}” has no duplicates.", &[(name).to_string()]) } else { i18n::trf("Removed {} from “{}”.", &[count(removed, "duplicate song"), name.to_string()]) };
                            Message::PlaylistsChanged(Ok(lists), note)
                        }
                        Err(e) => Message::PlaylistsChanged(Err(e), i18n::tr("Could not remove the duplicates.").to_string()),
                    }
                });
            }
            Message::OpenNewPlaylist(song) => {
                self.dialog_input.clear();
                self.dialog = Some(Dialog::NewPlaylist(song));
            }
            Message::DialogInput(s) => self.dialog_input = s,
            Message::CloseDialog => self.dialog = None,
            Message::OpenPhoneQr => {
                match credentials::load(&self.server_url, &self.server_user) {
                    Some(pass) => {
                        // The activity address goes in by default when one is set.
                        self.phone_qr = Some(PhoneQr { password: credentials::Secret(pass), with_activity: true, image: None });
                        self.rebuild_phone_qr();
                        self.dialog = Some(Dialog::PhoneQr);
                    }
                    None => self.tell(i18n::tr("The password is not in the keyring, so there is nothing to put in a code. Press RECONNECT first.")),
                }
            }
            Message::AskPhoneService => {
                self.dialog_input = self.activity_service.clone();
                self.dialog = Some(Dialog::PhoneService);
                self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new(Field::Dialog.id())));
            }
            Message::PhoneServiceEntered => match normalize_service_address(&self.dialog_input) {
                Some((address, _)) => {
                    self.activity_service = address.clone();
                    self.activity_input = address;
                    self.rebuild_activity_client();
                    self.update_inner(Message::OpenPhoneLogin);
                }
                None => self.tell(i18n::tr("That address is not valid.")),
            },
            Message::OpenPhoneLogin => {
                // The code names the Activity service and the phone leaves the sealed login there; without one it is asked for first.
                if self.activity_service.is_empty() {
                    self.update_inner(Message::AskPhoneService);
                    return;
                }
                let service = self.activity_service.clone();
                let Ok(client) = vizamba_core::activity::ActivityClient::new(&service) else {
                    self.tell(i18n::tr("That address is not valid."));
                    return;
                };
                let pairing = vizamba_core::pairing::Pairing::new();
                let id = pairing.id.clone();
                let image = phoneqr::image(&pairing.link(&service), 8, ui::palette::VIZAMBA.bg_base.into_rgba8(), ui::palette::VIZAMBA.text_primary.into_rgba8()).map(|(w, h, px)| iced::widget::image::Handle::from_rgba(w, h, px));
                let wait = async move {
                    match client.supports_pairing().await {
                        Ok(true) => {}
                        Ok(false) => return Err(PairWait::TooOld),
                        Err(e) => return Err(PairWait::Failed(e.to_string())),
                    }
                    let mut errors = 0;
                    // Five minutes, the time the service keeps it.
                    for _ in 0..150 {
                        match client.pair_get(&id).await {
                            Ok(Some(bytes)) => return Ok(bytes),
                            Ok(None) => errors = 0,
                            Err(e) => {
                                errors += 1;
                                if errors >= 5 {
                                    return Err(PairWait::Failed(e.to_string()));
                                }
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                    }
                    Err(PairWait::TimedOut)
                };
                let (task, handle) = Task::perform(wait, Message::PhoneLoginArrived).abortable();
                self.phone_login = Some(PhoneLogin { pairing, service, image, state: PairState::Waiting, _wait: handle.abort_on_drop() });
                self.dialog = Some(Dialog::PhoneLogin);
                self.tasks.push(task);
            }
            Message::PhoneLoginArrived(result) => {
                if let Some(p) = &mut self.phone_login {
                    p.state = match result {
                        Ok(bytes) => match p.pairing.open(&bytes) {
                            Some(login) => PairState::Arrived(login),
                            None => PairState::Failed(i18n::tr("What the phone sent could not be opened. Try again.").to_string()),
                        },
                        Err(PairWait::TooOld) => PairState::Failed(i18n::tr("The Activity service is too old to carry a sign-in. It needs version 0.3.1 or newer.").to_string()),
                        Err(PairWait::TimedOut) => PairState::Failed(i18n::tr("The phone did not answer in five minutes. Close this window and try again.").to_string()),
                        Err(PairWait::Failed(e)) => PairState::Failed(i18n::trf("The Activity service could not be used: {}", &[e])),
                    };
                }
            }
            Message::UsePhoneLogin => {
                let login = match self.phone_login.as_ref().map(|p| p.state.clone()) {
                    Some(PairState::Arrived(l)) => l,
                    _ => return,
                };
                self.form = ServerForm { url: login.server, user: login.user, pass: login.password, kind: KindChoice::Auto };
                self.pending_activity = login.activity;
                self.dialog = None;
                self.update_inner(Message::Connect);
            }
            Message::TogglePhoneQrActivity => {
                if let Some(q) = &mut self.phone_qr {
                    q.with_activity = !q.with_activity;
                }
                self.rebuild_phone_qr();
            }
            Message::AddFinished(playlist, song) => {
                self.adding.remove(&(playlist, song));
            }
            Message::AskDeletePlaylist(id, name) => self.dialog = Some(Dialog::ConfirmDelete(id, name)),
            Message::AddToPlaylist(playlist, song, name) => {
                self.dialog = None;
                if self.is_mix(&playlist) || self.is_smart(&playlist) {
                    return;
                }
                if !vizamba_storage::is_local(&playlist) && vizamba_storage::is_local(&song) {
                    self.notify(i18n::tr("The server cannot hold files from this device."));
                    return;
                }
                if vizamba_storage::is_local(&playlist) {
                    let Some(mut list) = self.local_list(&playlist) else { return };
                    if list.song_ids.contains(&song) {
                        self.notify(i18n::trf("It is already in “{}”.", &[name]));
                        return;
                    }
                    list.song_ids.push(song);
                    if self.save_local_list(&list) {
                        self.notify(i18n::trf("Added to “{}”.", &[name]));
                    }
                    return;
                }
                if self.server.is_none() {
                    self.notify(i18n::tr("Adding to a playlist needs a server."));
                    return;
                }
                // A playlist this program already knows has the song: say so at once.
                if self.playlist_songs.get(&playlist).is_some_and(|set| set.contains(&song)) {
                    self.notify(i18n::trf("It is already in “{}”.", &[name]));
                    return;
                }
                // A second click while the first is still being sent must not add it again.
                if !self.adding.insert((playlist.clone(), song.clone())) {
                    return;
                }
                if let Some(client) = self.server.clone() {
                    let tx = self.jobs.clone();
                    self.spawn(async move {
                        let key = (playlist.clone(), song.clone());
                        let done = async {
                            // Ask the server what is in it now, so a song is never added twice.
                            let (_, songs) = client.playlist(&playlist).await.map_err(|e| e.to_string())?;
                            if songs.iter().any(|s| s.id == song) {
                                return Ok(None);
                            }
                            client.add_to_playlist(&playlist, &[song]).await.map_err(|e| e.to_string())?;
                            let fresh = client.playlist(&playlist).await.map_err(|e| e.to_string())?;
                            let lists = client.playlists().await.map_err(|e| e.to_string())?;
                            Ok::<_, String>(Some((lists, fresh)))
                        }
                        .await;
                        let _ = tx.send(Message::AddFinished(key.0, key.1));
                        match done {
                            Ok(None) => Message::PlaylistsChanged(Err(String::new()), i18n::trf("It is already in “{}”.", &[name])),
                            Ok(Some((lists, (pl, songs)))) => {
                                let _ = tx.send(Message::PlaylistRefreshed(pl, songs));
                                Message::PlaylistsChanged(Ok(lists), i18n::trf("Added to “{}”.", &[name.clone()]))
                            }
                            Err(e) => Message::PlaylistsChanged(Err(e), i18n::tr("Could not add the song.").to_string()),
                        }
                    });
                }
            }
            Message::CreatePlaylist => {
                let name = self.dialog_input.trim().to_string();
                if name.is_empty() {
                    self.notify(i18n::tr("Give the playlist a name."));
                    return;
                }
                let Some(Dialog::NewPlaylist(song)) = self.dialog.clone() else { return };
                // Without a server, or for a file the server cannot hold, the playlist is kept on this device.
                if self.server.is_none() || song.as_deref().is_some_and(vizamba_storage::is_local) {
                    self.dialog = None;
                    let id = vizamba_storage::local_playlist_id(now_ms());
                    let playlist = Playlist { id, name: name.clone(), song_count: None, duration: None, owner: None, cover_art: None, comment: None };
                    if self.save_local_list(&PlaylistContents { playlist, song_ids: song.into_iter().collect() }) {
                        self.notify(i18n::trf("Created “{}”.", &[name]));
                    }
                    return;
                }
                if let Some(client) = self.server.clone() {
                    self.dialog = None;
                    self.spawn(async move {
                        let ids: Vec<String> = song.into_iter().collect();
                        let done = async {
                            client.create_playlist(&name, &ids).await.map_err(|e| e.to_string())?;
                            client.playlists().await.map_err(|e| e.to_string())
                        }
                        .await;
                        let note = if done.is_ok() { i18n::trf("Created “{}”.", &[name]) } else { i18n::tr("Could not create the playlist.").to_string() };
                        Message::PlaylistsChanged(done, note)
                    });
                }
            }
            Message::ConfirmDeletePlaylist(id) => {
                self.dialog = None;
                if self.is_mix(&id) {
                    return;
                }
                if vizamba_storage::is_local(&id) {
                    let Some(list) = self.local_list(&id) else { return };
                    if self.storage.as_ref().is_some_and(|s| s.library().delete_local_playlist(&id).is_ok()) {
                        self.forget_playlist_view(&id);
                        self.local_lists_changed(&id);
                        self.notify_undo(i18n::tr("Playlist deleted."), UndoAction::LocalPlaylist(Box::new(list)));
                    }
                    return;
                }
                if let Some(client) = self.server.clone() {
                    self.spawn(async move {
                        let done = async {
                            let (pl, songs) = client.playlist(&id).await.map_err(|e| e.to_string())?;
                            client.delete_playlist(&id).await.map_err(|e| e.to_string())?;
                            let lists = client.playlists().await.map_err(|e| e.to_string())?;
                            Ok::<_, String>((lists, pl.name, songs.into_iter().map(|s| s.id).collect::<Vec<_>>()))
                        }
                        .await;
                        match done {
                            Ok((lists, name, songs)) => Message::PlaylistDeleted(id, lists, Box::new(UndoAction::Playlist(name, songs))),
                            Err(e) => Message::PlaylistsChanged(Err(e), i18n::tr("Could not delete the playlist.").to_string()),
                        }
                    });
                }
            }
            Message::PlaylistDeleted(id, list, undo) => {
                self.forget_playlist_view(&id);
                self.update_inner(Message::PlaylistsChangedUndo(list, i18n::tr("Playlist deleted.").to_string(), undo));
            }
            Message::PlaylistsChangedUndo(list, note, undo) => {
                self.playlists = playlist::merged_playlists(list, &self.local_lists(), &self.server_user);
                self.playlist_note = note.clone();
                self.notify_undo(note, *undo);
            }
            Message::PlaylistsChanged(result, note) => match result {
                Ok(list) => {
                    self.playlists = playlist::merged_playlists(list, &self.local_lists(), &self.server_user);
                    self.playlist_note = note.clone();
                    self.notify(note);
                }
                Err(e) if e.is_empty() => {
                    self.playlist_note = note.clone();
                    self.server_status = note.clone();
                    self.notify(note);
                }
                Err(e) => {
                    self.playlist_note = format!("{note} ({e})");
                    self.notify_error(format!("{note} ({e})"), &e);
                }
            },
            Message::ToggleFavourite => {
                if self.prefs.auto_favourites {
                    // After this change has been made.
                    self.tasks.push(Task::done(Message::Upkeep(upkeep_view::Msg::ApplyRules)));
                }
                let song = self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone());
                if let Some(song) = song {
                    self.update_inner(Message::ToggleFavouriteOf(song));
                }
            }
            Message::ToggleFavouriteOf(song) => {
                self.song_menu = None;
                if !can_star(&song, self.server.is_some()) {
                    return;
                }
                let now_starred = !self.favourites.contains(&song);
                self.set_favourite_here(&song, now_starred);
                self.notify_undo(if now_starred { i18n::tr("Added to your favourites.") } else { i18n::tr("Removed from your favourites.") }, UndoAction::Favourite(song.clone()));
                // A local song's favourite stays on this device.
                if let (Some(client), false) = (self.server.clone(), vizamba_storage::is_local(&song)) {
                    self.spawn(async move {
                        // Ask the server to change it, then ask the server what it has, so the
                        // page can say whether the change really happened.
                        let answer = async {
                            client.set_starred(&song, now_starred).await.map_err(|e| e.to_string())?;
                            let starred = client.starred().await.map_err(|e| e.to_string())?;
                            Ok::<_, String>(starred.iter().any(|s| s.id == song))
                        }
                        .await;
                        Message::FavouriteChecked(song, now_starred, answer)
                    });
                }
            }
            Message::FavouriteChecked(song, wanted, answer) => match answer {
                Ok(actual) if actual == wanted => {}
                Ok(actual) => {
                    // The server accepted the request but its list says otherwise: trust the server.
                    self.set_favourite_here(&song, actual);
                    self.notify_auto(i18n::tr("The server accepted the change but its favourites list does not show it."));
                }
                Err(e) => {
                    self.set_favourite_here(&song, !wanted);
                    self.notify(i18n::trf("Could not change the favourite: {}", &[(e).to_string()]));
                }
            },
            Message::PlayFavourites => {
                let here = self.favourite_list();
                match self.favourites_server(&here) {
                    Some(client) => {
                        let request = self.play_request;
                        self.spawn(async move { Message::PlaySongs(request, with_server_favourites(client.starred().await.map_err(|e| e.to_string()), here)) })
                    }
                    None if here.is_empty() => self.notify(i18n::tr("There are no favourites to play.")),
                    None => self.play_songs(here),
                }
            }
            Message::OpenPlaylist(id) if vizamba_storage::is_local(&id) => {
                self.next_source = Some(PlaySource { kind: sm::PinKind::Playlist, id: id.clone(), name: self.playlist_name(&id) });
                let songs = self.local_page_of(&id).map(|(_, songs)| songs).unwrap_or_default();
                self.update_inner(Message::PlaySongs(self.play_request, Ok(songs)));
            }
            Message::OpenPlaylist(id) => match (
                {
                    self.next_source = Some(PlaySource { kind: sm::PinKind::Playlist, id: id.clone(), name: self.playlist_name(&id) });
                    self.server.clone()
                },
                &self.library,
            ) {
                (Some(client), _) => {
                    let request = self.play_request;
                    self.spawn(async move { Message::PlaySongs(request, client.playlist(&id).await.map(|(_, s)| s).map_err(|e| e.to_string())) });
                }
                // Offline: the playlist as it was at the last sync.
                (None, Some(lib)) => {
                    let songs: Vec<Song> = lib
                        .playlists
                        .iter()
                        .find(|p| p.playlist.id == id)
                        .map(|p| p.song_ids.iter().filter_map(|s| lib.song(s).cloned()).collect())
                        .unwrap_or_default();
                    self.update_inner(Message::PlaySongs(self.play_request, Ok(songs)));
                }
                (None, None) => {}
            },
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}
