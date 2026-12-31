//! The queue widget and the widget shortcut.

use iced::widget::column;

use super::*;

/// What a queue row's words and icons are drawn in: the playing row stands on its dimmed box, so they are held to be read there.
#[derive(Clone, Copy)]
struct RowInks {
    title: Color,
    second: Color,
    /// A button at rest, and one that is on.
    icon: Color,
    icon_on: Color,
    /// The box behind the row, when it has one.
    place: Option<namebox::Inks>,
}

impl RowInks {
    /// `playing` on `ground`, or a row like the others.
    fn of(playing: bool, ground: Color, accent: Color) -> RowInks {
        use ui::palette::{readable_on, ICON_ON_FILL, WORDS_ON_FILL};
        if !playing {
            return RowInks { title: pal().text_primary, second: pal().text_secondary, icon: pal().text_muted, icon_on: accent, place: None };
        }
        let inks = namebox::place_inks(ground, accent);
        let held = |want: Color, least: f32| readable_on(want, inks.right, least);
        RowInks { title: inks.words, second: held(pal().text_secondary, WORDS_ON_FILL), icon: held(pal().text_muted, ICON_ON_FILL), icon_on: inks.words, place: Some(inks) }
    }
}

/// A queue row's face: the dimmed name box for the one that plays, the wash of the pointer, or its look while it is dragged.
fn queue_face<'a>(body: container::Container<'a, Message>, place: Option<namebox::Inks>, lifted: bool, hovered: bool, accent: Color) -> Element<'a, Message> {
    let place = place.filter(|_| !lifted);
    let wash = place.map_or(accent, |inks| inks.words);
    let body = body.width(Length::Fill).height(Length::Fixed(QUEUE_ROW_H)).padding(queue_row_padding()).align_y(Alignment::Center).style(move |_| container::Style {
        background: if lifted { Some(Background::Color(pal().bg_lifted)) } else { hovered.then(|| Background::Color(alpha(wash, tint::HOVER))) },
        // The row being dragged keeps its place marked, like a selected section being dragged
        // in Edit Mode: a faded accent stroke.
        border: if lifted {
            iced::Border { color: alpha(accent, tint::LIFTED), width: stroke::SELECTED, radius: pal().soft.into() }
        } else {
            iced::Border { radius: pal().soft.into(), ..Default::default() }
        },
        ..Default::default()
    });
    match place {
        Some(inks) => namebox::still_box(inks, accent, pal().soft.into(), body),
        None => body.into(),
    }
}

impl App {
    /// Cover art id of queue entry `i`, if it is a server song that has one.
    pub(super) fn queue_cover(&self, i: usize) -> Option<&str> {
        self.queue.meta(self.queue.id_at(i)?)?.cover_art.as_deref()
    }

