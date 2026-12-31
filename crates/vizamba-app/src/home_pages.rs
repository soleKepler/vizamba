//! Home and its carousels.

use super::profile_pages::line_counts;
use iced::widget::column;

use super::*;

impl App {
    /// Work out the Home sections from the library and the play counts (off the UI thread).
    pub(super) fn refresh_home(&mut self) {
        let (Some(storage), Some(lib)) = (self.storage.clone(), self.library.clone()) else { return };
        self.home_generation += 1;
        let (generation, tx, avoided) = (self.home_generation, self.jobs.clone(), self.avoided.clone());
        runtime().spawn(async move {
            let data = tokio::task::spawn_blocking(move || storage.state().play_stats().map(|stats| home::build(&lib, &stats, &avoided))).await;
            if let Ok(Ok(data)) = data {
                let _ = tx.send(Message::HomeLoaded(generation, data));
            }
        });
    }

    /// Count the plays the scrobbler just decided on (a song counts after half of it, or 4 minutes).
    pub(super) fn record_plays(&self, actions: &[Scrobble]) {
        let Some(storage) = self.storage.clone() else { return };
        for a in actions {
            if let Scrobble::Submit(id, at) = a {
                let (storage, id, at, tx) = (storage.clone(), id.clone(), (*at).max(0) as u64, self.jobs.clone());
                runtime().spawn(async move {
                    let done = tokio::task::spawn_blocking(move || storage.state().record_play(&id, at)).await;
                    if matches!(done, Ok(Ok(_))) {
                        let _ = tx.send(Message::PlayCounted);
                    }
                });
            }
        }
    }

    /// The albums of the Home carousel: the most played here, then the server's most played.
    pub(super) fn home_albums(&self) -> Vec<&Album> {
        let mut out: Vec<&Album> = self.home_data.albums.iter().collect();
        for a in &self.frequent {
            if out.len() >= home::CAROUSEL_ITEMS {
                break;
            }
            if !out.iter().any(|x| x.id == a.id) && !self.avoided.album(a) {
                out.push(a);
            }
        }
        out
    }

    /// Home's recently added: the server's newest albums and this device's music, newest first. A song that was added is
    /// shown as its album; albums that are avoided are left out.
    pub(super) fn recent_albums(&self) -> Vec<&Album> {
        home::mix_recent(&self.albums, &self.newest_added, &self.home_data.recent_albums, &self.avoided, home::CAROUSEL_ITEMS)
    }

    /// The width of a carousel's items.
    pub(super) fn carousel_item_w(&self, c: home::Carousel) -> f32 {
        match c {
            home::Carousel::Lyrics => size::LYRIC_CARD_W,
            home::Carousel::Albums if self.home_albums == home::HomeAlbums::Cards => size::ALBUM_CARD_W,
            // A whole page of small cards at a time.
            home::Carousel::Recent => self.page_content_width(),
            home::Carousel::Artists => size::ARTIST_WIDE_W,
            _ => size::CAROUSEL_SMALL,
        }
    }

    /// The furthest item a carousel can be moved to: the row stops when there is no more
    /// content to scroll in (an enlarged selection can still reach the last items).
    pub(super) fn carousel_max_sel(&self, c: home::Carousel) -> usize {
        let len = self.carousel_len(c);
        // Home's classic albums (the row with its enlarged middle): any one can be in the middle.
        if c == home::Carousel::Albums && self.home_albums == home::HomeAlbums::Classic {
            len.saturating_sub(1)
        } else if c == home::Carousel::Recent {
            home::recent_pages(len, self.page_content_width()) - 1
        } else {
            let w = self.carousel_item_w(c);
            // (Search's lyrics keep the page's margin at both sides.)
            home::last_useful_selection(len, w, w, space::M, if c == home::Carousel::Lyrics { self.page_content_width() } else { self.carousel_bleed_width(c) })
        }
    }

    /// Slide a carousel to another item.
    pub(super) fn set_carousel_sel(&mut self, c: home::Carousel, to: usize) {
        let i = c.index();
        if self.carousel_sel[i] != to {
            self.carousel_sel[i] = to;
            self.carousel_from[i] = self.carousel_pos[i];
            self.carousel_t[i] = 0.0;
        }
    }

    pub(super) fn carousel_len(&self, c: home::Carousel) -> usize {
        match c {
            home::Carousel::Albums => self.home_albums().len(),
            // Favourites comes first.
            home::Carousel::Playlists => self.playlists.len() + 1,
            home::Carousel::Artists => self.home_data.artists.len(),
            home::Carousel::Recent => self.recent_albums().len(),
            home::Carousel::MadeForYou => self.made_for_you().len(),
            home::Carousel::ArtistAlbums => self.artist_page.as_ref().map_or(0, |a| a.albums.len()),
            home::Carousel::Lyrics => self.lyric_cards.len(),
        }
    }

