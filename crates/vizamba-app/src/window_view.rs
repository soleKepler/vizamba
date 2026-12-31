//! The window: title bar, frame and base view.

use iced::widget::column;

use super::*;

impl App {
    /// Every section with its rectangle, bar included (edit-mode geometry).
    pub(super) fn rects(&self) -> Vec<(Item, Rectangle)> {
        let geo = self.geo();
        let mut v = geo.columns;
        if self.layout.bar_on {
            v.push((Item::Bar, geo.bar));
        }
        v
    }

    /// While a drop settles, sections are placed by hand so they can slide, with
    /// a damped wobble across their direction of travel.
    pub(super) fn animated_view(&self, a: &Anim) -> Element<'_, Message> {
        let mut rects = self.rects();
        rects.sort_by_key(|(i, _)| *i == a.lead); // the dropped panel is drawn last, on top
        let mut layers: Vec<Element<'_, Message>> = Vec::new();
        for (item, start, end) in &a.gone {
            let r = lerp_rect(*start, *end, ease_in_out(a.t.clamp(0.0, 1.0)));
            layers.push(pin(self.section_at(*item, Some(r.size()))).x(r.x).y(r.y).width(Length::Fill).height(Length::Fill).into());
        }
        for (item, to) in rects {
            let r = Self::sliding_rect(a, item, to);
            layers.push(
                pin(self.section_at(item, Some(r.size()))).x(r.x).y(r.y).width(Length::Fill).height(Length::Fill).into(),
            );
        }
        if self.edit {
            // In focus mode the panels cannot be touched: no tags, no controls, no handles.
            if !self.home_focus {
                layers.extend(self.controls_layer(self.visible_rects()));
            }
            let bar = container(self.edit_bar()).width(Length::Fixed((self.window.width - 2.0 * EDIT_GAP).max(0.0)));
            layers.push(pin(bar).x(EDIT_GAP).y(EDIT_GAP).width(Length::Fill).height(Length::Fill).into());
        }
        container(stack(layers).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(|_| container::Style { background: Some(Background::Color(pal().bg_base)), text_color: Some(pal().text_primary), ..Default::default() })
            .into()
    }

