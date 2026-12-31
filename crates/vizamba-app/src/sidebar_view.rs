//! The sidebar and the middle page.

use iced::widget::column;

use super::*;

impl App {
    pub(super) fn sidebar_compact(&self) -> bool {
        self.layout.panel_w(Item::Sidebar) < size::SIDEBAR_MIN_W
    }

    pub(super) fn pin_cover_id(&self, p: &sm::Pin) -> Option<String> {
        let lib = self.library.as_ref()?;
        match p.kind {
            sm::PinKind::Album => lib.album(&p.id).and_then(|a| a.cover_art.clone()),
            sm::PinKind::Artist => lib.artists.iter().find(|a| a.id == p.id).and_then(|a| a.cover_art.clone()),
            sm::PinKind::Playlist => None,
        }
    }

    pub(super) fn playlist_name(&self, id: &str) -> String {
        self.library.as_ref().and_then(|l| l.playlists.iter().find(|p| p.playlist.id == id)).map(|p| p.playlist.name.clone()).unwrap_or_default()
    }

    pub(super) fn is_playing_source(&self, kind: sm::PinKind, id: &str) -> bool {
        self.play_source.as_ref().is_some_and(|s| s.kind == kind && s.id == id) && self.player.is_some()
    }

    pub(super) fn pin_cover(&self, p: &sm::Pin, side: f32) -> Element<'_, Message> {
        match p.kind {
            sm::PinKind::Playlist => self.playlist_picture(&p.id, side),
            sm::PinKind::Album => {
                let cover = self.pin_cover_id(p);
                self.art(cover.as_deref(), side)
            }
            sm::PinKind::Artist => {
                let cover = self.pin_cover_id(p);
                if cover.as_deref().is_some_and(|c| self.covers.contains_key(c)) {
                    self.art(cover.as_deref(), side)
                } else {
                    self.placeholder_cover(side, ph::USER)
                }
            }
        }
    }

    pub(super) fn sidebar(&self) -> Element<'_, Message> {
        use iced::widget::tooltip::Position;
        let compact = self.sidebar_compact();
        let side = size::SIDEBAR_COVER;
        let text_w = (self.layout.panel_w(Item::Sidebar) - 2.0 * space::XS - 2.0 * space::M - side - space::S).max(0.0);
        let inks = namebox::place_inks(pal().bg_raised, self.accent);
        let mut items = column![].spacing(space::XXS);
        for n in self.nav_shown() {
            let active = self.nav == n;
            let content: Element<'_, Message> = if compact {
                container(icon(n.icon(), icon_size::M)).center_x(Length::Fill).into()
            } else {
                {
                    let room = (self.layout.panel_w(Item::Sidebar) - 2.0 * space::XS - 2.0 * space::M - icon_size::M - space::S).max(0.0);
                    let shown = name_words(n.name(), room, 0.0, name_width);
                    row![icon(n.icon(), icon_size::M), Space::new().width(Length::Fixed(space::S)), cut_tip(n.name(), &shown, text(shown.clone()).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None))].align_y(Alignment::Center).into()
                }
            };
            let entry = button(content)
                .width(Length::Fill)
                .padding(if compact { [space::S, 0.0] } else { [space::S, space::M] })
                .on_press(Message::Navigate(n));
            let entry = if active { entry.style(place_button(inks.words)) } else { entry.style(nav_button(self.accent, false)) };
            items = items.push(if compact { tip_at(entry, n.name(), Position::Right) } else { entry.into() });
        }
        let mut pins = column![].spacing(0.0);
        // What is closed is not built at all, except while it closes (the pins past the first few slide in and away).
        let closing = self.pins_shut.is_some_and(|since| since.elapsed() < motion::PAGE);
        let mut extra = column![].spacing(0.0);
        let shown = if self.pins_open || closing || self.pinned.len() <= size::PINS_SHOWN { self.pinned.len() } else { size::PINS_SHOWN };
        for (idx, p) in self.pinned.iter().enumerate().take(shown) {
            let kind = match p.kind {
                sm::PinKind::Artist => i18n::tr("Artist"),
                sm::PinKind::Album => i18n::tr("Album"),
                sm::PinKind::Playlist => i18n::tr("Playlist"),
            };
            let cover = self.pin_cover(p, side);
            let playing = self.is_playing_source(p.kind, &p.id);
            let content: Element<'_, Message> = if compact {
                container(cover).center_x(Length::Fill).into()
            } else {
                let shown = name_words(&p.name, text_w, 0.0, name_width);
                row![
                    cover,
                    Space::new().width(Length::Fixed(space::S)),
                    column![
                        cut_tip(&p.name, &shown, text(shown.clone()).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None)),
                        if playing {
                            Element::from(row![icon(ph::PLAY, icon_size::XS).color(self.accent), text(i18n::tr("Playing")).size(ty::CAPTION).color(self.accent)].spacing(space::XXS).align_y(Alignment::Center))
                        } else {
                            text(kind).size(ty::CAPTION).color(pal().text_secondary).into()
                        }
                    ]
                    .spacing(0.0),
                ]
                .align_y(Alignment::Center)
                .into()
            };
            let entry = button(content)
                .width(Length::Fill)
                .padding(if compact { [space::XXS, 0.0] } else { [space::XS, space::M] })
                .style(nav_button(self.accent, playing))
                .on_press(Message::OpenPin(p.clone()));
            let entry: Element<'_, Message> = if compact { tip_at(entry, &format!("{} · {}", p.name, if playing { i18n::tr("Playing") } else { kind }), Position::Right) } else { entry.into() };
            // A pinned playlist takes a dragged song.
            let entry = if p.kind == sm::PinKind::Playlist {
                self.playlist_target(entry, &p.id, &p.name)
            } else {
                // Every pin can be taken off the sidebar, also one whose album or artist has left the library.
                mouse_area(entry).on_right_press(Message::LinkMenu(self.pin_menu(p))).into()
            };
            // Any pin can be dragged to another place in the list: where the pointer is says where it would land.
            let entry = probe::probe_with(entry, self.note_place(format!("pin:{idx}")));
            let entry = mouse_area(entry).on_enter(Message::HoverPin(Some(idx))).on_exit(Message::HoverPin(None));
            if idx < size::PINS_SHOWN {
                pins = pins.push(entry);
            } else {
                extra = extra.push(entry);
            }
        }
        if self.pinned.len() > size::PINS_SHOWN {
            pins = pins.push(motion::reveal(self.pins_open, extra));
        }
        // While a song is dragged the pinned part is always there (a place to drop it, which pins its album).
        let dragging_song = self.song_drag.is_some() || self.qdrag.is_some();
        let pinned_block: Element<'_, Message> = if self.pinned.is_empty() && !dragging_song {
            Space::new().height(Length::Fixed(0.0)).into()
        } else {
            let heading: Element<'_, Message> = if compact {
                container(hairline_h()).padding([space::M, space::M]).into()
            } else {
                container(row![icon(ph::PUSH_PIN, icon_size::XS).color(pal().text_muted), label(i18n::tr("Pinned"))].spacing(space::XS).align_y(Alignment::Center)).padding([space::L, space::L]).into()
            };
            let mut area = column![heading, container(pins).padding([0.0, space::XS])];
            if self.pinned.len() > size::PINS_SHOWN {
                let (glyph, words) = if self.pins_open { (ph::CARET_UP, i18n::tr("Show fewer pinned items").to_string()) } else { (ph::CARET_DOWN, i18n::trf("Show all {} pinned items", &[self.pinned.len().to_string()])) };
                let more = tip(icon_button(glyph, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::TogglePins), &words);
                // Centred across the navigation's width, whether it shows names or only icons.
                let placed = container(more).padding([space::XS, 0.0]).center_x(Length::Fill);
                area = area.push(placed);
            }
            if dragging_song {
                // The empty space under the pins takes the drop too.
                area = area.push(Space::new().height(Length::Fixed(size::PIN_DROP_H)));
            }
            let seen = probe::probe_with(area, self.note_place("__pins".to_string()));
            mouse_area(seen).on_enter(Message::HoverPins(true)).on_exit(Message::HoverPins(false)).into()
        };
        let edit_button: Element<'_, Message> = if self.layout.has(Item::Middle) { Space::new().into() } else { self.edit_layout_button() };
        let header: Element<'_, Message> = if compact {
            // With the own title bar the logo lives there; without it, it stays at the top of this widget.
            let mut col = column![].spacing(space::XS).align_x(Alignment::Center);
            if !self.custom_title {
                col = col.push(self.logo_link(size::LOGO_SYMBOL_H, true));
            }
            if !self.layout.has(Item::Middle) {
                col = col.push(edit_button);
            }
            container(col).center_x(Length::Fill).padding([if self.custom_title { space::XS } else { space::L }, 0.0]).into()
        } else {
            let mut line = row![].align_y(Alignment::Center);
            if !self.custom_title {
                line = line.push(self.logo_link(size::LOGO_BAR_H, false));
            }
            container(line.push(Space::new().width(Length::Fill)).push(edit_button)).padding([if self.custom_title { space::XS } else { space::L }, space::L]).into()
        };
        // The current page's row: the items are the first child of the first block of the column below.
        let current = self.nav_shown().iter().position(|n| *n == self.nav).map(|i| vec![0, 0, i]);
        // The list ends with the room of the fade, so its last item can slide out from under it.
        let list = column![container(items).padding([0.0, space::XS]), pinned_block, Space::new().height(Length::Fixed(size::NAV_FADE_H))];
        let body = fading_scroll(motion::sliding_place(list, current, namebox::Look { inks, dot: self.accent, corners: pal().soft.into() }));
        container(column![header, body]).width(Length::Fill).height(Length::Fill).into()
    }

    /// Which page the Page widget shows, for its arrival. Typing in a search, scrolling, a list loading and a sync are the
    /// same page, and so is another settings page: there only the page beside the categories comes in (`settings_page`).
    pub(super) fn page_key(&self) -> u64 {
        motion::key((
            self.nav,
            self.all_page,
            self.album_page.as_ref().map(|d| &d.album.id),
            self.playlist_page.as_ref().map(|p| &p.playlist.id),
            self.artist_page.as_ref().map(|a| (&a.id, &a.name)),
            &self.artist_filter,
            &self.genre_filter,
            (self.nav == Nav::Profile).then_some((&self.viewed_user, self.people_page)),
        ))
    }

    pub(super) fn middle(&self) -> Element<'_, Message> {
        // The Home page lets its albums box run to the edges, so it handles its own margins.
        let home_page = self.all_page.is_none() && self.album_page.is_none() && self.playlist_page.is_none() && self.artist_page.is_none() && self.nav == Nav::Home && self.has_pages() && self.search.trim().is_empty();
        // So do an artist page, whose picture lies across it, and album and playlist pages, whose wash does.
        let across = self.all_page.is_none() && (self.album_page.is_some() || self.playlist_page.is_some() || self.artist_page.is_some());
        let side = if home_page || across { 0.0 } else { space::XL };
        // The list of settings categories stands beside the scroll, which starts at the page's words.
        let settings = self.nav == Nav::Settings && self.all_page.is_none() && !across;
        // So does the head of an album page with two columns.
        let head = if settings { None } else { self.page_beside() };
        let has_beside = settings || head.is_some();
        let left = if has_beside { 0.0 } else { side };
        let mut content = column![].spacing(space::XL).padding(Padding { top: space::XS, bottom: size::SCROLL_END_PAD + self.look_float_room(), left, right: side });
        if self.edit && !self.home_focus && !self.edit_tip_seen {
            content = content.push(container(self.quick_tip()).padding(Padding { left: if has_beside { 0.0 } else { space::XL - side }, right: space::XL - side, ..Padding::ZERO }));
        }

        if let Some(kind) = self.all_page {
            content = content.push(self.all_page_view(kind));
        } else if let Some(d) = &self.album_page {
            content = content.push(self.album_page_view(d));
        } else if let Some(p) = &self.playlist_page {
            content = content.push(self.playlist_page_view(p));
        } else if let Some(a) = &self.artist_page {
            content = content.push(self.artist_page_view(a));
        } else if self.nav == Nav::Radio {
            content = content.push(self.radio_page());
        } else if self.nav == Nav::Local {
            content = content.push(self.local_page());
        } else if self.nav == Nav::Profile {
            content = content.push(self.profile_page());
        } else if self.nav != Nav::Settings && self.has_pages() && !self.search.trim().is_empty() {
            content = content.push(self.search_page());
        } else if self.nav == Nav::Settings {
            content = content.push(self.settings_page());
        } else if self.nav == Nav::Home && self.has_pages() {
            content = content.push(self.home_page());
        } else if self.has_pages() && self.nav != Nav::Home {
            content = content.push(self.library_page());
        } else {
            content = content.push(self.empty_state(ph::PLUGS_CONNECTED, i18n::tr("Not connected to a server."), i18n::tr("Your library shows here once you connect."), self.empty_way(i18n::tr("CONNECT A SERVER"), Message::OpenServerSettings)));
        }

        let own_search = self.playlist_page.is_some() || self.album_page.is_some() || self.nav == Nav::Albums;
        let has_search = !self.edit && !self.home_focus && self.has_pages() && self.nav != Nav::Settings && self.nav != Nav::Local && self.nav != Nav::Radio && self.nav != Nav::Profile && !own_search;
        let search_w = (self.page_width() - 2.0 * space::XL - size::HEADER_RESERVED_W).clamp(size::SEARCH_MIN_W, if self.nav == Nav::Home { size::SEARCH_HOME_W } else { size::SEARCH_COMPACT_W });
        // A search that is only its magnifier takes a button's room, so the title is not cut while there is space.
        let search_open = self.search_always_open(SearchBox::Library) || self.search_open[SearchBox::Library.index()] || !self.search.is_empty();
        let reserved = if has_search { (if search_open { search_w } else { size::TARGET }) + space::M } else { 0.0 } + size::TARGET + space::M + if self.back_t > 0.0 { size::BACK_BTN + space::M } else { 0.0 };
        let title_room = (self.page_width() - 2.0 * space::XL - reserved).max(size::BACK_BTN);
        let full_title = self.page_title().to_string();
        let named = self.album_page.is_some() || self.playlist_page.is_some() || self.artist_page.is_some() || ((self.viewed_user.is_some() || self.people_page.is_some()) && self.nav == Nav::Profile);
        let (word_size, word_colour) = if named && self.all_page.is_none() { (ty::SUBTITLE, self.header_ink()) } else { (ty::DISPLAY, pal().text_primary) };
        // A title too long for its room is set one step smaller before it is cut (as a settings page's name is).
        let word_size = if word_size == ty::DISPLAY && fit(&full_title, title_room, word_size) != full_title { ty::TITLE } else { word_size };
        let shown_title = fit(&full_title, title_room, word_size);
        let title = cut_tip(&full_title, &shown_title, text(shown_title.clone()).size(word_size).color(word_colour).font(title_font()).wrapping(iced::widget::text::Wrapping::None));
        let title: Element<'_, Message> = if self.edit {
            // In edit mode the title is the page's grab handle.
            mouse_area(title)
                .on_press(Message::Grab(Item::Middle))
                .on_right_press(Message::PanelMenu(Item::Middle))
                .interaction(if self.drag.is_some() { mouse::Interaction::Grabbing } else { mouse::Interaction::Grab })
                .into()
        } else {
            title
        };
        // When a page opens on top, the back arrow comes in from the left and pushes the title
        // (whatever it is: Home, Albums, Playlists...) over to the right.
        let slide = ease_in_out(self.back_t);
        let room = size::BACK_BTN + space::M;
        let title = container(title).height(Length::Fixed(size::BACK_BTN)).align_y(Alignment::Center);
        let mut layers: Vec<Element<'_, Message>> = vec![pin(title).x(slide * room).width(Length::Fill).height(Length::Fill).into()];
        if self.back_t > 0.0 {
            let back = tip_at(
                icon_box(ph::caret_start(), icon_size::L, size::BACK_BTN).style(ghost_button(self.header_ink(), pal().text_primary)).on_press(Message::GoBack),
                &self.keyed(i18n::tr("Back"), Action::Back),
                iced::widget::tooltip::Position::Bottom,
            );
            layers.push(pin(back).x(-(1.0 - slide) * room).width(Length::Fill).height(Length::Fill).into());
        }
        let title_area = clip::clip(stack(layers).width(Length::Fill).height(Length::Fixed(size::BACK_BTN)));
        let mut header = row![title_area].spacing(space::M).align_y(Alignment::Center).padding([space::L, space::XL]);
        // (The playlist page and the albums list have a search of their own.)
        if has_search {
            header = header.push(self.search_box(SearchBox::Library, &self.search, i18n::tr("Search artists, albums, songs"), search_w));
        }
        if self.home_focus && !self.edit && self.nav == Nav::Home {
            if bp::of(self.page_content_width()) != bp::Width::Compact {
                header = header.push(text(self.focus_title()).size(ty::BODY).font(body_bold()).color(self.accent).wrapping(iced::widget::text::Wrapping::None));
            }
            header = header.push(edit_words(i18n::tr("INFO"), self.accent, false).on_press(Message::OpenPopup(Popup::Info)));
            header = header.push(edit_words(i18n::tr("DONE"), self.accent, true).on_press(Message::HomeFocusDone));
        } else if !self.edit {
            // (In Edit Mode the edit bar has Done, and the top-right corner holds Delete.)
            header = header.push(self.edit_layout_button());
        }

        let content = motion::appear(self.page_key(), pal().bg_base, content).settled().length(motion::PAGE);
        let body: Element<'_, Message> = scrollable(content)
            .id(page_scroll_id())
            .on_scroll(|viewport| Message::PageScrolled(viewport.absolute_offset().y))
            .style(scroll_style(self.accent))
            .direction(thin_scrollbar())
            .height(Length::Fill)
            .into();
        // (Always a row, so the scroll keeps its place in the tree from page to page.)
        let beside: Element<'_, Message> = if settings { self.settings_list() } else { head.unwrap_or_else(|| Space::new().into()) };
        let beside = motion::appear(self.page_key(), pal().bg_base, beside).settled().length(motion::PAGE);
        let body = row![beside, body].height(Length::Fill);
        // (Always a stack, for the same reason.)
        let body: Element<'_, Message> = stack![body].push(self.page_strip()).height(Length::Fill).into();
        // In Edit Mode the page can be grabbed anywhere, except Home whose section cards need clicks.
        let cards_shown = self.nav == Nav::Home && self.has_pages() && self.album_page.is_none() && self.playlist_page.is_none() && self.artist_page.is_none();
        // On Home the grab area sits underneath the sections, so their own right-click menus work
        // on top of it and everything in between can still be dragged.
        let body = if self.edit && cards_shown {
            stack![self.grab_overlay(Item::Middle), body].into()
        } else if self.edit {
            stack![body, self.grab_overlay(Item::Middle)].into()
        } else {
            body
        };
        let body = match self.look_float() {
            Some(float) => stack![body, float].into(),
            None => body,
        };

        // In Edit Mode the whole header, not just the title, picks the page up.
        let header: Element<'_, Message> = if self.edit {
            mouse_area(header)
                .on_press(Message::Grab(Item::Middle))
                .on_right_press(Message::PanelMenu(Item::Middle))
                .interaction(if self.home_focus { mouse::Interaction::Idle } else if self.layout.is_pinned(Item::Middle) || self.drag.is_none() { mouse::Interaction::Grab } else { mouse::Interaction::Grabbing })
                .into()
        } else {
            header.into()
        };
        // (Always a stack, with or without a picture under the page, so the page's widgets keep their state.)
        let page = container(column![header, body]).width(Length::Fill).height(Length::Fill);
        stack![page].push_under(self.backdrop_layer()).width(Length::Fill).height(Length::Fill).into()
    }

    /// Short reminder shown at the top of the page the first time Edit Mode is used; afterwards Info says it.
    pub(super) fn quick_tip(&self) -> Element<'_, Message> {
        let accent = self.accent;
        container(
            column![
                text(i18n::tr(TIP_MOVE))
                    .size(ty::BODY)
                    .color(pal().text_primary),
                text(i18n::tr(TIP_STACK)).size(ty::CAPTION).color(pal().text_secondary),
                text(i18n::trf("Keys: {} select, Shift + key moves. More under Info and Shortcuts in the bar above.", &[(self.keymap.describe(&[Action::SelectUp, Action::SelectLeft, Action::SelectDown, Action::SelectRight])).to_string()]))
                .size(ty::CAPTION)
                .color(pal().text_secondary),
            ]
            .spacing(space::XS),
        )
        .padding(space::M)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(alpha(accent, tint::TOOLBAR))),
            border: iced::Border { color: accent, width: stroke::HAIRLINE, radius: RADIUS.into() },
            ..Default::default()
        })
        .into()
    }
}