    pub(super) fn empty_state<'a>(&self, glyph: char, title: &str, line: &str, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
        self.empty_block(glyph, title, line, action, false)
    }

    /// The same, smaller: for a list, a section of a page or a side widget with nothing in it.
    pub(super) fn empty_compact<'a>(&self, glyph: char, title: &str, line: &str, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
        self.empty_block(glyph, title, line, action, true)
    }

    pub(super) fn empty_block<'a>(&self, glyph: char, title: &str, line: &str, action: Option<Element<'a, Message>>, compact: bool) -> Element<'a, Message> {
        let (mark, glyph_size) = if compact { (size::EMPTY_MARK_S, icon_size::M) } else { (size::EMPTY_MARK, icon_size::L) };
        let (title_size, line_size) = if compact { (ty::BODY, ty::CAPTION) } else { (ty::SUBTITLE, ty::BODY) };
        // A theme with its gradients on gives the square a little depth.
        let depth = pal().gradients;
        let square = container(icon(glyph, glyph_size).color(pal().text_secondary)).center(Length::Fixed(mark)).style(move |_| container::Style {
            background: Some(if depth {
                Background::Gradient(iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, pal().bg_hover).add_stop(1.0, pal().bg_raised).into())
            } else {
                Background::Color(pal().bg_raised)
            }),
            border: iced::Border { color: pal().border_strong, width: stroke::HAIRLINE, radius: pal().soft.into() },
            ..Default::default()
        });
        // The words take the room there is and wrap inside it (a narrow widget is not wider than its words).
        let words = column![
            text(title.to_string()).size(title_size).font(title_font()).color(pal().text_primary).width(Length::Fill).align_x(iced::alignment::Horizontal::Center),
            text(line.to_string()).size(line_size).color(pal().text_secondary).width(Length::Fill).align_x(iced::alignment::Horizontal::Center),
        ]
        .spacing(space::XS)
        .width(Length::Fill);
        let mut col = column![square, words].spacing(if compact { space::S } else { space::M }).align_x(Alignment::Center).width(Length::Fill).max_width(size::SETUP_W);
        if let Some(a) = action {
            col = col.push(container(a).padding(Padding { top: space::XS, ..Padding::ZERO }));
        }
        container(col).center_x(Length::Fill).padding(if compact { [space::M, space::M] } else { [space::XL, space::M] }).into()
    }

    /// SYNC LIBRARY as a way out, while there is a server and no sync runs.
    pub(super) fn sync_way<'a>(&self) -> Option<Element<'a, Message>> {
        (self.server.is_some() && !self.syncing).then(|| self.empty_way(i18n::tr("SYNC LIBRARY"), Message::SyncLibrary)).flatten()
    }

    /// A button that leads out of an empty state.
    pub(super) fn empty_way<'a>(&self, words: &str, msg: Message) -> Option<Element<'a, Message>> {
        Some(primary_button(words.to_string(), self.accent).on_press(msg).into())
    }

    /// The player bar's cover: a song to drag to a playlist.
    pub(super) fn bar_cover_source(&self, px: f32) -> Element<'_, Message> {
        let picture = self.queue_cover(self.playing_row());
        // Another song's cover fades in over the last; a tile (loading, or none) is drawn as it is.
        let cover = match picture.and_then(|i| self.covers.get(i)) {
            Some(h) => motion::cover_fade(h.clone(), px, cover_radius(px)),
            None => self.art(picture, px),
        };
        match self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone()) {
            Some(id) => mouse_area(cover).on_enter(Message::HoverSong(Some(id.clone()))).on_exit(Message::HoverSongOff(id)).into(),
            None => cover,
        }
    }

    pub(super) fn hero_name<'a>(&self, name: &str) -> Element<'a, Message> {
        let content = self.page_content_width();
        self.hero_name_in(name, if bp::of(content) == bp::Width::Compact { content } else { content - size::ALBUM_PAGE_COVER - space::L })
    }

    /// The same name in the room a head of another shape leaves it.
    pub(super) fn hero_name_in<'a>(&self, name: &str, room: f32) -> Element<'a, Message> {
        // Words break between lines, so two lines hold less than twice one.
        let shown = fit(name, room * size::TWO_LINES, ty::DISPLAY);
        // A long name of hyphens can need three lines where words break, and the third would be cut away unseen: it then
        // breaks between letters and fills both lines.
        let chunks: Vec<f32> = shown.split_inclusive([' ', '-']).map(|c| drawn_width(c, ty::DISPLAY, title_font())).collect();
        let breaking = if line_counts(&chunks, 0.0, room).len() > 2 { iced::widget::text::Wrapping::Glyph } else { iced::widget::text::Wrapping::WordOrGlyph };
        let words = text(shown.clone()).size(ty::DISPLAY).font(title_font()).line_height(iced::widget::text::LineHeight::Absolute(size::HERO_LINE.into())).wrapping(breaking);
        cut_tip(name, &shown, clip::clip(container(words).max_height(2.0 * size::HERO_LINE)))
    }

    /// An artist's picture, or the grey tile with the user icon (the same one Home's artists show).
    pub(super) fn artist_art(&self, id: Option<&str>, side: f32) -> Element<'_, Message> {
        match id.filter(|i| self.covers.contains_key(*i)) {
            Some(_) => self.art(id, side),
            None => self.placeholder_cover(side, ph::USER),
        }
    }

    pub(super) fn placeholder_cover(&self, side: f32, glyph: char) -> Element<'_, Message> {
        self.placeholder_cut(side, glyph, cover_radius(side).into())
    }

    pub(super) fn placeholder_cut(&self, side: f32, glyph: char, corners: iced::border::Radius) -> Element<'_, Message> {
        self.placeholder_of(Size::new(side, side), glyph, corners)
    }

    /// The same tile for a picture that is not square.
    pub(super) fn placeholder_of(&self, area: Size, glyph: char, corners: iced::border::Radius) -> Element<'_, Message> {
        container(icon(glyph, area.width.min(area.height) * size::TILE_GLYPH).color(pal().text_secondary))
            .center_x(Length::Fixed(area.width))
            .center_y(Length::Fixed(area.height))
            .style(move |_| container::Style { background: Some(Background::Color(pal().placeholder)), border: iced::Border { radius: corners, ..Default::default() }, ..Default::default() })
            .into()
    }

    /// The lines of a lyrics card with every match in the accent colour (and bold), on the original
    /// text with its accents; the text runs in its own direction, so Arabic and Hebrew read correctly.
    /// The snippet of a card: the line before and the line after on one line each (cut with an ellipsis), and
    /// between them the matching line in full with the match in the accent colour (and bold).
    pub(super) fn snippet_box(&self, sn: &LyricSnippet, w: f32) -> Element<'_, Message> {
        let side = |words: &str| -> Element<'_, Message> {
            let shown = fit(words, w, ty::CAPTION);
            text(shown).size(ty::CAPTION).color(pal().text_muted).wrapping(iced::widget::text::Wrapping::None).into()
        };
        let chars: Vec<char> = sn.line.chars().collect();
        let mut spans: Vec<iced::widget::text::Span<'_, ()>> = Vec::new();
        let mut at = 0;
        for r in &sn.ranges {
            let (start, end) = (r.start.max(at), r.end.min(chars.len()));
            if start >= end {
                continue;
            }
            if start > at {
                spans.push(iced::widget::span(chars[at..start].iter().collect::<String>()).color(pal().text_secondary));
            }
            spans.push(iced::widget::span(chars[start..end].iter().collect::<String>()).color(self.accent).font(body_bold()));
            at = end;
        }
        if at < chars.len() {
            spans.push(iced::widget::span(chars[at..].iter().collect::<String>()).color(pal().text_secondary));
        }
        let matching = iced::widget::rich_text(spans).size(ty::CAPTION).wrapping(iced::widget::text::Wrapping::Word);
        // (In a box of its own, so it starts at the reading side in a mirrored window.)
        let matching = container(matching).width(Length::Fill);
        column![side(&sn.before), matching, side(&sn.after)].spacing(space::XXS).width(Length::Fixed(w)).into()
    }

    pub(super) fn tile_wash(&self, open: &Message) -> Color {
        let pressed = self.carousel_press.as_ref().is_some_and(|p| !p.moved && same_target(&p.open, open));
        alpha(self.accent, if pressed { tint::SOFT_PRESSED } else { tint::HOVER })
    }

    /// One carousel. With `emphasis` (the classic look of the most played albums, one colour for each item) the row
    /// spans the whole page and the selected cover is larger. The first album starts at the page's margin; once enough
    /// albums are before it, the selected one stays exactly in the middle and an odd number of covers fill the width.
    /// They all sit on one horizon.
    /// Otherwise the covers are left-aligned and the row stops at its end. Arrows or a drag slide the row; a click
    /// opens an item at once.
    pub(super) fn carousel_view(&self, which: home::Carousel, items: Vec<CarouselItem>) -> Element<'_, Message> {
        self.carousel_row(which, items, false, None, false)
    }

    /// `carousel_view` for a row whose parent gives it a left margin only (`left_margin`): it runs to the right edge of the widget.
    pub(super) fn carousel_bleed(&self, which: home::Carousel, items: Vec<CarouselItem>) -> Element<'_, Message> {
        self.carousel_row(which, items, false, None, true)
    }

    /// The width of a carousel that has only a left margin: from it to the widget's right edge, or to what stands beside it.
    pub(super) fn carousel_bleed_width(&self, which: home::Carousel) -> f32 {
        if let Some(w) = self.artist_list_width().filter(|_| which == home::Carousel::ArtistAlbums) {
            return w.max(size::CAROUSEL_MIN_W);
        }
        (self.page_width() - space::XL).max(size::CAROUSEL_MIN_W)
    }

    pub(super) fn carousel_row(&self, which: home::Carousel, items: Vec<CarouselItem>, emphasis: bool, cards: Option<Vec<Option<Color>>>, bleed: bool) -> Element<'_, Message> {
        let slot = which.index();
        let (preferred, large) = if emphasis { (size::CAROUSEL_SMALL, size::CAROUSEL_LARGE) } else { (self.carousel_item_w(which), self.carousel_item_w(which)) };
        let band_h = if cards.is_some() { large + size::ALBUM_CARD_TEXT_H } else { large + if which == home::Carousel::Lyrics { size::LYRIC_CARD_TEXT_H } else { size::CAROUSEL_TEXT_H } };
        let n = items.len();
        let pos = self.carousel_pos[slot];
        let gap = space::M;
        let (view_w, lay) = if emphasis {
            let view_w = self.page_width();
            let small = home::fit_small(view_w, large, gap, preferred);
            (view_w, home::carousel_layout_centred(n, pos, small, large, gap, view_w, space::XL))
        } else {
            let view_w = if bleed { self.carousel_bleed_width(which) } else { self.page_content_width() };
            (view_w, home::carousel_layout(n, pos, preferred, large, gap, view_w))
        };
        // An empty base layer first: a stack draws its first child differently from the others.
        let mut strip: Vec<Element<'_, Message>> = vec![Space::new().width(Length::Fill).height(Length::Fill).into()];
        for (i, item) in items.iter().enumerate() {
            let (x, w) = lay.boxes[i];
            // Items are cut off at the box edge, so build every one that could still show.
            if x + w < lay.left || x > lay.left + view_w + size::CAROUSEL_LARGE {
                continue; // off screen: not built
            }
            // A card holds its cover inside its padding.
            let cover_w = if cards.is_some() { w - 2.0 * space::S } else { w };
            let picture: Element<'_, Message> = match (&item.playlist, &item.cover, item.fallback) {
                _ if matches!(item.open, Message::OpenFavouritesPage) => self.favourites_tile(Size::new(cover_w, cover_w), cover_radius(cover_w).into()),
                (Some(id), _, _) => self.playlist_picture(id, cover_w),
                (None, None, Some(glyph)) => self.placeholder_cover(cover_w, glyph),
                _ if emphasis => {
                    let front = 1.0 - (i as f32 - pos).abs().min(1.0);
                    let r = cover_radius(cover_w);
                    let under = r * (1.0 - front);
                    let corners = iced::border::Radius::default().top_left(r).top_right(r).bottom_left(under).bottom_right(under);
                    self.art_cut(item.cover.as_deref(), cover_w, 1.0 - (1.0 - tint::ASIDE) * (1.0 - front), corners)
                }
                _ => self.art(item.cover.as_deref(), cover_w),
            };
            let picture = match &item.open {
                Message::OpenAlbumPage(id) | Message::ShowArtist(id, _) | Message::OpenPlaylistPage(id) => self.marked_cover(picture, cover_w, id),
                _ => picture,
            };
            // Covers sit on a common horizon (centred on the middle of the tallest one) and their
            // names hang right under them, cut off at the cover's width.
            let inset = space::XS; // the text keeps a little room from the cover's left edge
            // A tile reaching past the row's edge keeps its picture but its names fade away, so no letter is ever cut in two.
            let left = x - lay.left;
            let inside = ((left + w).min(view_w) - left.max(0.0)).max(0.0) / w.max(1.0);
            let words = ((inside - size::CAROUSEL_WORDS_FROM) / (1.0 - size::CAROUSEL_WORDS_FROM)).clamp(0.0, 1.0);
            let wash = self.tile_wash(&item.open);
            let body: Element<'_, Message> = if item.snippet.is_some() {
                veil::veil(self.lyric_card(item, picture, w, band_h, words), wash).rounded(cover_radius(w)).into()
            } else if let Some(colours) = &cards {
                veil::veil(self.album_card(item, picture, colours.get(i).copied().flatten(), words), wash).rounded(pal().soft).into()
            } else {
            // How far this item is the front one of Home's classic albums: its name stands in a box of its cover's colour
            // that hangs from the cover, with Play at its end.
            let front = if emphasis { 1.0 - (i as f32 - pos).abs().min(1.0) } else { 0.0 };
            let album = match &item.open {
                Message::OpenAlbumPage(id) if emphasis && front > 0.5 => Some(id.clone()),
                _ => None,
            };
            let inks = (front > 0.0).then(|| {
                let colour = item.cover.as_ref().and_then(|c| self.cover_accents.get(c)).copied().map_or(self.accent, on_theme);
                nameplate::inks(pal().bg_base, colour)
            });
            // On the box the words take the colour that is read on it.
            let inked = |plain: Color| inks.map_or(plain, |k| mix_colour(plain, k.words, front));
            let ink = inked(pal().text_primary);
            let second = inked(mix_colour(pal().text_secondary, pal().text_primary, front));
            let start = inset + (space::S - inset) * front;
            let room = (w - start - if album.is_some() { size::TARGET + 2.0 * space::XS } else { 0.0 }).max(0.0);
            // The names are cut to their room by `fit`, so no layer of their own is needed.
            let lines = column![
                {
                    let shown = fit(&item.title, room, ty::BODY);
                    cut_tip(&item.title, &shown, text(shown.clone()).size(ty::BODY).color(alpha(ink, words)).wrapping(iced::widget::text::Wrapping::None))
                },
                {
                    let shown = fit(&item.subtitle, room, ty::CAPTION);
                    cut_tip(&item.subtitle, &shown, text(shown.clone()).size(ty::CAPTION).color(alpha(second, words)).wrapping(iced::widget::text::Wrapping::None))
                },
            ];
            let play: Element<'_, Message> = match &album {
                Some(id) => container(tip(icon_button(ph::PLAY, icon_size::M).style(plate_button(ink)).on_press(Message::OpenAlbum(id.clone())), i18n::tr("Play album")))
                    .height(Length::Fill)
                    .align_y(Alignment::Center)
                    .into(),
                None => Space::new().into(),
            };
            let names = container(row![container(lines).width(Length::Fill).padding(Padding { top: space::XS, ..Padding::ZERO }), play].spacing(space::XS))
                .width(Length::Fixed(w))
                .height(Length::Fixed(size::CAROUSEL_TEXT_H))
                .padding(Padding { left: start, right: if album.is_some() { space::XS } else { 0.0 }, ..Padding::ZERO });
            let names: Element<'_, Message> = match inks {
                Some(inks) => {
                    let plate = nameplate::nameplate(inks, cover_radius(w), size::CAROUSEL_TEXT_H, front * words, self.motion && self.animations);
                    stack![plate, names].width(Length::Fixed(w)).into()
                }
                None => names.into(),
            };
            // The box has a button of its own, so the tooltip that says "Open" stays on the cover above it.
            let picture: Element<'_, Message> = if album.is_some() { tip(picture, &i18n::trf("Open {}", &[item.title.clone()])) } else { picture };
            // The wash lies over the tile only, not over the room above it.
            let tile = veil::veil(column![picture, names].width(Length::Fixed(w)), wash).rounded(cover_radius(w));
            column![Space::new().height(Length::Fixed(((large - w) / 2.0).max(0.0))), tile].width(Length::Fixed(w)).into()
            };
            // A click opens the item right away; moving the pointer first drags the row instead.
            // Every item is placed on its own, so none is squeezed when it reaches the edge.
            // (A lyrics card plays where the others open.)
            let body: Element<'_, Message> = if emphasis && (i as f32 - pos).abs() < 0.5 {
                body
            } else if item.snippet.is_some() {
                tip(body, i18n::tr("Play from the matching line"))
            } else {
                tip(body, &i18n::trf("Open {}", &[item.title.clone()]))
            };
            let item_view = mouse_area(body)
                .on_press(Message::CarouselPress(which, Box::new(item.open.clone())))
                .interaction(mouse::Interaction::Pointer);
            // A playlist in a row takes a dragged song.
            let item_view: Element<'_, Message> = if let Some(id) = &item.playlist {
                self.playlist_target(item_view, id, &item.title)
            } else if matches!(item.open, Message::OpenFavouritesPage) {
                self.song_place(item_view, FAVOURITES_ID, &item.title).into()
            } else {
                item_view.into()
            };
            strip.push(pin(item_view).x(x - lay.left).width(Length::Fill).height(Length::Fill).into());
        }
        // The strip is laid out wider than the box, so an item at the edge is cut off, not squeezed.
        let strip = clip::clip(stack(strip).width(Length::Fill).height(Length::Fill)).overflow(size::CAROUSEL_LARGE);

        let content: Element<'_, Message> = strip.into();
        // The wheel is left alone, so the page scrolls over it.
        container(content).width(Length::Fill).height(Length::Fixed(band_h)).into()
    }

    pub(super) fn header_label(&self, name: &str, buttons: f32) -> Element<'_, Message> {
        let room = (self.page_content_width() - buttons).max(space::XXL);
        let shown = fit(name, room * size::LABEL_ROOM, ty::CAPTION);
        container(cut_tip(name, &shown, clip::clip(label(&shown).wrapping(iced::widget::text::Wrapping::None)))).width(Length::Fill).into()
    }

    /// About how wide the SHOW ALL button of a section header is, with the gap before it.
    pub(super) fn show_all_room() -> f32 {
        i18n::tr("SHOW ALL").chars().map(em_of).sum::<f32>() * ty::CAPTION + 2.0 * space::M + space::S
    }

    pub(super) fn home_header(&self, section: home::HomeSection, carousel: Option<home::Carousel>) -> Element<'_, Message> {
        let compact = bp::of(self.page_content_width()) == bp::Width::Compact;
        let name: Element<'_, Message> = if carousel.is_some() && compact { self.header_label(section.name(), Self::show_all_room()) } else { label(section.name()).into() };
        let mut header = row![name].spacing(space::XS).align_y(Alignment::Center);
        if self.home_layout.is_pinned(section) {
            header = header.push(tip(icon(ph::LOCK_SIMPLE, icon_size::XS).color(pal().text_secondary), i18n::tr("Pinned: keeps its place")));
        }
        if !(carousel.is_some() && compact) {
            header = header.push(Space::new().width(Length::Fill));
        }
        if let Some(c) = carousel {
            let sel = self.carousel_sel[c.index()].min(self.carousel_max_sel(c));
            let (can_back, can_next) = home::can_step(sel, self.carousel_max_sel(c));
            let arrow = |glyph: char, can: bool, by: i32, label: &'static str| self.header_action(glyph, label, can.then_some(Message::CarouselStep(c, by)));
            if !compact {
                header = header.push(arrow(ph::caret_start(), can_back, -1, i18n::tr("Previous"))).push(arrow(ph::caret_end(), can_next, 1, i18n::tr("Next")));
            }
            // The whole list is a page of its own: the Albums, Playlists or Artists page.
            let page = match c {
                home::Carousel::Playlists | home::Carousel::MadeForYou => Some(Nav::Playlists),
                home::Carousel::Artists => Some(Nav::Artists),
                home::Carousel::Albums | home::Carousel::Recent => Some(Nav::Albums),
                _ => None,
            };
            if c == home::Carousel::Recent {
                header = header.push(self.show_all_button(AllKind::RecentAlbums));
            } else if let Some(nav) = page {
                header = header.push(text_button(i18n::tr("SHOW ALL"), self.accent, false).on_press(Message::Navigate(nav)));
            }
        }
        if section == home::HomeSection::Songs && !self.home_data.songs.is_empty() {
            header = header
                .push(self.header_action(ph::PLAY, i18n::tr("Play these songs"), Some(Message::PlayTopSongs)))
                .push(self.header_action(ph::SHUFFLE, i18n::tr("Shuffle these songs"), Some(Message::ShuffleTopSongs)))
                .push(self.header_action(ph::DOWNLOAD_SIMPLE, i18n::tr("Keep these songs offline"), (self.server.is_some() && self.home_data.songs.iter().any(|(s, _)| !vizamba_storage::is_local(&s.id))).then_some(Message::DownloadTopSongs)));
        }
        header.into()
    }

    /// One Home section; right-clicking it opens its menu.
    pub(super) fn home_section(&self, section: home::HomeSection) -> Element<'_, Message> {
        use home::{Carousel, HomeSection};
        let (carousel, body): (Option<Carousel>, Element<'_, Message>) = match section {
            HomeSection::Albums => match self.home_albums.look(self.home_albums().len()) {
                home::AlbumsLook::Empty => (None, self.empty_compact(ph::VINYL_RECORD, i18n::tr("No most played albums yet"), i18n::tr("The albums you play most will show up here."), None)),
                home::AlbumsLook::Cards => (Some(Carousel::Albums), self.album_cards_view()),
                home::AlbumsLook::Classic => (Some(Carousel::Albums), self.classic_albums_view()),
            },
            HomeSection::Shuffle => (None, self.shuffle_cards()),
            HomeSection::Songs => (None, self.top_songs_list()),
            HomeSection::Playlists => {
                let favourites = CarouselItem {
                        snippet: None,
                    title: i18n::tr("Favourites").to_string(),
                    subtitle: count(self.liked(), "song"),
                    cover: None,
                    fallback: Some(ph::STAR),
                    playlist: None,
                    open: Message::OpenFavouritesPage,
                };
                let items: Vec<CarouselItem> = std::iter::once(favourites)
                    .chain(self.playlists.iter().map(|p| {
                        CarouselItem {
                        snippet: None,
                            title: p.name.clone(),
                            subtitle: p.song_count.map(|n| count(n as usize, "song")).unwrap_or_default(),
                            cover: None,
                            fallback: None,
                            playlist: Some(p.id.clone()),
                            open: Message::OpenPlaylistPage(p.id.clone()),
                        }
                    }))
                    .collect();
                if items.is_empty() {
                    (None, self.empty_compact(ph::PLAYLIST, i18n::tr("No playlists yet."), i18n::tr("Make one to keep songs together."), self.empty_way(i18n::tr("NEW PLAYLIST"), Message::OpenNewPlaylist(None))))
                } else {
                    (Some(Carousel::Playlists), self.carousel_bleed(Carousel::Playlists, items))
                }
            }
            HomeSection::MadeForYou => {
                let items: Vec<CarouselItem> = self
                    .made_for_you()
                    .into_iter()
                    .map(|p| {
                        // The plugin's "ListenBrainz " is left off the name; the line under it says where the playlist comes from.
                        let (title, from_plugin) = vizamba_core::discover::made_for_you_name(p);
                        let songs = p.song_count.map(|n| count(n as usize, "song")).unwrap_or_default();
                        CarouselItem {
                            snippet: None,
                            title,
                            subtitle: if from_plugin { format!("ListenBrainz · {songs}") } else { songs },
                            cover: None,
                            fallback: None,
                            playlist: Some(p.id.clone()),
                            open: Message::OpenPlaylistPage(p.id.clone()),
                        }
                    })
                    .collect();
                (Some(Carousel::MadeForYou), self.carousel_bleed(Carousel::MadeForYou, items))
            }
            HomeSection::Recent => {
                let albums = self.recent_albums();
                if albums.is_empty() {
                    (None, self.empty_compact(ph::VINYL_RECORD, i18n::tr("Nothing added yet"), i18n::tr("Recently added albums show up here."), None))
                } else {
                    (Some(Carousel::Recent), self.recent_cards(albums))
                }
            }
            HomeSection::Artists => {
                if self.home_data.artists.is_empty() {
                    (None, self.empty_compact(ph::MICROPHONE_STAGE, i18n::tr("No artists yet"), i18n::tr("Artists show up here once the library is synced."), self.sync_way()))
                } else {
                    (Some(Carousel::Artists), self.artist_pictures())
                }
            }
        };
        // Sections keep the page margins; only the classic albums box runs to the page's edges.
        let body = if carousel == Some(Carousel::Albums) && self.home_albums == home::HomeAlbums::Classic {
            body
        } else if carousel.is_some() {
            // The rows start at the page's margin and run to the widget's edge, where the cards are cut. (Recently added
            // turns its pages between the two margins.)
            if carousel == Some(Carousel::Recent) { side_margins(body) } else { left_margin(body) }
        } else {
            side_margins(body)
        };
        let column = column![side_margins(self.home_header(section, carousel)), body].spacing(space::M);
        mouse_area(column).on_right_press(Message::HomeMenu(section)).into()
    }

    /// A row that slides: `n` things, each `item_w` wide and built by `item` with how much of its words is seen (they fade
    /// where the row is cut), in a box `view_w` by `high`. The things off screen are not built.
    fn sliding_row<'a>(&self, which: home::Carousel, n: usize, item_w: f32, view_w: f32, high: f32, item: impl Fn(usize, f32) -> Element<'a, Message>) -> Element<'a, Message> {
        let lay = home::carousel_layout(n, self.carousel_pos[which.index()].min(self.carousel_max_sel(which) as f32), item_w, item_w, space::M, view_w);
        // An empty base layer first: a stack draws its first child differently from the others.
        let mut strip: Vec<Element<'a, Message>> = vec![Space::new().width(Length::Fill).height(Length::Fill).into()];
        for (i, (x, w)) in lay.boxes.iter().enumerate() {
            let left = x - lay.left;
            if left + w <= 0.0 || left >= view_w {
                continue;
            }
            let inside = ((left + w).min(view_w) - left.max(0.0)) / w.max(1.0);
            let words = ((inside - size::CAROUSEL_WORDS_FROM) / (1.0 - size::CAROUSEL_WORDS_FROM)).clamp(0.0, 1.0);
            strip.push(pin(item(i, words)).x(left).width(Length::Fill).height(Length::Fill).into());
        }
        // Laid out wider than its box, so what reaches past the edge is cut off, not squeezed.
        let strip = clip::clip(stack(strip).width(Length::Fill).height(Length::Fill)).overflow(item_w);
        container(strip).width(Length::Fixed(view_w)).height(Length::Fixed(high)).into()
    }

    /// Recently added: small cards, two rows to a page of them; the arrows or a drag turn the page.
    fn recent_cards(&self, albums: Vec<&Album>) -> Element<'_, Message> {
        let w = self.page_content_width();
        let (cols, rows) = home::recent_page(w);
        let card_w = (w - (cols - 1) as f32 * space::XS) / cols as f32;
        let high = rows as f32 * size::SONG_CARD_H + (rows - 1) as f32 * space::XS;
        self.sliding_row(home::Carousel::Recent, home::recent_pages(albums.len(), w), w, w, high, |page, _| {
            let mut shown = column![].spacing(space::XS);
            for line in albums.chunks(cols).skip(page * rows).take(rows) {
                let mut cards = row![].spacing(space::XS);
                for a in line {
                    let card = SmallCard { cover: a.cover_art.as_deref(), title: &a.name, line: a.artist.as_deref().unwrap_or_default(), id: &a.id, open: Message::OpenAlbumPage(a.id.clone()) };
                    cards = cards.push(self.small_card(card, card_w, Some(home::Carousel::Recent)));
                }
                shown = shown.push(cards);
            }
            shown.into()
        })
    }

    /// Home's artists: wide pictures with the name on them.
    fn artist_pictures(&self) -> Element<'_, Message> {
        let c = home::Carousel::Artists;
        let artists = &self.home_data.artists;
        self.sliding_row(c, artists.len(), size::ARTIST_WIDE_W, self.carousel_bleed_width(c), size::ARTIST_WIDE_H, |i, words| {
            let a = &artists[i];
            let line = a.album_count.map(|n| count(n as usize, "album")).unwrap_or_default();
            let picture = WidePicture { id: Some(&a.id), cover: a.cover_art.as_deref(), large: None, name: &a.name, line, open: Message::ShowArtist(a.id.clone(), a.name.clone()), pin: true, words };
            self.wide_picture(picture, size::ARTIST_WIDE_W, size::ARTIST_WIDE_H, Some(c))
        })
    }

    /// The most played songs with how often each was played, numbered down two columns where the page has room for them.
    /// The song's buttons take the plays' place while the pointer is on its card.
    pub(super) fn top_songs_list(&self) -> Element<'_, Message> {
        let songs = &self.home_data.songs;
        if songs.is_empty() {
            return self.empty_compact(ph::MUSIC_NOTES, i18n::tr("Nothing ranked yet"), i18n::tr("Songs you play will be ranked here."), None);
        }
        let plays_words = |plays: u32| if plays == 1 { i18n::tr("1 play").to_string() } else { i18n::trf("{} plays", &[i18n::number(u64::from(plays))]) };
        let w = self.page_content_width();
        let cols = if w >= bp::COLUMNS_W { 2 } else { 1 };
        let room = if cols == 1 { self.page_room() } else { ListRoom::column((w - space::XS) / 2.0) };
        // The end is as wide as the longest count and the step after it need, or the buttons.
        let end = |words: &dyn Fn(u32) -> String| songs.iter().map(|(_, n)| drawn_width(&words(*n), ty::CAPTION, body_font()) + space::S).fold(room.actions_w(), f32::max);
        let number = |plays: u32| i18n::number(u64::from(plays));
        // The number alone where its word would cut a name.
        let longest = songs.iter().map(|(s, _)| drawn_width(&s.title, ty::BODY, body_font())).fold(0.0, f32::max);
        let worded = longest <= top_song_names_w(room, end(&plays_words)) || end(&plays_words) <= end(&number);
        let words: &dyn Fn(u32) -> String = if worded { &plays_words } else { &number };
        let end_w = end(words);
        let mut list = row![].spacing(space::XS);
        for part in home_view::down_columns(songs.len(), cols) {
            let cards = part.into_iter().map(|i| self.top_song(i, room, end_w, words(songs[i].1)));
            list = list.push(column(cards).spacing(space::XS).width(Length::Fixed(room.w)));
        }
        list.into()
    }

    fn top_song(&self, i: usize, room: ListRoom, end_w: f32, plays: String) -> Element<'_, Message> {
        let s = &self.home_data.songs[i].0;
        let lead = room.lead(true);
        let words_w = top_song_names_w(room, end_w);
        let mut before: Vec<Element<'_, Message>> = Vec::new();
        if room.roomy() {
            before.push(card_index((i + 1).to_string(), None));
        }
        before.push(self.art(s.cover_art.as_deref(), size::SONG_COVER));
        // Cut off at its own width, so it can never run into what stands beside it.
        let shown = fit(&s.title, words_w, ty::BODY);
        let names = column![
            cut_tip(&s.title, &shown, text(shown.clone()).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None)),
            self.song_line(&s.id, self.song_credits(s), words_w, !room.roomy()),
        ];
        before.push(container(clip::clip(names)).width(Length::Fixed(words_w)).into());
        let menu = SongRef::Plain(Box::new(s.clone()));
        let hot = self.hover_song.as_deref() == Some(s.id.as_str()) || self.menu_on_plain(&s.id);
        let end: Element<'_, Message> = if hot {
            self.song_actions(s, menu.clone(), room)
        } else {
            container(text(plays).size(ty::CAPTION).color(pal().text_secondary)).padding(Padding { right: space::XS, ..Padding::ZERO }).into()
        };
        let card = SongCard {
            lead: before,
            lead_w: lead + words_w,
            rest: Vec::new(),
            actions: Some(container(end).width(Length::Fixed(end_w)).align_x(Alignment::End).into()),
            actions_w: end_w,
            words: i18n::trf("Play “{}”", &[s.title.clone()]),
            play: Message::PlaySong(Box::new(s.clone())),
            wash: self.card_wash(&s.id, self.menu_on_plain(&s.id)),
            height: size::SONG_CARD_H,
        };
        mouse_area(self.song_card(card))
            .on_right_press(Message::SongMenu(menu))
            .on_enter(Message::HoverSong(Some(s.id.clone())))
            .on_exit(Message::HoverSongOff(s.id.clone()))
            .into()
    }

    /// Home with a server: the user's sections, then the connection and sync status.
    pub(super) fn home_page(&self) -> Element<'_, Message> {
        // The content of Home is arranged in focus mode only (right click a section, "Focus in").
        if self.home_focus {
            return container(self.home_focus_view()).padding([0.0, space::XL]).into();
        }
        let mut page = column![].spacing(space::XL);
        for s in &self.home_layout.order {
            // Made for you shows only while the server has playlists of that kind; nothing is left in its place.
            if *s == home::HomeSection::MadeForYou && self.made_for_you().is_empty() {
                continue;
            }
            let section = self.home_section(*s);
            // Edit Mode only moves sections around: the content does nothing, but a right click
            // still opens the section's menu.
            let section: Element<'_, Message> = if self.edit {
                let cover = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill))
                    .on_press(Message::Grab(Item::Middle))
                    .on_right_press(Message::HomeMenu(*s))
                    .interaction(if self.drag.is_some() { mouse::Interaction::Grabbing } else { mouse::Interaction::Grab });
                stack![section, cover].into()
            } else {
                section
            };
            page = page.push(section);
        }
        if self.home_layout.order.is_empty() {
            page = page.push(
                self.empty_state(ph::HOUSE, i18n::tr("Every widget is hidden."), i18n::tr("Add them back to fill your Home page."), self.empty_way(i18n::tr("ARRANGE HOME"), Message::HomeFocus)),
            );
        }
        page.into()
    }

    /// Focus mode: the Home sections as cards to arrange. Drag to move, pin to keep a place,
    /// delete to hide; hidden ones can be added back.
    pub(super) fn home_focus_view(&self) -> Element<'_, Message> {
        let accent = self.accent;
        let dragging = self.home_drag.is_some();
        let step = size::HOME_CARD_H + space::S;
        let n = self.home_layout.order.len();
        let eased = self.home_anim.as_ref().map(|(_, t)| ease_in_out(t.clamp(0.0, 1.0)));
        let mut cards: Vec<Element<'_, Message>> = Vec::new();
        for (i, s) in self.home_layout.order.iter().enumerate() {
            let s = *s;
            let pinned = self.home_layout.is_pinned(s);
            let lifted = self.home_drag == Some(s);
            // The card being dragged fades, like a dragged queue row or panel.
            let title_colour = if lifted { alpha(pal().text_primary, tint::LIFTED_TEXT) } else { pal().text_primary };
            let actions: Element<'_, Message> = if lifted {
                Space::new().into()
            } else {
                row![
                    self.item_action(ph::LOCK_SIMPLE, pinned, if pinned { i18n::tr("Unpin position") } else { i18n::tr("Pin position") }, Some(Message::HomePin(s))),
                    self.item_action(ph::X, false, i18n::tr("Remove widget (you can add it back)"), Some(Message::HomeDelete(s))),
                ]
                .into()
            };
            let card = container(
                row![text(s.name()).size(ty::SUBTITLE).font(body_bold()).color(title_colour), Space::new().width(Length::Fill), actions].align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fixed(size::HOME_CARD_H))
            .padding([0.0, space::M])
            .align_y(Alignment::Center)
            .style(move |_| frame_style(accent, false, lifted)); // a pinned card shows its lock, not an accent frame
            let mut area = mouse_area(card).on_right_press(Message::HomeMenu(s)).on_enter(Message::HomeOver(i)).interaction(if pinned {
                mouse::Interaction::None
            } else if dragging {
                mouse::Interaction::Grabbing
            } else {
                mouse::Interaction::Grab
            });
            if !pinned {
                area = area.on_press(Message::HomeGrab(s));
            }
            // After a drop each card slides from where it was to where it is now.
            let from = self.home_anim.as_ref().and_then(|(f, _)| f.iter().find(|(x, _)| *x == s)).map_or(i as f32, |(_, p)| *p);
            let at = from + (i as f32 - from) * eased.unwrap_or(1.0);
            cards.push(pin(area).y(at * step).width(Length::Fill).height(Length::Fixed(n as f32 * step)).into());
        }
        let board = stack(cards).width(Length::Fill).height(Length::Fixed(n as f32 * step));
        let mut page = column![
            container(
                text(i18n::tr("Drag to move. The lock keeps a place. X removes a widget."))
                    .size(ty::CAPTION)
                    .color(pal().text_secondary),
            )
            .height(Length::Fixed(size::FOCUS_HINT_H)),
            board,
        ]
        .spacing(space::M);
        if !self.home_layout.hidden.is_empty() {
            page = page.push(Space::new().height(Length::Fixed(space::S))).push(container(label(i18n::tr("Removed: click + to add back"))).padding([0.0, space::M]));
            for s in &self.home_layout.hidden {
                page = page.push(
                    row![
                        text(s.name()).size(ty::BODY).color(pal().text_secondary),
                        Space::new().width(Length::Fill),
                        self.item_action(ph::PLUS, false, i18n::tr("Add back"), Some(Message::HomeRestore(*s))),
                    ]
                    .align_y(Alignment::Center)
                    // The cards' inset, so the names and buttons stand under theirs.
                    .padding([0.0, space::M]),
                );
            }
        }
        page.into()
    }
}

/// Do two tiles' clicks open the same thing? (Only what a row's tiles can open.)
fn same_target(a: &Message, b: &Message) -> bool {
    match (a, b) {
        (Message::OpenAlbumPage(x), Message::OpenAlbumPage(y)) | (Message::OpenPlaylistPage(x), Message::OpenPlaylistPage(y)) | (Message::ShowArtist(x, _), Message::ShowArtist(y, _)) => x == y,
        (Message::OpenFavouritesPage, Message::OpenFavouritesPage) => true,
        _ => false,
    }
}

/// The room a most played song's names have on its card, with `end_w` for the plays or the buttons.
fn top_song_names_w(room: ListRoom, end_w: f32) -> f32 {
    (room.w - 2.0 * space::XS - room.lead(true) - space::S - end_w).max(space::XXL)
}
