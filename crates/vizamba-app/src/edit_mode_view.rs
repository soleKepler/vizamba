//! Edit mode: controls over panels and dragging them.

use iced::widget::column;

use super::*;

impl App {
    /// Chip, Eat buttons and Delete of every section, drawn above all sections so
    /// that no section's content (even overflowing) can cover them.
    pub(super) fn controls_layer(&self, rects: Vec<(Item, Rectangle)>) -> Vec<Element<'_, Message>> {
        rects
            .into_iter()
            .map(|(item, r)| {
                let narrow = r.width < size::EDIT_CONTROLS_MIN_W;
                let bottom: Element<'_, Message> = if item == Item::Bar || narrow {
                    self.corner_controls(item, narrow)
                } else {
                    row![self.name_tag(item, narrow), Space::new().width(Length::Fill), self.corner_controls(item, narrow)].align_y(Alignment::Center).into()
                };
                let corner = container(bottom)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(space::XS)
                    .align_x(Alignment::End)
                    .align_y(iced::alignment::Vertical::Bottom);
                let top = container(self.top_controls(item, narrow)).width(Length::Fill).height(Length::Fill).padding(space::XS).align_x(Alignment::Start).align_y(iced::alignment::Vertical::Top);
                let both: Element<'_, Message> = if item == Item::Bar { corner.into() } else if narrow {
                    let tag = container(self.name_tag(item, narrow)).width(Length::Fill).height(Length::Fill).padding(space::XS).align_x(Alignment::End).align_y(iced::alignment::Vertical::Top);
                    stack![corner, top, tag].into()
                } else {
                    stack![corner, top].into()
                };
                pin(container(both).width(Length::Fixed(r.width)).height(Length::Fixed(r.height)))
                    .x(r.x)
                    .y(r.y)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            })
            .collect()
    }

    /// Transparent layer that swallows clicks and turns the cursor into a hand.
    pub(super) fn grab_overlay(&self, item: Item) -> Element<'_, Message> {
        mouse_area(container(Space::new()).width(Length::Fill).height(Length::Fill))
            .on_press(Message::Grab(item))
            .on_right_press(Message::PanelMenu(item))
            .interaction(if self.layout.is_pinned(item) {
                mouse::Interaction::Idle // a pinned panel cannot be picked up
            } else if self.drag.is_some() {
                mouse::Interaction::Grabbing
            } else {
                mouse::Interaction::Grab
            })
            .into()
    }

    /// The name tag of a panel in Edit Mode: at the bottom beside its buttons (top right when the panel is too narrow).
    pub(super) fn name_tag(&self, item: Item, narrow: bool) -> Element<'_, Message> {
        let selected = self.selected == Some(item);
        let colour = if selected { self.accent } else { pal().text_secondary };
        let mut tag = row![].spacing(space::XXS).align_y(Alignment::Center);
        if self.layout.is_pinned(item) {
            tag = tag.push(icon(ph::LOCK_SIMPLE, icon_size::XS).color(colour));
        } else if narrow {
            return Space::new().into();
        }
        if !narrow {
            tag = tag.push(text(i18n::upper(item.name())).size(ty::CAPTION).font(body_bold()).color(colour));
        }
        let accent = self.accent;
        container(tag)
            .padding([space::XXS, space::XS])
            .style(move |_| container::Style {
                background: Some(Background::Color(pal().bg_overlay)),
                border: iced::Border { color: if selected { accent } else { pal().border_line }, width: stroke::HAIRLINE, radius: pal().soft.into() },
                ..Default::default()
            })
            .into()
    }

    /// Delete and Eat buttons in a section's bottom-right corner.
    pub(super) fn eat_button(&self, item: Item, narrow: bool) -> Element<'_, Message> {
        let up = self.layout.bar == BarPos::Top;
        let eating = self.layout.eats(item);
        let can = self.layout.can_toggle_eat(item);
        let words = match (narrow, eating, up) {
            (true, _, _) => i18n::tr("EAT"),
            (false, false, true) => i18n::tr("EAT UP"),
            (false, true, true) => i18n::tr("EATING UP"),
            (false, false, false) => i18n::tr("EAT DOWN"),
            (false, true, false) => i18n::tr("EATING DOWN"),
        };
        let button = edit_words(words, self.accent, eating).on_press_maybe(can.then_some(Message::ToggleEat(item)));
        if can {
            return button.into();
        }
        let host = self.layout.host_of(item);
        let at_edge = self.layout.columns.first() == Some(&host) || self.layout.columns.last() == Some(&host);
        let reason = if self.layout.is_pinned(Item::Bar) || (eating && self.layout.is_pinned(item)) {
            i18n::tr("The bar or this widget is pinned in place")
        } else if !at_edge && !eating {
            i18n::tr("Only a widget at the left or right edge can eat the bar's row")
        } else {
            i18n::tr("The bar needs room for its controls")
        };
        tip_at(Self::gate(button, false), reason, iced::widget::tooltip::Position::Top)
    }

    pub(super) fn corner_controls(&self, item: Item, narrow: bool) -> Element<'_, Message> {
        if narrow {
            if !self.layout.bar_on || self.layout.bar == BarPos::Top {
                return Space::new().into();
            }
            return self.eat_button(item, true);
        }
        // Delete is the first of the panel's controls.
        let delete = tip_at(
            icon_box(ph::X, icon_size::S, size::TARGET).style(edit_button(self.accent, false)).raised().on_press(Message::Delete(item)),
            i18n::tr("Delete this widget"),
            iced::widget::tooltip::Position::Top,
        );
        let r = row![delete].spacing(space::XS).align_y(Alignment::Center);
        if item == Item::Bar {
            let r = row![self.name_tag(item, false), r].spacing(space::XS).align_y(Alignment::Center);
            let side = |dir: Dir, glyph: char| {
                let eat = self.layout.can_bar_extend(dir);
                let back = if dir == Dir::Left { Dir::Right } else { Dir::Left };
                let shrink = !eat && self.layout.can_bar_shrink(back);
                let word = if shrink { i18n::tr("SHRINK") } else { i18n::tr("EAT") };
                let words = text(word).size(ty::CAPTION).font(body_bold());
                let face = if dir == Dir::Left { row![icon(glyph, icon_size::XS), words] } else { row![words, icon(glyph, icon_size::XS)] };
                let msg = if eat { Some(Message::BarEat(dir)) } else if shrink { Some(Message::BarShrink(back)) } else { None };
                let can = msg.is_some();
                let button = button(container(face.spacing(space::XXS).align_y(Alignment::Center)).center_y(Length::Fill))
                    .height(Length::Fixed(size::BUTTON_H))
                    .padding([0.0, space::M])
                    .style(edit_button(self.accent, false))
                    .raised()
                    .on_press_maybe(msg);
                // (In a mirrored window the button of the first side is drawn at the other edge.)
                let side_word = if (dir == Dir::Left) != i18n::is_rtl() { "left" } else { "right" };
                let on_left = side_word == "left";
                let reason = if eat {
                    if on_left { i18n::tr("Eat the widget on the left") } else { i18n::tr("Eat the widget on the right") }.to_string()
                } else if shrink {
                    if on_left {
                        i18n::tr("Shrink the bar toward the left, giving room back to the widget on the right")
                    } else {
                        i18n::tr("Shrink the bar toward the right, giving room back to the widget on the left")
                    }
                    .to_string()
                } else {
                    i18n::tr("The bar cannot grow or shrink this way (it is pinned, or needs room for its controls)").to_string()
                };
                tip_at(Self::gate(button, can), &reason, iced::widget::tooltip::Position::Top)
            };
            let (first, second) = if i18n::is_rtl() { (ph::CARET_RIGHT, ph::CARET_LEFT) } else { (ph::CARET_LEFT, ph::CARET_RIGHT) };
            return r.push(side(Dir::Left, first)).push(side(Dir::Right, second)).into();
        }
        if !self.layout.bar_on || self.layout.bar == BarPos::Top {
            return r.into();
        }
        r.push(self.eat_button(item, false)).into()
    }

    pub(super) fn top_controls(&self, item: Item, narrow: bool) -> Element<'_, Message> {
        if item == Item::Bar || !self.layout.bar_on || self.layout.bar != BarPos::Top {
            return Space::new().into();
        }
        self.eat_button(item, narrow)
    }

    /// The translucent, accent-stroked box that marks where a dragged thing will land.
    pub(super) fn drop_zone(&self, r: Rectangle) -> Element<'_, Message> {
        self.drop_zone_with(r, Space::new().into())
    }

    pub(super) fn drop_zone_with<'a>(&self, r: Rectangle, label: Element<'a, Message>) -> Element<'a, Message> {
        let accent = self.accent;
        let zone = container(label).width(Length::Fixed(r.width)).height(Length::Fixed(r.height)).clip(true).style(move |_| {
            container::Style {
                background: Some(Background::Color(alpha(accent, tint::DROP_ZONE))),
                border: iced::Border { color: accent, width: stroke::SELECTED, radius: cover_radius(r.width.min(r.height)).into() },
                ..Default::default()
            }
        });
        container(zone)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding { left: r.x, top: r.y, ..Padding::ZERO })
            .into()
    }

    /// The small label that follows the pointer while dragging.
    pub(super) fn ghost(&self, label: String) -> Element<'_, Message> {
        let accent = self.accent;
        let ghost = container(text(label).size(ty::CAPTION).font(body_bold()).color(accent)).padding([space::XS, space::M]).style(move |_| container::Style {
            background: Some(Background::Color(pal().bg_overlay)),
            border: iced::Border { color: accent, width: stroke::HAIRLINE, radius: pal().soft.into() },
            ..Default::default()
        });
        container(ghost).padding(Padding { top: self.cursor.y + space::M, left: self.cursor.x + space::M, ..Padding::ZERO }).into()
    }

    /// Ghost label under the cursor plus the box showing where the panel will land.
    pub(super) fn drag_feedback(&self, item: Item) -> Vec<Element<'_, Message>> {
        let Some(r) = self.zone else { return Vec::new() };
        let settled = self.zone_goal.is_none_or(|g| (g.x - r.x).abs() + (g.y - r.y).abs() + (g.width - r.width).abs() + (g.height - r.height).abs() < space::XS);
        let words = if settled { self.drop_words(item) } else { None };
        vec![self.guide_box(r, words), self.ghost(i18n::upper(item.name()))]
    }

    pub(super) fn drop_words(&self, item: Item) -> Option<(String, String)> {
        use layout::Drop;
        if let Some((_, what)) = self.drag_gesture(item) {
            return Some((what.to_string(), String::new()));
        }
        let stays = || Some((i18n::tr("Stays here").to_string(), String::new()));
        let Some(drop) = self.drop_shown else { return stays() };
        let mut after = self.layout.clone();
        after.apply(item, drop);
        if after.same_arrangement(&self.layout) {
            return stays();
        }
        let name = |i: Item| i.name().to_string();
        Some(match drop {
            Drop::Stack(target, true) => (i18n::tr("Stack above").to_string(), name(target)),
            Drop::Stack(target, false) => (i18n::tr("Stack below").to_string(), name(target)),
            Drop::SwapStack => {
                let partner = self.layout.stack_of(item).map(|s| if s.host == item { s.other } else { s.host })?;
                (i18n::tr("Swap with").to_string(), name(partner))
            }
            Drop::Bar(pos) => (if pos == BarPos::Top { i18n::tr("Bar to the top") } else { i18n::tr("Bar to the bottom") }.to_string(), String::new()),
            Drop::BarUnder(pos, under) => (if pos == BarPos::Top { i18n::tr("Bar to the top") } else { i18n::tr("Bar to the bottom") }.to_string(), i18n::trf("under {}", &[name(under)])),
            Drop::BarBetween(pos, a, b) => (if pos == BarPos::Top { i18n::tr("Bar to the top") } else { i18n::tr("Bar to the bottom") }.to_string(), i18n::trf("under {} and {}", &[(name(a)).to_string(), (name(b)).to_string()])),
            Drop::Column(_) => {
                let at = after.columns.iter().position(|i| *i == item)?;
                let verb = if self.layout.is_stacked(item) { i18n::tr("Unstack, before") } else { i18n::tr("Move here, before") };
                let verb_after = if self.layout.is_stacked(item) { i18n::tr("Unstack, after") } else { i18n::tr("Move here, after") };
                match (after.columns.get(at + 1), at.checked_sub(1).and_then(|k| after.columns.get(k))) {
                    (Some(next), _) => (verb.to_string(), name(*next)),
                    (None, Some(prev)) => (verb_after.to_string(), name(*prev)),
                    _ => (i18n::tr("Move here").to_string(), String::new()),
                }
            }
        })
    }

    pub(super) fn guide_box(&self, r: Rectangle, words: Option<(String, String)>) -> Element<'_, Message> {
        let label: Element<'_, Message> = match words {
            Some((action, target)) if r.height >= size::GUIDE_LABEL_MIN_H && r.width >= size::GUIDE_LABEL_MIN_W => {
                let mut col = column![text(action).size(ty::BODY).font(body_bold()).color(pal().text_primary)].spacing(space::XXS).align_x(Alignment::Center);
                if !target.is_empty() {
                    col = col.push(text(target).size(ty::CAPTION).color(pal().text_secondary));
                }
                container(col).padding([space::S, space::XS]).center_x(Length::Fill).align_y(iced::alignment::Vertical::Top).into()
            }
            Some((action, target)) => container(text(fit(format!("{action} {target}").trim(), (r.width - 2.0 * space::XS).max(0.0), ty::CAPTION)).size(ty::CAPTION).font(body_bold()).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::None))
                .padding([space::XXS, space::XS])
                .center_x(Length::Fill)
                .into(),
            None => Space::new().into(),
        };
        self.drop_zone_with(r, label)
    }

    pub(super) fn drag_gesture(&self, item: Item) -> Option<(Layout, &'static str)> {
        let (_, from) = self.press.filter(|(i, _)| *i == item)?;
        let (dx, dy) = (self.cursor.x - from.x, self.cursor.y - from.y);
        if dx.abs().max(dy.abs()) < size::DRAG_GESTURE_MIN {
            return None;
        }
        let mut next = self.layout.clone();
        if item == Item::Bar {
            if dx.abs() <= 1.5 * dy.abs() {
                return None;
            }
            let (dir, back) = if dx < 0.0 { (Dir::Left, Dir::Right) } else { (Dir::Right, Dir::Left) };
            if next.bar_extend(dir) {
                return Some((next, if dx < 0.0 { i18n::tr("Eat left") } else { i18n::tr("Eat right") }));
            }
            if next.bar_shrink(back) {
                return Some((next, if dx < 0.0 { i18n::tr("Shrink toward the left") } else { i18n::tr("Shrink toward the right") }));
            }
            return None;
        }
        if dy.abs() <= 1.5 * dx.abs()
            || !self.layout.bar_on
            || matches!(self.layout.drop_for(item, self.cursor, self.window), Some(layout::Drop::Stack(..) | layout::Drop::SwapStack))
            || self.layout.is_stacked(item)
        {
            return None;
        }
        let toward_bar = (dy < 0.0) == (self.layout.bar == BarPos::Top);
        let eating = self.layout.eats(item);
        if toward_bar && !eating && next.toggle_eat(item) {
            return Some((next, if self.layout.bar == BarPos::Top { i18n::tr("Eat up") } else { i18n::tr("Eat down") }));
        }
        if !toward_bar && eating && next.toggle_eat(item) {
            return Some((next, i18n::tr("Stop eating")));
        }
        None
    }

    pub(super) fn gesture_rect(&self, item: Item, layout: &Layout) -> Option<Rectangle> {
        let geo = layout.geometry(self.window, EDIT_GAP);
        if item == Item::Bar {
            return layout.bar_on.then_some(geo.bar);
        }
        geo.columns.into_iter().find(|(i, _)| *i == item).map(|(_, r)| r)
    }
}
