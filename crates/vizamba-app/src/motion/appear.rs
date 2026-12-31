//! Brings in what has just arrived (a page, a song's names, an icon, a first-start step): it rises into place while the
//! colour behind it lifts off it. It is in the tree at rest too, so nothing under it loses its scroll or its text.
//! `leave` is the way out, for what has just closed (a menu, a dialog, a notice).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::{window, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

use super::{ease, Curve, Tween, ENTER, LEAVE, POPUP_FROM, RISE};

/// The key of what is shown: another key is something new.
pub fn key(of: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);
    hasher.finish()
}

/// Whether it starts again: something else is shown than before, or nothing was yet.
pub fn restart(shown: Option<u64>, key: u64) -> bool {
    shown != Some(key)
}

/// `content`, arriving whenever `key` changes. `veil` is the colour behind it, which lies over it and lifts off; with a
/// transparent one it only rises.
pub fn appear<'a, M>(key: u64, veil: Color, content: impl Into<Element<'a, M>>) -> Appear<'a, M> {
    Appear { key, veil, content: content.into(), length: ENTER, rise: RISE, settled: false, ink: false }
}

pub struct Appear<'a, Message> {
    key: u64,
    veil: Color,
    content: Element<'a, Message>,
    length: Duration,
    rise: f32,
    settled: bool,
    ink: bool,
}

impl<Message> Appear<'_, Message> {
    pub fn length(mut self, length: Duration) -> Self {
        self.length = length;
        self
    }

    /// How far below its place it starts.
    pub fn rise(mut self, rise: f32) -> Self {
        self.rise = rise;
        self
    }

    /// Already in place when the wrapper itself is new, so only another key moves it. For what is rebuilt without having
    /// changed: a slide of the layout or Edit Mode makes the whole tree under a widget anew.
    pub fn settled(mut self) -> Self {
        self.settled = true;
        self
    }

    /// The words or icon fade in the colour they take from around them (none of their own). For what sits on colour that
    /// no flat veil could match.
    pub fn ink(mut self) -> Self {
        self.ink = true;
        self
    }
}

#[derive(Clone, Copy, Debug)]
struct State {
    shown: Option<u64>,
    /// 0 as it arrives, 1 in place.
    tween: Tween,
}

impl State {
    fn new(on: bool, key: u64, settled: bool, length: Duration, now: Instant) -> Self {
        let mut state = State { shown: settled.then_some(key), tween: Tween::at(1.0) };
        state.see(on, key, length, now);
        state
    }

    /// The wrapper is given `key`. `on` is the Animations switch.
    fn see(&mut self, on: bool, key: u64, length: Duration, now: Instant) {
        if !restart(self.shown, key) {
            return;
        }
        self.shown = Some(key);
        // Changed again while still on its way: on from there, never dimmer than what is on screen.
        let from = if self.tween.running_if(on, now) { self.tween.value_if(on, now) } else { 0.0 };
        self.tween = Tween::at(from);
        self.tween.go_if(on, 1.0, now, length, Curve::Out);
    }
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Appear<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(super::enabled(), self.key, self.settled, self.length, Instant::now()))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        // Here, and not at the next frame: a window nobody draws finds the movement over when it is shown again.
        tree.state.downcast_mut::<State>().see(super::enabled(), self.key, self.length, Instant::now());
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            if tree.state.downcast_ref::<State>().tween.running_if(super::enabled(), *now) {
                shell.request_redraw();
            }
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let t = tree.state.downcast_ref::<State>().tween.value_if(super::enabled(), Instant::now());
        let content = self.content.as_widget();
        if t >= 1.0 {
            content.draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
            return;
        }
        let left = 1.0 - t;
        let mut style = *style;
        if self.ink {
            style.text_color.a *= 1.0 - (1.0 - POPUP_FROM) * left;
        }
        let down = self.rise * left;
        renderer.with_translation(Vector::new(0.0, down), |renderer| {
            content.draw(&tree.children[0], renderer, theme, &style, layout, cursor, viewport);
        });
        let veil = Color { a: self.veil.a * (1.0 - POPUP_FROM) * left, ..self.veil };
        // Down to where the content reaches while it is still low, in a layer of its own so that it lies on the words.
        let bounds = layout.bounds();
        let reach = Rectangle { height: bounds.height + down, ..bounds };
        if veil.a > 0.0 && !self.ink {
            if let Some(area) = reach.intersection(viewport) {
                renderer.with_layer(area, |renderer| renderer.fill_quad(renderer::Quad { bounds: area, ..Default::default() }, veil));
            }
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<Appear<'a, Message>> for Element<'a, Message> {
    fn from(appear: Appear<'a, Message>) -> Self {
        Element::new(appear)
    }
}

/// Whether what was drawn last is kept to leave: something was open (`before`) that is not any more, or another took
/// its place. The keys say what was open before and after a message; `on` is the Animations switch.
pub fn hands_over(before: Option<u64>, after: Option<u64>, on: bool) -> bool {
    on && before.is_some() && before != after
}

/// How much of its way out (0 to 1) something that started leaving at `since` has gone. All of it with the switch off.
fn gone_if(on: bool, since: Instant, now: Instant) -> f32 {
    if !on {
        return 1.0;
    }
    (now.saturating_duration_since(since).as_secs_f32() / LEAVE.as_secs_f32()).min(1.0)
}

pub fn gone(since: Instant) -> f32 {
    gone_if(super::enabled(), since, Instant::now())
}

/// `content`, on its way out since `since`: it sinks `RISE` while `veil`, the colour behind it, comes down over it.
/// Nothing in it can be touched: it gets no events, takes no focus, shows no tooltip and leaves the pointer to what is
/// under it.
pub fn leave<'a, M: 'a>(since: Instant, veil: Color, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Leave { since: Some(since), veil, content: content.into() })
}

