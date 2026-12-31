//! Dragging songs and pins onto places.

use super::*;

impl App {
    /// The words on the ghost of a dragged song: its name, or, over a playlist, where it will go.
    pub(super) fn song_drag_words(&self, title: &str) -> String {
        match self.song_target() {
            Some(SongTarget::Playlist(_, name)) => i18n::upper(&i18n::trf("Add to “{}”", &[name])),
            Some(SongTarget::Pins) => i18n::upper(i18n::tr("Pin its album")),
            Some(SongTarget::NewPlaylist) => i18n::upper(i18n::tr("New playlist with this song")),
            None => i18n::upper(title),
        }
    }

    /// What notes where a drop place was drawn: only while the pointer is on it, and moved by however far a scrolling
    /// area has shifted what is inside it (the pointer is known in both frames).
    pub(super) fn note_place(&self, key: String) -> impl Fn(Rectangle, Option<Point>) + 'static {
        let (rects, cursor) = (self.target_rects.clone(), self.window_cursor.clone());
        move |bounds, seen| {
            if let Some(c) = seen.filter(|c| bounds.contains(*c)) {
                let real = cursor.get();
                let moved = Rectangle::new(Point::new(bounds.x + real.x - c.x, bounds.y + real.y - c.y), bounds.size());
                rects.borrow_mut().insert(key.clone(), moved);
            }
        }
    }

    /// Where a dragged song would go if it were dropped now.
    pub(super) fn song_target(&self) -> Option<SongTarget> {
        if let Some((id, name)) = &self.hover_playlist {
            // A mix takes no song, and is not an empty place either.
            return (!self.is_mix(id) && !self.is_smart(id)).then(|| SongTarget::Playlist(id.clone(), name.clone()));
        }
        if self.hover_pins {
            return Some(SongTarget::Pins);
        }
        // An empty place on Home: a new playlist with the song.
        let on_home = self.nav == Nav::Home && !self.edit && !self.home_focus && !self.sub_page_open() && self.dialog.is_none() && self.has_pages();
        // (The widget shortcut's popup lies on the page: a drag inside it, reordering its queue, is not on Home.)
        let in_popup = self.dock_pop_rect(self.dock_item).is_some_and(|r| r.contains(self.cursor));
        (on_home && !in_popup && self.middle_rect().is_some_and(|r| r.contains(self.cursor))).then_some(SongTarget::NewPlaylist)
    }

    /// The transparent drop box over a place noted by `note_place`.
    /// Put the pinned thing at `from` where `to` is, and keep the order.
    pub(super) fn move_pin(&mut self, from: usize, to: usize) {
        let pin = self.pinned.remove(from);
        self.pinned.insert(to, pin);
        let Some(s) = self.storage.clone() else { return };
        if let Err(e) = s.state().reorder_pins(&self.pinned) {
            let words = i18n::trf("Could not save the pin: {}", &[e.to_string()]);
            self.tell(words.clone());
            self.notice_log = Some(error_log(&words, &e.to_string()));
        }
    }

    pub(super) fn push_place<'a>(&'a self, layers: &mut Vec<Element<'a, Message>>, key: &str) {
        if let Some(seen) = self.target_rects.borrow().get(key).copied() {
            let x = if i18n::is_rtl() { self.window.width - seen.x - seen.width } else { seen.x };
            layers.push(self.drop_zone(Rectangle::new(Point::new(x, seen.y - self.chrome()), seen.size())));
        }
    }

    /// Do what dropping the song `id` on `target` means.
    pub(super) fn drop_song(&mut self, id: Option<String>, target: SongTarget) {
        let Some(id) = id else {
            self.notify(i18n::tr("Only songs in your library can go into a playlist."));
            return;
        };
        match target {
            // The favourites are not a list to add to: the song gets its star.
            SongTarget::Playlist(pid, name) if pid == FAVOURITES_ID => {
                if self.favourites.contains(&id) {
                    self.notify(i18n::trf("It is already in “{}”.", &[name]));
                } else {
                    self.update_inner(Message::ToggleFavouriteOf(id));
                }
            }
            SongTarget::Playlist(pid, name) => self.update_inner(Message::AddToPlaylist(pid, id, name)),
            SongTarget::Pins => self.update_inner(Message::PinAlbumOf(id)),
            SongTarget::NewPlaylist => self.update_inner(Message::OpenNewPlaylist(Some(id))),
        }
    }

    pub(super) fn playlist_menu(&self, id: &str, name: &str) -> Vec<MenuItem> {
        let pinned = is_pinned(&self.pinned, sm::PinKind::Playlist, id);
        let mut items = vec![
            MenuItem::new(Group::Play, ph::PLAY, i18n::tr("Play playlist"), Message::OpenPlaylist(id.to_string())),
            MenuItem::new(Group::Play, ph::SHUFFLE, i18n::tr("Shuffle playlist"), Message::ShufflePlaylist(id.to_string())),
            MenuItem::new(Group::Library, ph::PUSH_PIN, if pinned { i18n::tr("Unpin") } else { i18n::tr("Pin to the sidebar") }, Message::TogglePin(sm::PinKind::Playlist, id.to_string(), name.to_string())).on(pinned),
            MenuItem::new(Group::GoTo, ph::PLAYLIST, i18n::tr("Open the playlist"), Message::OpenPlaylistPage(id.to_string())),
            MenuItem::new(Group::Destructive, ph::TRASH, i18n::tr("Delete playlist"), Message::AskDeletePlaylist(id.to_string(), name.to_string())),
        ];
        if self.is_mix(id) {
            items.retain(|i| i.group != Group::Destructive);
        }
        if self.can_suggest() && id != FAVOURITES_ID && !vizamba_storage::is_local(id) && !self.is_mix(id) {
            let at = items.iter().position(|i| i.group == Group::GoTo).unwrap_or(items.len());
            items.insert(at, MenuItem::new(Group::Library, ph::SHARE_NETWORK, i18n::tr("Suggest to someone"), Message::OpenSuggest(SuggestItem::Playlist(id.to_string(), name.to_string()))));
        }
        if self.server.is_some() && id != FAVOURITES_ID && !vizamba_storage::is_local(id) && !self.is_mix(id) {
            let at = items.iter().position(|i| i.group == Group::GoTo).unwrap_or(items.len());
            items.insert(at, discover_view::share_item(discover_view::ShareOf::Playlist(id.to_string(), name.to_string())));
        }
        items
    }

    /// A deleted playlist's page closes with it, and a pin of it goes.
    pub(super) fn forget_playlist_view(&mut self, id: &str) {
        if self.playlist_page.as_ref().is_some_and(|p| p.playlist.id == id) {
            self.playlist_page = None;
        }
        if is_pinned(&self.pinned, sm::PinKind::Playlist, id) {
            if let Some(st) = self.storage.clone() {
                let name = self.pinned.iter().find(|p| p.kind == sm::PinKind::Playlist && p.id == id).map(|p| p.name.clone()).unwrap_or_default();
                if st.state().toggle_pin(&sm::Pin { kind: sm::PinKind::Playlist, id: id.to_string(), name }).is_ok() {
                    if let Ok(pins) = st.state().pins() {
                        self.pinned = pins;
                    }
                }
            }
        }
    }

    /// The right-click menu of an album or artist pin: go there, take it off the sidebar, avoid it.
    pub(super) fn pin_menu(&self, p: &sm::Pin) -> Vec<MenuItem> {
        let (artist, avoided) = (p.kind == sm::PinKind::Artist, self.avoided.has(if p.kind == sm::PinKind::Artist { avoid::Kind::Artist } else { avoid::Kind::Album }, &p.id));
        let mut items = vec![
            MenuItem::new(Group::GoTo, if artist { ph::MICROPHONE_STAGE } else { ph::VINYL_RECORD }, if artist { i18n::tr("Go to the artist") } else { i18n::tr("Go to the album") }, Message::OpenPin(p.clone())),
            MenuItem::new(Group::Library, ph::PUSH_PIN, i18n::tr("Unpin"), Message::TogglePin(p.kind, p.id.clone(), p.name.clone())).on(true),
        ];
        let kind = if artist { avoid::Kind::Artist } else { avoid::Kind::Album };
        let words = match (artist, avoided) {
            (true, true) => i18n::tr("Stop avoiding this artist"),
            (true, false) => i18n::tr("Avoid this artist"),
            (false, true) => i18n::tr("Stop avoiding this album"),
            (false, false) => i18n::tr("Avoid this album"),
        };
        let item = avoid::Item { kind, id: p.id.clone(), name: p.name.clone() };
        items.push(MenuItem::new(Group::Avoid, ph::PROHIBIT, words, Message::ToggleAvoid(item)).on(avoided));
        menu::for_song(items, vizamba_storage::is_local(&p.id))
    }

    /// Make something a place to drop a dragged song on: the playlist `id`, or the favourites.
    pub(super) fn song_place<'a>(&self, el: impl Into<Element<'a, Message>>, id: &str, name: &str) -> iced::widget::MouseArea<'a, Message> {
        let seen = probe::probe_with(el, self.note_place(id.to_string()));
        mouse_area(seen).on_enter(Message::HoverPlaylist(Some((id.to_string(), name.to_string())))).on_exit(Message::HoverPlaylist(None))
    }

    /// A playlist takes a dragged song, and has its right-click menu.
    pub(super) fn playlist_target<'a>(&self, el: impl Into<Element<'a, Message>>, id: &str, name: &str) -> Element<'a, Message> {
        self.song_place(el, id, name)
            .on_right_press(Message::LinkMenu(self.playlist_menu(id, name)))
            .into()
    }

    /// The button beside a song that could not be played: try it again.
    pub(super) fn retry_button(&self, entry: u64) -> Element<'_, Message> {
        tip(
            icon_button(ph::ARROW_CLOCKWISE, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::RetryEntry(entry)),
            i18n::tr("This song could not be played. Try it again"),
        )
    }
}
