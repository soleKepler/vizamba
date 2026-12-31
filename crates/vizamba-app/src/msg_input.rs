//! Messages from the keyboard, the pointer and Escape.

use super::*;

impl App {
    pub(super) fn on_keys(&mut self, msg: Message) {
        match msg {
            Message::StartKeyCapture(action, slot) => {
                self.key_capture = Some((action, slot));
                self.key_conflict = None;
                self.key_focus = None;
            }
            Message::CancelKeyCapture => self.key_capture = None,
            Message::RemoveKey(action, i) => {
                let binding = self.keymap.bindings_for(action).get(i).map(|b| (*b).clone());
                if let Some(binding) = binding.filter(|_| self.keymap.remove(action, i)) {
                    self.key_conflict = None;
                    let words = i18n::trf("Shortcut {} removed from “{}”.", &[binding.label(), i18n::tr(action.label()).to_string()]);
                    self.notify_undo(words, UndoAction::ShortcutRemoved(action, i, binding));
                }
            }
            Message::ResetKeys => {
                let before = self.keymap.clone();
                self.keymap = Keymap::default();
                self.key_conflict = None;
                self.notify_undo(i18n::tr("All shortcuts are back to their defaults."), UndoAction::Keymap(Box::new(before)));
            }
            Message::ShowKeyConflict(other) => {
                self.key_conflict = None;
                self.key_focus = Some(other);
                self.tasks.push(iced::widget::operation::scroll_to(page_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y: self.shortcut_scroll_y(other) }));
            }
            Message::DismissKeyConflict => {
                self.key_conflict = None;
                self.key_focus = None;
            }
            Message::OpenShortcutSettings => {
                self.popup = None;
                if self.edit {
                    self.update_inner(Message::ToggleEdit);
                }
                self.open_settings(SettingsCategory::Shortcuts, None);
            }
            Message::Key(key, mods, _) if self.key_capture.is_some() => {
                // A shortcut is being set: this key press is the answer, not a command.
                let Some((action, slot)) = self.key_capture else { return };
                if matches!(key.as_str(), "shift" | "control" | "alt" | "super" | "meta" | "hyper" | "altgraph" | "capslock" | "numlock" | "fn" | "fnlock") {
                    return; // wait for the key itself
                }
                if key == "escape" && mods == Mods::default() {
                    self.key_capture = None; // Esc cancels (it cannot be set while capturing)
                    return;
                }
                let binding = Binding { key, mods };
                let result = match slot {
                    Some(i) => self.keymap.replace(action, i, binding.clone()),
                    None => self.keymap.add(action, binding.clone()),
                };
                self.key_capture = None;
                match result {
                    Ok(()) => self.key_conflict = None,
                    Err(other) => {
                        self.notify(i18n::trf("{} is already used by “{}”.", &[binding.label(), i18n::tr(other.label()).to_string()]));
                        self.key_conflict = Some((action, binding, other));
                    }
                }
            }
            Message::Key(key, mods, _) if key == "tab" => {
                self.apply_volume_edit();
                // Tab moves to the next text field (Shift and Tab to the previous), while typing in one.
                let shift = mods.shift;
                self.tasks.push(iced::advanced::widget::operate(AnyFocused(false)).map(move |focused| Message::TabChecked(shift, focused)));
            }
            Message::ArrowChecked(key, repeat, focused) => {
                let way = if key == "arrowup" { 1 } else { -1 };
                let number = focused.as_ref().and_then(|id| prefs_view::Num::ALL.into_iter().find(|n| *id == iced::widget::Id::new(n.id())));
                if let Some(n) = number {
                    self.prefs_update(prefs_view::Msg::Step(n, way));
                } else if focused == Some(iced::widget::Id::new(Field::Pause.id())) {
                    self.prefs_update(prefs_view::Msg::GapStep(way));
                } else {
                    // Not over a number: the key does what it always does.
                    self.arrow_checked = true;
                    self.update_inner(Message::Key(key, Mods::default(), repeat));
                    self.arrow_checked = false;
                }
            }
            Message::Key(key, mods, repeat) if self.nav == Nav::Settings && !self.arrow_checked && self.key_capture.is_none() && mods == Mods::default() && (key == "arrowup" || key == "arrowdown") => {
                self.tasks.push(iced::advanced::widget::operate(FocusedField(None)).map(move |focused| Message::ArrowChecked(key.clone(), repeat, focused)));
            }
            Message::SettingsSearch(typed) => {
                self.settings_search = typed;
                self.settings_found = self.search_settings(&self.settings_search);
                self.scroll_page(0.0);
            }
            Message::SettingsSearchOpen => {
                self.settings_search_open = true;
                self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new(settings_search::FIELD)));
            }
            Message::SettingsSearchClear => self.clear_settings_search(),
            Message::SettingsFound(at) => {
                let Some(hit) = self.settings_found.get(at).cloned() else { return };
                self.clear_settings_search();
                self.open_settings(hit.category, hit.sub);
                if let Some(action) = hit.action {
                    self.scroll_page(self.shortcut_scroll_y(action));
                }
            }
            Message::TabChecked(shift, focused) => {
                if focused {
                    self.tasks.push(if shift { iced::widget::operation::focus_previous() } else { iced::widget::operation::focus_next() });
                }
            }
            Message::FieldMenu(f) => {
                let has_text = !self.field_value(f).is_empty();
                let mut items: Vec<MenuItem> = Vec::new();
                // A password is never copied out; pasting into it is fine.
                if has_text && f != Field::ServerPass {
                    items.push(MenuItem::new(Group::Edit, ph::SCISSORS, i18n::tr("Cut all"), Message::FieldCut(f)));
                    items.push(MenuItem::new(Group::Edit, ph::COPY, i18n::tr("Copy all"), Message::FieldCopy(f)));
                }
                items.push(MenuItem::new(Group::Edit, ph::CLIPBOARD_TEXT, i18n::tr("Paste"), Message::FieldPaste(f)));
                if has_text {
                    items.push(MenuItem::new(Group::Edit, ph::SELECTION_ALL, i18n::tr("Select all"), Message::FieldSelectAll(f)));
                }
                self.song_menu = None;
                self.link_menu = Some((items, self.cursor));
            }
            Message::FieldCopy(f) => {
                self.link_menu = None;
                self.tasks.push(iced::clipboard::write(self.field_value(f)));
            }
            Message::FieldCut(f) => {
                self.link_menu = None;
                self.tasks.push(iced::clipboard::write(self.field_value(f)));
                self.set_field(f, String::new());
            }
            Message::FieldPaste(f) => {
                self.link_menu = None;
                self.tasks.push(iced::clipboard::read().map(move |text| Message::FieldPasted(f, text)));
            }
            Message::FieldPasted(f, text) => {
                if let Some(text) = text {
                    // One line only (a text field has no line breaks), added at the end.
                    let line: String = text.lines().next().unwrap_or("").to_string();
                    let mut now = self.field_value(f);
                    now.push_str(&line);
                    self.set_field(f, now);
                    self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new(f.id())));
                    self.tasks.push(iced::widget::operation::move_cursor_to_end(iced::widget::Id::new(f.id())));
                }
            }
            Message::FieldSelectAll(f) => {
                self.link_menu = None;
                self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new(f.id())));
                self.tasks.push(iced::widget::operation::select_all(iced::widget::Id::new(f.id())));
            }
            #[cfg(debug_assertions)]
            Message::Key(key, mods, _) if mods.ctrl && mods.alt && mods.shift && key == "s" => {
                // The next size of the list, so every layout can be looked at quickly.
                let (name, w, h) = DEBUG_SIZES[self.debug_size % DEBUG_SIZES.len()];
                self.debug_size += 1;
                let scale = self.scale();
                if let Some(id) = self.window_id {
                    let bar = if self.custom_title { size::TITLE_BAR_H + stroke::HAIRLINE } else { 0.0 };
                    self.tasks.push(iced::window::resize(id, Size::new(w * scale, (h + bar) * scale)));
                }
                self.notify(format!("Debug size: {name}, {w} x {h}"));
            }
            // The link warning: Enter is OPEN (Esc closes it like any dialog).
            Message::Key(key, mods, repeat) if key == "enter" && mods == Mods::default() && !repeat && matches!(self.dialog, Some(Dialog::ExternalLink(_))) => {
                if let Some(Dialog::ExternalLink(url)) = self.dialog.clone() {
                    self.update_inner(Message::OpenUrlNow(url));
                }
            }
            // On the connect screen no key is a shortcut, but Esc still closes a dialog opened over it.
            Message::Key(key, mods, _) if self.needs_setup() && self.dialog.is_some() && key == "escape" && mods == Mods::default() => self.update_inner(Message::CloseDialog),
            Message::Key(..) if self.needs_setup() => {}
            Message::Key(key, mods, repeat) => {
                if let Some(action) = self.keymap.action_for(&key, mods, self.edit) {
                    self.run_action(action, repeat);
                } else if !mods.ctrl && !mods.alt && self.nav == Nav::Settings {
                    // Typing on a settings page searches the settings.
                    let mut chars = key.chars();
                    if let (Some(c), None) = (chars.next(), chars.next()) {
                        if c.is_alphanumeric() {
                            let typed = if mods.shift { c.to_uppercase().collect::<String>() } else { c.to_string() };
                            self.update_inner(Message::SettingsSearchOpen);
                            self.update_inner(Message::SettingsSearch(format!("{}{typed}", self.settings_search)));
                            self.tasks.push(iced::widget::operation::move_cursor_to_end(iced::widget::Id::new(settings_search::FIELD)));
                        }
                    }
                } else if !mods.ctrl && !mods.alt && self.search_available() {
                    // A normal character that no shortcut uses starts a search: type-to-search.
                    let mut chars = key.chars();
                    if let (Some(c), None) = (chars.next(), chars.next()) {
                        if c.is_alphanumeric() {
                            let typed = if mods.shift { c.to_uppercase().collect::<String>() } else { c.to_string() };
                            self.search_open[SearchBox::Library.index()] = true;
                            self.tasks.push(iced::widget::operation::focus(iced::widget::Id::new(SearchBox::Library.id())));
                            self.update_inner(Message::SearchInput(format!("{}{typed}", self.search)));
                        }
                    }
                }
            }
            Message::KeyUp(key) => {
                if self.keymap.is_bound(Action::PlayPauseHold, &key) {
                    self.release_hold(true);
                }
            }
            Message::FocusLost => {
                self.apply_volume_edit();
                self.vol_press = None; // the release goes to another window
                self.release_hold(false)
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_pointer(&mut self, msg: Message) {
        match msg {
            Message::CursorMoved(p) => {
                self.window_cursor.set(if i18n::is_rtl() { Point::new(self.window.width - p.x, p.y) } else { p });
                // A drag may carry the pointer past the window edge; treat that as
                // "at the edge" so the drop target and resize limits stay sensible.
                // (The pointer is measured from the top of what is drawn below the title bar.)
                let p = Point::new(p.x.clamp(0.0, self.window.width), (p.y - self.chrome()).clamp(0.0, self.window.height));
                // A mirrored window works on the layout's own frame: the pointer is mirrored with it.
                let p = if i18n::is_rtl() { Point::new(self.window.width - p.x, p.y) } else { p };
                self.cursor = p;
                self.cursor_moved_dock(p);
                if let (Some((id, from)), None, None) = (self.song_press.clone(), self.song_drag.as_ref(), self.carousel_press.as_ref()) {
                    let (dx, dy) = (p.x - from.x, p.y - from.y);
                    if dx * dx + dy * dy > size::SONG_DRAG_MIN * size::SONG_DRAG_MIN {
                        self.song_drag = Some(id);
                    }
                }
                if let (Some((i, from)), None) = (self.pin_press, self.pin_drag) {
                    let (dx, dy) = (p.x - from.x, p.y - from.y);
                    if dx * dx + dy * dy > size::SONG_DRAG_MIN * size::SONG_DRAG_MIN {
                        self.pin_drag = Some(i);
                    }
                }
                if let Some(grab) = self.qthumb {
                    self.qscroll_to_thumb(grab);
                }
                if let Some(host) = self.split_drag {
                    let g = if self.edit { EDIT_GAP } else { 0.0 };
                    let rects: Vec<Rectangle> = self
                        .layout
                        .stack_of(host)
                        .map(|s| [s.host, s.other])
                        .into_iter()
                        .flatten()
                        .filter_map(|i| self.layout.geometry(self.window, g).columns.into_iter().find(|(c, _)| *c == i).map(|(_, r)| r))
                        .collect();
                    if let (Some(top), Some(bottom)) = (rects.iter().map(|r| r.y).reduce(f32::min), rects.iter().map(|r| r.y + r.height).reduce(f32::max)) {
                        let room = (bottom - top - g).max(1.0);
                        let extra = if self.edit { size::EDIT_TAG_H + size::EDIT_CONTROLS_H } else { 0.0 };
                        let (need_top, need_bottom) = self.layout.stack_needs(host, extra).unwrap_or((size::STACK_MIN_H, size::STACK_MIN_H));
                        let (lo, hi) = if room >= need_top + need_bottom { (need_top / room, 1.0 - need_bottom / room) } else { let f = need_top / (need_top + need_bottom); (f, f) };
                        let fraction = ((p.y - top - g / 2.0) / room).clamp(lo.min(hi), hi.max(lo));
                        self.layout.set_split(host, fraction);
                    }
                    return;
                }
                if let (Some((i, from)), None) = (self.fq_press, self.fq_drag) {
                    let (dx, dy) = (p.x - from.x, p.y - from.y);
                    if dx * dx + dy * dy > 25.0 {
                        self.fq_drag = Some(i);
                    }
                }
                if let Some((which, start_x, start_pos, moved)) = self.carousel_press.as_ref().map(|c| (c.which, c.start_x, c.start_pos, c.moved)) {
                    // Dragging a carousel: the row follows the pointer.
                    let dx = p.x - start_x;
                    if moved || dx.abs() > space::XXS {
                        let small = self.carousel_item_w(which);
                        let max = self.carousel_max_sel(which) as f32;
                        let i = which.index();
                        self.carousel_pos[i] = (start_pos - dx / (small + space::M)).clamp(0.0, max);
                        self.carousel_t[i] = 1.0;
                        if let Some(c) = &mut self.carousel_press {
                            c.moved = true;
                        }
                    }
                }
                if let Some(dir) = self.bar_span {
                    let g = if self.edit { EDIT_GAP } else { 0.0 };
                    let (x, window) = (p.x, self.window);
                    self.change_layout(Item::Bar, |l| l.bar_span_to(dir, x, window, g));
                    return;
                }
                if let Some((item, _)) = self.resizing {
                    let g = if self.edit && !self.lyrics_full { EDIT_GAP } else { 0.0 };
                    if item == Item::Bar {
                        // The edge facing the panels follows the cursor.
                        let h = match if self.lyrics_full { BarPos::Bottom } else { self.layout.bar } {
                            BarPos::Bottom => self.window.height - g - (p.y + g / 2.0),
                            BarPos::Top => (p.y - g / 2.0) - g - self.layout.top_inset,
                        } - Layout::bar_extra(g) - self.layout.bar_strip;
                        self.layout.set_bar_h(h, self.window);
                    } else {
                        // The edge facing the page follows the cursor.
                        let cols = self.layout.geometry(self.window, g).columns;
                        let page_x = cols.iter().find(|(i, _)| *i == Item::Middle).map_or(0.0, |(_, r)| r.x);
                        if let Some((_, r)) = cols.iter().find(|(i, _)| *i == item) {
                            let w = if r.x < page_x { p.x - g / 2.0 - r.x } else { r.x + r.width - (p.x + g / 2.0) };
                            self.layout.set_panel_w(item, w, self.window);
                        }
                    }
                    return;
                }
                if let (Some((i, from)), None, false) = (self.qpress, self.qdrag, self.queue_history) {
                    let (dx, dy) = (p.x - from.x, p.y - from.y);
                    if dx * dx + dy * dy > 25.0 {
                        self.qdrag = Some(i);
                    }
                }
                if let (Some((item, from)), None) = (self.press, self.drag) {
                    let (dx, dy) = (p.x - from.x, p.y - from.y);
                    if dx * dx + dy * dy > 16.0 {
                        self.drag = Some(item);
                    }
                }
            }
            Message::Released => {
                if let Some(press) = self.dock_press.take() {
                    if press.dragging {
                        // Let go: the shortcut glides to the nearest corner (the guide showed which).
                        self.dock_goal = Some(self.dock_corner());
                    } else {
                        self.update_inner(Message::DockToggle);
                    }
                }
                self.pin_press = None;
                if let Some(from) = self.pin_drag.take() {
                    self.pin_drag_end_ms = now_ms();
                    if let Some(to) = self.hover_pin.filter(|to| *to != from && *to < self.pinned.len() && from < self.pinned.len()) {
                        self.move_pin(from, to);
                    }
                }
                self.song_press = None;
                if let Some(id) = self.song_drag.take() {
                    self.song_drag_end_ms = now_ms();
                    if let Some(target) = self.song_target() {
                        self.drop_song(Some(id), target);
                    }
                }
                self.volume_dragging = false;
                self.qthumb = None;
                self.split_drag = None;
                if let Some(from) = self.fq_drag.take() {
                    if let Some(to) = self.fq_target().filter(|to| *to != from) {
                        self.move_queue_entry(from, to);
                    }
                    self.fq_zone = None;
                    self.fq_press = None;
                } else if let Some((i, _)) = self.fq_press.take() {
                    if let Some(id) = self.queue.id_at(i) {
                        self.play_entry(id);
                    }
                }
                if let Some((_, held)) = self.vol_press.take() {
                    // A short press is a click: mute or unmute. A long one already did its work.
                    if !held {
                        self.muted = !self.muted;
                        self.apply_volume();
                    }
                }
                if let Some(press) = self.carousel_press.take() {
                    let i = press.which.index();
                    if press.moved {
                        // Let go: settle on the nearest item.
                        let to = (self.carousel_pos[i].round().max(0.0) as usize).min(self.carousel_max_sel(press.which));
                        self.carousel_sel[i] = to;
                        self.carousel_from[i] = self.carousel_pos[i];
                        self.carousel_t[i] = 0.0;
                    } else {
                        self.update_inner(press.open); // a click: straight to what it opens, no sliding
                    }
                }
                if let Some(s) = self.home_drag.take() {
                    if let Some(to) = self.home_over.take() {
                        let before: Vec<(home::HomeSection, f32)> = self.home_layout.order.iter().enumerate().map(|(i, x)| (*x, i as f32)).collect();
                        if self.home_layout.move_to(s, to) {
                            self.home_anim = Some((before, 0.0));
                        }
                    }
                    self.home_zone = None;
                }
                if let (Some(from), Some(target)) = (self.qdrag, self.song_target()) {
                    // Dropped on a playlist (or the pins, or Home): the queue stays as it is.
                    self.qdrag = None;
                    self.qzone = None;
                    self.qpress = None;
                    self.settle_queue_scroll();
                    let song = self.queue.id_at(from).and_then(|id| self.queue.meta(id)).and_then(|m| m.id.clone());
                    self.drop_song(song, target);
                } else if let Some(from) = self.qdrag.take() {
                    // Dropped on a row: the entry moves there (sliding, like sections do).
                    // Dropped away from the list: nothing happens.
                    if let Some(to) = self.queue_target().filter(|to| *to != from) {
                        self.move_queue_entry(from, to);
                    }
                    self.qzone = None;
                    self.qpress = None;
                    self.settle_queue_scroll();
                } else if let Some((i, _)) = self.qpress.take() {
                    // Released without dragging: it was a click.
                    if self.queue_history {
                        if let Some(song) = self.home_data.recent.get(i).cloned() {
                            self.queue_history = false;
                            self.update_inner(Message::PlaySong(Box::new(song)));
                        }
                    } else if let Some(id) = self.queue.id_at(i) {
                        self.play_entry(id);
                    }
                }
                self.resizing = None;
                self.bar_span = None;
                if self.dragging.is_some() {
                    self.update_inner(Message::SeekRelease);
                }
                if let Some(item) = self.drag.take() {
                    if let Some((next, _)) = self.drag_gesture(item) {
                        self.change_layout(item, |l| {
                            *l = next;
                            true
                        });
                    } else if let Some(drop) = self.drop_shown.or_else(|| self.layout.drop_for(item, self.cursor, self.window)) {
                        self.change_layout(item, |l| {
                            l.apply(item, drop);
                            true
                        });
                    }
                    self.zone = None;
                    self.drop_shown = None;
                }
                self.press = None;
            }
            Message::Resized(_) => {
                // The size in the event was worked out with whatever scale iced had then, and a
                // burst of them (maximizing) arrives after the scale changed. So ask for the size
                // now, together with the scale it is measured at.
                if let Some(id) = self.window_id {
                    let applied = self.scale_read.get();
                    self.tasks.push(iced::window::size(id).map(move |size| Message::SizeAt(size, applied)));
                }
            }
            Message::SizeAt(size, applied) => {
                self.phys = Size::new(size.width * applied, size.height * applied);
                let now = self.scale();
                self.window = self.drawn(now);
                self.make_room();
                if self.custom_title {
                    if let Some(id) = self.window_id {
                        self.tasks.push(iced::window::is_maximized(id).map(Message::Maximized));
                    }
                }
                self.qscroll = self.qscroll.min(self.queue_max_scroll());
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }

    pub(super) fn on_escape(&mut self, msg: Message) {
        match msg {
            Message::Escape => {
                if self.volume_edit.take().is_some() {
                    return;
                }
                if self.song_drag.take().is_some() | self.song_press.take().is_some() | self.pin_drag.take().is_some() | self.pin_press.take().is_some() {
                    return;
                }
                if self.autoscroll.take().is_some() {
                    return;
                }
                // Esc on the filling's question is "not now".
                if self.filling.ask.is_some() {
                    self.fill_update(fill_view::Msg::Flip(fill_view::Switch::NoQuiet));
                    self.fill_update(fill_view::Msg::NotNow);
                    return;
                }
                // Esc on the request for support is "not now".
                if self.support_visible() {
                    self.support_update(support::Msg::Escape);
                    return;
                }
                if self.choice.take().is_some() {
                    return;
                }
                if self.link_menu.take().is_some() {
                    return;
                }
                if self.dialog.take().is_some() {
                    return;
                }
                if self.popup.take().is_some() {
                    return;
                }
                if self.lyric_menu.take().is_some() {
                    return;
                }
                if self.bar_more.take().is_some() {
                    return;
                }
                if self.react_menu.take().is_some() {
                    return;
                }
                if std::mem::take(&mut self.party_pick) || std::mem::take(&mut self.party_engine.perms_open) {
                    return;
                }
                if self.devices.menu.take().is_some() {
                    return;
                }
                if self.emoji_pick.take().is_some() {
                    return;
                }
                if self.suggest_pick.take().is_some() {
                    return;
                }
                if std::mem::take(&mut self.notes_open) {
                    return;
                }
                // Whatever is open on top (menus, drags) closes before the full screen or a search is left.
                if self.home_menu.take().is_some() | self.home_drag.take().is_some() | self.song_menu.take().is_some() | self.panel_menu.take().is_some() {
                    return;
                }
                if self.fq_drag.take().is_some() | self.fq_press.take().is_some() {
                    self.fq_zone = None;
                    return;
                }
                if self.qdrag.take().is_some() | self.qpress.take().is_some() {
                    self.settle_queue_scroll();
                    return;
                }
                if std::mem::take(&mut self.lyrics_full) {
                    return;
                }
                if self.nav == Nav::Settings && (!self.settings_search.is_empty() || self.settings_search_open) {
                    self.clear_settings_search();
                    return;
                }
                // (On a page opened from the search, Back comes first: its field may not even be on screen, and Back
                // returns to the results.)
                if !self.search.is_empty() && !self.sub_page_open() {
                    // In the search: the first Esc clears it.
                    self.update_inner(Message::SearchInput(String::new()));
                    return;
                }
                if self.bar_span.take().is_some() {
                    return; // the bar keeps the span it has reached
                }
                if let Some((item, w)) = self.resizing.take() {
                    // cancel the resize
                    if item == Item::Bar {
                        self.layout.set_bar_h(w, self.window);
                    } else {
                        self.layout.set_panel_w(item, w, self.window);
                    }
                    return;
                }
                if self.drag.is_some() || self.press.is_some() {
                    self.drag = None; // cancel the move
                    self.press = None;
                    return;
                }
                // Edit Mode is left before anything underneath is closed.
                if self.edit {
                    self.update_inner(Message::ToggleEdit);
                    return;
                }
                // Esc is Back wherever a page has a Back arrow: also on a page inside a settings category and on a genre's songs.
                if self.sub_page_open() || (self.nav == Nav::Settings && self.settings_sub.is_some()) || (self.nav == Nav::Genres && self.genre_filter.is_some()) {
                    self.navigate_back();
                    return;
                }
                // Last: leave focus mode.
                self.home_focus = false;
            }
            _ => debug_assert!(false, "routed to the wrong place"),
        }
    }
}
