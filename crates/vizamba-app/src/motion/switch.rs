//! Adapted from iced 0.14.2's `toggler` widget (MIT): its knob slides to the other side instead of jumping.

use std::time::Instant;

use iced::advanced::widget::{tree, Tree};
use iced::advanced::{layout, mouse, renderer, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::widget::toggler::{default, StyleFn};
use iced::{border, touch, window, Background, Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme};

use super::button::{between, colour, wash};
use super::{Curve, Tween, HOVER};
use crate::ui::palette::{pal, Palette};
use crate::ui::theme::size;

pub use iced::widget::toggler::{Status, Style};

/// A switch that is `on` or off: iced's own, with a knob that slides over and colours that follow it.
pub fn toggler<'a, M>(on: bool) -> Switch<'a, M> {
    Switch { is_on: on, on_toggle: None, label: None, spacing: 0.0, size: size::SWITCH, style: Box::new(default) }
}

pub struct Switch<'a, Message> {
    is_on: bool,
    on_toggle: Option<Box<dyn Fn(bool) -> Message + 'a>>,
    /// Words to the right of the switch, `spacing` away. Pressing them switches it too.
    label: Option<Element<'a, Message>>,
    spacing: f32,
    size: f32,
    style: StyleFn<'a, Theme>,
}

impl<'a, Message> Switch<'a, Message> {
    /// The height of the track; it is twice as wide.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Without one of the `on_toggle` calls the switch is disabled.
    pub fn on_toggle(mut self, on_toggle: impl Fn(bool) -> Message + 'a) -> Self {
        self.on_toggle = Some(Box::new(on_toggle));
        self
    }

    pub fn on_toggle_maybe(mut self, on_toggle: Option<impl Fn(bool) -> Message + 'a>) -> Self {
        self.on_toggle = on_toggle.map(|f| Box::new(f) as _);
        self
    }

    /// Words beside the switch. They take the style's text colour and are not sent events.
    pub fn label(mut self, label: impl Into<Element<'a, Message>>, spacing: f32) -> Self {
        self.label = Some(label.into());
        self.spacing = spacing;
        self
    }

    #[must_use]
    pub fn style(mut self, style: impl Fn(&Theme, Status) -> Style + 'a) -> Self {
        self.style = Box::new(style);
        self
    }

    fn status(&self, over: bool) -> Status {
        let is_toggled = self.is_on;
        if self.on_toggle.is_none() {
            Status::Disabled { is_toggled }
        } else if over {
            Status::Hovered { is_toggled }
        } else {
            Status::Active { is_toggled }
        }
    }
}

#[derive(Default)]
struct State {
    /// None until the first frame: a new switch shows its knob in place, without sliding to it.
    look: Option<Look>,
}

/// Where the knob is, and what the last frame saw.
#[derive(Clone, Copy, Debug)]
struct Look {
    /// 0 off, 1 on.
    tween: Tween,
    status: Status,
    at: iced::Point,
    now: Instant,
    /// A change of theme is instant.
    palette: Palette,
}

impl Look {
    fn resting(palette: Palette, status: Status, at: iced::Point, now: Instant) -> Self {
        Look { tween: Tween::at(goal(status)), status, at, now, palette }
    }

    /// A frame: the switch is at `at`, in the state `status`. `on` is the Animations switch.
    fn see(&mut self, on: bool, palette: Palette, status: Status, at: iced::Point, now: Instant) {
        // As with a button: a switch that has moved, or has just been switched off, answers at once. It sees only the
        // place, so another switch that takes this one's slot (another settings page) slides to its own value.
        let disabled = |s: Status| matches!(s, Status::Disabled { .. });
        if !on || palette != self.palette || at != self.at || (disabled(status) && !disabled(self.status)) {
            *self = Look::resting(palette, status, at, now);
            return;
        }
        self.tween.go_if(on, goal(status), now, HOVER, Curve::Out);
        self.status = status;
        self.now = now;
    }

    /// Where the knob was at the last frame.
    fn t(&self, on: bool) -> f32 {
        self.tween.value_if(on, self.now)
    }
}

/// Where the knob is heading in this state.
fn goal(status: Status) -> f32 {
    if toggled(status) { 1.0 } else { 0.0 }
}

fn toggled(status: Status) -> bool {
    match status {
        Status::Active { is_toggled } | Status::Hovered { is_toggled } | Status::Disabled { is_toggled } => is_toggled,
    }
}

/// The same state on the other side.
fn turned(status: Status, is_toggled: bool) -> Status {
    match status {
        Status::Active { .. } => Status::Active { is_toggled },
        Status::Hovered { .. } => Status::Hovered { is_toggled },
        Status::Disabled { .. } => Status::Disabled { is_toggled },
    }
}

