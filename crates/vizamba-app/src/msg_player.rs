//! Messages about playing: transport, the queue, shuffles, seeking and volume.

use super::*;

impl App {
    pub(super) fn on_player(&mut self, msg: Message) {
        match msg {
            Message::TogglePause => {
                if self.cast_toggle() {
                    // A speaker or screen plays: it was told.
                } else if self.waiting.is_some() {
                    // During the pause between songs, play starts the next one at once.
                    self.skip_wait();
                } else if self.finished {
                    if let Some(first) = self.queue.id_at(0) {
                        self.play_entry(first);
                    }
                } else if let Some((id, at)) = self.unstarted.filter(|(id, _)| self.queue.current() == Some(*id)) {
                    // The song the program opened on was never loaded: Play loads it where it was.
                    self.start_at = Some((at, true));
                    self.play_entry(id);
                } else if let Some(p) = &self.player {
                    p.set_paused(!p.is_paused());
                    self.paused = p.is_paused();
                } else {
                    self.paused = !self.paused; // placeholder mode
                }
            }
            Message::Next => {
                self.before_skip();
                match self.walk_to_playable(true) {
                    Some(id) => self.play_entry(id),
                    None => {
                        // Nothing to skip to: the pause that was to be kept is not for whatever is chosen next.
                        self.start_at = None;
                        if self.queue.peek_next(false).is_some() {
                            self.notify(i18n::tr("Nothing further in the queue can be played now."));
                        }
                    }
                }
            }
            Message::Previous => {
                self.before_skip();
                // Past the first seconds, Previous restarts the track; otherwise it goes back.
                let back = if self.position > 3.0 { None } else { self.walk_to_playable(false) };
                match back.or(self.queue.current()) {
                    Some(id) => self.play_entry(id),
                    None => self.start_at = None,
                }
            }
            Message::QueueThumbPress => {
                let Some(v) = self.queue_view() else { return };
                if self.queue_max_scroll() > 0.0 {
                    let (thumb_h, thumb_y) = self.queue_thumb(v.height);
                    let rel = self.cursor.y - v.y;
                    let grab = if rel >= thumb_y && rel <= thumb_y + thumb_h { rel - thumb_y } else { thumb_h / 2.0 };
                    self.qthumb = Some(grab);
                    self.queue_follow = false;
                    self.qscroll_to_thumb(grab);
                }
            }
            Message::AddToQueue(song) => {
                let path = song_path(self.library.as_deref(), &song, &self.cache_dir);
                let title = song.title.clone();
                let meta = Meta { title: song.title, artist: song.artist, album: song.album, id: Some(song.id), suffix: song.suffix, cover_art: song.cover_art };
                let id = self.queue.add_song(path, meta);
                self.apply_known_loudness();
                self.request_covers();
                if self.player.is_none() || self.finished {
                    self.play_entry(id);
                } else {
                    self.preload_next();
                }
                self.notify(i18n::trf("Added “{}” to the queue.", &[(title).to_string()]));
            }
            Message::PlayNext(song) => {
                let path = song_path(self.library.as_deref(), &song, &self.cache_dir);
                let title = song.title.clone();
                let meta = Meta { title: song.title, artist: song.artist, album: song.album, id: Some(song.id), suffix: song.suffix, cover_art: song.cover_art };
                if self.queue.current().is_none() || self.finished {
                    // The queue is empty or has run out: "next" is now.
                    let id = self.queue.add_song(path, meta);
                    self.apply_known_loudness();
                    self.request_covers();
                    self.play_entry(id);
                    self.notify(i18n::trf("Playing “{}”.", &[title.to_string()]));
                } else {
                    self.queue.play_next_song(path, meta);
                    self.apply_known_loudness();
                    self.request_covers();
                    self.preload_next();
                    self.notify(i18n::trf("“{}” plays next.", &[(title).to_string()]));
                }
            }
            Message::SetRating(song, stars) => {
                let Some(client) = self.server.clone() else {
                    self.notify(i18n::tr("Rating a song needs a server."));
                    return;
                };
                let before = self.ratings.get(&song).copied().or_else(|| self.library.as_ref().and_then(|l| l.song(&song)).and_then(|s| s.user_rating)).unwrap_or(0);
                self.set_rating_here(&song, stars);
                let name = self.library.as_ref().and_then(|l| l.song(&song)).map(|s| s.title.clone()).unwrap_or_else(|| i18n::tr("the song").to_string());
                let words = if stars == 0 { i18n::trf("Rating removed from “{}”.", &[(name).to_string()]) } else { i18n::trf("Rated “{}” {} of 5.", &[name.to_string(), stars.to_string()]) };
                self.notify_undo(words, UndoAction::Rating(song.clone(), before));
                self.spawn(async move {
                    let answer = client.set_rating(&song, stars).await.map_err(|e| e.to_string());
                    Message::RatingSaved(song, stars, before, answer)
                });
            }
            Message::RatingSaved(song, sent, before, answer) => {
                // A newer rating made meanwhile is left alone.
                if let (Err(e), true) = (answer, self.ratings.get(&song) == Some(&sent)) {
                    self.set_rating_here(&song, before);
                    self.notify_error(i18n::trf("Could not save the rating: {}", &[(e).to_string()]), &e);
                }
            }
            Message::QueuePress => {
                if let Some(v) = self.queue_view() {
                    let in_strip = self.cursor.x >= v.x + v.width - size::SCROLL_HIT;
                    let in_actions = self.queue_history && self.cursor.x >= v.x + v.width - space::M - 2.0 * size::TARGET;
                    if in_strip || in_actions {
                        return;
                    }
                }
                if self.player.is_some() || self.queue_history {
                    if let Some(i) = self.queue_row_at(self.cursor) {
                        self.qpress = Some((i, self.cursor));
                    }
                }
            }
            Message::QueueWheel(dy) => {
                // A list that all fits does not scroll: it goes on following, and no sync button appears.
                if self.queue_max_scroll() <= 0.0 {
                    return;
                }
                self.qwheel_acc += dy;
                if self.qwheel_acc.abs() < space::L {
                    return;
                }
                let dir = if self.qwheel_acc > 0.0 { -1 } else { 1 };
                self.qwheel_acc = 0.0;
                let streak = match self.qwheel_last {
                    Some((at, d, n)) if d == dir && at.elapsed() < Duration::from_millis(300) => n + 1,
                    _ => 1,
                };
                self.qwheel_last = Some((Instant::now(), dir, streak));
                let base = self.qwheel_slide.map_or_else(|| (self.qscroll / QUEUE_ROW_H).round() * QUEUE_ROW_H, |s| s.1);
                let to = (base + dir as f32 * streak.min(6) as f32 * QUEUE_ROW_H).clamp(0.0, self.queue_max_scroll());
                self.qwheel_slide = Some((self.qscroll, to, 0.0));
                self.qslide = None;
                self.queue_follow = false;
            }
            Message::QueueSync => self.queue_follow = true,
            Message::QueueHistory(on) => {
                self.queue_history = on;
                self.qpress = None;
                self.qscroll = 0.0;
                self.queue_follow = true;
                self.request_covers();
            }
            Message::ToggleShuffle => {
                let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
                self.queue.set_shuffle(!self.queue.shuffle(), seed);
                self.preload_next();
            }
            Message::AlbumLoaded(request, _) if request != self.play_request => {}
            Message::AlbumLoaded(_, result) => match result {
                Ok(detail) => self.play_songs(detail.songs),
                Err(e) => { let words = i18n::trf("Could not open the album: {}", &[(e).to_string()]); self.tell(words.clone()); self.notice_log = Some(error_log(&words, &e.to_string())); },
            },
            Message::PlaySongs(request, _) if request != self.play_request => {}
            Message::PlaySongs(_, result) => match result {
                Ok(songs) => self.play_songs(songs),
                Err(e) => self.notify_error(i18n::trf("Could not open it: {}", &[(e).to_string()]), &e),
            },
            Message::PlayShuffled(request, _) if request != self.play_request => {}
            Message::PlayShuffled(_, result) => match result {
                Ok(songs) if songs.is_empty() => self.notify(i18n::tr("There is nothing to shuffle.")),
                Ok(songs) => {
                    self.play_songs(playlist::shuffled(songs, playlist::fresh_seed()));
                }
                Err(e) => self.notify_error(i18n::trf("Could not shuffle: {}", &[(e).to_string()]), &e),
            },
            Message::GroupPlay(kind, id, name, shuffled) => match (kind, shuffled) {
                (GroupKind::Album, false) => self.update_inner(Message::OpenAlbum(id)),
                (GroupKind::Album, true) => self.update_inner(Message::ShuffleAlbum(id)),
                (GroupKind::Playlist, false) => self.update_inner(Message::OpenPlaylist(id)),
                (GroupKind::Playlist, true) => self.update_inner(Message::ShufflePlaylist(id)),
                (GroupKind::Artist, _) => {
                    // Their songs in the library copy, oldest album first, like their page.
                    let songs: Vec<Song> = self.library.as_ref().map_or_else(Vec::new, |lib| lib.albums_of_artist(&id).into_iter().rev().filter_map(|a| lib.album_detail(&a.id)).flat_map(|d| d.songs).collect());
                    if songs.is_empty() {
                        self.notify(i18n::trf("Nothing by {} is in your library yet.", &[name]));
                    } else {
                        self.next_source = Some(PlaySource { kind: sm::PinKind::Artist, id, name });
                        if shuffled {
                            self.update_inner(Message::PlayShuffled(self.play_request, Ok(songs)));
                        } else {
                            self.play_songs_at(songs, 0);
                        }
                    }
                }
            },
            Message::GroupQueue(kind, id) => {
                let local = match kind {
                    GroupKind::Album => self.library.as_ref().and_then(|l| l.album_detail(&id)).filter(|d| !d.songs.is_empty()).map(|d| d.songs),
                    GroupKind::Playlist => self.library.as_ref().and_then(|lib| {
                        let p = lib.playlists.iter().find(|p| p.playlist.id == id)?;
                        Some(p.song_ids.iter().filter_map(|s| lib.song(s).cloned()).collect::<Vec<Song>>())
                    }),
                    GroupKind::Artist => None,
                };
                match (local, self.server.clone(), kind) {
                    (Some(songs), _, _) => self.update_inner(Message::QueueSongs(Ok(songs))),
                    (None, Some(client), GroupKind::Album) => self.spawn(async move { Message::QueueSongs(client.album(&id).await.map(|d| d.songs).map_err(|e| e.to_string())) }),
                    (None, Some(client), GroupKind::Playlist) => self.spawn(async move { Message::QueueSongs(client.playlist(&id).await.map(|(_, s)| s).map_err(|e| e.to_string())) }),
                    _ => self.notify(i18n::tr("That is not on your server.")),
                }
            }
            Message::QueueSongs(result) => match result {
                Ok(songs) if !songs.is_empty() => {
                    let count_of = songs.len();
                    let mut first = None;
                    for song in songs {
                        let path = song_path(self.library.as_deref(), &song, &self.cache_dir);
                        let meta = Meta { title: song.title, artist: song.artist, album: song.album, id: Some(song.id), suffix: song.suffix, cover_art: song.cover_art };
                        let id = self.queue.add_song(path, meta);
                        first.get_or_insert(id);
                    }
                    self.apply_known_loudness();
                    self.request_covers();
                    match first {
                        Some(id) if self.player.is_none() || self.finished => self.play_entry(id),
                        _ => self.preload_next(),
                    }
                    self.notify(i18n::trf("Added {} to the queue.", &[count(count_of, "song")]));
                }
                Ok(_) => self.notify(i18n::tr("There is nothing in it to add.")),
                Err(e) => self.notify(i18n::trf("Could not get the songs: {}", &[e])),
            },
            Message::ShuffleAlbum(id) => {
                let name = self.library.as_ref().and_then(|l| l.album(&id)).map(|a| a.name.clone()).unwrap_or_default();
                self.next_source = Some(PlaySource { kind: sm::PinKind::Album, id: id.clone(), name });
                let local = self.library.as_ref().and_then(|l| l.album_detail(&id)).filter(|d| !d.songs.is_empty());
                // An album made of this device's files is only here.
                match (local, self.server.clone().filter(|_| !vizamba_storage::is_local(&id))) {
                    (Some(d), _) => self.update_inner(Message::PlayShuffled(self.play_request, Ok(d.songs))),
                    (None, Some(client)) => {
                        let request = self.play_request;
                        self.spawn(async move { Message::PlayShuffled(request, client.album(&id).await.map(|d| d.songs).map_err(|e| e.to_string())) })
                    }
                    (None, None) => self.notify(album_gone(&id)),
                }
            }
            Message::ShufflePlaylist(id) => match (
                {
                    self.next_source = Some(PlaySource { kind: sm::PinKind::Playlist, id: id.clone(), name: self.playlist_name(&id) });
                    self.server.clone()
                },
                &self.library,
            ) {
                _ if self.playlist_page.as_ref().is_some_and(|p| p.playlist.id == id) => {
                    let songs = self.playlist_page.as_ref().map(|p| p.songs.clone()).unwrap_or_default();
                    self.update_inner(Message::PlayShuffled(self.play_request, Ok(songs)));
                }
                _ if vizamba_storage::is_local(&id) => {
                    let songs = self.local_page_of(&id).map(|(_, songs)| songs).unwrap_or_default();
                    self.update_inner(Message::PlayShuffled(self.play_request, Ok(songs)));
                }
                (Some(client), _) => {
                    let request = self.play_request;
                    self.spawn(async move { Message::PlayShuffled(request, client.playlist(&id).await.map(|(_, s)| s).map_err(|e| e.to_string())) });
                }
                (None, Some(lib)) => {
                    let songs: Vec<Song> = lib
                        .playlists
                        .iter()
                        .find(|p| p.playlist.id == id)
                        .map(|p| p.song_ids.iter().filter_map(|s| lib.song(s).cloned()).collect())
                        .unwrap_or_default();
                    self.update_inner(Message::PlayShuffled(self.play_request, Ok(songs)));
                }
                (None, None) => {}
            },
            Message::ShuffleFavourites => {
                let mut here = self.favourite_list();
                let server = self.favourites_server(&here);
                here.retain(|s| !self.avoided.song(s));
                match server {
                    Some(client) => {
                        let request = self.play_request;
                        self.spawn(async move { Message::PlayShuffled(request, with_server_favourites(client.starred().await.map_err(|e| e.to_string()), here)) })
                    }
                    None if here.is_empty() => self.notify(i18n::tr("There are no favourites to shuffle.")),
                    None => self.update_inner(Message::PlayShuffled(self.play_request, Ok(here))),
                }
            }
            Message::ShuffleLibrary => match &self.library {
                Some(lib) if !lib.songs.is_empty() => {
                    // The whole library would be thousands of queue entries: a random part of it.
                    let allowed: Vec<Song> = lib.songs.iter().filter(|s| !self.avoided.song(s)).cloned().collect();
                    let mut songs = playlist::shuffled(allowed, playlist::fresh_seed());
                    songs.truncate(home::SHUFFLE_QUEUE_MAX);
                    self.update_inner(Message::PlayShuffled(self.play_request, Ok(songs)));
                }
                _ => self.notify(i18n::tr("The library has no songs yet.")),
            },
            Message::SurpriseAlbum => {
                let Some(lib) = &self.library else { return };
                // Never suggested: what is avoided. An album left with nothing is passed over.
                let albums: Vec<&str> = lib.albums.iter().filter(|a| !self.avoided.album(a)).map(|a| a.id.as_str()).collect();
                let songs = playlist::shuffled(albums, playlist::fresh_seed()).into_iter().find_map(|id| {
                    let songs: Vec<Song> = lib.album_detail(id)?.songs.into_iter().filter(|s| !self.avoided.song(s)).collect();
                    (!songs.is_empty()).then_some(songs)
                });
                match songs {
                    Some(songs) => {
                        self.home_view.surprise = playlist::fresh_seed();
                        self.deal_cards();
                        self.request_covers();
                        self.play_songs(songs);
                    }
                    None => self.notify(i18n::tr("The library has no songs yet.")),
                }
            }
            Message::PlayTopSongs => {
                let songs: Vec<Song> = self.home_data.songs.iter().map(|(s, _)| s.clone()).collect();
                self.play_songs(songs);
            }
            Message::ShuffleTopSongs => {
                let songs: Vec<Song> = self.home_data.songs.iter().map(|(s, _)| s.clone()).collect();
                self.update_inner(Message::PlayShuffled(self.play_request, Ok(songs)));
            }
            Message::DownloadTopSongs => {
                if self.server.is_none() {
                    self.notify(i18n::tr("Keeping a song offline needs a server."));
                } else {
                    let songs: Vec<Song> = self.home_data.songs.iter().map(|(s, _)| s.clone()).filter(|s| !vizamba_storage::is_local(&s.id)).collect();
                    self.notify(i18n::trf("Keeping {} offline…", &[(count(songs.len(), "song")).to_string()]));
                    for s in &songs {
                        let with_album = self.offline.iter().any(|o| !o.id.starts_with("song:") && o.songs.iter().any(|(x, _)| *x == s.id));
                        if !with_album {
                            self.keep_song(s);
                        }
                    }
                }
            }
            Message::RemoveFromQueue(id) => {
                self.song_menu = None;
                self.remove_from_queue(vec![id]);
            }
            Message::ClearQueue => {
                self.song_menu = None;
                if self.queue.len() > 0 {
                    self.remove_from_queue(self.queue.order());
                }
            }
            Message::RetryEntry(id) => {
                self.failed_entries.remove(&id);
                if self.queue.get(id).is_some() {
                    self.queue.set_current(id);
                    self.play_entry(id);
                }
            }
            Message::QueueRightPress => {
                if let Some(i) = self.queue_row_at(self.cursor) {
                    let which = if self.queue_history {
                        match self.home_data.recent.get(i) {
                            Some(s) => SongRef::Plain(Box::new(s.clone())),
                            None => return,
                        }
                    } else {
                        SongRef::Queue(i)
                    };
                    self.link_menu = None;
                    self.song_menu = Some((which, self.cursor));
                }
            }
            Message::ToggleStopAfter => {
                self.stop_after = !self.stop_after;
                self.song_menu = None;
                self.preload_next();
            }
            Message::ToggleRemaining => self.show_remaining = !self.show_remaining,
            Message::ThumbButton(button) => match button {
                thumbbar::Button::Previous => self.update_inner(Message::Previous),
                thumbbar::Button::PlayPause => self.update_inner(Message::TogglePause),
                thumbbar::Button::Next => self.update_inner(Message::Next),
                thumbbar::Button::Favourite => self.update_inner(Message::ToggleFavourite),
            },
            Message::Media(event) if presses::is_press(&event, cfg!(windows)) => {
                // The single Play/Pause key: its presses are counted, each count with its own action.
                let (now, chosen) = (std::time::Instant::now(), self.prefs.presses);
                self.settle_presses(now);
                if let Some(count) = self.presses.press(now, chosen) {
                    self.pressed(count);
                }
            }
            Message::Media(event) => self.media_event(event),
            Message::CycleRepeat => {
                self.queue.repeat = self.queue.repeat.cycle();
                self.preload_next();
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_sliders(&mut self, msg: Message) {
        match msg {
            Message::VolumeHover(on) => self.volume_hover = on,
            Message::VolumeDrag(v) => {
                // The slider wins over what was being typed.
                self.volume_edit = None;
                self.volume_dragging = true;
                self.update_inner(Message::Volume(v));
            }
            Message::VolumeDone => self.volume_dragging = false,
            Message::ScrubHover(h) => self.scrub_hover = h,
            Message::LogoHover(h) => self.logo_hover = h,
            Message::ScrubMove(f) => {
                self.scrub_x = f;
                if self.dragging.is_some() {
                    self.dragging = Some(f as f64 * self.duration);
                }
            }
            Message::ScrubPress if self.radio_live() => {}
            Message::ScrubPress => self.dragging = Some(self.scrub_x as f64 * self.duration),
            Message::SeekRelease => {
                if let Some(v) = self.dragging.filter(|_| self.cast_active()) {
                    self.dragging = None;
                    self.cast_seek(v);
                } else if let (Some(v), Some(p)) = (self.dragging.take(), &self.player) {
                    p.seek(Duration::from_secs_f64(v));
                    self.position = v;
                    self.media_dirty = 3; // the engine seeks a moment later: publish the new position a few ticks in a row
                    self.seeked();
                }
            }
            Message::Volume(v) => {
                self.volume = v.clamp(0.0, 1.0);
                self.muted = false; // moving the volume is asking to hear it
                self.apply_volume();
                if self.volume_edit.is_some() {
                    self.volume_edit = Some(((self.volume * 100.0).round() as u32).to_string());
                }
            }
            Message::VolumeWheel(d) if d != 0.0 => self.update_inner(Message::Volume(self.volume + d)),
            Message::VolumeWheel(_) => {}
            Message::VolumeIconHover(on) => self.volume_icon_hover = on,
            Message::VolumeIconDown => self.vol_press = Some((now_ms(), false)),
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}