/// `content`, still open: it changes nothing. It is the same widget as `leave`, so what leaves keeps the state it had
/// (a list stays where it was scrolled to).
pub fn stay<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Leave { since: None, veil: Color::TRANSPARENT, content: content.into() })
}

struct Leave<'a, Message> {
    since: Option<Instant>,
    veil: Color,
    content: Element<'a, Message>,
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Leave<'a, Message> {
    fn tag(&self) -> tree::Tag {
        struct Marker;
        tree::Tag::of::<Marker>()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        // What leaves cannot be found by an operation, so it cannot be given the keyboard.
        if self.since.is_none() {
            self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Some(since) = self.since else {
            self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
            return;
        };
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            // Only the frame, with no pointer: buttons and fields take their look from it (without it they are drawn
            // switched off). Whatever they say or ask for in answer goes nowhere.
            let mut said = Vec::new();
            let mut deaf = Shell::new(&mut said);
            self.content.as_widget_mut().update(&mut tree.children[0], event, layout, mouse::Cursor::Unavailable, renderer, clipboard, &mut deaf, viewport);
            if gone_if(super::enabled(), since, *now) < 1.0 {
                shell.request_redraw();
            }
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        // `None` is what lets a stack give the pointer to the layer below.
        match self.since {
            Some(_) => mouse::Interaction::None,
            None => self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer),
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let content = self.content.as_widget();
        let Some(since) = self.since else {
            content.draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
            return;
        };
        let t = gone(since);
        // Gone, and only waiting to be dropped.
        if t >= 1.0 {
            return;
        }
        let out = ease(Curve::In, t);
        let down = RISE * out;
        renderer.with_translation(Vector::new(0.0, down), |renderer| {
            content.draw(&tree.children[0], renderer, theme, style, layout, mouse::Cursor::Unavailable, viewport);
        });
        let veil = Color { a: self.veil.a * (1.0 - POPUP_FROM) * out, ..self.veil };
        let bounds = layout.bounds();
        let reach = Rectangle { y: bounds.y + down, ..bounds };
        if veil.a > 0.0 {
            if let Some(area) = reach.intersection(viewport) {
                renderer.with_layer(area, |renderer| renderer.fill_quad(renderer::Quad { bounds: area, ..Default::default() }, veil));
            }
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        match self.since {
            Some(_) => None,
            None => self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_millis(100);

    fn at(state: &State, now: Instant) -> f32 {
        state.tween.value_if(true, now)
    }

    #[test]
    fn only_a_new_key_starts_it_again() {
        assert!(restart(None, 7));
        assert!(restart(Some(3), 7));
        assert!(!restart(Some(7), 7));
    }

    #[test]
    fn another_key_is_another_number() {
        assert_eq!(key((1, "a")), key((1, "a")));
        assert_ne!(key((1, "a")), key((1, "b")));
    }

    #[test]
    fn a_new_one_arrives_and_a_settled_one_is_there() {
        let t0 = Instant::now();
        let new = State::new(true, 7, false, LONG, t0);
        assert_eq!(at(&new, t0), 0.0);
        assert_eq!(at(&new, t0 + LONG), 1.0);
        let settled = State::new(true, 7, true, LONG, t0);
        assert!(!settled.tween.running_if(true, t0));
        assert_eq!(at(&settled, t0), 1.0);
    }

    #[test]
    fn a_settled_one_still_moves_for_another_key() {
        let t0 = Instant::now();
        let mut state = State::new(true, 7, true, LONG, t0);
        state.see(true, 7, LONG, t0);
        assert_eq!(at(&state, t0), 1.0);
        state.see(true, 8, LONG, t0);
        assert_eq!(at(&state, t0), 0.0);
    }

    #[test]
    fn changed_again_on_the_way_it_goes_on_from_there() {
        let t0 = Instant::now();
        let mut state = State::new(true, 7, false, LONG, t0);
        let mid = t0 + LONG / 4;
        let seen = at(&state, mid);
        assert!(seen > 0.0 && seen < 1.0);
        state.see(true, 8, LONG, mid);
        assert!((at(&state, mid) - seen).abs() < 1e-6);
        assert_eq!(at(&state, mid + LONG), 1.0);
    }

    #[test]
    fn hand_over_only_when_an_overlay_closes() {
        // Closed, and one menu replaced by another: what was drawn last leaves.
        assert!(hands_over(Some(1), None, true));
        assert!(hands_over(Some(1), Some(2), true));
        // No change, nothing was open, switched off: nothing is kept.
        assert!(!hands_over(Some(1), Some(1), true));
        assert!(!hands_over(None, Some(1), true));
        assert!(!hands_over(None, None, true));
        assert!(!hands_over(Some(1), None, false));
        assert!(!hands_over(Some(1), Some(2), false));
    }

    #[test]
    fn what_leaves_is_gone_after_its_time_and_at_once_when_off() {
        let t0 = Instant::now();
        assert_eq!(gone_if(true, t0, t0), 0.0);
        let half = gone_if(true, t0, t0 + LEAVE / 2);
        assert!(half > 0.0 && half < 1.0);
        assert_eq!(gone_if(true, t0, t0 + LEAVE), 1.0);
        assert_eq!(gone_if(false, t0, t0), 1.0);
    }

    #[test]
    fn switched_off_nothing_arrives() {
        let t0 = Instant::now();
        let mut state = State::new(false, 7, false, LONG, t0);
        assert!(!state.tween.running_if(false, t0));
        state.see(false, 8, LONG, t0);
        assert!(!state.tween.running_if(false, t0));
        assert_eq!(state.tween.value_if(false, t0), 1.0);
    }
}
