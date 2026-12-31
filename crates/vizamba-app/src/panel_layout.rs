//! Changing the panels and the keyboard actions.

use super::*;

impl App {
    /// Change the layout and, if anything actually moved, slide it there.
    /// Every way of rearranging (mouse, keyboard, buttons) goes through here.
    /// The layout as the user left it: while widgets are put away, the one they come from; if the user has changed what
    /// is shown since, that change, with what is away in it again.
    pub(super) fn whole_layout(&self) -> Layout {
        whole_of(self.parked.as_ref(), &self.layout)
    }

    /// Fits the layout to the window: widgets that cannot stand beside the page are put away until there is room again.
    pub(super) fn make_room(&mut self) {
        let was_away = self.parked.as_ref().map(|(_, _, away)| away.len());
        // (The room for the edit bar is the current one, not the one the kept layout was taken with.)
        let whole = Layout { top_inset: self.layout.top_inset, bar_strip: self.layout.bar_strip, ..self.whole_layout() };
        let (shown, away) = whole.fitted(self.window);
        // Panels narrowed for a small window are the same kind of loss as widgets put away: the layout the user made is
        // kept, and comes back when the window grows.
        let narrowed = !shown.same_arrangement(&whole);
        self.layout = shown;
        if away.is_empty() && !narrowed {
            self.parked = None;
            return;
        }
        self.parked = Some((whole, self.layout.clone(), away.clone()));
        if !away.is_empty() && was_away.is_none_or(|n| n < away.len()) {
            let names: Vec<String> = away.iter().map(|i| i.name().to_string()).collect();
            self.notify(i18n::trf("Put away until the window is wider: {}", &[names.join(", ")]));
        }
    }

    /// The player bar is higher by the party's strip while there is one; it slides there like every change of the layout.
    pub(super) fn fit_party_strip(&mut self) {
        let want = if self.has_party_strip() { size::PARTY_STRIP_H } else { 0.0 };
        if self.layout.bar_strip != want {
            self.change_layout(Item::Bar, |l| {
                l.bar_strip = want;
                true
            });
        }
    }

    /// Whether the page would keep its minimum width with `item` added to the layout.
    pub(super) fn page_keeps_room_for(&self, item: Item) -> bool {
        let mut trial = self.layout.clone();
        trial.add(item);
        // With the gaps the layout really has: Edit Mode's take room from the page too.
        let page = trial.geometry(self.window, if self.edit { EDIT_GAP } else { 0.0 }).columns.iter().find(|(i, _)| *i == Item::Middle).map(|(_, r)| r.width);
        !page.is_some_and(|w| w < PAGE_MIN_W - 0.5)
    }

    pub(super) fn change_layout(&mut self, lead: Item, change: impl FnOnce(&mut Layout) -> bool) {
        // Start from what is on screen right now, so a quick second move
        // continues smoothly (and a bit faster) instead of jumping.
        let mut from = self.visible_rects();
        let old_stacks = self.layout.stacks.clone();
        let chained = self.anim.is_some();
        let before_layout = self.layout.clone();
        if !change(&mut self.layout) {
            return;
        }
        // A panel that grew only so the player bar keeps its controls: say so, with Undo.
        if self.layout.eaters != before_layout.eaters {
            let grown = self.layout.columns.iter().find(|i| match (self.layout.fixed_width(**i), before_layout.fixed_width(**i)) {
                (Some(now), Some(was)) => now > was + 0.5,
                _ => false,
            });
            if let Some(item) = grown.copied() {
                self.notify_undo(i18n::trf("{} widened so the player bar keeps its controls.", &[item.name().to_string()]), UndoAction::Layout(Box::new(before_layout)));
            }
        }
        let to = self.rects();
        let width = self.window.width;
        let collapsed = move |r: Rectangle| {
            let edge = if r.x + r.width >= width - 1.0 { r.x + r.width } else { r.x };
            Rectangle::new(Point::new(edge, r.y), Size::new(0.0, r.height))
        };
        let gone: Vec<(Item, Rectangle, Rectangle)> = from
            .iter()
            .filter(|(i, _)| !to.iter().any(|(j, _)| j == i))
            .map(|(i, r)| match old_stacks.iter().find(|s| s.host == *i || s.other == *i) {
                Some(s) => {
                    let first = (s.other_on_top && s.other == *i) || (!s.other_on_top && s.host == *i);
                    let edge = if first { r.y } else { r.y + r.height };
                    (*i, *r, Rectangle::new(Point::new(r.x, edge), Size::new(r.width, 0.0)))
                }
                None => (*i, *r, collapsed(*r)),
            })
            .collect();
        for (item, r) in &to {
            if !from.iter().any(|(i, _)| i == item) {
                from.push((*item, collapsed(*r)));
            }
        }
        let moved = !gone.is_empty()
            || to.iter().any(|(item, a)| {
                from.iter().find(|(i, _)| i == item).is_none_or(|(_, b)| (a.x - b.x).abs() + (a.y - b.y).abs() + (a.width - b.width).abs() + (a.height - b.height).abs() > 1.0)
            });
        if moved {
            self.anim = Some(Anim { from, lead, gone, t: 0.0, dur: if chained { motion::DRAG_CHAINED } else { motion::DRAG }.as_secs_f32() });
        }
    }