    fn queue_star(&self, i: usize, hovered: bool, inks: RowInks) -> Element<'_, Message> {
        let hot = hovered || matches!(self.song_menu, Some((SongRef::Queue(j), _)) if j == i);
        let song = self.song_id_of(&SongRef::Queue(i));
        let starred = song.as_ref().is_some_and(|s| self.favourites.contains(s));
        match song {
            Some(song) if starred || hot => {
                let words = if starred { i18n::tr("Remove from favourites") } else { i18n::tr("Add to favourites") };
                let msg = (!self.edit && can_star(&song, self.server.is_some())).then(|| Message::ToggleFavouriteOf(song));
                self.row_action_in(ph::STAR, starred, if starred { inks.icon_on } else { inks.icon }, words, msg)
            }
            _ => Space::new().width(Length::Fixed(size::TARGET)).height(Length::Fixed(size::TARGET)).into(),
        }
    }

    /// The end of a queue row: its star and, while the pointer is on the row or its menu is open, a button that takes the
    /// song out. A listener's queue is the DJ's, so there is none for one. Both keep their room, so nothing moves.
    fn queue_row_actions(&self, i: usize, hovered: bool, inks: RowInks) -> Element<'_, Message> {
        let hot = hovered || matches!(self.song_menu, Some((SongRef::Queue(j), _)) if j == i);
        let remove: Element<'_, Message> = match self.queue.id_at(i) {
            Some(id) if hot && !self.follows_dj() => self.row_action_in(ph::X, false, inks.icon, i18n::tr("Remove from the queue"), (!self.edit).then_some(Message::RemoveFromQueue(id))),
            _ => Space::new().width(Length::Fixed(size::TARGET)).height(Length::Fixed(size::TARGET)).into(),
        };
        row![self.queue_star(i, hovered, inks), remove].spacing(space::XS).into()
    }

    /// (title, artist) of the queue's row `i` (play order).
    pub(super) fn queue_entry(&self, i: usize) -> (String, String) {
        if let Some(meta) = self.queue.id_at(i).and_then(|id| self.queue.meta(id)) {
            (meta.title.clone(), meta.artist.clone().unwrap_or_default())
        } else if let Some(track) = self.queue.id_at(i).and_then(|id| self.queue.get(id)) {
            let name = track.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            (name, i18n::tr("Local file").into())
        } else {
            (i18n::tr("Nothing playing").into(), String::new())
        }
    }

    pub(super) fn queue_len(&self) -> usize {
        self.queue.len()
    }

    pub(super) fn playing_row(&self) -> usize {
        if self.player.is_some() { self.current_index() } else { 0 }
    }

    /// The queue panel's content area in window coordinates (inside the Edit Mode frame, if any).
    pub(super) fn queue_inner(&self) -> Option<Rectangle> {
        self.panel_inner(Item::Queue)
    }

    pub(super) fn panel_inner(&self, item: Item) -> Option<Rectangle> {
        // A widget shown in the shortcut's popup has no panel: its place is the popup, so everything that is measured
        // from the panel (its size, where it is drawn, what is under the pointer) works the same.
        if let Some(pop) = self.dock_pop_rect(item) {
            return Some(pop);
        }
        let g = if self.edit { EDIT_GAP } else { 0.0 };
        let r = match self.layout.geometry(self.window, g).columns.into_iter().find(|(i, _)| *i == item) {
            Some((_, r)) => r,
            None => self.anim.as_ref()?.gone.iter().find(|(i, _, _)| *i == item)?.1,
        };
        let inset = 0.0; // frame padding + border in Edit Mode
        Some(Rectangle::new(
            Point::new(r.x + inset, r.y + inset + if self.edit { size::EDIT_TAG_H } else { 0.0 }),
            Size::new((r.width - 2.0 * inset).max(0.0), (r.height - 2.0 * inset - if self.edit { size::EDIT_CONTROLS_H + size::EDIT_TAG_H } else { 0.0 }).max(0.0)),
        ))
    }

    /// The widgets the shortcut can open in its popup.
    pub(super) fn dock_items() -> [Item; 5] {
        [Item::Queue, Item::Lyrics, Item::Visualizer, Item::Equalizer, Item::Chat]
    }

    pub(super) fn dock_icon(item: Item) -> char {
        match item {
            Item::Queue => ph::QUEUE,
            Item::Lyrics => ph::QUOTES,
            Item::Visualizer => ph::CHART_BAR,
            Item::Equalizer => ph::SLIDERS_HORIZONTAL,
            _ => ph::USERS_THREE,
        }
    }

    /// Is a menu, popover, dialog or picker open (a click outside the shortcut's popup then belongs to that, not to the shortcut)?
    pub(super) fn other_overlay_open(&self) -> bool {
        self.lyric_menu.is_some()
            || self.song_menu.is_some()
            || self.link_menu.is_some()
            || self.react_menu.is_some()
            || self.emoji_pick.is_some()
            || self.suggest_pick.is_some()
            || self.popup.is_some()
            || self.dialog.is_some()
            || self.party_pick
            || self.devices.menu.is_some()
            || self.notes_open
            || self.party_engine.perms_open
            || self.bar_more.is_some()
            || self.dock_options
    }

    /// Is the shortcut on screen: at the bottom right of the Page widget, whichever page is in it, outside Edit Mode and the setup screen.
    pub(super) fn dock_on_page(&self) -> bool {
        // (Full-screen lyrics cover the page, and the shortcut belongs to the page. It steps aside while APPLY and DISCARD
        // float in its corner.)
        // (A dialog lies over it and leaves it there, so Add to playlist from its popup does not take the popup away.)
        self.dock_visible && self.look_float_room() == 0.0 && !self.needs_setup() && !self.edit && !self.home_focus && !self.lyrics_full && self.layout.has(Item::Middle)
    }

    /// Can its widget open: the widget is not already on screen as a panel of the layout.
    pub(super) fn dock_available(&self) -> bool {
        self.dock_on_page() && !self.layout.has(self.dock_item)
    }

    /// Is `item` open in the popup right now.
    pub(super) fn dock_shows(&self, item: Item) -> bool {
        self.dock_open && self.dock_item == item && self.dock_available()
    }

    /// Tell the wrapper around the page where the shortcut rests, so it can find out what is clickable under it.
    pub(super) fn dock_probe_update(&self) {
        let p = &self.dock_avoid;
        let target = match (self.dock_on_page(), self.dock_press.is_some_and(|d| d.dragging), self.middle_rect()) {
            (true, false, Some(page)) => {
                let (fx, fy) = self.dock_corner();
                // It slides away from its corner: left from a right corner, right from a left one; down from the top, up from the bottom.
                p.page.set(page);
                p.room.set(Rectangle::new(Point::new(page.x + space::L, page.y + space::L), Size::new((page.width - 2.0 * space::L).max(0.0), (page.height - 2.0 * space::L).max(0.0))));
                p.toward.set(iced::Vector::new(if fx > 0.5 { 1.0 } else { -1.0 }, if fy > 0.5 { 1.0 } else { -1.0 }));
                p.max_shift.set(iced::Vector::new(size::DOCK_AVOID_MAX, size::DOCK_AVOID_MAX_Y));
                Some(dock::geometry(page, self.dock_size, 0.0, 0.0, self.dock_fx, self.dock_fy, iced::Vector::ZERO).button)
            }
            _ => None,
        };
        p.target.set(target);
    }

    /// The corner the shortcut is in or heads for: `fx` 1 is a left corner, `fy` 1 a top one.
    pub(super) fn dock_corner(&self) -> (f32, f32) {
        (if self.dock_fx > 0.5 { 1.0 } else { 0.0 }, if self.dock_fy > 0.5 { 1.0 } else { 0.0 })
    }

    /// The widget the shortcut stands for must not be a panel of the layout already (then it could not open): when it is, the
    /// first widget that is not one takes its place.
    pub(super) fn dock_pick_free(&mut self) {
        if !self.layout.has(self.dock_item) {
            return;
        }
        if let Some(free) = [Item::Chat, Item::Equalizer, Item::Visualizer, Item::Lyrics, Item::Queue].into_iter().find(|i| !self.layout.has(*i)) {
            self.dock_item = free;
        }
    }

    /// While the shortcut is dragged: the corner it will go to, drawn as the same drop box as in the queue and in Edit Mode.
    pub(super) fn dock_drop_guide(&self) -> Option<Rectangle> {
        if !self.dock_press.is_some_and(|d| d.dragging) {
            return None;
        }
        let page = self.middle_rect()?;
        let (fx, fy) = self.dock_corner();
        Some(dock::geometry(page, self.dock_size, 0.0, 0.0, fx, fy, iced::Vector::ZERO).button)
    }

    /// The pointer moved: a press on the shortcut becomes a drag after `SONG_DRAG_MIN`, and the shortcut then follows the pointer.
    pub(super) fn cursor_moved_dock(&mut self, p: Point) {
        let Some(mut press) = self.dock_press else { return };
        if !press.dragging && (p.x - press.start.x).hypot(p.y - press.start.y) >= size::SONG_DRAG_MIN {
            press.dragging = true;
            self.dock_goal = None;
        }
        if press.dragging {
            if let Some(page) = self.middle_rect() {
                let btn = size::DOCK_BTN;
                let (tx, ty) = ((page.width - 2.0 * space::L - btn).max(1.0), (page.height - 2.0 * space::L - btn).max(1.0));
                let (right, bottom) = (page.x + page.width - space::L - btn, page.y + page.height - space::L - btn);
                self.dock_fx = ((right - (p.x - press.grab.x)) / tx).clamp(0.0, 1.0);
                self.dock_fy = ((bottom - (p.y - press.grab.y)) / ty).clamp(0.0, 1.0);
            }
        }
        self.dock_press = Some(press);
    }

    /// The shortcut's and its popup's background: the theme's floating surface, or a soft wash of the accent.
    pub(super) fn dock_fill(&self) -> Color {
        match self.dock_bg {
            2 => alpha_over(pal().bg_base, self.accent, tint::ON),
            _ => pal().bg_overlay,
        }
    }

    /// Does the shortcut stand in for this widget's own button (the lyrics button in the player bar, the party button in the title bar)?
    pub(super) fn dock_hides(&self, item: Item) -> bool {
        self.dock_on_page() && self.dock_item == item && !self.layout.has(item)
    }

    pub(super) fn dock_geo(&self) -> Option<dock::Geometry> {
        (self.dock_on_page() || self.dock_fade > 0.0).then(|| self.middle_rect()).flatten().map(|page| dock::geometry(page, self.dock_size, ease3(self.dock_t), ease3(self.dock_hide_t), self.dock_fx, self.dock_fy, self.dock_shift))
    }

    pub(super) fn dock_pop_rect(&self, item: Item) -> Option<Rectangle> {
        self.dock_shows(item).then(|| self.dock_geo()).flatten().map(|g| g.pop)
    }

    pub(super) fn dock_hide_goal(&self) -> f32 {
        if self.dock_open && self.dock_auto_hide && self.dock_available() { 1.0 } else { 0.0 }
    }

    /// 1 while the pointer is on the shortcut (or its options are open): the options button slides in.
    pub(super) fn dock_hover_goal(&self) -> f32 {
        let Some(page) = self.dock_on_page().then(|| self.middle_rect()).flatten() else { return 0.0 };
        let full = dock::geometry(page, self.dock_size, 1.0, 0.0, self.dock_fx, self.dock_fy, self.dock_shift).bar;
        if self.dock_options || (self.dialog.is_none() && self.dock_hide_t < 0.5 && full.contains(self.cursor)) { 1.0 } else { 0.0 }
    }

    pub(super) fn dock_layers(&self) -> Vec<Element<'_, Message>> {
        let Some(geo) = self.dock_geo() else { return Vec::new() };
        let accent = self.accent;
        let item = self.dock_item;
        let avail = !self.layout.has(item);
        let open = self.dock_shows(item);
        let ease = ease3(self.dock_t);
        let name = item.name().to_string();
        let words = if !avail { i18n::trf("{} is already on screen", &[name.clone()]) } else if open { i18n::tr("Shrink to the shortcut").to_string() } else { i18n::trf("Open {}", &[name.clone()]) };
        // The button reacts to the press itself (not the release), so it can be dragged: a press that does not move is a click (`Released`).
        let ink = if open { accent } else if avail { pal().text_secondary } else { pal().text_disabled };
        let face = container(icon(Self::dock_icon(item), icon_size::M).color(ink)).center(Length::Fixed(size::DOCK_BTN));
        let face = veil::veil(face, if avail { alpha(accent, tint::HOVER) } else { Color::TRANSPARENT });
        let face: Element<'_, Message> = if avail { mouse_area(face).on_press(Message::DockPress).interaction(mouse::Interaction::Pointer).into() } else { face.into() };
        let main = tip(face, &words);
        // The options button slides in at the left: its room grows with `ease`, and the box behind grows with it.
        // Like the main button it reacts to the press (a release can be lost while the view is rebuilt every frame, as it is while music plays).
        let opt_x = if self.dock_corner().0 > 0.5 { geo.bar.x + size::DOCK_BTN } else { geo.bar.x };
        let opt_hot = Rectangle::new(Point::new(opt_x, geo.bar.y), Size::new(size::DOCK_BTN, size::DOCK_BTN)).contains(self.cursor);
        let opt_ink = if self.dock_options { accent } else if opt_hot { pal().text_primary } else { pal().text_secondary };
        let opt_face = veil::veil(container(icon(ph::DOTS_THREE, icon_size::M).color(opt_ink)).center(Length::Fixed(size::DOCK_BTN)), if opt_hot { alpha(accent, tint::HOVER) } else { Color::TRANSPARENT });
        let options = container(tip(mouse_area(opt_face).on_press(Message::DockOptions).interaction(mouse::Interaction::Pointer), i18n::tr("Shortcut options")))
            .width(Length::Fixed(size::DOCK_BTN * ease))
            .height(Length::Fixed(size::DOCK_BTN))
            .align_x(if self.dock_corner().0 > 0.5 { iced::alignment::Horizontal::Left } else { iced::alignment::Horizontal::Right })
            .clip(true);
        let rim = if open { accent } else { pal().border_strong };
        let fill = self.dock_fill();
        // The options button grows from the button towards the page's middle: to its left in a right corner, to its right in a left one.
        let strip = if self.dock_corner().0 > 0.5 { row![main, options] } else { row![options, main] };
        let bar = container(strip)
            .height(Length::Fixed(size::DOCK_BTN))
            .style(move |_| container::Style { background: Some(Background::Color(fill)), border: iced::Border { color: rim, width: stroke::HAIRLINE, radius: pal().soft.into() }, ..Default::default() });
        let Some(page) = self.middle_rect() else { return Vec::new() };
        // Sliding away (auto-hide), the button fades too.
        let gone = self.dock_hide_t.max(1.0 - self.dock_fade);
        let bar: Element<'_, Message> = if gone > 0.0 {
            let veil = alpha(pal().bg_base, ease3(gone));
            stack![bar, container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(veil)), border: iced::Border { radius: pal().soft.into(), ..Default::default() }, ..Default::default() })].into()
        } else {
            bar.into()
        };
        let mut layers: Vec<Element<'_, Message>> = Vec::new();
        let mut inner: Vec<Element<'_, Message>> = Vec::new();
        if open {
            let pop = geo.pop;
            let t = if self.animations { (now_ms().saturating_sub(self.dock_open_ms) as f32 / motion::ENTER.as_millis() as f32).clamp(0.0, 1.0) } else { 1.0 };
            let (seen, to_rise) = motion::coming(t);
            let widget: Element<'_, Message> = match item {
                Item::Queue => self.queue(),
                Item::Lyrics => self.lyrics_widget(),
                Item::Visualizer => self.visualizer_widget(),
                Item::Equalizer => self.equalizer_widget(),
                _ => self.party_widget(),
            };
            let mut card: Element<'_, Message> = container(widget).width(Length::Fixed(pop.width)).height(Length::Fixed(pop.height)).clip(true).style(move |_| container::Style { background: Some(Background::Color(fill)), ..card_style() }).into();
            if seen < 1.0 {
                let veil = alpha(pal().bg_base, 1.0 - seen);
                card = stack![card, container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(Background::Color(veil)), ..Default::default() })].into();
            }
            let card = pointer_owner(card);
            inner.push(container(card).width(Length::Fill).height(Length::Fill).padding(Padding { left: pop.x - page.x, top: pop.y - page.y + to_rise * motion::RISE, ..Padding::ZERO }).into());
        }
        inner.push(container(bar).width(Length::Fill).height(Length::Fill).padding(Padding { left: geo.bar.x - page.x, top: geo.bar.y - page.y, ..Padding::ZERO }).into());
        // Everything is clipped to the page, so a button that slides down (auto-hide) goes under the player bar and the window's edge.
        layers.push(container(container(stack(inner)).width(Length::Fixed(page.width)).height(Length::Fixed(page.height)).clip(true)).width(Length::Fill).height(Length::Fill).padding(Padding { left: page.x, top: page.y, ..Padding::ZERO }).into());
        if self.dock_options {
            layers.push(self.dock_options_view(geo.bar));
        }
        layers
    }

    /// The head of a side widget (`widget_head`); in the shortcut's popup its last button shrinks the popup.
    pub(super) fn widget_header<'a>(&self, item: Item, head: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        if !self.dock_shows(item) {
            return widget_head(head);
        }
        let shrink = tip(icon_button(ph::MINUS, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::DockToggle), i18n::tr("Shrink to the shortcut"));
        widget_head(row![container(head).width(Length::Fill), shrink].spacing(space::XS).align_y(Alignment::Center))
    }

    /// What the shrink button takes of the head's width.
    pub(super) fn shrink_room(&self, item: Item) -> f32 {
        if self.dock_shows(item) { size::TARGET + space::XS } else { 0.0 }
    }

    /// The shortcut's options: which widget it opens, how big the popup is, and hiding the shortcut.
    pub(super) fn dock_options_view(&self, anchor: Rectangle) -> Element<'_, Message> {
        let accent = self.accent;
        let fill = self.dock_fill();
        let mut list = column![].spacing(0.0);
        for item in Self::dock_items() {
            let on = item == self.dock_item;
            let free = !self.layout.has(item);
            let line = row![
                icon(Self::dock_icon(item), icon_size::S).color(if on { accent } else if free { pal().text_secondary } else { pal().text_disabled }),
                text(item.name().to_string()).size(ty::BODY).color(if on { accent } else if free { pal().text_primary } else { pal().text_disabled }).width(Length::Fill),
                if on { icon(ph::CHECK, icon_size::S).color(accent).into() } else { Element::from(Space::new()) },
            ]
            .spacing(space::S)
            .align_y(Alignment::Center);
            let b = button(container(line).center_y(Length::Fill)).width(Length::Fill).height(Length::Fixed(size::MENU_ROW_H)).padding([0.0, space::S]).style(row_button(accent, on)).on_press_maybe(free.then_some(Message::DockPick(item)));
            list = list.push(if free { b.into() } else { tip(b, &i18n::trf("{} is already on screen", &[item.name().to_string()])) });
        }
        let sizes = [i18n::tr("Small"), i18n::tr("Medium"), i18n::tr("Large")].map(str::to_string).to_vec();
        let grounds = [i18n::tr("Default"), i18n::tr("Accent")].map(str::to_string).to_vec();
        // Both lists as wide as the longest choice of either, so their edges meet.
        let pick_w = pick_width(sizes.iter().chain(&grounds), size::ZOOM_PICK_W);
        // Every line starts at the same inset (`space.s` inside the card's padding): the title, the widgets, the settings and the button.
        fn inset(e: Element<'_, Message>) -> Element<'_, Message> {
            container(e).padding([0.0, space::S]).width(Length::Fill).into()
        }
        let header = container(row![label(i18n::tr("Widget shortcut")), Space::new().width(Length::Fill), tip(icon_box(ph::X, icon_size::S, size::OPTIONS_HEADER_H).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::DockOptions), i18n::tr("Close"))].align_y(Alignment::Center)).height(Length::Fixed(size::OPTIONS_HEADER_H)).padding(Padding { left: space::S, ..Padding::ZERO }).align_y(Alignment::Center);
        let card = container(
            column![
                header,
                list,
                Self::fixed_row(self.popover_row(i18n::tr("Popup size"), "", self.choice_list(sizes, self.dock_size.min(2), pick_w, Message::DockSize))),
                Self::fixed_row(self.popover_row(i18n::tr("Background"), "", self.choice_list(grounds, usize::from(self.dock_bg == 2), pick_w, Message::DockBg))),
                Self::fixed_row(self.popover_switch_row(i18n::tr("Hide while open"), self.dock_auto_hide, true, Message::DockAutoHide)),
                Self::fixed_row(self.popover_switch_row(i18n::tr("Close on page click"), self.dock_close_outside, true, Message::DockCloseOnClick)),
                inset(text_button(i18n::tr("HIDE THE SHORTCUT"), accent, false).on_press(Message::DockHide).into()),
            ]
            .spacing(space::S),
        )
        .width(Length::Fixed(size::DOCK_OPTIONS_W))
        .height(Length::Fixed(size::DOCK_OPTIONS_H))
        .padding(space::M)
        .style(move |_| container::Style { background: Some(Background::Color(fill)), ..card_style() });
        self.popover(anchor, self.appear(card.into()), size::DOCK_OPTIONS_W, size::DOCK_OPTIONS_H, Message::DockOptions)
    }

    pub(super) fn lyrics_open(&self) -> bool {
        self.layout.has(Item::Lyrics) || self.dock_shows(Item::Lyrics)
    }

    pub(super) fn lyrics_inner(&self) -> Option<Rectangle> {
        self.panel_inner(Item::Lyrics)
    }

    /// Where the queue's rows are drawn, in window coordinates.
    pub(super) fn queue_view(&self) -> Option<Rectangle> {
        let r = self.queue_inner()?;
        let top = QUEUE_HEADER_H + self.queue_source_h() + self.party_queue_h();
        let rows = ((r.height - top).max(0.0) / QUEUE_ROW_H).floor();
        Some(Rectangle::new(Point::new(r.x, r.y + top), Size::new(r.width, rows * QUEUE_ROW_H)))
    }

    pub(super) fn list_len(&self) -> usize {
        if self.queue_history { self.home_data.recent.len() } else { self.queue_len() }
    }

    pub(super) fn queue_max_scroll(&self) -> f32 {
        let h = self.queue_view().map_or(0.0, |v| v.height);
        list_max_scroll(self.list_len(), h)
    }

    pub(super) fn queue_follow_target(&self) -> f32 {
        let h = self.queue_view().map_or(0.0, |v| v.height);
        let centred = self.playing_row() as f32 * QUEUE_ROW_H + QUEUE_ROW_H / 2.0 - h / 2.0;
        ((centred / QUEUE_ROW_H).round() * QUEUE_ROW_H).clamp(0.0, self.queue_max_scroll())
    }

    pub(super) fn settle_queue_scroll(&mut self) {
        let to = ((self.qscroll / QUEUE_ROW_H).round() * QUEUE_ROW_H).clamp(0.0, self.queue_max_scroll());
        if (to - self.qscroll).abs() > 0.5 {
            self.qwheel_slide = Some((self.qscroll, to, 0.0));
        }
    }

    pub(super) fn qscroll_to_thumb(&mut self, grab: f32) {
        let Some(v) = self.queue_view() else { return };
        let (thumb_h, _) = self.queue_thumb(v.height);
        let span = (v.height - thumb_h).max(1.0);
        let raw = ((self.cursor.y - v.y - grab) / span).clamp(0.0, 1.0) * self.queue_max_scroll();
        self.qscroll = ((raw / QUEUE_ROW_H).round() * QUEUE_ROW_H).clamp(0.0, self.queue_max_scroll());
    }

    pub(super) fn queue_source_h(&self) -> f32 {
        if self.play_source.is_some() && self.player.is_some() && !self.queue_history { size::QUEUE_SOURCE_H } else { 0.0 }
    }

    pub(super) fn queue_source_row(&self) -> Element<'_, Message> {
        let Some(s) = self.play_source.as_ref().filter(|_| self.queue_source_h() > 0.0) else { return Space::new().into() };
        let (glyph, words, open) = match s.kind {
            sm::PinKind::Album => (ph::VINYL_RECORD, i18n::tr("Playing the album"), Message::OpenAlbumPage(s.id.clone())),
            sm::PinKind::Playlist => (ph::PLAYLIST, i18n::tr("Playing the playlist"), Message::OpenPlaylistPage(s.id.clone())),
            sm::PinKind::Artist => (ph::MICROPHONE_STAGE, i18n::tr("Playing the artist"), Message::ShowArtist(s.id.clone(), s.name.clone())),
        };
        let name_w = (self.queue_inner().map_or(size::QUEUE_W, |r| r.width) - space::L - space::M - icon_size::S - 2.0 * space::S - size::QUEUE_SOURCE_WORDS_W).max(0.0);
        let shown = fit(&s.name, name_w, ty::BODY);
        // Only the name is a link: the rest of the row is plain, with no hover wash.
        container(
            row![
                icon(glyph, icon_size::S).color(self.accent),
                text(words).size(ty::CAPTION).color(pal().text_secondary),
                cut_tip(&s.name, &shown, self.text_link(shown.clone(), ty::BODY, true, pal().text_primary, open)),
            ]
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fixed(size::QUEUE_SOURCE_H))
        .padding(queue_row_padding())
        .align_y(Alignment::Center)
        .into()
    }

    pub(super) fn queue_thumb(&self, view_h: f32) -> (f32, f32) {
        let max = self.queue_max_scroll();
        let total = self.list_len() as f32 * QUEUE_ROW_H + size::SCROLL_END_PAD;
        let thumb_h = (view_h * view_h / total.max(1.0)).max(size::TARGET * 3.0 / 4.0).min(view_h);
        let thumb_y = if max > 0.0 { self.qscroll / max * (view_h - thumb_h) } else { 0.0 };
        (thumb_h, thumb_y)
    }

    pub(super) fn queue_following(&self) -> bool {
        self.queue_follow && !self.queue_history && self.player.is_some() && self.qdrag.is_none() && self.qpress.is_none()
    }

    pub(super) fn queue_sync_button(&self) -> Element<'_, Message> {
        if self.queue_follow || self.queue_history || self.player.is_none() {
            return Space::new().into();
        }
        tip(
            icon_button(ph::ARROWS_IN_LINE_VERTICAL, icon_size::S).style(ghost_button(self.accent, pal().text_primary)).on_press(Message::QueueSync),
            i18n::tr("Back to the playing song"),
        )
    }

    /// Clear queue, in a queue's header: not on a queue that is the DJ's; faded while there is nothing to take out.
    pub(super) fn queue_clear_button(&self) -> Element<'_, Message> {
        if self.follows_dj() {
            return Space::new().into();
        }
        self.header_action(ph::TRASH, i18n::tr("Clear the queue"), (self.queue.len() > 0 && !self.edit).then_some(Message::ClearQueue))
    }

    /// The row under a point, if the point is over the list.
    pub(super) fn queue_row_at(&self, p: Point) -> Option<usize> {
        let v = self.queue_view()?;
        if !v.contains(p) {
            return None;
        }
        // Where the rows are drawn now, which is not yet where they end up while a gap moves.
        let (gap, shift) = self.queue_gap();
        motion::gap_row_at(p.y - v.y + self.qscroll - shift, QUEUE_ROW_H, gap).filter(|&i| i < self.list_len())
    }

    /// The gap the queue panel is drawn with, and how far the whole list still is from where it ends up.
    pub(super) fn queue_gap(&self) -> (Option<(usize, bool, f32)>, f32) {
        let gap = if self.queue_history { None } else { self.gap_in(ListId::Queue) };
        (gap, gap.map_or(0.0, |(.., t)| self.row_gap_jump * (1.0 - t)))
    }

    /// Where a dragged entry would land: the row under the pointer, or the first/last
    /// row when the pointer is above/below the list. `None` if it is away from the list sideways.
    pub(super) fn queue_target(&self) -> Option<usize> {
        let v = self.queue_view()?;
        if self.queue_len() == 0 || self.cursor.x < v.x - 40.0 || self.cursor.x > v.x + v.width + 40.0 {
            return None;
        }
        let y = self.cursor.y.clamp(v.y, (v.y + v.height - 1.0).max(v.y));
        Some((((y - v.y + self.qscroll) / QUEUE_ROW_H).floor().max(0.0) as usize).min(self.queue_len() - 1))
    }

    /// The window rectangle of row `i`, cut to what is visible.
    pub(super) fn queue_slot(&self, i: usize) -> Option<Rectangle> {
        let v = self.queue_view()?;
        let top = (v.y + i as f32 * QUEUE_ROW_H - self.qscroll).max(v.y);
        let bottom = (v.y + (i as f32 + 1.0) * QUEUE_ROW_H - self.qscroll).min(v.y + v.height);
        Some(Rectangle::new(Point::new(v.x, top), Size::new(v.width, (bottom - top).max(0.0))))
    }

    /// Move an entry and slide the rows to their new places. Only what is on screen
    /// animates: an entry coming from far outside the view starts at the view's edge.
    pub(super) fn move_queue_entry(&mut self, from: usize, to: usize) {
        if from >= self.queue.len() {
            return;
        }
        let view_h = self.queue_view().map_or(0.0, |v| v.height);
        let (lo, hi) = (self.qscroll / QUEUE_ROW_H - 1.0, (self.qscroll + view_h) / QUEUE_ROW_H);
        let before: Vec<(u64, f32)> =
            self.queue.order().iter().enumerate().map(|(i, id)| (*id, (i as f32).clamp(lo, hi))).collect();
        self.queue.move_entry(from, to);
        self.preload_next();
        self.qanim = Some(QAnim { from: before, t: 0.0, dur: motion::DRAG.as_secs_f32() });
    }

    pub(super) fn queue(&self) -> Element<'_, Message> {
        let header =
            row![
                {
                    let words = if self.queue_history {
                        i18n::tr("History").to_string()
                    } else if let Some(dj) = self.party.as_ref().filter(|_| self.party_level().is_some()).map(|p| p.leader.clone()) {
                        // A listener's queue is the DJ's.
                        i18n::trf("{}'s queue", &[dj])
                    } else {
                        i18n::tr("Queue").to_string()
                    };
                    // One line, cut with "…", whatever the DJ's name (the header's buttons keep their room).
                    let room = (self.queue_inner().map_or(size::QUEUE_W, |r| r.width) - space::L - space::M - 4.0 * (size::TARGET + space::XS) - self.shrink_room(Item::Queue)).max(space::XXL);
                    let shown = fit(&words, room / size::LABEL_TRACKING, ty::CAPTION);
                    Element::from(cut_tip(&words, &shown, label(&shown).wrapping(iced::widget::text::Wrapping::None)))
                },
                Space::new().width(Length::Fill),
                if self.layout.has(Item::Middle) || self.layout.has(Item::Sidebar) { Space::new().into() } else { self.edit_layout_button() },
                self.queue_sync_button(),
                if self.queue_history { Space::new().into() } else { self.queue_clear_button() },
                tip(
                    icon_button(ph::CLOCK_COUNTER_CLOCKWISE, icon_size::S)
                        .style(ghost_button(if self.queue_history { self.accent } else { pal().text_secondary }, pal().text_primary))
                        .on_press(Message::QueueHistory(!self.queue_history)),
                    if self.queue_history { i18n::tr("Back to the queue") } else { i18n::tr("History: the songs played last") },
                ),
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center);
        let accent = self.accent;
        let history = self.queue_history;
        let live = self.player.is_some();
        let view_h = self.queue_view().map_or(2000.0, |v| v.height);
        let now = self.playing_row();
        let playing_song = self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone());
        let (gap, shift) = self.queue_gap();
        let hovered = if self.qdrag.is_none() && (live || history) && !self.edit { self.queue_row_at(self.cursor) } else { None };
        // History rows end in play and add, queue rows in the star and remove: two buttons either way.
        let actions_w = 2.0 * size::TARGET + space::XS;
        let words_w = (self.queue_inner().map_or(size::QUEUE_W, |r| r.width) - space::L - space::M - size::QUEUE_COVER - space::S - actions_w).max(0.0);
        let lifted_row = self.qdrag;
        // Sliding after a drop: a plain ease-in-out.
        let slide = self.qanim.as_ref().map(|a| (a, ease_in_out(a.t.clamp(0.0, 1.0))));

        let mut layers: Vec<Element<'_, Message>> = Vec::new();
        for i in 0..self.list_len() {
            let id = if live && !history { self.queue.id_at(i) } else { None };
            let mut at = i as f32;
            if let (Some((a, e)), Some(id)) = (&slide, id) {
                if let Some((_, from)) = a.from.iter().find(|(f, _)| *f == id) {
                    at = from + (i as f32 - from) * e;
                }
            }
            // A row that left: those below close up. A new one: it opens from nothing, pushing those below.
            let moved = motion::gap_span(i, QUEUE_ROW_H, gap).0 - i as f32 * QUEUE_ROW_H;
            let y = at * QUEUE_ROW_H + moved + shift - self.qscroll;
            let grow = match gap {
                Some((g, true, t)) if g == i => motion::Gap::Grow(t),
                _ => motion::Gap::None,
            };
            if y < -QUEUE_ROW_H || y > view_h {
                continue; // off screen: not drawn, not animated
            }
            let (title, artist, cover) = if history {
                let s = &self.home_data.recent[i];
                (s.title.clone(), s.artist.clone().unwrap_or_default(), s.cover_art.as_deref())
            } else {
                let (t, a) = self.queue_entry(i);
                (t, a, self.queue_cover(i))
            };
            let active = if history { playing_song.as_deref() == Some(self.home_data.recent[i].id.as_str()) } else { i == now };
            let lifted = lifted_row == Some(i);
            let inks = RowInks::of(active && !lifted, pal().bg_raised, accent);
            let played = live && !history && i < now;
            let fade = if played { tint::PLAYED } else { 1.0 };
            let dim = |c: Color| alpha(c, c.a * fade * if lifted { tint::LIFTED_TEXT } else { 1.0 });
            let is_hovered = hovered == Some(i);
            // A song that could not be played: the disabled look, and a button to try it again.
            let failed = id.filter(|e| self.failed_entries.contains(e));
            let dim = |c: Color| if failed.is_some() { pal().text_disabled } else { dim(c) };
            let fade = if failed.is_some() { tint::PLAYED } else { fade };
            let words_w = if failed.is_some() { (words_w - size::TARGET - space::XS).max(0.0) } else { words_w };
            let body = container(
                row![
                    self.art_with(cover, size::QUEUE_COVER, fade),
                    Space::new().width(Length::Fixed(space::S)),
                    column![
                        {
                            let shown = fit(&title, words_w, ty::BODY);
                            cut_tip(&title, &shown, text(shown.clone()).size(ty::BODY).color(dim(if active { inks.title } else { pal().text_primary })).wrapping(iced::widget::text::Wrapping::None))
                        },
                        self.queue_artist_el(i, history, &artist, words_w, (dim(inks.second), inks.place.is_some())),
                    ]
                    .width(Length::Fill),
                    if history {
                        let song = self.home_data.recent[i].clone();
                        row![
                            self.ghost_action(ph::PLAY, inks.icon, i18n::tr("Play now"), Some(Message::PlaySong(Box::new(song.clone())))),
                            self.ghost_action(ph::QUEUE, inks.icon, i18n::tr("Add to the queue"), Some(Message::AddToQueue(Box::new(song)))),
                        ]
                        .spacing(space::XS)
                        .into()
                    } else if let Some(e) = failed {
                        row![self.retry_button(e), self.queue_row_actions(i, is_hovered, inks)].spacing(space::XS).into()
                    } else {
                        self.queue_row_actions(i, is_hovered, inks)
                    },
                ]
                .align_y(Alignment::Center),
            );
            let body = queue_face(body, inks.place, lifted, is_hovered, accent);
            layers.push(motion::placed(y, motion::gapped(grow, body)));
        }

        // A thin scroll indicator, since the list is drawn by hand.
        let max = self.queue_max_scroll();
        if max > 0.0 {
            let thumb_colour = if self.qthumb.is_some() {
                self.accent
            } else if self.queue_view().is_some_and(|v| v.contains(self.cursor)) {
                pal().text_secondary
            } else {
                alpha(pal().text_muted, tint::SCROLL_REST)
            };
            let (thumb_h, thumb_y) = self.queue_thumb(view_h);
            let thumb = container(Space::new()).width(Length::Fixed(stroke::SCROLLBAR)).height(Length::Fixed(thumb_h)).style(move |_| container::Style {
                background: Some(Background::Color(thumb_colour)),
                ..Default::default()
            });
            let strip = container(container(thumb).padding(Padding { top: thumb_y, right: stroke::RAIL, ..Padding::ZERO }).width(Length::Fill).align_x(Alignment::End))
                .width(Length::Fixed(size::SCROLL_HIT))
                .height(Length::Fixed(view_h));
            layers.push(
                container(mouse_area(strip).on_press(Message::QueueThumbPress).interaction(mouse::Interaction::Pointer))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::End)
                    .into(),
            );
        }

        if history && self.home_data.recent.is_empty() {
            layers.push(self.empty_compact(ph::CLOCK_COUNTER_CLOCKWISE, i18n::tr("Nothing played yet."), i18n::tr("A song shows up here once you have listened to half of it."), None));
        } else if !history && self.list_len() == 0 && self.party_level().is_none() {
            let songs = self.empty_way(&i18n::upper(i18n::tr("Browse songs")), Message::Navigate(Nav::Songs));
            layers.push(self.empty_compact(ph::QUEUE, i18n::tr("The queue is empty"), i18n::tr("Play a song, or add one with Add to queue."), songs));
        }
        let list = mouse_area(container(stack(layers)).width(Length::Fill).height(Length::Fixed(view_h)).clip(true))
            .on_press(Message::QueuePress)
            .on_right_press(Message::QueueRightPress)
            .on_scroll(|d| {
                Message::QueueWheel(match d {
                    mouse::ScrollDelta::Lines { y, .. } => y * space::XXL,
                    mouse::ScrollDelta::Pixels { y, .. } => y,
                })
            })
            .interaction(if self.qdrag.is_some() {
                mouse::Interaction::Grabbing
            } else if hovered.is_some() {
                mouse::Interaction::Pointer
            } else {
                mouse::Interaction::None
            });
        let party = self.party_queue_block().unwrap_or_else(|| Space::new().into());
        let panel = column![self.widget_header(Item::Queue, header), self.queue_source_row(), party, list];
        container(panel).width(Length::Fill).height(Length::Fill).into()
    }

    pub(super) fn full_body_h(&self) -> f32 {
        (self.window.height - size::FULLSCREEN_HEADER_H - self.layout.bar_total() - stroke::HAIRLINE).max(0.0)
    }

    /// Where the queue beside the full-screen lyrics is heading: open or closed.
    pub(super) fn fq_open_goal(&self) -> f32 {
        if self.lyric_full_queue { 1.0 } else { 0.0 }
    }

    /// The queue's width when it is open, whatever the slide is doing.
    pub(super) fn full_queue_open_w(&self) -> f32 {
        size::LYRICS_QUEUE_W.min(self.window.width / 2.0)
    }

    pub(super) fn full_queue_w(&self) -> f32 {
        if self.lyric_full_queue { size::LYRICS_QUEUE_W.min(self.window.width / 2.0) } else { 0.0 }
    }

    pub(super) fn full_queue_list_h(&self) -> f32 {
        (self.full_body_h() - size::SECTION_HEADER_H).max(0.0)
    }

    pub(super) fn fq_rect(&self) -> Option<Rectangle> {
        let w = self.full_queue_w();
        if !self.lyrics_full || w <= 0.0 {
            return None;
        }
        let x = if self.lyric_queue_left { 0.0 } else { self.window.width - w };
        Some(Rectangle::new(Point::new(x, size::FULLSCREEN_HEADER_H + size::SECTION_HEADER_H), Size::new(w, self.full_queue_list_h())))
    }

    pub(super) fn fq_target(&self) -> Option<usize> {
        let r = self.fq_rect()?;
        let len = self.queue_len();
        if len == 0 || self.cursor.x < r.x - 40.0 || self.cursor.x > r.x + r.width + 40.0 {
            return None;
        }
        let y = self.cursor.y.clamp(r.y, (r.y + r.height - 1.0).max(r.y));
        Some((((y - r.y + self.fq_scroll) / QUEUE_ROW_H).floor().max(0.0) as usize).min(len - 1))
    }

    pub(super) fn fq_slot(&self, i: usize) -> Option<Rectangle> {
        let r = self.fq_rect()?;
        let top = (r.y + i as f32 * QUEUE_ROW_H - self.fq_scroll).max(r.y);
        let bottom = (r.y + (i as f32 + 1.0) * QUEUE_ROW_H - self.fq_scroll).min(r.y + r.height);
        Some(Rectangle::new(Point::new(r.x, top), Size::new(r.width, (bottom - top).max(0.0))))
    }

    pub(super) fn full_queue_target(&self) -> f32 {
        let h = self.full_queue_list_h();
        let max = list_max_scroll(self.queue_len(), h);
        (self.playing_row() as f32 * QUEUE_ROW_H + QUEUE_ROW_H / 2.0 - h / 2.0).clamp(0.0, max)
    }

    pub(super) fn follow_full_queue(&mut self, snap: bool) {
        if self.lyrics_full && self.lyric_full_queue {
            self.fq_follow = Some(snap);
        }
    }

    pub(super) fn full_queue_view(&self, w: f32, h: f32) -> Element<'_, Message> {
        let accent = self.accent;
        let sync: Element<'_, Message> = if self.fq_detached && self.player.is_some() {
            tip(
                icon_button(ph::ARROWS_IN_LINE_VERTICAL, icon_size::S).style(ghost_button(accent, pal().text_primary)).on_press(Message::FullQueueSync),
                i18n::tr("Back to the playing song"),
            )
        } else {
            Space::new().into()
        };
        let header = container(row![label(i18n::tr("Queue")), Space::new().width(Length::Fill), sync, self.queue_clear_button()].spacing(space::XS).align_y(Alignment::Center))
            .height(Length::Fixed(size::SECTION_HEADER_H))
            .padding(Padding { left: space::L, right: space::M, ..Padding::ZERO })
            .align_y(Alignment::Center);
        let list_h = (h - size::SECTION_HEADER_H).max(0.0);
        let len = self.queue_len();
        let first = ((self.fq_scroll / QUEUE_ROW_H).floor().max(0.0) as usize).saturating_sub(2).min(len);
        let last = (first + (list_h / QUEUE_ROW_H).ceil() as usize + 5).min(len);
        let words_w = (w - space::L - space::M - size::QUEUE_COVER - space::S - space::M - 2.0 * size::TARGET - space::XS).max(0.0);
        let now = self.playing_row();
        let live = self.player.is_some();
        let gap = motion::gap_row(self.gap_in(ListId::Queue), first..last);
        let mut col = column![Space::new().height(Length::Fixed(first as f32 * QUEUE_ROW_H))];
        for i in first..last {
            let (title, artist) = self.queue_entry(i);
            let active = live && i == now;
            let fade = if live && i < now { tint::PLAYED } else { 1.0 };
            let lifted = self.fq_drag == Some(i);
            let inks = RowInks::of(active && !lifted, pal().bg_base, accent);
            let hovered = self.fq_drag.is_none() && self.gap_in(ListId::Queue).is_none() && self.fq_rect().is_some_and(|r| r.contains(self.cursor)) && self.fq_target() == Some(i);
            let fade = if lifted { fade * tint::LIFTED_TEXT } else { fade };
            let failed = self.queue.id_at(i).filter(|e| self.failed_entries.contains(e));
            let (title_colour, artist_colour) = match failed {
                Some(_) => (pal().text_disabled, pal().text_disabled),
                None => (alpha(if active { inks.title } else { pal().text_primary }, fade), alpha(inks.second, fade)),
            };
            let words_w = if failed.is_some() { (words_w - size::TARGET - space::XS).max(0.0) } else { words_w };
            let shown_title = fit(&title, words_w, ty::BODY);
            col = col.push(motion::gapped(motion::gap_of(gap, i), mouse_area(queue_face(
                container(
                    row![
                        self.art_with(self.queue_cover(i), size::QUEUE_COVER, if failed.is_some() { tint::PLAYED } else { fade }),
                        Space::new().width(Length::Fixed(space::S)),
                        column![
                            cut_tip(&title, &shown_title, text(shown_title.clone()).size(ty::BODY).color(title_colour).wrapping(iced::widget::text::Wrapping::None)),
                            self.queue_artist_el(i, false, &artist, words_w, (artist_colour, inks.place.is_some())),
                        ]
                        .width(Length::Fill),
                        match failed {
                            Some(e) => row![self.retry_button(e), self.queue_row_actions(i, hovered, inks)].spacing(space::XS).into(),
                            None => self.queue_row_actions(i, hovered, inks),
                        },
                    ]
                    .align_y(Alignment::Center),
                ),
                inks.place,
                lifted,
                hovered,
                accent,
            ))
            .on_press(Message::FullQueuePress(i))
            .on_right_press(Message::SongMenu(SongRef::Queue(i)))
            .interaction(if self.fq_drag.is_some() { mouse::Interaction::Grabbing } else { mouse::Interaction::Pointer })));
        }
        let end = if list_max_scroll(len, list_h) > 0.0 { size::SCROLL_END_PAD } else { 0.0 };
        col = col.push(Space::new().height(Length::Fixed(len.saturating_sub(last) as f32 * QUEUE_ROW_H + end)));
        let list = scrollable(col)
            .id(full_queue_scroll_id())
            .style(scroll_style(accent))
            .direction(thin_scrollbar())
            .on_scroll(|v| Message::FullQueueScrolled(v.absolute_offset().y))
            .height(Length::Fixed(list_h));
        container(column![header, list]).width(Length::Fixed(w)).height(Length::Fixed(h)).into()
    }
}

fn list_max_scroll(rows: usize, view_h: f32) -> f32 {
    let total = rows as f32 * QUEUE_ROW_H;
    if total > view_h { total + size::SCROLL_END_PAD - view_h } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_queue_scrolls_past_its_last_row_and_a_short_one_stays() {
        let view = 4.0 * QUEUE_ROW_H;
        assert_eq!(list_max_scroll(4, view), 0.0);
        assert_eq!(list_max_scroll(10, view), 6.0 * QUEUE_ROW_H + size::SCROLL_END_PAD);
    }
}
