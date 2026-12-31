//! Album, artist, playlist and library pages.

use iced::widget::column;

use super::*;

impl App {
    /// Where a playlist's own picture is kept.
    pub(super) fn playlist_file(&self, id: &str) -> std::path::PathBuf {
        let safe = download::safe_file_stem(id);
        self.playlist_dir.join(format!("{safe}.img"))
    }

    /// Read the pictures the user chose earlier.
    pub(super) fn load_playlist_images(&mut self) {
        let Ok(entries) = std::fs::read_dir(&self.playlist_dir) else { return };
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("img") {
                continue;
            }
            if let (Some(stem), Ok(bytes)) = (path.file_stem().and_then(|x| x.to_str()), std::fs::read(&path)) {
                self.playlist_images.insert(stem.to_string(), iced::widget::image::Handle::from_bytes(bytes));
            }
        }
    }

    /// The covers each playlist's generated picture is made of (from the local library).
    pub(super) fn rebuild_mosaics(&mut self) {
        let Some(lib) = self.library.clone() else { return };
        for p in &lib.playlists {
            let covers = mosaic::distinct_covers(p.song_ids.iter().map(|id| lib.song(id).and_then(|s| s.cover_art.as_deref())));
            self.playlist_mosaics.insert(p.playlist.id.clone(), covers);
            self.playlist_songs.insert(p.playlist.id.clone(), p.song_ids.iter().cloned().collect());
        }
    }

    /// A generated cover: one picture, a 2x2 grid, or a grid with a grid in its last square.
    /// Cut to `area`, with the corners as they are seen.
    fn mosaic_cut(&self, plan: &mosaic::Mosaic, area: Size, corners: iced::border::Radius) -> Element<'_, Message> {
        let half = Size::new(area.width / 2.0, area.height / 2.0);
        // The parts make one picture, so only its own corners are rounded. A mirrored window moves each part to the other
        // side, but not its corners.
        let none = iced::border::Radius::default();
        let c = collection_view::reading(corners);
        let only = |r: iced::border::Radius| collection_view::reading(r);
        let (top_first, top_last, foot_first, foot_last) = (only(none.top_left(c.top_left)), only(none.top_right(c.top_right)), only(none.bottom_left(c.bottom_left)), only(none.bottom_right(c.bottom_right)));
        let tile = |id: &str, s: Size, corners: iced::border::Radius| self.picture_cut(Some(id), s, corners);
        match plan {
            mosaic::Mosaic::Empty => self.placeholder_of(area, ph::PLAYLIST, corners),
            mosaic::Mosaic::Single(id) => tile(id, area, corners),
            mosaic::Mosaic::Grid([a, b, c, d]) => column![row![tile(a, half, top_first), tile(b, half, top_last)], row![tile(c, half, foot_first), tile(d, half, foot_last)]].into(),
            mosaic::Mosaic::Nested { big: [a, b, c], small: [d, e, f, g] } => {
                let quarter = Size::new(half.width / 2.0, half.height / 2.0);
                let last = column![row![tile(d, quarter, none), tile(e, quarter, none)], row![tile(f, quarter, none), tile(g, quarter, foot_last)]];
                column![row![tile(a, half, top_first), tile(b, half, top_last)], row![tile(c, half, foot_first), last]].into()
            }
        }
    }

    /// A playlist's picture: the one the user chose, else one made from its songs' covers.
    pub(super) fn playlist_picture(&self, id: &str, side: f32) -> Element<'_, Message> {
        self.playlist_picture_cut(id, Size::new(side, side), cover_radius(side).into())
    }

    pub(super) fn playlist_picture_cut(&self, id: &str, area: Size, corners: iced::border::Radius) -> Element<'_, Message> {
        if let Some(handle) = self.playlist_images.get(&download::safe_file_stem(id)) {
            return iced::widget::image(handle.clone()).width(Length::Fixed(area.width)).height(Length::Fixed(area.height)).content_fit(iced::ContentFit::Cover).border_radius(image_corners(corners)).into();
        }
        let covers = self.playlist_mosaics.get(id).map(Vec::as_slice).unwrap_or(&[]);
        self.mosaic_cut(&mosaic::plan(covers), area, corners)
    }

    /// One playlist, in the album page's shape: its head, then the songs with a search field above their right corner. A
    /// click on a song plays the playlist from there.
    pub(super) fn playlist_page_view<'a>(&'a self, page: &'a PlaylistPage) -> Element<'a, Message> {
        let p = &page.playlist;
        let accent = self.accent;
        let is_favourites = p.id == FAVOURITES_ID;
        let search = self.search_box(SearchBox::Playlist, &self.playlist_filter, i18n::tr("Search this playlist"), size::SEARCH_COMPACT_W);
        let list_head = row![label(i18n::tr("Songs")), Space::new().width(Length::Fill), search].align_y(Alignment::Center);

        let query = vizamba_storage::textmatch::fold(self.playlist_filter.trim());
        let playing_song = self.queue.current().and_then(|id| self.queue.meta(id).and_then(|m| m.id.clone()));
        let room = self.collection_room();
        let lead = room.lead(true);
        let (words, album) = room.widths(lead, 0.0);
        let mut list = column![].spacing(space::XS);
        let hits: Vec<(usize, &'a Song)> = page
            .songs
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                query.is_empty()
                    || holds(&s.title, &query)
                    || holds(s.artist.as_deref().unwrap_or(""), &query)
                    || holds(s.album.as_deref().unwrap_or(""), &query)
            })
            .collect();
        let shown = hits.len();
        let gap = motion::gap_row(self.gap_in(if is_favourites { ListId::Favourites } else { ListId::Playlist }), hits.iter().map(|(i, _)| *i));
        for (i, s) in hits {
            let current = playing_song.as_deref() == Some(s.id.as_str());
            let mut before: Vec<Element<'a, Message>> = Vec::new();
            if room.roomy() {
                before.push(card_index((i + 1).to_string(), current.then_some(accent)));
            }
            before.push(self.art(s.cover_art.as_deref(), size::SONG_COVER));
            before.push(container(clip::clip(column![self.song_title(s, if current { accent } else { pal().text_primary }, words), self.song_artist_line(s, room, words)])).width(Length::Fixed(words)).into());
            let card = SongCard {
                lead: before,
                lead_w: lead + words,
                rest: self.card_rest(s, room, Some(album)),
                actions: Some(self.song_actions(s, SongRef::Playlist(i), room)),
                actions_w: room.actions_w(),
                words: i18n::trf("Play “{}”", &[s.title.clone()]),
                play: Message::PlayPlaylistFrom(i),
                wash: self.card_wash(&s.id, current || self.menu_on_index(false, i)),
                height: size::SONG_CARD_H,
            };
            list = list.push(motion::gapped(
                motion::gap_of(gap, i),
                mouse_area(self.song_card(card)).on_right_press(Message::SongMenu(SongRef::Playlist(i))).on_enter(Message::HoverSong(Some(s.id.clone()))).on_exit(Message::HoverSongOff(s.id.clone())),
            ));
        }
        if shown == 0 {
            let songs = || self.empty_way(&i18n::upper(i18n::tr("Browse songs")), Message::Navigate(Nav::Songs));
            list = list.push(if !page.songs.is_empty() {
                let line = i18n::trf("No songs match “{}”.", &[(self.playlist_filter.trim()).to_string()]);
                let clear = self.empty_way(&i18n::upper(i18n::tr("Clear search")), Message::PlaylistFilter(String::new()));
                self.empty_compact(ph::MAGNIFYING_GLASS, i18n::tr("No matches"), &line, clear)
            } else if is_favourites {
                self.empty_state(ph::STAR, i18n::tr("No favourites yet"), i18n::tr("Star a song in the player bar, or in its menu, to add it here."), songs())
            } else {
                self.empty_state(ph::PLAYLIST, i18n::tr("This playlist is empty."), i18n::tr("Add songs from any song’s menu."), songs())
            });
        }
        let songs = column![list_head, list].spacing(space::S);
        match self.collection_shape() {
            // The head stands beside the scroll (`page_beside`); its notes come first here where they have no room under it.
            Some(collection_view::PageShape::Columns { gap, about_below, .. }) => {
                let notes = about_below.then(|| self.playlist_notes_view(page)).flatten();
                self.beside_head(column![].push(notes).push(songs).spacing(space::M).into(), gap)
            }
            _ => side_margins(column![self.collection_card(self.playlist_head(page))].push(self.playlist_notes_view(page)).push(songs).spacing(space::L).into()),
        }
    }

    /// A list beside a head that stays. (Most of the gap belongs to the scroll, so its bar lies on neither a card nor the
    /// cover in a mirrored window.)
    pub(super) fn beside_head<'a>(&self, songs: Element<'a, Message>, gap: f32) -> Element<'a, Message> {
        container(songs).padding(Padding { left: gap - space::XS, right: space::XL, ..Padding::ZERO }).into()
    }

    /// Is a song kept offline: on its own (a "song:" record) or with a kept album? And the words
    /// for its button's tooltip.
    pub(super) fn song_kept(&self, song_id: &str) -> (bool, String) {
        let own = format!("song:{song_id}");
        let with_album = self.offline.iter().any(|o| !o.id.starts_with("song:") && o.songs.iter().any(|(s, _)| s == song_id));
        match self.offline.iter().find(|o| o.id == own) {
            Some(_) if self.offline_ready.contains(song_id) => (true, i18n::tr("Kept offline. Click to let it go").to_string()),
            Some(_) => (true, i18n::tr("Downloading for offline…").to_string()),
            None if with_album => (true, i18n::tr("Kept offline with its album").to_string()),
            None => (false, i18n::tr("Keep offline").to_string()),
        }
    }

    pub(super) fn compact_page(&self) -> bool {
        bp::of(self.page_content_width()) == bp::Width::Compact
    }

    /// A song row's title: one line, shortened with "…" to its room, the whole title on hover.
    pub(super) fn song_title<'a>(&self, s: &Song, colour: Color, room: f32) -> Element<'a, Message> {
        let shown = fit(&s.title, room, ty::BODY);
        cut_tip(&s.title, &shown, text(shown.clone()).size(ty::BODY).color(colour).wrapping(iced::widget::text::Wrapping::None))
    }

    pub(super) fn song_artist_line(&self, s: &Song, list: ListRoom, room: f32) -> Element<'_, Message> {
        // Cut with "…" like the title, never mid-letter.
        if list.roomy() {
            return self.song_line(&s.id, self.song_credits(s), room, false);
        }
        let length = row_length(!self.song_credits(s).is_empty() || self.labelled(&s.id), s.duration.unwrap_or(0));
        let left = room - length.chars().map(em_of).sum::<f32>() * ty::CAPTION;
        if left - if self.labelled(&s.id) { self.local_mark_w(true) } else { 0.0 } < space::XXL {
            return self.song_line(&s.id, self.song_credits(s), room, true);
        }
        row![self.song_line(&s.id, self.song_credits(s), left, true), text(length).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None)].align_y(Alignment::Center).into()
    }

    /// The actions at the end of a song row: favourite, keep offline, add to a playlist.
    pub(super) fn song_actions(&self, s: &Song, menu: SongRef, room: ListRoom) -> Element<'_, Message> {
        let (kept, words) = self.song_kept(&s.id);
        let starred = self.favourites.contains(&s.id);
        if room.form != SongForm::Full {
            let hot = self.hover_song.as_deref() == Some(s.id.as_str()) || self.song_menu.as_ref().is_some_and(|(r, _)| self.song_id_of(r).as_deref() == Some(s.id.as_str()));
            let button: Element<'_, Message> = if hot || starred || kept {
                self.row_action(ph::DOTS_THREE, starred || kept, i18n::tr("Song menu"), Some(Message::SongMenu(menu)))
            } else {
                Space::new().width(Length::Fixed(size::TARGET)).height(Length::Fixed(size::TARGET)).into()
            };
            return container(button).width(Length::Fixed(size::TARGET)).into();
        }
        let reason = if self.avoided.has(avoid::Kind::Song, &s.id) {
            Some(i18n::tr("this song"))
        } else if s.album_id.as_deref().is_some_and(|a| self.avoided.has(avoid::Kind::Album, a)) {
            Some(i18n::tr("its album"))
        } else if s.artist_id.as_deref().is_some_and(|a| self.avoided.artist(a)) {
            Some(i18n::tr("its artist"))
        } else {
            None
        };
        let mark: Element<'_, Message> = match reason {
            Some(why) => tip(
                container(icon(ph::PROHIBIT, icon_size::S).color(pal().text_secondary)).center(Length::Fixed(size::TARGET)),
                &i18n::trf("Avoided: you avoid {}", &[(why).to_string()]),
            ),
            // Nothing avoided: no slot (the actions stay at the row's right end, and more room is left for the title).
            None => Space::new().width(Length::Fixed(0.0)).into(),
        };
        let hot = self.hover_song.as_deref() == Some(s.id.as_str()) || self.song_menu.as_ref().is_some_and(|(r, _)| self.song_id_of(r).as_deref() == Some(s.id.as_str()));
        let gap = || -> Element<'_, Message> { Space::new().width(Length::Fixed(size::TARGET)).height(Length::Fixed(size::TARGET)).into() };
        container(row![
            if hot || starred { self.row_action(
                ph::STAR,
                starred,
                if starred { i18n::tr("Remove from favourites") } else { i18n::tr("Add to favourites") },
                can_star(&s.id, self.server.is_some()).then(|| Message::ToggleFavouriteOf(s.id.clone())),
            ) } else { gap() },
            if (hot || kept) && !vizamba_storage::is_local(&s.id) { self.row_action(ph::DOWNLOAD_SIMPLE, kept, &words, self.server.is_some().then(|| Message::ToggleOfflineSong(Box::new(s.clone())))) } else { gap() },
            if hot { self.row_action(ph::LIST_PLUS, false, i18n::tr("Add to playlist"), Some(Message::OpenAddToPlaylist(s.id.clone(), s.title.clone()))) } else { gap() },
            mark,
        ]
        .spacing(space::XS))
        .width(Length::Fixed(size::ROW_ACTIONS_W - space::XS))
        .into()
    }

    /// Whether an album is kept offline, and the words for its button's tooltip.
    pub(super) fn offline_state(&self, id: &str) -> (bool, String) {
        match self.offline.iter().find(|o| o.id == id) {
            None => (false, i18n::tr("Keep offline").to_string()),
            Some(o) => match album_progress(o, &self.offline_ready) {
                (n, t) if n >= t => (true, i18n::tr("Available offline (click to remove)").to_string()),
                (n, t) => (true, i18n::trf("Downloading for offline: {}/{}", &[(n).to_string(), (t).to_string()])),
            },
        }
    }

    /// The songs of an artist page as a list (the first `limit` of them): a click plays the artist's songs from there.
    pub(super) fn artist_songs_list<'a>(&'a self, page: &'a ArtistPage, limit: usize, room: ListRoom) -> iced::widget::Column<'a, Message> {
        let accent = self.accent;
            let playing_song = self.queue.current().and_then(|id| self.queue.meta(id).and_then(|m| m.id.clone()));
            let lead = room.lead(true);
            let (words, album) = room.widths(lead, 0.0);
            let mut list = column![].spacing(space::XS);
            for (i, s) in page.songs.iter().enumerate().take(limit) {
                let current = playing_song.as_deref() == Some(s.id.as_str());
                let mut before: Vec<Element<'a, Message>> = Vec::new();
                if room.roomy() {
                    before.push(card_index((i + 1).to_string(), current.then_some(accent)));
                }
                before.push(self.art(s.cover_art.as_deref(), size::SONG_COVER));
                let mut names = column![self.song_title(s, if current { accent } else { pal().text_primary }, words)];
                if !room.roomy() {
                    names = names.push(text(mmss(s.duration.unwrap_or(0))).size(ty::CAPTION).color(pal().text_secondary));
                }
                before.push(container(clip::clip(names)).width(Length::Fixed(words)).into());
                let card = SongCard {
                    lead: before,
                    lead_w: lead + words,
                    rest: self.card_rest(s, room, Some(album)),
                    actions: Some(self.song_actions(s, SongRef::Plain(Box::new(s.clone())), room)),
                    actions_w: room.actions_w(),
                    words: i18n::trf("Play “{}”", &[s.title.clone()]),
                    play: Message::PlayArtistFrom(i),
                    wash: self.card_wash(&s.id, current || self.menu_on_plain(&s.id)),
                    height: size::SONG_CARD_H,
                };
                list = list.push(mouse_area(self.song_card(card)).on_right_press(Message::SongMenu(SongRef::Plain(Box::new(s.clone())))).on_enter(Message::HoverSong(Some(s.id.clone()))).on_exit(Message::HoverSongOff(s.id.clone())));
            }
        list
    }

    pub(super) fn backdrop_layer(&self) -> Element<'_, Message> {
        let shown = self.all_page.is_none() && self.album_page.is_none() && self.playlist_page.is_none();
        let home = shown && self.artist_page.is_none() && self.nav == Nav::Home && self.has_pages() && self.search.trim().is_empty() && !self.home_focus;
        if home && pal().gradients {
            return self.home_wash();
        }
        if pal().gradients {
            if let Some(colour) = self.collection_wash_colour() {
                return self.collection_wash(colour);
            }
        }
        if pal().gradients && self.profile_shown() {
            return self.profile_wash();
        }
        self.artist_picture_layer()
    }

    /// The colour of the gradient behind the top of an album or playlist page, or of an artist's in the same shape: its cover's
    /// (a playlist's own picture has none read from it, so its first song's cover), else the accent. None on another page.
    pub(super) fn collection_wash_colour(&self) -> Option<Color> {
        if self.all_page.is_some() {
            return None;
        }
        let cover = if let Some(d) = &self.album_page {
            d.album.cover_art.as_deref()
        } else if let Some(p) = &self.playlist_page {
            self.playlist_mosaics.get(&p.playlist.id).and_then(|m| m.first()).map(String::as_str)
        } else {
            self.artist_page.as_ref().filter(|_| self.artist_shape() == Some(artist_view::ArtistShape::Square))?.cover_art.as_deref()
        };
        Some(cover.and_then(|c| self.cover_accents.get(c)).copied().map_or(self.accent, on_theme))
    }

    /// The same flowing gradient as behind the top of Home, from the page's top edge past the album or playlist header.
    pub(super) fn collection_wash(&self, colour: Color) -> Element<'_, Message> {
        use collection_view::PageShape;
        let header = size::BACK_BTN + 2.0 * space::L + space::XS;
        let (body, scrolled) = match self.collection_shape() {
            // The head stays while the songs scroll, and so does the colour behind it.
            Some(PageShape::Columns { .. }) => (size::ALBUM_PAGE_COVER, 0.0),
            _ => (size::COLLECTION_CARD_H, self.page_scroll),
        };
        let height = header + body + 2.0 * space::L + space::XXL;
        self.wash_at(COLLECTION_WASH, colour, height, scrolled)
    }

    /// A flowing gradient `height` high at the top of the page, scrolling away with it.
    pub(super) fn wash(&self, key: u32, colour: Color, height: f32) -> Element<'_, Message> {
        self.wash_at(key, colour, height, self.page_scroll)
    }

    fn wash_at(&self, key: u32, colour: Color, height: f32, scrolled: f32) -> Element<'_, Message> {
        if scrolled >= height {
            return Space::new().into();
        }
        let base = pal().bg_base;
        let cap = flowfield::limit(base, pal().text_secondary, ui::theme::flowfield::WORDS);
        let field = flowfield::flowfield(key, colour, base, cap, height).fading(ui::theme::flowfield::HOME_FADE_FROM).moving(self.motion && self.animations);
        let moving = clip::clip(pin(field).y(-scrolled).width(Length::Fill).height(Length::Fill));
        container(moving).padding(stroke::HAIRLINE).width(Length::Fill).height(Length::Fill).into()
    }

    pub(super) fn home_wash(&self) -> Element<'_, Message> {
        let header = size::BACK_BTN + 2.0 * space::L + space::XS;
        let height = header + size::TARGET + space::M + size::CAROUSEL_LARGE + size::CAROUSEL_TEXT_H + space::XXL;
        self.wash(0, self.home_wash_colour(), height)
    }

    /// The colour of that gradient: the selected cover's in the classic albums (crossfading as the row slides), else the
    /// accent, which follows the song that is played.
    pub(super) fn home_wash_colour(&self) -> Color {
        let albums = self.home_albums();
        if self.home_albums != home::HomeAlbums::Classic || albums.is_empty() || !self.home_layout.order.contains(&home::HomeSection::Albums) {
            return self.accent;
        }
        // A cover that has no colour (yet) leaves the accent.
        let tint = |a: &Album| a.cover_art.as_ref().and_then(|c| self.cover_accents.get(c).copied()).unwrap_or(self.accent);
        let pos = self.carousel_pos[home::Carousel::Albums.index()];
        let k = (pos.floor().max(0.0) as usize).min(albums.len() - 1);
        let next = (k + 1).min(albums.len() - 1);
        on_theme(mix_colour(tint(albums[k]), tint(albums[next]), (pos - pos.floor()).clamp(0.0, 1.0)))
    }

    /// One album's songs, under or beside its head (`collection_view`), and what there is to say about its artist.
    /// A song plays the album from that song.
    pub(super) fn album_page_view<'a>(&'a self, d: &'a AlbumDetail) -> Element<'a, Message> {
        let a = &d.album;
        let accent = self.accent;
        let playing_song = self.queue.current().and_then(|id| self.queue.meta(id).and_then(|m| m.id.clone()));
        let several_discs = d.songs.iter().filter_map(|s| s.disc_number).max().unwrap_or(1) > 1;
        let search = self.search_box(SearchBox::AlbumPage, &self.album_filter, i18n::tr("Search this album"), size::SEARCH_COMPACT_W);
        let list_head = row![label(i18n::tr("Songs")), Space::new().width(Length::Fill), search].align_y(Alignment::Center);
        let query = vizamba_storage::textmatch::fold(self.album_filter.trim());
        let room = self.collection_room();
        let lead = room.lead(false);
        let (words, _) = room.widths(lead, 0.0);
        let mut list = column![].spacing(space::XS);
        let mut disc = 0;
        if !query.is_empty() && !d.songs.iter().any(|s| holds(&s.title, &query) || holds(s.artist.as_deref().unwrap_or(""), &query)) {
            let line = i18n::trf("No songs match “{}”.", &[(self.album_filter.trim()).to_string()]);
            let clear = self.empty_way(&i18n::upper(i18n::tr("Clear search")), Message::AlbumFilter(String::new()));
            list = list.push(self.empty_compact(ph::MAGNIFYING_GLASS, i18n::tr("No matches"), &line, clear));
        }
        for (i, s) in d.songs.iter().enumerate() {
            if !query.is_empty() && !(holds(&s.title, &query) || holds(s.artist.as_deref().unwrap_or(""), &query)) {
                continue;
            }
            if several_discs && s.disc_number.unwrap_or(1) != disc {
                disc = s.disc_number.unwrap_or(1);
                list = list.push(container(label(&i18n::trf("Disc {}", &[disc.to_string()]))).padding([space::S, space::S]));
            }
            let current = playing_song.as_deref() == Some(s.id.as_str());
            let artist_differs = s.artist.is_some() && s.artist != a.artist;
            let mut names = column![self.song_title(s, if current { accent } else { pal().text_primary }, words)];
            // A local song among a server's has its second line for the label, also with the album's own artist.
            if artist_differs || self.labelled(&s.id) {
                names = names.push(self.song_artist_line(s, room, words));
            } else if !room.roomy() {
                names = names.push(text(mmss(s.duration.unwrap_or(0))).size(ty::CAPTION).color(pal().text_secondary));
            }
            let mut before: Vec<Element<'a, Message>> = Vec::new();
            if room.roomy() {
                before.push(card_index(s.track.map_or_else(|| (i + 1).to_string(), |t| t.to_string()), current.then_some(accent)));
            }
            before.push(container(clip::clip(names)).width(Length::Fixed(words)).into());
            let card = SongCard {
                lead: before,
                lead_w: lead + words,
                // The album is the page itself: the length stays at the card's end.
                rest: self.card_rest(s, room, None),
                actions: Some(self.song_actions(s, SongRef::Album(i), room)),
                actions_w: room.actions_w(),
                words: i18n::trf("Play “{}”", &[s.title.clone()]),
                play: Message::PlayAlbumFrom(i),
                wash: self.card_wash(&s.id, current || self.menu_on_index(true, i)),
                height: size::SONG_CARD_SLIM_H,
            };
            list = list.push(mouse_area(self.song_card(card)).on_right_press(Message::SongMenu(SongRef::Album(i))).on_enter(Message::HoverSong(Some(s.id.clone()))).on_exit(Message::HoverSongOff(s.id.clone())));
        }
        let songs = column![list_head, list].spacing(space::S);
        match self.collection_shape() {
            // The head stands beside the scroll (`page_beside`).
            Some(collection_view::PageShape::Columns { gap, about_below, .. }) => {
                let songs = songs.push(about_below.then(|| self.artist_about_card(room.w)).flatten().map(|c| container(c).padding(Padding { top: space::M, ..Padding::ZERO })));
                self.beside_head(songs.into(), gap)
            }
            _ => side_margins(column![self.collection_card(self.album_head(d)), songs].push(self.artist_about_card(room.w)).spacing(space::L).into()),
        }
    }

    /// Album covers in as many columns as fit, growing a little to use the full width;
    /// long names are cut to fit. Click one to play it.
    /// Columns, tile side and gap of a tile grid (albums and playlists share it).
    pub(super) fn tile_geometry(&self) -> (usize, f32, f32) {
        tile_layout(self.page_content_width())
    }

    /// The Playlists page: the favourites and every playlist as a tile, like the albums page.
    pub(super) fn playlist_grid(&self) -> Element<'_, Message> {
        self.playlist_grid_of(true)
    }

    /// The tiles of `playlist_grid`, with or without the mixes (a profile counts and shows none).
    pub(super) fn playlist_grid_of(&self, mixes: bool) -> Element<'_, Message> {
        let (cols, tile, gap) = self.tile_geometry();
        struct Entry<'a> {
            title: String,
            detail: String,
            picture: Element<'a, Message>,
            open: Option<Message>,
            actions: Vec<Element<'a, Message>>,
            /// The playlist a dragged song can be dropped on.
            playlist: Option<(String, String)>,
            /// It fills itself from rules (a Navidrome smart playlist).
            smart: bool,
        }
        let mut entries: Vec<Entry<'_>> = Vec::new();
        entries.push(Entry {
            title: i18n::tr("Favourites").into(),
            detail: count(self.liked(), "song"),
            picture: self.favourites_tile(Size::new(tile, tile), cover_radius(tile).into()),
            open: Some(Message::OpenFavouritesPage),
            playlist: Some((FAVOURITES_ID.to_string(), i18n::tr("Favourites").into())),
            smart: false,
            actions: vec![
                self.cover_action(ph::PLAY, false, i18n::tr("Play favourites"), (self.liked() > 0).then_some(Message::PlayFavourites)),
                self.cover_action(ph::SHUFFLE, false, i18n::tr("Shuffle favourites"), (self.liked() > 0).then_some(Message::ShuffleFavourites)),
            ],
        });
        for p in self.playlists.iter().filter(|p| mixes || !vizamba_core::mixes::is_mix(p)) {
            let pinned = is_pinned(&self.pinned, sm::PinKind::Playlist, &p.id);
            let mut actions = vec![
                self.cover_action(ph::PLAY, false, i18n::tr("Play playlist"), Some(Message::OpenPlaylist(p.id.clone()))),
                self.cover_action(ph::SHUFFLE, false, i18n::tr("Shuffle playlist"), Some(Message::ShufflePlaylist(p.id.clone()))),
                self.cover_action(ph::PUSH_PIN, pinned, if pinned { i18n::tr("Unpin") } else { i18n::tr("Pin to the sidebar") }, Some(Message::TogglePin(sm::PinKind::Playlist, p.id.clone(), p.name.clone()))),
            ];
            if !vizamba_core::mixes::is_mix(p) {
                actions.push(self.cover_action(ph::TRASH, false, i18n::tr("Delete playlist"), Some(Message::AskDeletePlaylist(p.id.clone(), p.name.clone()))));
            }
            entries.push(Entry {
                title: p.name.clone(),
                detail: p.song_count.map(|n| count(n as usize, "song")).unwrap_or_default(),
                picture: self.marked_cover(self.playlist_picture(&p.id, tile), tile, &p.id),
                open: Some(Message::OpenPlaylistPage(p.id.clone())),
                playlist: Some((p.id.clone(), p.name.clone())),
                smart: self.is_smart(&p.id),
                actions,
            });
        }
        // A tile a song is being carried to shows its drop box, not its buttons.
        let carrying = self.song_drag.is_some() || self.qdrag.is_some();
        let mut grid = column![].spacing(space::L);
        let mut it = entries.into_iter().peekable();
        while it.peek().is_some() {
            let mut line = row![].spacing(gap);
            for e in it.by_ref().take(cols) {
                let target = e.playlist.clone();
                let hint = i18n::trf("Open {}", &[e.title.clone()]);
                let cover = veil::veil(button(column![
                            e.picture,
                            tile_words(&e.title, tile, {
                                // A playlist that fills itself carries its marker before the count.
                                let room = tile_words_room(tile) - if e.smart { icon_size::XS + space::XS } else { 0.0 };
                                let shown = fit(&e.detail, room, ty::CAPTION);
                                let words = cut_tip(&e.detail, &shown, text(shown.clone()).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None));
                                if e.smart {
                                    row![self.smart_marker(), words].spacing(space::XS).align_y(Alignment::Center).into()
                                } else {
                                    words
                                }
                            }),
                        ])
                        .width(Length::Fixed(tile))
                        .padding(0.0)
                        .style(bare_tile_button(pal().text_primary, pal().text_primary, cover_radius(tile)))
                        .on_press_maybe(e.open), alpha(self.accent, tint::HOVER)).rounded(cover_radius(tile));
                let shown: Element<'_, Message> = if carrying { cover.into() } else { self.with_cover_actions(cover, tile, e.actions) };
                let tile_view = tip(shown, &hint);
                line = line.push(match target {
                    Some((id, name)) if id == FAVOURITES_ID => self.song_place(tile_view, &id, &name).into(),
                    Some((id, name)) => self.playlist_target(tile_view, &id, &name),
                    None => tile_view,
                });
            }
            // A lone tile (a narrow page) sits in the middle, not at the left edge.
            grid = grid.push(if cols == 1 { Element::from(container(line).width(Length::Fill).center_x(Length::Fill)) } else { line.into() });
        }
        grid.into()
    }

    /// A grid of cards as wide as the page: `n` of them, each built by `card` with its number and its width.
    pub(super) fn card_grid<'a>(&self, n: usize, card: impl Fn(usize, f32) -> Element<'a, Message>) -> Element<'a, Message> {
        let w = self.page_content_width();
        let cols = grid_columns(w);
        let each = (w - (cols - 1) as f32 * space::M) / cols as f32;
        let lines = (0..n).step_by(cols).map(|from| row((from..n.min(from + cols)).map(|i| card(i, each))).spacing(space::M).into());
        column(lines).spacing(space::M).into()
    }

    /// Long lists are shown in pieces; this button adds the next one, a step under the last of the piece.
    pub(super) fn show_more(&self, shown: usize, total: usize, msg: Message) -> Element<'_, Message> {
        if shown < total {
            let button = text_button(i18n::trf("SHOW MORE ({} of {})", &[i18n::number(shown as u64), i18n::number(total as u64)]), self.accent, false).on_press(msg);
            container(button).padding(iced::Padding { top: space::M, ..iced::Padding::ZERO }).into()
        } else {
            Space::new().height(Length::Fixed(0.0)).into()
        }
    }

    pub(super) fn album_grid(&self, albums: &[Album]) -> Element<'_, Message> {
        self.album_grid_in(albums, self.page_content_width())
    }

    /// Artists as wide pictures.
    pub(super) fn artist_grid(&self, artists: &[vizamba_storage::model::Artist]) -> Element<'_, Message> {
        self.card_grid(artists.len(), |i, w| self.artist_card(&artists[i], w))
    }

    pub(super) fn artist_card(&self, a: &vizamba_storage::model::Artist, w: f32) -> Element<'_, Message> {
        let line = a.album_count.map(|n| count(n as usize, "album")).unwrap_or_default();
        let roomy = w >= size::GRID_MIN_W;
        // On a small picture the pin would take the name's room: it is on the artist's page.
        let picture = WidePicture { id: Some(&a.id), cover: a.cover_art.as_deref(), large: None, name: &a.name, line, open: Message::ShowArtist(a.id.clone(), a.name.clone()), pin: roomy, words: 1.0 };
        self.wide_picture(picture, w, if roomy { size::ARTIST_WIDE_H } else { size::ARTIST_SMALL_H }, None)
    }

    /// `album_grid` in a column `w` wide.
    pub(super) fn album_grid_in(&self, albums: &[Album], w: f32) -> Element<'_, Message> {
        let (cols, tile, gap) = tile_layout(w);
        let mut grid = column![].spacing(space::L);
        for chunk in albums.chunks(cols) {
            let mut line = row![].spacing(gap);
            for a in chunk {
                let (kept, kept_label) = self.offline_state(&a.id);
                let pinned = is_pinned(&self.pinned, sm::PinKind::Album, &a.id);
                let cover = veil::veil(button(column![
                    self.marked_cover(self.art(a.cover_art.as_deref(), tile), tile, &a.id),
                    tile_words(&a.name, tile, self.artist_line(self.album_credits(a), tile_words_room(tile))),
                ])
                .width(Length::Fixed(tile))
                .padding(0.0)
                .style(bare_tile_button(pal().text_primary, pal().text_primary, cover_radius(tile)))
                .on_press(Message::OpenAlbumPage(a.id.clone())), alpha(self.accent, tint::HOVER)).rounded(cover_radius(tile));
                let mut actions = vec![
                    self.cover_action(ph::PLAY, false, i18n::tr("Play album"), Some(Message::OpenAlbum(a.id.clone()))),
                    self.cover_action(ph::SHUFFLE, false, i18n::tr("Shuffle album"), Some(Message::ShuffleAlbum(a.id.clone()))),
                ];
                if !vizamba_storage::is_local(&a.id) {
                    actions.push(self.cover_action(
                        ph::DOWNLOAD_SIMPLE,
                        kept,
                        &kept_label,
                        self.server.is_some().then(|| Message::ToggleOffline(a.id.clone(), a.name.clone())),
                    ));
                }
                actions.push(self.cover_action(ph::PUSH_PIN, pinned, if pinned { i18n::tr("Unpin") } else { i18n::tr("Pin to the sidebar") }, Some(Message::TogglePin(sm::PinKind::Album, a.id.clone(), a.name.clone()))));
                line = line.push(tip(self.with_cover_actions(cover, tile, actions), &i18n::trf("Open {}", &[a.name.clone()])));
            }
            // A lone tile (a narrow page) sits in the middle, not at the left edge.
            grid = grid.push(if cols == 1 { Element::from(container(line).width(Length::Fill).center_x(Length::Fill)) } else { line.into() });
        }
        grid.into()
    }

    /// The one quiet line at the top of a library page, under the page's title: how many there are (never the title again).
    pub(super) fn page_note(&self, words: String) -> Element<'_, Message> {
        // As high as the lines that hold a button too (Albums' search, Radio's reload), so every list starts at one height.
        container(text(words).size(ty::CAPTION).color(pal().text_secondary)).height(Length::Fixed(size::TARGET)).align_y(Alignment::Center).into()
    }

    /// Artists, Albums and Songs pages, read from the local library.
    pub(super) fn library_page(&self) -> Element<'_, Message> {
        if self.nav == Nav::Playlists {
            let new = primary_button(i18n::tr("NEW PLAYLIST"), self.accent)
                .on_press(Message::OpenNewPlaylist(None));
            return column![
                row![new].push(self.smart_new_button().unwrap_or_else(|| Space::new().into())).spacing(space::M).align_y(Alignment::Center).wrap().vertical_spacing(space::XS),
                text(self.playlist_note.clone()).size(ty::CAPTION).color(pal().text_secondary),
                Space::new().height(Length::Fixed(space::M)),
                self.playlist_grid()
            ]
            // The page scrolls at its own edge, however wide the tiles are.
            .width(Length::Fill)
            .into();
        }
        let Some(lib) = &self.library else {
            return column![text(i18n::tr("Loading the library…")).size(ty::BODY).color(pal().text_secondary), self.loading_rows(LOADING_ROWS)].spacing(space::M).into();
        };
        if lib.counts.songs == 0 {
            // Without a server there is nothing to sync: the music comes from a folder.
            let (line, way) = if !self.has_server() {
                let choose = primary_button(i18n::tr("CHOOSE FOLDER"), self.accent).on_press(Message::ChooseLocalFolder);
                (i18n::tr("Choose the folder with your music to see your songs, albums and artists here.").to_string(), choose.into())
            } else if self.syncing {
                (self.library_status.clone(), self.sync_button())
            } else {
                (i18n::tr("Sync the library to see your songs, albums and artists here.").to_string(), self.sync_button())
            };
            return self.empty_state(ph::BOOKS, i18n::tr("The library is empty"), &line, Some(way));
        }
        let more = |shown: usize, total: usize, msg: Message| self.show_more(shown, total, msg);
        match self.nav {
            Nav::Artists => {
                let list = self.artist_grid(&lib.artists[..lib.artists.len().min(self.artists_shown)]);
                column![self.page_note(count(lib.artists.len(), "artist")), Space::new().height(Length::Fixed(space::M)), list, more(lib.artists.len().min(self.artists_shown), lib.artists.len(), Message::MoreArtists)].into()
            }
            Nav::Albums => {
                let shown: Vec<Album> = lib
                    .albums
                    .iter()
                    .filter(|a| self.artist_filter.as_ref().is_none_or(|(id, _)| a.artist_id.as_deref() == Some(id.as_str())))
                    .filter(|a| {
                        let q = vizamba_storage::textmatch::fold(self.albums_filter.trim());
                        q.is_empty() || holds(&a.name, &q) || holds(a.artist.as_deref().unwrap_or(""), &q)
                    })
                    .cloned()
                    .collect();
                let total = shown.len();
                // The page's title already says "Albums": this line says how many, or whose they are.
                let title = self.artist_filter.as_ref().map_or_else(|| count(total, "album"), |(_, name)| i18n::trf("Albums by {}", &[name.to_string()]));
                let page: Vec<Album> = shown.into_iter().take(self.albums_shown).collect();
                let head = row![self.page_note(title), Space::new().width(Length::Fill), self.search_box(SearchBox::Albums, &self.albums_filter, i18n::tr("Search albums"), size::SEARCH_COMPACT_W)]
                    .align_y(Alignment::Center);
                let body = if total == 0 && !self.albums_filter.trim().is_empty() {
                    let line = i18n::trf("Nothing found for “{}”.", &[self.albums_filter.trim().to_string()]);
                    let clear = self.empty_way(&i18n::upper(i18n::tr("Clear search")), Message::AlbumsFilter(String::new()));
                    self.empty_state(ph::MAGNIFYING_GLASS, i18n::tr("No matches"), &line, clear)
                } else {
                    self.album_grid(&page)
                };
                column![head, Space::new().height(Length::Fixed(space::M)), body, more(page.len(), total, Message::MoreAlbums)].spacing(space::XXS).into()
            }
            Nav::Songs => {
                let list = self.song_rows(lib.songs.iter().take(self.songs_shown), self.page_room());
                column![self.page_note(count(lib.songs.len(), "song")), Space::new().height(Length::Fixed(space::M)), list, more(lib.songs.len().min(self.songs_shown), lib.songs.len(), Message::MoreSongs)].into()
            }
            Nav::Genres => match &self.genre_filter {
                None => {
                    if lib.genres.is_empty() {
                        return self.empty_state(ph::TAG, i18n::tr("No genres"), i18n::tr("The songs on your server have no genre information."), self.sync_way());
                    }
                    let shown = lib.genres.len().min(self.albums_shown);
                    let covers = |name: &str| self.home_data.genre_covers.get(name).map_or(&[][..], Vec::as_slice);
                    let fans: Vec<Option<Vec<Option<Color>>>> = lib.genres[..shown].iter().map(|g| Some(covers(&g.name).iter().map(|c| self.cover_accents.get(c).copied()).collect())).collect();
                    let colours = home_view::spread_colours(&fans, grid_columns(self.page_content_width()));
                    let list = self.card_grid(shown, |i, w| {
                        let g = &lib.genres[i];
                        let name = if g.name.is_empty() { i18n::tr("Unknown").to_string() } else { g.name.clone() };
                        let mut covers: Vec<_> = covers(&g.name).iter().map(|c| self.covers.get(c).cloned()).collect();
                        let (front, colour) = colours[i];
                        match motion::fan::front(covers.len()) {
                            Some(place) if front < covers.len() => covers.swap(place, front),
                            Some(_) => {}
                            // None of its albums has a cover: a blank one.
                            None => covers.push(None),
                        }
                        let high = if w >= size::GRID_MIN_W { size::KIND_CARD_H } else { size::SHUFFLE_CARD_H };
                        let words = i18n::trf("Open {}", &[name.clone()]);
                        tip(self.shuffle_card(home_view::CardSpec { glyph: None, title: name, detail: count(g.song_count as usize, "song"), press: Some(Message::ShowGenre(Some(g.name.clone()))), shape: (w, high, false), covers, colour, look: home::HomeCards::Fanned }), &words)
                    });
                    column![self.page_note(count(lib.genres.len(), "genre")), Space::new().height(Length::Fixed(space::M)), list, more(shown, lib.genres.len(), Message::MoreAlbums)].width(Length::Fill).into()
                }
                Some(name) => {
                    let total = self.genre_albums.len();
                    let page: Vec<Album> = self.genre_albums.iter().take(self.albums_shown).cloned().collect();
                    let back = self.header_action(ph::caret_start(), i18n::tr("All genres"), Some(Message::ShowGenre(None)));
                    column![
                        row![back, label(i18n::tr("Genre"))].spacing(space::XS).align_y(Alignment::Center),
                        text(if name.is_empty() { i18n::tr("Unknown").to_string() } else { name.clone() }).size(ty::CAPTION).color(pal().text_secondary),
                        Space::new().height(Length::Fixed(space::M)),
                        self.album_grid(&page),
                        more(page.len(), total, Message::MoreAlbums)
                    ]
                    .spacing(space::XXS)
                    .into()
                }
            },
            _ => text(i18n::tr("Coming later.")).size(ty::BODY).color(pal().text_secondary).into(),
        }
    }
}