    /// Where a section is drawn right now (mid-slide included, wobble excluded).
    pub(super) fn visible_rects(&self) -> Vec<(Item, Rectangle)> {
        self.rects()
            .into_iter()
            .map(|(item, to)| match &self.anim {
                Some(a) => (item, Self::sliding_rect(a, item, to)),
                None => (item, to),
            })
            .collect()
    }

    pub(super) fn sliding_rect(a: &Anim, item: Item, to: Rectangle) -> Rectangle {
        let from = a.from.iter().find(|(i, _)| *i == item).map_or(to, |(_, r)| *r);
        lerp_rect(from, to, ease_in_out(a.t.clamp(0.0, 1.0)))
    }

    /// Do what a shortcut means. Layout shortcuts only work in edit mode.
    /// Space released (or focus lost): end fast-forward, or count it as a tap.
    pub(super) fn release_hold(&mut self, tap_counts: bool) {
        if self.hold_started.take().is_none() {
            return;
        }
        if self.fast {
            self.fast = false;
            if let Some(p) = &self.player {
                p.set_fast(false);
            }
        } else if tap_counts {
            self.update_inner(Message::TogglePause);
        }
    }

    pub(super) fn run_action(&mut self, action: Action, repeat: bool) {
        match action {
            Action::ZoomIn => return self.update_inner(Message::ZoomIn),
            Action::ZoomOut => return self.update_inner(Message::ZoomOut),
            Action::ZoomReset => return self.update_inner(Message::ZoomReset),
            Action::FocusSearch => return self.update_inner(Message::FocusSearch),
            _ => {}
        }
        if self.dialog.is_some() && action != Action::Cancel {
            return; // a dialog is open: only Esc counts
        }
        match action {
            Action::TogglePlay => {
                if !repeat {
                    self.update_inner(Message::TogglePause);
                }
                return;
            }
            Action::PlayPauseHold | Action::SeekBack | Action::SeekForward if self.follows_dj() => {
                if !repeat {
                    // A tap of the play key still joins the DJ again; nothing else moves a member's player.
                    if action == Action::PlayPauseHold {
                        self.update_inner(Message::TogglePause);
                    } else {
                        self.tell_dj_drives();
                    }
                }
                return;
            }
            Action::PlayPauseHold => {
                if !repeat && self.hold_started.is_none() {
                    self.hold_started = Some(Instant::now());
                }
                return;
            }
            Action::SeekBack | Action::SeekForward => {
                if let Some(p) = self.player.as_ref().filter(|_| !self.radio_live()) {
                    p.seek_relative(if action == Action::SeekBack { -SEEK_STEP } else { SEEK_STEP });
                    self.media_dirty = 3; // the engine seeks a moment later: publish the new position a few ticks in a row
                    self.seeked();
                }
                return;
            }
            Action::NextSong | Action::PreviousSong => {
                // The same as the buttons (a party member's player is the DJ's: Next and Previous say so).
                if !repeat {
                    self.update_inner(if action == Action::NextSong { Message::Next } else { Message::Previous });
                }
                return;
            }
            Action::VolumeUp | Action::VolumeDown => {
                let d = if action == Action::VolumeUp { VOLUME_STEP } else { -VOLUME_STEP };
                self.update_inner(Message::Volume(self.volume + d));
                return;
            }
            Action::ToggleLyrics => {
                if !repeat {
                    self.update_inner(Message::ToggleLyrics);
                }
                return;
            }
            _ => {}
        }
        if self.popup.is_some() && !matches!(action, Action::Cancel | Action::Apply) {
            return;
        }
        match action {
            // Through `update` (a task), so the page opens at its top like any other way in.
            // Not behind the setup screen, where nothing of it would be seen.
            Action::OpenSettings if self.needs_setup() => return,
            Action::OpenSettings => return self.tasks.push(Task::done(Message::Navigate(Nav::Settings))),
            Action::Back => return self.update_inner(Message::GoBack),
            Action::Forward => return self.update_inner(Message::GoForward),
            Action::PageUp | Action::PageDown => {
                let step = self.window.height * size::PAGE_KEY_STEP;
                let y = if action == Action::PageUp { -step } else { step };
                return self.tasks.push(iced::widget::operation::scroll_by(page_scroll_id(), scrollable::AbsoluteOffset { x: 0.0, y }));
            }
            Action::PageTop | Action::PageBottom => {
                let y = if action == Action::PageTop { 0.0 } else { 1.0 };
                return self.tasks.push(iced::widget::operation::snap_to(page_scroll_id(), scrollable::RelativeOffset { x: 0.0, y }));
            }
            Action::Quit => return self.quit(),
            Action::ToggleEditMode => return self.update_inner(Message::ToggleEdit),
            // While Home's content is being arranged the panels are locked: no key changes the layout.
            Action::Undo | Action::Redo | Action::Delete if self.home_focus && self.edit => return,
            Action::Undo => return self.update_inner(Message::Undo),
            Action::Redo => return self.update_inner(Message::Redo),
            Action::Delete => {
                if let (true, Some(item)) = (self.edit, self.selected) {
                    self.update_inner(Message::Delete(item));
                }
                return;
            }
            _ => {}
        }
        if self.home_focus && self.edit && !matches!(action, Action::Cancel | Action::Apply | Action::ToggleEditMode) {
            return; // the panels are locked while the page's content is being arranged
        }
        let dir = match action {
            Action::SelectLeft | Action::MoveLeft => Dir::Left,
            Action::SelectRight | Action::MoveRight => Dir::Right,
            Action::SelectUp | Action::MoveUp => Dir::Up,
            Action::SelectDown | Action::MoveDown => Dir::Down,
            Action::Cancel => return self.update_inner(Message::Escape),
            Action::ToggleEditMode | Action::Delete | Action::Undo | Action::Redo => return,
            Action::TogglePlay
            | Action::PlayPauseHold
            | Action::SeekBack
            | Action::SeekForward
            | Action::NextSong
            | Action::PreviousSong
            | Action::VolumeUp
            | Action::VolumeDown
            | Action::ToggleLyrics
            | Action::ZoomIn
            | Action::ZoomOut
            | Action::ZoomReset
            | Action::FocusSearch
            | Action::Back
            | Action::Forward
            | Action::OpenSettings
            | Action::PageUp
            | Action::PageDown
            | Action::PageTop
            | Action::PageBottom
            | Action::Quit => return,
            Action::Apply => return self.update_inner(Message::ApplyEdit),
            Action::ShrinkLeft | Action::ShrinkRight | Action::Release => {
                if let (true, Some(item)) = (self.edit, self.selected) {
                    let side = match action {
                        Action::ShrinkLeft => Some(self.seen_dir(Dir::Left)),
                        Action::ShrinkRight => Some(self.seen_dir(Dir::Right)),
                        _ => None,
                    };
                    match (item, side) {
                        (Item::Bar, Some(d)) => self.update_inner(Message::BarShrink(d)),
                        (Item::Bar, None) => {}
                        // A panel "eats itself" by ceasing to eat the bar.
                        _ if self.layout.eats(item) => self.update_inner(Message::ToggleEat(item)),
                        _ => {}
                    }
                }
                return;
            }
            Action::ToggleEat | Action::EatLeft | Action::EatRight => {
                if let (true, Some(item)) = (self.edit, self.selected) {
                    match (item, action) {
                        (Item::Bar, Action::EatLeft) => self.update_inner(Message::BarEat(self.seen_dir(Dir::Left))),
                        (Item::Bar, Action::EatRight) => self.update_inner(Message::BarEat(self.seen_dir(Dir::Right))),
                        (Item::Bar, _) => {}
                        _ => self.update_inner(Message::ToggleEat(item)),
                    }
                }
                return;
            }
        };
        // (Left and right on the keyboard are on the screen: a mirrored window swaps them.)
        let dir = self.seen_dir(dir);
        if !self.edit || self.drag.is_some() || self.resizing.is_some() {
            return;
        }
        let Some(item) = self.selected else {
            self.selected = Some(Item::Middle); // first press just picks a section
            return;
        };
        match action {
            Action::SelectLeft | Action::SelectRight | Action::SelectUp | Action::SelectDown => {
                if let Some(next) = self.layout.neighbor(item, dir, self.window) {
                    self.selected = Some(next);
                }
            }
            _ if self.layout.is_stacked(item) => self.notify(i18n::tr("Unstack it first (right-click it), then move it.")),
            _ => self.change_layout(item, |l| l.move_item(item, dir)),
        }
    }
}

/// The layout the user made, from what is `shown` now and what is `parked`: (the whole layout, what was shown in its
/// place, what was put away). The room for the edit bar is not part of the arrangement, so Edit Mode does not count as
/// a change.
fn whole_of(parked: Option<&(Layout, Layout, Vec<Item>)>, current: &Layout) -> Layout {
    match parked {
        Some((whole, shown, _)) if shown.same_arrangement(current) => whole.clone(),
        Some((_, _, away)) => current.with_back(away),
        None => current.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_mode_does_not_turn_the_narrowed_layout_into_the_real_one() {
        let mut whole = Layout::default();
        whole.add(Item::Chat);
        let mut shown = whole.clone();
        shown.remove(Item::Chat);
        let parked = (whole.clone(), shown.clone(), vec![Item::Chat]);
        // Entering Edit Mode only reserves room for its bar.
        let editing = Layout { top_inset: 52.0, ..shown };
        assert_eq!(whole_of(Some(&parked), &editing), whole);
    }
}