/// How far from the track's left edge the knob starts when it is `t` of the way (0 off, 1 on) across a track of this
/// size, keeping `pad` around it.
pub fn knob_x(t: f32, width: f32, height: f32, pad: f32) -> f32 {
    pad + t * (width - height)
}

/// The style a part of the way (0 to 1) from off to on.
fn mix(off: Style, on: Style, t: f32) -> Style {
    if t <= 0.0 {
        return off;
    }
    if t >= 1.0 {
        return on;
    }
    let fill = |a: Background, b: Background| wash(Some(a), Some(b), t).unwrap_or(b);
    let line = |a: Color, b: Color| colour(a, b, t);
    Style {
        background: fill(off.background, on.background),
        background_border_width: between(off.background_border_width, on.background_border_width, t),
        background_border_color: line(off.background_border_color, on.background_border_color),
        foreground: fill(off.foreground, on.foreground),
        foreground_border_width: between(off.foreground_border_width, on.foreground_border_width, t),
        foreground_border_color: line(off.foreground_border_color, on.foreground_border_color),
        text_color: off.text_color.zip(on.text_color).map(|(a, b)| line(a, b)).or(on.text_color),
        border_radius: on.border_radius,
        padding_ratio: between(off.padding_ratio, on.padding_ratio, t),
    }
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Switch<'a, Message>
where
    Message: 'a,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.label.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(self.label.as_slice());
    }

    fn size(&self) -> Size<Length> {
        Size { width: Length::Shrink, height: Length::Shrink }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let track = layout::Node::new(Size::new(2.0 * self.size, self.size));
        match &mut self.label {
            None => track,
            Some(label) => layout::next_to_each_other(
                &limits.width(Length::Shrink),
                self.spacing,
                |_| track,
                |limits| label.as_widget_mut().layout(&mut tree.children[0], renderer, limits),
            ),
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let over = cursor.is_over(layout.bounds());
        // At the press, not the release, as iced's does: the rows around a switch rely on it being captured.
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) | Event::Touch(touch::Event::FingerPressed { .. }) = event {
            if let Some(on_toggle) = self.on_toggle.as_ref().filter(|_| over) {
                shell.publish(on_toggle(!self.is_on));
                shell.capture_event();
            }
        }

        let status = self.status(over);
        let state = tree.state.downcast_mut::<State>();

        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let at = layout.bounds().position();
            let on = super::enabled();
            let palette = pal();
            let look = state.look.get_or_insert_with(|| Look::resting(palette, status, at, *now));
            look.see(on, palette, status, at, *now);
            if look.tween.running_if(on, *now) {
                shell.request_redraw();
            }
        } else if state.look.is_some_and(|look| look.status != status) {
            shell.request_redraw();
        }
    }

    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            mouse::Interaction::default()
        } else if self.on_toggle.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::NotAllowed
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let look = tree.state.downcast_ref::<State>().look;
        let status = look.map_or_else(|| self.status(false), |look| look.status);
        let t = look.map_or_else(|| goal(status), |look| look.t(super::enabled()));
        let side = |is_toggled| (self.style)(theme, turned(status, is_toggled));
        // At rest only the one style is asked for.
        let style = if t <= 0.0 {
            side(false)
        } else if t >= 1.0 {
            side(true)
        } else {
            mix(side(false), side(true), t)
        };

        let bounds = match &self.label {
            None => layout.bounds(),
            Some(label) => {
                let mut children = layout.children();
                let track = children.next().unwrap();
                label.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    &renderer::Style { text_color: style.text_color.unwrap_or(defaults.text_color) },
                    children.next().unwrap(),
                    cursor,
                    viewport,
                );
                track.bounds()
            }
        };

        let radius = style.border_radius.unwrap_or_else(|| border::Radius::new(bounds.height / 2.0));
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: Border { radius, width: style.background_border_width, color: style.background_border_color },
                ..renderer::Quad::default()
            },
            style.background,
        );

        let pad = (style.padding_ratio * bounds.height).round();
        let knob = bounds.height - 2.0 * pad;
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle { x: bounds.x + knob_x(t, bounds.width, bounds.height, pad), y: bounds.y + pad, width: knob, height: knob },
                border: Border { radius, width: style.foreground_border_width, color: style.foreground_border_color },
                ..renderer::Quad::default()
            },
            style.foreground,
        );
    }
}