    /// The daemon asks for a view per window; there is only ever the one.
    pub(super) fn view_window(&self, window: iced::window::Id) -> Element<'_, Message> {
        set_accent(self.accent);
        if Some(window) == self.mini_window {
            return self.mini_lyrics_view();
        }
        self.view()
    }

    /// The window: its own title bar (unless the system draws one) above the app, and thin
    /// strips along the edges that resize it, since a window without a system frame has none.
    pub(super) fn view(&self) -> Element<'_, Message> {
        motion::light::set_accent(self.accent);
        set_tips_off(self.pin_notice.is_some() || self.dock_press.is_some_and(|p| p.dragging));
        set_accent(self.accent);
        let mut view = self.framed_view();
        if self.prefs.figures {
            let corner = container(container(text(self.figures()).size(ty::CAPTION).color(pal().text_secondary)).padding([space::XXS, space::XS]).style(|_| card_style()))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(space::XS);
            view = stack![view, corner].into();
        }
        if self.prefs.outlines {
            view = view.explain(self.accent);
        }
        mirror::mirrored(view)
    }

    pub(super) fn framed_view(&self) -> Element<'_, Message> {
        let content = self.view_content();
        if !self.custom_title {
            // The system's frame has no strip of ours: the sync's line lies along the top edge of the content instead (its count is in
            // Settings > Library).
            return match self.sync_progress.as_ref().filter(|_| self.syncing) {
                Some(p) => stack![content, container(self.sync_line(p.fraction())).width(Length::Fill).height(Length::Fill).align_y(iced::alignment::Vertical::Top)].into(),
                None => content,
            };
        }
        let framed: Element<'_, Message> = column![self.title_bar(), container(content).width(Length::Fill).height(Length::Fill)].into();
        let mut layers = vec![framed];
        if !self.maximized {
            layers.extend(Self::resize_strips(self.window.width, self.window.height + self.chrome(), self.title_buttons() as f32 * size::TITLE_BAR_H, Message::ResizeEdge));
        }
        stack(layers).width(Length::Fill).height(Length::Fill).into()
    }

    /// The invisible strips along a frameless window's edges and corners that resize it. The
    /// window buttons (`buttons_w` wide, at the top right) end the top edge and the corner there.
    /// How many buttons the title bar holds: the top resize strip stops where they start.
    fn title_buttons(&self) -> usize {
        // Pin, minimize, maximize and close; the bell and the party button once the program is set up.
        let set_up = !self.needs_setup();
        4 + usize::from(set_up) + usize::from(set_up && !self.dock_hides(Item::Chat))
    }

    pub(super) fn resize_strips(w: f32, h: f32, buttons_w: f32, to_msg: fn(iced::window::Direction) -> Message) -> Vec<Element<'static, Message>> {
        use iced::window::Direction as D;
        use mouse::Interaction as I;
        let (e, c) = (size::RESIZE_EDGE, size::RESIZE_CORNER);
        let strip = |d: D, x: f32, y: f32, sw: f32, sh: f32, cursor: mouse::Interaction| -> Element<'static, Message> {
            let area = mouse_area(container(Space::new()).width(Length::Fixed(sw)).height(Length::Fixed(sh))).on_press(to_msg(d)).interaction(cursor);
            pin(area).x(x).y(y).width(Length::Fill).height(Length::Fill).into()
        };
        vec![
            strip(D::North, c, 0.0, (w - c - buttons_w).max(0.0), e, I::ResizingVertically),
            strip(D::South, c, h - e, (w - 2.0 * c).max(0.0), e, I::ResizingVertically),
            strip(D::West, 0.0, c, e, (h - 2.0 * c).max(0.0), I::ResizingHorizontally),
            strip(D::East, w - e, size::TITLE_BAR_H, e, (h - size::TITLE_BAR_H - c).max(0.0), I::ResizingHorizontally),
            strip(D::NorthWest, 0.0, 0.0, c, c, I::ResizingDiagonallyDown),
            strip(D::SouthWest, 0.0, h - c, c, c, I::ResizingDiagonallyUp),
            strip(D::SouthEast, w - c, h - c, c, c, I::ResizingDiagonallyDown),
        ]
    }

    /// One icon button of a title bar: 40 px square, a wash under the pointer.
    pub(super) fn title_button(&self, glyph: char, label: &'static str, msg: Message, hover: Color, on: bool, off: bool) -> Element<'_, Message> {
        let accent = self.accent;
        tip_at(
            icon_box(glyph, icon_size::S, size::TITLE_BAR_H).style(move |_: &Theme, status| {
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: hovered.then_some(Background::Color(hover)),
                    // On the close button's red, the cross is white in every theme.
                    text_color: if off { pal().text_disabled } else if on { accent } else if hovered && hover == CLOSE_HOVER { Color::WHITE } else if hovered { pal().text_primary } else { pal().text_secondary },
                    ..Default::default()
                }
            })
            .on_press_maybe((!off).then_some(msg)),
            label,
            iced::widget::tooltip::Position::Bottom,
        )
    }

    /// The small lyrics window's title bar: drag, minimize and close.
    pub(super) fn mini_title_bar(&self) -> Element<'_, Message> {
        let drag = mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill)).on_press(Message::MiniDrag);
        let buttons = row![
            self.title_button(ph::MINUS, i18n::tr("Minimize"), Message::MiniMinimize, pal().bg_hover, false, false),
            self.title_button(ph::X, i18n::tr("Close the small lyrics window"), Message::MiniClosed, CLOSE_HOVER, false, false),
        ];
        let bar = row![drag, buttons].height(Length::Fixed(size::TITLE_BAR_H));
        column![container(bar).style(|_| container::Style { background: Some(Background::Color(pal().bg_base)), ..Default::default() }), hairline_h()].into()
    }

    /// The title bar: an empty strip that drags the window (a double click maximizes it or
    /// brings it back), and the three window buttons at its right end.
    pub(super) fn title_bar(&self) -> Element<'_, Message> {
        let sync = if self.syncing { self.sync_progress.as_ref() } else { None };
        let drag_fill: Element<'_, Message> = match sync {
            Some(p) => {
                let words = Self::sync_title_words(p);
                // It has its own room (the window is never narrower than the logo, this and the buttons); shortened with "…", never cut.
                container(text(fit(&words, size::SYNC_WORDS_MAX_W, ty::CAPTION)).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding([0.0, space::M])
                    .align_y(Alignment::Center)
                    .into()
            }
            None => container(Space::new()).width(Length::Fill).height(Length::Fill).into(),
        };
        let drag = mouse_area(drag_fill).on_press(Message::TitlePress).on_release(Message::TitleRelease).on_move(|_| Message::TitleMove).on_double_click(Message::TitleMaximize);
        let button_for = |glyph: char, label: &'static str, msg: Message, hover: Color, on: bool| -> Element<'_, Message> {
            self.title_button(glyph, label, msg, hover, on, glyph == ph::PUSH_PIN && !can_stay_on_top())
        };
        let mut chat_part: Option<Element<'_, Message>> = None;
        // The party button sits left of the pin: it opens and closes the Party widget (the layout slides it in and out).
        if !self.needs_setup() && !self.dock_hides(Item::Chat) {
            let open = self.layout.has(Item::Chat);
            chat_part = Some(self.title_button(ph::USERS_THREE, if open { i18n::tr("Close the party widget") } else { i18n::tr("Open the party widget") }, Message::ToggleChat, pal().bg_hover, open, false));
        }
        let buttons = row![
            button_for(
                ph::PUSH_PIN,
                if !can_stay_on_top() { i18n::tr("Not possible on Wayland") } else if self.on_top { i18n::tr("Stop keeping above other windows") } else { i18n::tr("Keep above other windows") },
                Message::ToggleOnTop,
                pal().bg_hover,
                self.on_top,
            ),
            button_for(ph::MINUS, i18n::tr("Minimize"), Message::TitleMinimize, pal().bg_hover, false),
            button_for(if self.maximized { ph::COPY } else { ph::SQUARE }, if self.maximized { i18n::tr("Restore") } else { i18n::tr("Maximize") }, Message::TitleMaximize, pal().bg_hover, false),
            button_for(
                ph::X,
                if self.close_to_tray && self.tray.as_ref().is_some_and(|t| t.is_online()) { i18n::tr("Close to the tray") } else { i18n::tr("Quit") },
                Message::CloseRequested,
                CLOSE_HOVER,
                false,
            ),
        ];
        let buttons = match chat_part {
            Some(c) => row![c, buttons],
            None => buttons,
        };
        let buttons = if self.needs_setup() { buttons } else { row![self.bell_button(), buttons] };
        // The logo sits at the left end (it links to Home); the connect screen has its own, larger one.
        let mut bar = row![].height(Length::Fixed(size::TITLE_BAR_H)).align_y(Alignment::Center);
        if !self.needs_setup() {
            bar = bar.push(container(self.logo_link(size::LOGO_BAR_H, false)).padding([0.0, space::M]));
        }
        let bar = bar.push(drag).push(buttons);
        let strip: Element<'_, Message> = column![container(bar).style(|_| container::Style { background: Some(Background::Color(pal().bg_base)), ..Default::default() }), hairline_h()].into();
        match sync {
            // The line lies over the hairline under the strip and takes no clicks, so nothing moves while it shows.
            Some(p) => stack![strip, container(self.sync_line(p.fraction())).width(Length::Fill).height(Length::Fixed(size::TITLE_BAR_H + stroke::HAIRLINE)).align_y(iced::alignment::Vertical::Bottom)].into(),
            None => strip,
        }
    }

    /// The words beside the logo while the library syncs: the songs (or albums) read and about how many there will be.
    pub(super) fn sync_title_words(p: &vizamba_core::sync::Progress) -> String {
        use vizamba_core::sync::Phase;
        let counted = |with_total: &'static str, plain: &'static str| match p.total {
            Some(t) if t >= p.done => i18n::trf(with_total, &[i18n::number(p.done as u64), i18n::number(t as u64)]),
            _ => i18n::trf(plain, &[i18n::number(p.done as u64)]),
        };
        match p.phase {
            Phase::Artists | Phase::Rest => i18n::tr("Syncing the library…").to_string(),
            Phase::Albums => counted("Syncing: {} of about {} albums", "Syncing: {} albums"),
            Phase::Songs => counted("Syncing: {} of about {} songs", "Syncing: {} songs"),
        }
    }

    /// A thin line, the accent for what has been read and `track` for the rest. Without a fraction (the server gave no
    /// count to measure against) the whole line is the accent at rest: it says "working", not a number.
    pub(super) fn sync_line(&self, fraction: Option<f32>) -> Element<'_, Message> {
        let accent = self.accent;
        let part = |w: u16, colour: Color| container(Space::new().height(Length::Fixed(stroke::RAIL))).width(Length::FillPortion(w.max(1))).style(move |_| container::Style { background: Some(Background::Color(colour)), ..Default::default() });
        let filled = (fraction.unwrap_or(0.0).clamp(0.0, 1.0) * 1000.0).round() as u16;
        let line: Element<'_, Message> = if filled >= 1000 { row![part(1000, accent)].into() } else { row![part(filled, accent), part(1000 - filled, pal().track)].into() };
        // Only as high as the line itself: the strip's hairline shows through above it.
        container(line).width(Length::Fill).height(Length::Fixed(stroke::RAIL)).into()
    }

    pub(super) fn view_content(&self) -> Element<'_, Message> {
        if self.needs_setup() {
            let mut layers = vec![self.setup_view()];
            layers.extend(self.notice_layers(Rectangle::new(Point::ORIGIN, Size::new(self.window.width, self.window.height))));
            self.push_dialog(&mut layers);
            layers.push(self.leaving_menu_layer());
            // The fields' own right-click menu.
            if let Some((entries, at)) = &self.link_menu {
                layers.push(self.context_menu(*at, entries.clone(), Message::CloseLinkMenu));
            }
            return stack(layers).width(Length::Fill).height(Length::Fill).into();
        }
        let mut layers = vec![self.base_view()];
        // The pet, over the page and the player bar and under every menu and dialog. Always the second layer, shown or
        // not, so it keeps its place and the layers above keep theirs.
        let pet_shown = self.pet && !self.edit && !self.home_focus && !self.lyrics_full;
        let perches = if pet_shown {
            let geo = self.layout.geometry(self.window, 0.0);
            let widgets: Vec<Rectangle> = geo.columns.iter().filter(|(i, _)| *i != Item::Middle).map(|(_, r)| *r).collect();
            motion::pet::perches(self.pet_choice(), self.window.width, &widgets)
        } else {
            Vec::new()
        };
        layers.push(motion::pet::layer(pet_shown, self.button_shows_pause(), self.pet_choice(), perches));
        if self.home_focus {
            // Everything but the page fades back and cannot be clicked: only the page is in focus.
            let geo = self.layout.geometry(self.window, if self.edit { EDIT_GAP } else { 0.0 });
            let fade = alpha(Color::BLACK, tint::FOCUS_FADE);
            let rects = geo.columns.iter().filter(|(i, _)| *i != Item::Middle).map(|(_, r)| *r).chain(self.layout.bar_on.then_some(geo.bar));
            for r in rects {
                let veil = container(Space::new())
                    .width(Length::Fixed(r.width))
                    .height(Length::Fixed(r.height))
                    .style(move |_| container::Style { background: Some(Background::Color(fade)), ..Default::default() });
                // It also swallows clicks: nothing outside the page can be selected or used.
                let veil = mouse_area(veil).on_press(Message::Noop).on_right_press(Message::Noop).interaction(mouse::Interaction::Idle);
                layers.push(pin(veil).x(r.x).y(r.y).width(Length::Fill).height(Length::Fill).into());
            }
        }
        if self.edit || self.home_focus {
            if let Some(p) = self.popup {
                layers.push(self.popup_view(p));
            }
        } else if !self.layout.has(Item::Middle) && !self.layout.has(Item::Sidebar) && !self.layout.has(Item::Queue) {
            // Without the page there is no Edit Mode button: a sidebar or queue header offers one,
            // and only when there is none of those either does it float.
            let b = text_button(i18n::tr("EDIT LAYOUT"), self.accent, false)
                .on_press(Message::ToggleEdit);
            layers.push(container(b).width(Length::Fill).align_x(Alignment::End).padding(space::S).into());
        }
        if self.lyrics_full {
            layers.push(self.lyrics_full_view());
        }
        // The widget shortcut lies under every dialog. Always three places, shown or not, so the dialog keeps its own
        // place in the stack (and with it its scroll and its typed text).
        self.dock_probe_update();
        layers.push(match self.dock_drop_guide() {
            Some(z) => self.drop_zone(z),
            None => Space::new().into(),
        });
        let mut dock = self.dock_layers().into_iter();
        for _ in 0..2 {
            layers.push(dock.next().unwrap_or_else(|| Space::new().into()));
        }
        self.push_dialog(&mut layers);
        if self.autoscroll.is_some() {
            // Catches every click, so the one that stops auto-scroll opens nothing underneath.
            layers.push(
                mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill))
                    .on_press(Message::StopAutoscroll)
                    .on_right_press(Message::StopAutoscroll)
                    .interaction(mouse::Interaction::Idle)
                    .into(),
            );
        }
        if let Some(anchor) = self.autoscroll {
            let marker = container(icon(ph::ARROWS_OUT_CARDINAL, icon_size::M).color(self.accent))
                .center(Length::Fixed(size::TARGET))
                .style(|_| card_style());
            layers.push(pin(marker).x(anchor.x - size::TARGET / 2.0).y(anchor.y - size::TARGET / 2.0).width(Length::Fill).height(Length::Fill).into());
        }
        if let Some(s) = self.home_drag {
            // The same drop box and ghost as when dragging a panel or a queue song.
            if let Some(z) = self.home_zone {
                layers.push(self.drop_zone(z));
            }
            layers.push(self.ghost(i18n::upper(s.name())));
        }
        let area = self.middle_rect().unwrap_or_else(|| Rectangle::new(Point::ORIGIN, self.window));
        layers.extend(self.notice_layers(area));
        layers.extend(self.pin_notice_layer());
        layers.push(self.leaving_menu_layer());
        // Menus and popovers are above the notices: a right-click menu may cover one.
        if let Some(s) = self.home_menu {
            layers.push(self.home_menu_view(s));
        }
        if let Some((r, at)) = &self.song_menu {
            layers.push(self.song_menu_view(r, *at));
        }
        if let Some((entries, at)) = &self.link_menu {
            layers.push(self.context_menu(*at, entries.clone(), Message::CloseLinkMenu));
        }
        if let Some((item, at)) = self.panel_menu {
            layers.push(self.panel_menu_view(item, at));
        }
        if let Some(full) = self.lyric_menu {
            layers.push(self.lyrics_options_view(full));
        }
        if let Some(perms) = self.party_perms_view() {
            layers.push(perms);
        }
        if self.party_pick {
            layers.push(self.party_pick_view());
        }
        if self.devices.menu.is_some() {
            layers.push(self.devices_view());
        }
        if self.emoji_pick.is_some() {
            layers.push(self.emoji_view());
        }
        if self.suggest_pick.is_some() {
            layers.push(self.suggest_pick_view());
        }
        if self.notes_open {
            layers.push(self.notes_view());
        }
        if let Some(at) = self.bar_more {
            layers.push(self.bar_more_view(at));
        }
        if let Some((user, _)) = &self.react_menu {
            layers.push(self.react_view(user));
        }
        if let Some(i) = self.fq_drag {
            if let Some(r) = self.fq_zone {
                layers.push(self.drop_zone(r));
            }
            layers.push(self.ghost(i18n::upper(&self.queue_entry(i).0)));
        }
        if self.song_drag.is_some() || self.qdrag.is_some() {
            // Where the song will go: the same transparent box as when dragging a queue row or a widget.
            match self.song_target() {
                Some(SongTarget::Playlist(id, _)) => self.push_place(&mut layers, &id),
                Some(SongTarget::Pins) => self.push_place(&mut layers, "__pins"),
                Some(SongTarget::NewPlaylist) => {
                    if let Some(r) = self.middle_rect() {
                        let words = container(text(i18n::upper(i18n::tr("New playlist with this song"))).size(ty::CAPTION).font(body_bold()).color(self.accent)).center(Length::Fill);
                        layers.push(self.drop_zone_with(r, words.into()));
                    }
                }
                None => {}
            }
        }
        if let Some(i) = self.pin_drag {
            // Where the pinned thing will land: the same transparent box as every other drag.
            if let Some(to) = self.hover_pin.filter(|to| *to != i) {
                self.push_place(&mut layers, &format!("pin:{to}"));
            }
            layers.push(self.ghost(i18n::upper(&self.pinned.get(i).map_or_else(String::new, |p| p.name.clone()))));
        }
        if let Some(id) = &self.song_drag {
            let title = self.library.as_ref().and_then(|l| l.song(id)).map_or_else(String::new, |s| s.title.clone());
            layers.push(self.ghost(self.song_drag_words(&title)));
        }
        if let Some(i) = self.qdrag {
            // Same drop indicator and ghost as when dragging a section.
            if let Some(r) = self.qzone {
                layers.push(self.drop_zone(r));
            }
            layers.push(self.ghost(self.song_drag_words(&self.queue_entry(i).0)));
        }
        stack(layers).width(Length::Fill).height(Length::Fill).into()
    }

    /// Left and right as the user means them (on the screen) in the order of the layout's
    /// columns: a mirrored window has them the other way round.
    pub(super) fn seen_dir(&self, dir: Dir) -> Dir {
        match (i18n::is_rtl(), dir) {
            (true, Dir::Left) => Dir::Right,
            (true, Dir::Right) => Dir::Left,
            _ => dir,
        }
    }

    pub(super) fn base_view(&self) -> Element<'_, Message> {
        if let Some(a) = &self.anim {
            return self.animated_view(a);
        }
        let gap = 0.0;
        let hair = stroke::HAIRLINE;

        let entries: Vec<Element<'_, Message>> = if !self.layout.bar_on {
            self.layout.columns.iter().map(|&i| self.column_cell(i)).collect()
        } else {
        // Panels that eat the bar sit beside it at full height; the rest share
        // one block with the bar. Eaters are always at the edges, so the
        // block is one contiguous run: [eaters] [band + bar] [eaters].
        let (mut before, mut middle, mut after) = (Vec::new(), Vec::new(), Vec::new());
        for &item in &self.layout.columns {
            if !self.layout.eats(item) {
                middle.push(item);
            } else if middle.is_empty() {
                before.push(item);
            } else {
                after.push(item);
            }
        }

        let mut band = row![].spacing(gap);
        for (i, item) in middle.iter().enumerate() {
            if i > 0 {
                band = band.push(hairline_v());
            }
            band = band.push(self.column_cell(*item));
        }
        let band = band.height(Length::Fill);
        let bar = self.section(Item::Bar);
        let divider = || -> Element<'_, Message> {
            hairline_h()
        };
        let block = match self.layout.bar {
            BarPos::Top => column![bar, divider(), band],
            BarPos::Bottom => column![band, divider(), bar],
        }
        .spacing(gap);
        // A block of fixed-width panels must not stretch (the bar inside is `Fill`).
        let block_w = if middle.iter().any(|&i| self.layout.fixed_width(i).is_none()) {
            Length::Fill
        } else {
            let fixed: f32 = middle.iter().filter_map(|&i| self.layout.fixed_width(i)).sum();
            if self.layout.has_fill_column() {
                Length::Fixed(fixed + (gap + hair) * middle.len().saturating_sub(1) as f32)
            } else {
                Length::FillPortion(fixed.round() as u16) // no page: the panels share the width
            }
        };
        let block = container(block).width(block_w).height(Length::Fill);

        let mut entries: Vec<Element<'_, Message>> = before.into_iter().map(|i| self.column_cell(i)).collect();
        entries.push(block.into());
        entries.extend(after.into_iter().map(|i| self.column_cell(i)));
        entries
        };
        let mut page = row![].spacing(gap);
        for (i, e) in entries.into_iter().enumerate() {
            if i > 0 {
                page = page.push(hairline_v());
            }
            page = page.push(e);
        }
        let page = page.height(Length::Fill);
        let page: Element<'_, Message> = if self.edit {
            column![self.edit_bar(), page].height(Length::Fill).into()
        } else {
            page.into()
        };

        let mut root = container(page)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(if self.edit { EDIT_GAP } else { 0.0 })
            .style(|_| container::Style {
                background: Some(Background::Color(pal().bg_base)),
                text_color: Some(pal().text_primary),
                ..Default::default()
            });
        root = root.clip(true);

        let mut layers: Vec<Element<'_, Message>> = vec![root.into()];
        if self.edit && !self.home_focus {
            layers.extend(self.controls_layer(self.rects()));
        }
        if let Some(item) = self.drag {
            layers.extend(self.drag_feedback(item));
        } else if self.press.is_none() && !self.home_focus {
            layers.extend(self.resize_handles());
        }
        let shell = stack(layers).width(Length::Fill).height(Length::Fill);
        // While dragging, every pixel shows the "grabbing" cursor.
        mouse_area(shell)
            .interaction(if self.drag.is_some() {
                mouse::Interaction::Grabbing
            } else if self.bar_span.is_some() {
                mouse::Interaction::ResizingHorizontally
            } else if let Some((item, _)) = self.resizing {
                if item == Item::Bar { mouse::Interaction::ResizingVertically } else { mouse::Interaction::ResizingHorizontally }
            } else {
                mouse::Interaction::None
            })
            .into()
    }

    /// Thin strips on the edges you can drag: the bar's inner edge (height) and
    /// the page-facing edge of each resizable panel (width).
    pub(super) fn resize_handles(&self) -> Vec<Element<'_, Message>> {
        let g = if self.edit { EDIT_GAP } else { 0.0 };
        let geo = self.layout.geometry(self.window, g);
        let strip = g.max(space::XS);
        let mut out = Vec::new();

        // The bar's height can be dragged any time; its ends (which columns it spans) in Edit Mode only.
        if self.layout.bar_on {
        let r = geo.bar;
        let edge = match self.layout.bar {
            BarPos::Bottom => r.y - g / 2.0,
            BarPos::Top => r.y + r.height + g / 2.0,
        };
        out.push(self.handle(Item::Bar, r.x, (edge - strip / 2.0).max(0.0), r.width, strip, None));

        if self.edit {
            // The bar's two ends: drag sideways to eat (or give back) neighbouring columns.
            let edge_w = g.max(space::XS);
            let (lx, rx) = (r.x - g, r.x + r.width);
            out.push(self.span_handle(Dir::Left, lx, r.y, edge_w, r.height));
            out.push(self.span_handle(Dir::Right, rx, r.y, edge_w, r.height));
        }
        }

        let page_x = geo.columns.iter().find(|(i, _)| *i == Item::Middle).map_or(0.0, |(_, r)| r.x);
        for (item, r) in &geo.columns {
            if self.layout.fixed_width(*item).is_none() || !self.layout.columns.contains(item) {
                continue;
            }
            let r = match self.layout.stack_of(*item) {
                Some(s) => {
                    let other = if s.host == *item { s.other } else { s.host };
                    match geo.columns.iter().find(|(i, _)| *i == other) {
                        Some((_, o)) => Rectangle::new(Point::new(r.x, r.y.min(o.y)), Size::new(r.width, (r.y + r.height).max(o.y + o.height) - r.y.min(o.y))),
                        None => *r,
                    }
                }
                None => *r,
            };
            let r = &r;
            // In edit mode the strip fills the gap between panels; otherwise it
            // sits just inside the panel so it never covers the page's scrollbar.
            let x = if r.x < page_x {
                if self.edit { r.x + r.width } else { r.x + r.width - strip }
            } else if self.edit {
                r.x - g
            } else {
                r.x
            };
            // One handle for the whole stack: it runs the full window height, so the
            // edge can also be grabbed beside the bar, not just beside the panel.
            let (mut top, mut bottom) = (g + self.layout.top_inset, self.window.height - g);
            // Where the bar crosses the edge it is the bar's (its progress line, say), not the panel's.
            if self.layout.bar_on {
                let b = geo.bar;
                if x + strip > b.x && x < b.x + b.width {
                    match self.layout.bar {
                        BarPos::Bottom => bottom = bottom.min(b.y - g),
                        BarPos::Top => top = top.max(b.y + b.height + g),
                    }
                }
            }
            // The strip grabs along the whole height, but only the panel's own part lights up.
            out.push(self.handle(*item, x, top, strip, (bottom - top).max(0.0), Some((r.y, r.height))));
        }
        for s in &self.layout.stacks {
            let (first, second) = if s.other_on_top { (s.other, s.host) } else { (s.host, s.other) };
            let find = |i: Item| geo.columns.iter().find(|(c, _)| *c == i).map(|(_, r)| *r);
            if let (Some(a), Some(b)) = (find(first), find(second)) {
                let seam = (a.y + a.height + b.y) / 2.0;
                out.push(self.split_handle(s.host, a.x, seam - strip / 2.0, a.width, strip));
            }
        }
        out
    }

    pub(super) fn span_handle(&self, dir: Dir, x: f32, y: f32, w: f32, h: f32) -> Element<'_, Message> {
        let (accent, active) = (self.accent, self.bar_span == Some(dir));
        let line = container(Space::new().width(Length::Fixed(w)).height(Length::Fixed(h))).style(move |_| container::Style {
            background: active.then(|| Background::Color(alpha(accent, tint::HANDLE))),
            ..Default::default()
        });
        container(mouse_area(line).on_press(Message::StartBarSpan(dir)).interaction(mouse::Interaction::ResizingHorizontally))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding { top: y.max(0.0), left: x.max(0.0), ..Padding::ZERO })
            .into()
    }

    pub(super) fn split_handle(&self, host: Item, x: f32, y: f32, w: f32, h: f32) -> Element<'_, Message> {
        let (accent, active) = (self.accent, self.split_drag == Some(host));
        let line = container(Space::new().width(Length::Fixed(w)).height(Length::Fixed(h))).style(move |_| container::Style {
            background: active.then(|| Background::Color(alpha(accent, tint::HANDLE))),
            ..Default::default()
        });
        let menu = menu_views::stack_entries(&self.layout, host);
        let mut grip = mouse_area(line).on_press(Message::StartSplit(host)).interaction(mouse::Interaction::ResizingVertically);
        // (With a pinned widget in the stack there is nothing to offer, so no empty menu opens.)
        if !menu.is_empty() {
            grip = grip.on_right_press(Message::LinkMenu(menu));
        }
        container(grip)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding { top: y.max(0.0), left: x, ..Padding::ZERO })
            .into()
    }

    /// `visible`: (top, height) of the part to highlight while dragging, if not all of it.
    pub(super) fn handle(&self, item: Item, x: f32, y: f32, w: f32, h: f32, visible: Option<(f32, f32)>) -> Element<'_, Message> {
        let (accent, active) = (self.accent, self.resizing.map(|r| r.0) == Some(item));
        let cursor = if item == Item::Bar { mouse::Interaction::ResizingVertically } else { mouse::Interaction::ResizingHorizontally };
        let lit = move |wd: f32, ht: f32| {
            container(Space::new().width(Length::Fixed(wd)).height(Length::Fixed(ht))).style(move |_| container::Style {
                background: Some(Background::Color(alpha(accent, tint::HANDLE))),
                ..Default::default()
            })
        };
        let line: Element<'_, Message> = match (active, visible) {
            (true, Some((top, height))) => column![Space::new().height(Length::Fixed((top - y).max(0.0))), lit(w, height)]
                .width(Length::Fixed(w))
                .height(Length::Fixed(h))
                .into(),
            (true, None) => lit(w, h).into(),
            _ => Space::new().width(Length::Fixed(w)).height(Length::Fixed(h)).into(),
        };
        container(mouse_area(line).on_press(Message::StartResize(item)).interaction(cursor))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding { top: y, left: x, ..Padding::ZERO })
            .into()
    }

    pub(super) fn bar_glows<'a>(&self) -> Element<'a, Message> {
        self.bar_fill(1.0)
    }

    pub(super) fn on_bar(&self, want: Color) -> Color {
        match self.bar_wash() {
            Some((first, second, room)) => glow::words_on_fill(want, pal().bg_base, first, second, room),
            None => want,
        }
    }

    pub(super) fn icon_on_bar(&self, want: Color) -> Color {
        match self.bar_wash() {
            Some((first, second, room)) => glow::icon_on_fill(want, pal().bg_base, first, second, room),
            None => want,
        }
    }

    /// The `look` of a button on the bar, with its glyph held to that.
    pub(super) fn bar_look(&self, look: impl Fn(&Theme, button::Status) -> button::Style) -> impl Fn(&Theme, button::Status) -> button::Style {
        let (wash, ground) = (self.bar_wash(), pal().bg_base);
        move |theme, status| {
            let drawn = look(theme, status);
            match wash {
                Some((first, second, room)) => glow::inked(drawn, status, |want| glow::icon_on_fill(want, ground, first, second, room)),
                None => drawn,
            }
        }
    }

    /// The song's name on the bar: it never reads worse than the quiet words under it.
    pub(super) fn title_on_bar(&self) -> Color {
        match self.bar_wash() {
            Some((first, second, room)) => glow::title_on_fill(pal().text_primary, pal().text_secondary, pal().bg_base, first, second, room),
            None => pal().text_primary,
        }
    }

    /// The two colours of the bar's fill and how much of their strength they keep; none with the glow off.
    fn bar_wash(&self) -> Option<(Color, Color, f32)> {
        if !self.prefs.bar_glow {
            return None;
        }
        let strength = self.prefs.glow_strength as f32 / 100.0;
        // Without gradients the fill is one flat wash of half the strength.
        let (second, room) = if pal().gradients { (accent::second_colour(self.accent), strength) } else { (self.accent, strength * 0.5) };
        Some((self.accent, second, room))
    }

    /// `bar_glows` keeping `room` of its strength.
    pub(super) fn bar_fill<'a>(&self, room: f32) -> Element<'a, Message> {
        if !self.prefs.bar_glow {
            return Space::new().width(Length::Fill).height(Length::Fill).into();
        }
        let room = room * self.prefs.glow_strength as f32 / 100.0;
        glow::bar(self.bar_motion, self.accent, accent::second_colour(self.accent), self.motion, room).into()
    }

    /// Outer size of a section.
    pub(super) fn dims(&self, item: Item) -> (Length, Length) {
        match item {
            // With no page, the panels share the whole width in proportion to their own.
            Item::Sidebar if !self.layout.has_fill_column() => (Length::FillPortion(self.layout.sidebar_w.round() as u16), Length::Fill),
            Item::Queue if !self.layout.has_fill_column() => (Length::FillPortion(self.layout.queue_w.round() as u16), Length::Fill),
            Item::Sidebar => (Length::Fixed(self.layout.sidebar_w), Length::Fill),
            Item::Queue => (Length::Fixed(self.layout.queue_w), Length::Fill),
            Item::Lyrics if !self.layout.has_fill_column() => (Length::FillPortion(self.layout.lyrics_w.round() as u16), Length::Fill),
            Item::Lyrics => (Length::Fixed(self.layout.lyrics_w), Length::Fill),
            Item::Visualizer if !self.layout.has_fill_column() => (Length::FillPortion(self.layout.visualizer_w.round() as u16), Length::Fill),
            Item::Visualizer => (Length::Fixed(self.layout.visualizer_w), Length::Fill),
            Item::Equalizer if !self.layout.has_fill_column() => (Length::FillPortion(self.layout.equalizer_w.round() as u16), Length::Fill),
            Item::Equalizer => (Length::Fixed(self.layout.equalizer_w), Length::Fill),
            Item::Chat if !self.layout.has_fill_column() => (Length::FillPortion(self.layout.chat_w.round() as u16), Length::Fill),
            Item::Chat => (Length::Fixed(self.layout.chat_w), Length::Fill),
            Item::Middle => (Length::Fill, Length::Fill),
            Item::Bar => (Length::Fill, Length::Fixed(self.layout.bar_total() + Layout::bar_extra(if self.edit { EDIT_GAP } else { 0.0 }))),
        }
    }

    /// A section as shown: plain normally; shrunk, outlined and grabbable in edit mode.
    pub(super) fn section(&self, item: Item) -> Element<'_, Message> {
        self.section_at(item, None)
    }

    /// `size` overrides the section's normal dimensions (used while sliding).
    pub(super) fn section_at(&self, item: Item, size: Option<Size>) -> Element<'_, Message> {
        self.section_dims(item, size, None)
    }
}
