//! Right-click menus and search fields.

use iced::widget::column;

use super::*;

/// May the stack `item` is in be rearranged? Not while either of the two is pinned: the layout refuses it, so no
/// menu offers it.
pub(super) fn stack_movable(layout: &layout::Layout, item: Item) -> bool {
    layout.stack_of(item).is_some_and(|s| !layout.is_pinned(s.host) && !layout.is_pinned(s.other))
}

/// The two menu rows of a stacked widget, where they can do something.
pub(super) fn stack_entries(layout: &layout::Layout, item: Item) -> Vec<menu::Item<Message>> {
    if !stack_movable(layout, item) {
        return Vec::new();
    }
    vec![
        menu::Item::new(menu::Group::Layout, ph::ARROWS_DOWN_UP, i18n::tr("Swap places in the stack"), Message::SwapStack(item)),
        menu::Item::new(menu::Group::Layout, ph::STACK_SIMPLE, i18n::tr("Unstack"), Message::Unstack(item)),
    ]
}

impl App {
    pub(super) fn context_menu(&self, at: Point, items: Vec<menu::Item<Message>>, close: Message) -> Element<'_, Message> {
        self.drew(Ghost::Menu { at, items: items.clone() });
        let (menu, menu_h) = self.menu_card(items);
        let menu = self.appear_sized(menu, Length::Fixed(size::MENU_W), Length::Fixed(menu_h));
        let (x, y) = menu::origin(at.x, at.y, size::MENU_W, menu_h, self.window.width, self.window.height, space::XS);
        // The pointer is the menu's while it is open, so no row or tooltip behind it answers.
        let backdrop = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill)).on_press(close.clone()).on_right_press(close).interaction(mouse::Interaction::Idle);
        stack![backdrop, container(menu).padding(Padding { left: x, top: y + self.popup_rise(), ..Padding::ZERO })].into()
    }

    /// A menu that has just closed, where it was, on its way out.
    pub(super) fn leaving_menu(&self, at: Point, items: &[menu::Item<Message>], since: Instant) -> Element<'_, Message> {
        let (menu, menu_h) = self.menu_card(items.to_vec());
        let (x, y) = menu::origin(at.x, at.y, size::MENU_W, menu_h, self.window.width, self.window.height, space::XS);
        // The same wrapper as the open menu's, so both have the same shape.
        let menu = veiled(menu, Color::TRANSPARENT, Length::Fixed(size::MENU_W), Length::Fixed(menu_h));
        container(motion::leave(since, pal().bg_base, menu)).padding(Padding { left: x, top: y, ..Padding::ZERO }).into()
    }

    /// A menu's card and its height.
    pub(super) fn menu_card(&self, items: Vec<menu::Item<Message>>) -> (Element<'_, Message>, f32) {
        let items: Vec<menu::Item<Message>> = items.into_iter().filter(|i| i.needs.is_none_or(|f| self.can(f))).collect();
        let groups = menu::arrange(items);
        let rows: usize = groups.iter().map(Vec::len).sum();
        let dividers = groups.len().saturating_sub(1);
        let pad_v = space::XXS + stroke::HAIRLINE;
        let room = self.window.height - 2.0 * space::XS - 2.0 * pad_v - dividers as f32 * size::MENU_DIVIDER_H;
        let row_h = (room / rows.max(1) as f32).clamp(size::TARGET, size::MENU_ROW_H).floor();
        let mut list = column![];
        for (n, group) in groups.into_iter().enumerate() {
            if n > 0 {
                list = list.push(container(hairline_h()).height(Length::Fixed(size::MENU_DIVIDER_H)).align_y(iced::alignment::Vertical::Center));
            }
            for item in group {
                list = list.push(self.menu_row(item, row_h));
            }
        }
        let margin = space::XS;
        let natural_h = rows as f32 * row_h + dividers as f32 * size::MENU_DIVIDER_H + 2.0 * pad_v;
        let menu_h = natural_h.min((self.window.height - 2.0 * margin).max(size::TARGET));
        let body: Element<'_, Message> = if natural_h > menu_h { themed_scroll(list, self.accent).height(Length::Fixed(menu_h - 2.0 * pad_v)).into() } else { list.into() };
        let menu = container(body).width(Length::Fixed(size::MENU_W)).padding(Padding { top: pad_v, bottom: pad_v, left: stroke::HAIRLINE, right: stroke::HAIRLINE }).style(|_| card_style());
        (menu.into(), menu_h)
    }

    /// The room for a name inside a menu row: the row's width less its padding, the icon column and
    /// the words around the name.
    pub(super) fn menu_label_w(&self) -> f32 {
        size::MENU_W - 2.0 * space::M - icon_size::S - space::S - size::MENU_LABEL_RESERVE
    }

    /// One row of a menu: its icon (accent while the thing is on) and words, or the rating stars.
    /// Whatever is chosen, the menu closes first.
    pub(super) fn menu_row(&self, item: menu::Item<Message>, row_h: f32) -> Element<'_, Message> {
        match item.action {
            menu::Action::Do(msg) => {
                let glyph = container(icon(item.icon, icon_size::S).color(if item.on { self.accent } else { pal().text_secondary }))
                    .width(Length::Fixed(icon_size::S))
                    .center_x(Length::Fixed(icon_size::S));
                // The words and the icon sit in the middle of the row's height.
                let content = container(row![glyph, text(item.label).size(ty::BODY)].spacing(space::S).align_y(Alignment::Center)).height(Length::Fill).align_y(iced::alignment::Vertical::Center);
                button(content)
                    .width(Length::Fill)
                    .height(Length::Fixed(row_h))
                    .padding([0.0, space::M])
                    .style(row_button(self.accent, false))
                    .on_press(Message::MenuChoose(Box::new(msg)))
                    .into()
            }
            menu::Action::Rate { song_id, current } => {
                // The stars are the star glyph again, so the row says "Rating" in words and has no
                // icon of its own (the Favourite row above it has the star).
                let mut stars = row![].align_y(Alignment::Center);
                for n in 1..=5u8 {
                    let colour = if n <= current { self.accent } else { pal().text_muted };
                    let set = Message::SetRating(song_id.clone(), menu::rating_after_press(current, n));
                    stars = stars.push(tip(
                        icon_box(ph::STAR, icon_size::S, size::TARGET).style(bare_button(colour, pal().text_primary)).on_press(Message::MenuChoose(Box::new(set))),
                        &if n == current { i18n::tr("Clear the rating").to_string() } else { i18n::trf("{} of 5", &[n.to_string()]) },
                    ));
                }
                // The word starts where the other rows' words start (after the icon column).
                let indent = Space::new().width(Length::Fixed(icon_size::S + space::S));
                let word_room = size::MENU_W - 2.0 * space::M - (icon_size::S + space::S) - 5.0 * size::TARGET - space::XS;
                container(row![indent, text(fit(item.label.as_ref(), word_room, ty::BODY)).size(ty::BODY).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::None), Space::new().width(Length::Fill), stars].align_y(Alignment::Center))
                    .width(Length::Fill)
                    .height(Length::Fixed(row_h))
                    .padding([0.0, space::M])
                    .align_y(iced::alignment::Vertical::Center)
                    .into()
            }
        }
    }

    /// The right-click menu of a Home section.
    pub(super) fn home_menu_view(&self, section: home::HomeSection) -> Element<'_, Message> {
        let pinned = self.home_layout.is_pinned(section);
        // The content of Home is only edited in focus mode: outside it the menu just opens it.
        let entries = if self.home_focus {
            vec![
                MenuItem::new(Group::Layout, ph::CROSSHAIR, i18n::tr("Focus out"), Message::HomeFocusDone).on(true),
                MenuItem::new(Group::Layout, ph::LOCK_SIMPLE, if pinned { i18n::tr("Unpin position") } else { i18n::tr("Pin position") }, Message::HomePin(section)).on(pinned),
                MenuItem::new(Group::Layout, ph::ARROW_COUNTER_CLOCKWISE, i18n::tr("Reset widgets to default"), Message::HomeReset),
                MenuItem::new(Group::Destructive, ph::X, i18n::tr("Delete"), Message::HomeDelete(section)),
            ]
        } else {
            vec![MenuItem::new(Group::Layout, ph::CROSSHAIR, i18n::tr("Focus in"), Message::HomeFocus)]
        };
        self.context_menu(self.home_menu_at, entries, Message::CloseHomeMenu)
    }

    /// THE search component: a small magnifier that opens a field when clicked; the clear icon sits
    /// inside the field (it empties it, or closes it when it is already empty).
    /// Home's library search is always open (and the long one); every other search is a magnifier that opens on a click.
    pub(super) fn search_always_open(&self, which: SearchBox) -> bool {
        which == SearchBox::Library && self.nav == Nav::Home
    }

    pub(super) fn search_box(&self, which: SearchBox, value: &str, placeholder: &str, width: f32) -> Element<'_, Message> {
        let always = self.search_always_open(which);
        let open = always || self.search_open[which.index()] || !value.is_empty();
        if !open {
            return tip(
                icon_button(ph::MAGNIFYING_GLASS, icon_size::S).style(ghost_button(if which == SearchBox::Library { self.header_ink() } else { pal().text_secondary }, pal().text_primary)).on_press(Message::SearchToggle(which)),
                i18n::tr("Search"),
            );
        }
        let on_input: fn(String) -> Message = match which {
            SearchBox::Library => Message::SearchInput,
            SearchBox::Playlist => Message::PlaylistFilter,
            SearchBox::Albums => Message::AlbumsFilter,
            SearchBox::AlbumPage => Message::AlbumFilter,
            SearchBox::Avoided => Message::AvoidedFilter,
        };
        let field = search_field(search_hint(placeholder, width), value, self.accent, on_input).id(iced::widget::Id::new(which.id())).width(Length::Fixed(width));
        // The clear button empties the field; when there is nothing to clear it closes the search (Home's stays open).
        let clear: Element<'_, Message> = if value.is_empty() && always {
            Space::new().into()
        } else {
            container(tip(
                icon_box(if value.is_empty() { ph::X } else { ph::BACKSPACE }, icon_size::XS, size::FIELD_H - 2.0 * stroke::HAIRLINE).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::SearchClear(which)),
                if value.is_empty() { i18n::tr("Close search") } else { i18n::tr("Clear search") },
            ))
            .width(Length::Fixed(width))
            .height(Length::Fixed(size::FIELD_H))
            // Inside the field's hairline, so the wash never covers its focus ring.
            .padding(stroke::HAIRLINE)
            .align_x(Alignment::End)
            .align_y(iced::alignment::Vertical::Center)
            .into()
        };
        let field: Element<'_, Message> = if which == SearchBox::Library { mouse_area(field).on_right_press(Message::FieldMenu(Field::Search)).into() } else { field.into() };
        stack![field, clear].into()
    }

    /// Where the focus mode card at this (fractional) position of the list is on screen.
    pub(super) fn focus_slot(&self, pos: f32) -> Option<Rectangle> {
        let r = self.middle_rect()?;
        let inset = 0.0;
        let tag = if self.edit { size::EDIT_TAG_H } else { 0.0 };
        let x = r.x + inset + space::XL;
        let y = r.y + inset + tag + size::PAGE_HEADER_H + space::XS + size::FOCUS_HINT_H + space::M + pos * (size::HOME_CARD_H + space::S);
        Some(Rectangle::new(Point::new(x, y), Size::new((r.width - 2.0 * inset - 2.0 * space::XL).max(0.0), size::HOME_CARD_H)))
    }

    /// The title at the top of the page: the album or playlist page says which section it is in,
    /// and search results are titled "Search" wherever they are shown.
    pub(super) fn page_title(&self) -> String {
        if let Some(kind) = self.all_page {
            let who = self.artist_page.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            return match kind {
                AllKind::SearchArtists => i18n::tr("Artists").to_string(),
                AllKind::SearchAlbums => i18n::tr("Albums").to_string(),
                AllKind::SearchSongs => i18n::tr("Songs").to_string(),
                AllKind::SearchLyrics => i18n::tr("Lyrics").to_string(),
                AllKind::RecentAlbums => i18n::tr("Recently added").to_string(),
                AllKind::ArtistAlbums => i18n::trf("Albums by {}", &[who]),
                AllKind::ArtistSongs => i18n::trf("Songs by {}", &[who]),
            };
        }
        if self.album_page.is_some() {
            return i18n::tr("Albums").to_string();
        }
        if self.playlist_page.is_some() {
            return i18n::tr("Playlists").to_string();
        }
        if self.artist_page.is_some() {
            return i18n::tr("Artists").to_string();
        }
        if self.nav != Nav::Settings && self.has_pages() && !self.search.trim().is_empty() {
            return i18n::tr("Search").to_string();
        }
        self.nav.name().to_string()
    }

    /// The mode label while Home's content is being arranged: which section is in focus.
    pub(super) fn focus_title(&self) -> String {
        i18n::trf("FOCUS MODE > {}", &[(i18n::upper(Item::Middle.name())).to_string()])
    }

    /// The right-click menu of a panel in Edit Mode.
    pub(super) fn panel_menu_view(&self, item: Item, at: Point) -> Element<'_, Message> {
        if self.home_focus {
            return self.context_menu(at, vec![MenuItem::new(Group::Layout, ph::CROSSHAIR, i18n::tr("Focus out"), Message::HomeFocusDone).on(true)], Message::ClosePanelMenu);
        }
        let mut entries: Vec<MenuItem> = Vec::new();
        // Focus mode arranges the content of the page, which only Home has.
        if item == Item::Middle && self.nav == Nav::Home && self.has_pages() {
            entries.push(MenuItem::new(Group::Layout, ph::CROSSHAIR, i18n::tr("Focus in"), Message::HomeFocus));
        }
        // (Any section in the layout can be pinned; one that is not there offers nothing.)
        if self.layout.can_pin(item) {
            let pinned = self.layout.is_pinned(item);
            entries.push(MenuItem::new(Group::Layout, ph::LOCK_SIMPLE, if pinned { i18n::tr("Unpin position") } else { i18n::tr("Pin position") }, Message::PanelPin(item)).on(pinned));
        }
        entries.extend(stack_entries(&self.layout, item));
        entries.push(MenuItem::new(Group::Layout, ph::ARROW_COUNTER_CLOCKWISE, i18n::tr("Reset layout to default"), Message::ResetLayout));
        entries.push(MenuItem::new(Group::Destructive, ph::X, i18n::tr("Delete"), Message::Delete(item)));
        self.context_menu(at, entries, Message::ClosePanelMenu)
    }

    /// Is the song menu open on this song (a plain list)? Its row keeps its emphasis then, even
    /// though the pointer is on the menu.
    pub(super) fn menu_on_plain(&self, id: &str) -> bool {
        self.song_menu.as_ref().is_some_and(|(r, _)| matches!(r, SongRef::Plain(_) | SongRef::Local(_)) && self.song_id_of(r).as_deref() == Some(id))
    }

    /// The library id of the song in the folder at this place of the Local music page.
    pub(super) fn local_row_id(&self, i: usize) -> Option<String> {
        self.local_songs.get(i).map(|s| vizamba_storage::local_song_id(&s.key))
    }

    /// The same for the song at this place of the open album (`album`) or playlist.
    /// The id of the song a menu reference points at (the queue and the player bar resolve through the queue).
    pub(super) fn song_id_of(&self, which: &SongRef) -> Option<String> {
        match which {
            SongRef::Playlist(i) => self.playlist_page.as_ref().and_then(|p| p.songs.get(*i)).map(|s| s.id.clone()),
            SongRef::Album(i) => self.album_page.as_ref().and_then(|d| d.songs.get(*i)).map(|s| s.id.clone()),
            SongRef::Plain(s) => Some(s.id.clone()),
            SongRef::Queue(i) => self.queue.id_at(*i).and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone()),
            SongRef::Current => self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone()),
            SongRef::Local(i) => self.local_row_id(*i),
        }
    }

    pub(super) fn menu_on_index(&self, album: bool, i: usize) -> bool {
        match &self.song_menu {
            Some((SongRef::Album(j), _)) => album && *j == i,
            Some((SongRef::Playlist(j), _)) => !album && *j == i,
            _ => false,
        }
    }

    pub(super) fn song_menu_view(&self, which: &SongRef, at: Point) -> Element<'_, Message> {
        let online = self.server.is_some();
        // The song the menu is on: from the list it was opened in, or from the library for the
        // queue and the player bar.
        let song_id = self.song_id_of(which);
        let song: Option<Song> = match which {
            SongRef::Playlist(i) => self.playlist_page.as_ref().and_then(|p| p.songs.get(*i)).cloned(),
            SongRef::Album(i) => self.album_page.as_ref().and_then(|d| d.songs.get(*i)).cloned(),
            SongRef::Plain(s) => Some((**s).clone()),
            SongRef::Queue(_) | SongRef::Current | SongRef::Local(_) => song_id.as_deref().and_then(|id| self.library.as_ref().and_then(|l| l.song(id)).cloned()),
        };
        // What can be done with a song needs the server, unless the song is this device's own.
        let usable = online || song_id.as_deref().is_some_and(vizamba_storage::is_local);
        let mut items: Vec<MenuItem> = Vec::new();

        // Play.
        match which {
            SongRef::Playlist(i) => {
                if self.playlist_page.as_ref().is_none_or(|p| p.songs.get(*i).is_none()) {
                    return Space::new().into();
                }
                items.push(MenuItem::new(Group::Play, ph::PLAY, i18n::tr("Play from here"), Message::PlayPlaylistFrom(*i)));
            }
            SongRef::Album(i) => {
                if self.album_page.as_ref().is_none_or(|d| d.songs.get(*i).is_none()) {
                    return Space::new().into();
                }
                items.push(MenuItem::new(Group::Play, ph::PLAY, i18n::tr("Play from here"), Message::PlayAlbumFrom(*i)));
            }
            SongRef::Plain(song) => items.push(MenuItem::new(Group::Play, ph::PLAY, i18n::tr("Play"), Message::PlaySong(song.clone()))),
            SongRef::Queue(i) => {
                if self.queue.id_at(*i).is_none() {
                    return Space::new().into();
                }
                items.push(MenuItem::new(Group::Play, ph::PLAY, i18n::tr("Play"), Message::PlayQueueAt(*i)));
            }
            SongRef::Current => {
                if self.queue.current().and_then(|id| self.queue.meta(id)).is_none() {
                    return Space::new().into();
                }
                items.push(MenuItem::new(Group::Play, ph::STOP_CIRCLE, i18n::tr("Stop after this song"), Message::ToggleStopAfter).on(self.stop_after));
            }
            SongRef::Local(i) => {
                if self.local_songs.get(*i).is_none() {
                    return Space::new().into();
                }
                items.push(MenuItem::new(Group::Play, ph::PLAY, i18n::tr("Play from here"), Message::PlayLocal(*i)));
            }
        }
        // A party's listener: only what the DJ allows (the song goes to the DJ's queue, or is suggested to the DJ).
        let party_level = self.party_level();
        if let (Some(level), Some(song), true) = (party_level, song.clone().or_else(|| if matches!(which, SongRef::Current) { self.playing_song() } else { None }), online) {
            match level {
                party_engine::Level::Add => items.push(MenuItem::new(Group::Play, ph::QUEUE, i18n::tr("Add to the DJ's queue"), Message::PartySync(party_engine::Msg::AddToDj(Box::new(song)))).server_only()),
                party_engine::Level::Suggest => items.push(MenuItem::new(Group::Play, ph::SHARE_NETWORK, i18n::tr("Suggest to the DJ"), Message::PartySync(party_engine::Msg::SuggestToDj(Box::new(song)))).server_only()),
                party_engine::Level::Nothing => {}
            }
        }
        // A song already in the queue does not need to be put there again.
        if let (Some(song), true, false, false, None) = (&song, usable, matches!(which, SongRef::Queue(_)), matches!(which, SongRef::Current), party_level) {
            items.push(MenuItem::new(Group::Play, ph::ARROW_ELBOW_DOWN_RIGHT, i18n::tr("Play next"), Message::PlayNext(Box::new(song.clone()))));
            items.push(MenuItem::new(Group::Play, ph::QUEUE, i18n::tr("Add to queue"), Message::AddToQueue(Box::new(song.clone()))));
        }
        // "Play on…", last of the Play group: this one song on another of the user's devices.
        if let (Some(chosen), true) = (song.clone().or_else(|| if matches!(which, SongRef::Current) { self.playing_song() } else { None }), self.can_use_devices()) {
            items.push(MenuItem::new(Group::Play, ph::DEVICES, i18n::tr("Play on…"), Message::Devices(devices_view::Msg::OpenFor(Box::new(chosen)))).server_only());
        }
        if let (Some(chosen), true) = (song.clone().or_else(|| if matches!(which, SongRef::Current) { self.playing_song() } else { None }), online && self.can_radio()) {
            items.push(discover_view::radio_item(discover_view::RadioFrom { kind: vizamba_core::discover::Seed::Song, id: chosen.id.clone(), name: chosen.title.clone(), seed: vec![chosen] }));
        }

        let playing = match which {
            SongRef::Current => true,
            SongRef::Queue(i) => self.player.is_some() && *i == self.playing_row(),
            _ => false,
        };
        if playing {
            let kind = self.output_id.as_ref().and_then(|id| self.prefs.outputs.get(id)).map(|o| o.kind).unwrap_or_default();
            items.push(MenuItem::new(Group::Play, devices_view::output_glyph(kind), i18n::tr("Sound output"), Message::Devices(devices_view::Msg::OpenOutputs)));
        }

        // Library.
        if let (Some(id), true) = (&song_id, usable) {
            let title = song.as_ref().map(|s| s.title.clone()).or_else(|| self.queue.current().and_then(|c| self.queue.meta(c)).map(|m| m.title.clone())).unwrap_or_default();
            let title = match which {
                SongRef::Queue(i) => self.queue.id_at(*i).and_then(|q| self.queue.meta(q)).map_or(title, |m| m.title.clone()),
                _ => title,
            };
            items.push(MenuItem::new(Group::Library, ph::LIST_PLUS, i18n::tr("Add to playlist"), Message::OpenAddToPlaylist(id.clone(), title)));
            let shareable = song.clone().or_else(|| if matches!(which, SongRef::Current) { self.playing_song() } else { None });
            if let (Some(song), true) = (shareable, self.can_suggest()) {
                items.push(MenuItem::new(Group::Library, ph::SHARE_NETWORK, i18n::tr("Suggest to someone"), Message::OpenSuggest(SuggestItem::Song(Box::new(song)))).server_only());
            }
            if let (Some(song), true) = (song.clone().or_else(|| if matches!(which, SongRef::Current) { self.playing_song() } else { None }), online) {
                items.push(discover_view::share_item(discover_view::ShareOf::Song(song.id.clone(), song.title.clone())));
            }
            let fav = self.favourites.contains(id);
            items.push(
                MenuItem::new(Group::Library, ph::STAR, if fav { i18n::tr("Remove from favourites") } else { i18n::tr("Add to favourites") }, Message::ToggleFavouriteOf(id.clone())).on(fav),
            );
        }
        if let (Some(song), true) = (&song, online) {
            let (kept, _) = self.song_kept(&song.id);
            items.push(
                MenuItem::new(
                    Group::Library,
                    if kept { ph::CLOUD_SLASH } else { ph::DOWNLOAD_SIMPLE },
                    if kept { i18n::tr("Stop keeping it offline") } else { i18n::tr("Keep offline") },
                    Message::ToggleOfflineSong(Box::new(song.clone())),
                )
                .on(kept)
                .server_only(),
            );
            items.push(MenuItem::rating(song.id.clone(), self.rating_of(&song.id, song.user_rating)));
        }

        // Go to.
        if let Some(song) = &song {
            if let (Some(album_id), Some(_)) = (&song.album_id, &song.album) {
                items.push(MenuItem::new(Group::GoTo, ph::VINYL_RECORD, i18n::tr("Go to the album"), Message::OpenAlbumPage(album_id.clone())));
            }
            let credits = self.song_credits(song);
            let several = credits.len() > 1;
            let shorten = |name: &str| fit(name, self.menu_label_w(), ty::BODY);
            for credit in &credits {
                let go = Message::ShowArtist(credit.id.clone().unwrap_or_default(), credit.name.clone());
                let words = if several { i18n::trf("Go to {}", &[shorten(&credit.name).to_string()]) } else { i18n::tr("Go to the artist").to_string() };
                items.push(MenuItem::new(Group::GoTo, ph::MICROPHONE_STAGE, words, go));
            }
        }
        match (which, &song) {
            (SongRef::Current, _) => items.push(MenuItem::new(Group::GoTo, ph::INFO, i18n::tr("Song info"), Message::OpenSongInfo)),
            (_, Some(song)) => items.push(MenuItem::new(Group::GoTo, ph::INFO, i18n::tr("Song info"), Message::OpenSongInfoFor(Box::new(song.clone())))),
            // A song the library does not know (a local file, or the library not loaded): its queue entry still has the facts.
            (SongRef::Queue(i), None) => items.push(MenuItem::new(Group::GoTo, ph::INFO, i18n::tr("Song info"), Message::OpenQueueSongInfo(*i))),
            _ => {}
        }

        // Avoid.
        if let Some(song) = &song {
            let shorten = |name: &str| fit(name, self.menu_label_w(), ty::BODY);
            let on = self.avoided.has(avoid::Kind::Song, &song.id);
            let item = avoid::Item { kind: avoid::Kind::Song, id: song.id.clone(), name: song.title.clone() };
            items.push(MenuItem::new(Group::Avoid, ph::PROHIBIT, if on { i18n::tr("Stop avoiding this song") } else { i18n::tr("Avoid this song") }, Message::ToggleAvoid(item)).on(on));
            let credits = self.song_credits(song);
            let several = credits.len() > 1;
            for credit in &credits {
                if let Some(artist_id) = &credit.id {
                    let on = self.avoided.artist(artist_id);
                    let item = avoid::Item { kind: avoid::Kind::Artist, id: artist_id.clone(), name: credit.name.clone() };
                    let words = match (on, several) {
                        (true, true) => i18n::trf("Stop avoiding {}", &[(shorten(&credit.name)).to_string()]),
                        (false, true) => i18n::trf("Avoid {}", &[shorten(&credit.name).to_string()]),
                        (true, false) => i18n::tr("Stop avoiding this artist").to_string(),
                        (false, false) => i18n::tr("Avoid this artist").to_string(),
                    };
                    items.push(MenuItem::new(Group::Avoid, ph::PROHIBIT, words, Message::ToggleAvoid(item)).on(on));
                }
            }
            if let (Some(album_id), Some(album)) = (&song.album_id, &song.album) {
                let on = self.avoided.has(avoid::Kind::Album, album_id);
                let item = avoid::Item { kind: avoid::Kind::Album, id: album_id.clone(), name: album.clone() };
                items.push(MenuItem::new(Group::Avoid, ph::PROHIBIT, if on { i18n::tr("Stop avoiding this album") } else { i18n::tr("Avoid this album") }, Message::ToggleAvoid(item)).on(on));
            }
        }

        // Destructive, last.
        match which {
            SongRef::Playlist(i) => {
                if let (Some(page), true) = (&self.playlist_page, online || self.playlist_page.as_ref().is_some_and(|p| vizamba_storage::is_local(&p.playlist.id))) {
                    if page.playlist.id != FAVOURITES_ID && !vizamba_core::mixes::is_mix(&page.playlist) && !self.is_smart(&page.playlist.id) {
                        let name = fit(&page.playlist.name, self.menu_label_w(), ty::BODY);
                        items.push(MenuItem::new(Group::Destructive, ph::X, i18n::trf("Remove from “{}”", &[(name).to_string()]), Message::RemoveFromPlaylist(*i)));
                    }
                }
            }
            SongRef::Queue(i) => {
                if let Some(id) = self.queue.id_at(*i) {
                    items.push(MenuItem::new(Group::Destructive, ph::X, i18n::tr("Remove from the queue"), Message::RemoveFromQueue(id)));
                }
            }
            _ => {}
        }
        // Opened from someone's row in the list of who is listening: they can be blocked there (Avoid group).
        if let (Some(user), SongRef::Plain(_)) = (&self.menu_user, which) {
            if self.can_invite(user) {
                items.push(MenuItem::new(Group::Library, ph::USERS_THREE, i18n::tr("Invite to party"), Message::PartyInviteUser(user.clone())));
            }
            if !user.eq_ignore_ascii_case(&self.server_user) {
                let blocked = self.activity_blocked.contains(user);
                items.push(MenuItem::new(Group::Avoid, ph::PROHIBIT, if blocked { i18n::trf("Unblock {}", &[user.clone()]) } else { i18n::trf("Block {}", &[user.clone()]) }, Message::BlockUser(user.clone(), !blocked)).on(blocked));
            }
        }
        let items = menu::for_song(items, song_id.as_deref().is_some_and(vizamba_storage::is_local));
        self.context_menu(at, items, Message::CloseSongMenu)
    }

    /// The rating the user gave a song (0 when none): what was chosen in this session first, then
    /// what the song carries.
    pub(super) fn rating_of(&self, song_id: &str, own: Option<u8>) -> u8 {
        self.ratings.get(song_id).copied().or(own).or_else(|| self.library.as_ref().and_then(|l| l.song(song_id)).and_then(|s| s.user_rating)).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stack_with_a_pinned_widget_offers_neither_swap_nor_unstack() {
        let mut l = layout::Layout::default();
        l.add(Item::Equalizer);
        l.add(Item::Visualizer);
        assert!(l.stack(Item::Visualizer, Item::Equalizer, false));
        assert_eq!(stack_entries(&l, Item::Equalizer).len(), 2);
        assert!(l.toggle_pin(Item::Visualizer));
        for item in [Item::Equalizer, Item::Visualizer] {
            assert!(stack_entries(&l, item).is_empty(), "{item:?}");
        }
        assert!(stack_entries(&l, Item::Sidebar).is_empty(), "not stacked at all");
    }
}