impl<'a, Message: 'a> From<Switch<'a, Message>> for Element<'a, Message> {
    fn from(switch: Switch<'a, Message>) -> Self {
        Element::new(switch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::palette::VIZAMBA;
    use iced::Point;
    use std::time::Duration;

    const OFF: Status = Status::Active { is_toggled: false };
    const ON: Status = Status::Active { is_toggled: true };

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// A switch that has been drawn once, at rest.
    fn resting(status: Status) -> (Look, Instant) {
        let t0 = Instant::now();
        (Look::resting(VIZAMBA, status, Point::ORIGIN, t0), t0)
    }

    fn frame(look: &mut Look, status: Status, now: Instant) {
        look.see(true, VIZAMBA, status, Point::ORIGIN, now);
    }

    /// Where the knob is at `now`.
    fn knob(look: &Look, now: Instant) -> f32 {
        Look { now, ..*look }.t(true)
    }

    #[test]
    fn the_knob_ends_on_each_side() {
        assert_eq!(knob_x(0.0, 32.0, 16.0, 3.0), 3.0);
        assert_eq!(knob_x(1.0, 32.0, 16.0, 3.0), 19.0);
    }

    #[test]
    fn the_first_frame_does_not_slide() {
        let (look, t0) = resting(ON);
        assert_eq!(knob(&look, t0), 1.0);
        assert!(!look.tween.running_if(true, t0));
    }

    #[test]
    fn a_flip_slides_over_and_stops() {
        let (mut look, t0) = resting(OFF);
        frame(&mut look, ON, t0);
        assert_eq!(knob(&look, t0), 0.0);
        let half = knob(&look, t0 + HOVER / 2);
        assert!(half > 0.0 && half < 1.0, "{half}");
        assert_eq!(knob(&look, t0 + HOVER), 1.0);
        // Seen again on the way (the next frame): it does not start over.
        frame(&mut look, ON, t0 + HOVER / 2);
        assert!(!look.tween.running_if(true, t0 + HOVER));
    }

    #[test]
    fn flipped_back_mid_way_it_turns_round_where_it_is() {
        let (mut look, t0) = resting(OFF);
        frame(&mut look, ON, t0);
        let turn = t0 + ms(30);
        let before = knob(&look, turn);
        frame(&mut look, OFF, turn);
        assert!((knob(&look, turn) - before).abs() < 1e-5);
        assert_eq!(knob(&look, turn + HOVER), 0.0);
    }

    #[test]
    fn switched_off_nothing_slides() {
        let (mut look, t0) = resting(OFF);
        look.see(false, VIZAMBA, ON, Point::ORIGIN, t0);
        assert_eq!(look.t(false), 1.0);
        assert!(!look.tween.running_if(false, t0));
    }

    #[test]
    fn moved_disabled_or_rethemed_it_is_there_at_once() {
        let other = Palette { light: true, ..VIZAMBA };
        let there = Point::new(0.0, 40.0);
        let off_and_disabled = Status::Disabled { is_toggled: true };
        for (palette, status, at) in [(VIZAMBA, ON, there), (VIZAMBA, off_and_disabled, Point::ORIGIN), (other, ON, Point::ORIGIN)] {
            let (mut look, t0) = resting(OFF);
            look.see(true, palette, status, at, t0);
            assert_eq!(knob(&look, t0), 1.0, "{status:?} at {at:?}");
            assert!(!look.tween.running_if(true, t0));
        }
        // A theme change in the middle of a slide finishes it.
        let (mut look, t0) = resting(OFF);
        frame(&mut look, ON, t0);
        look.see(true, other, ON, Point::ORIGIN, t0 + ms(30));
        assert_eq!(knob(&look, t0 + ms(30)), 1.0);
    }

    #[test]
    fn half_way_the_colours_are_half_way_and_the_ends_are_exact() {
        let side = |grey: f32| Style {
            background: Color::from_rgb(grey, grey, grey).into(),
            background_border_width: 1.0,
            background_border_color: Color::from_rgb(grey, grey, grey),
            foreground: Color::from_rgb(grey, grey, grey).into(),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(Color::from_rgb(grey, grey, grey)),
            border_radius: None,
            padding_ratio: 0.2,
        };
        let (off, on) = (side(0.2), side(0.6));
        assert_eq!(mix(off, on, 0.0), off);
        assert_eq!(mix(off, on, 1.0), on);
        let half = mix(off, on, 0.5);
        let Background::Color(knob) = half.foreground else { panic!("no colour") };
        let Background::Color(track) = half.background else { panic!("no colour") };
        for c in [knob, track, half.background_border_color] {
            assert!((c.r - 0.4).abs() < 1e-5, "{c:?}");
        }
    }
}
