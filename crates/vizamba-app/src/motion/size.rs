use std::time::Instant;

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::{window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

use super::{Curve, Tween, PAGE};

/// The height of a row's gap `t` (0 to 1) of the way through: a row that has gone closes, a new one opens.
pub fn gap_height(t: f32, row_h: f32, inserting: bool) -> f32 {
    let t = t.clamp(0.0, 1.0);
    row_h * if inserting { t } else { 1.0 - t }
}

/// Where row `i` of a list placed by sums (rows `row_h` tall) is drawn from the top of its content while `gap` (place,
/// whether a row is coming, how far along) moves, and how much of it shows. The view and the hit test both go by this.
pub fn gap_span(i: usize, row_h: f32, gap: Option<(usize, bool, f32)>) -> (f32, f32) {
    let top = i as f32 * row_h;
    match gap {
        Some((at, false, t)) if i >= at => (top + gap_height(t, row_h, false), row_h),
        Some((at, true, t)) if i == at => (top, gap_height(t, row_h, true)),
        Some((at, true, t)) if i > at => (top - row_h + gap_height(t, row_h, true), row_h),
        _ => (top, row_h),
    }
}

/// The row drawn at `y` of such a list's content: `None` above the first, and in the space a row has left.
pub fn gap_row_at(y: f32, row_h: f32, gap: Option<(usize, bool, f32)>) -> Option<usize> {
    if y < 0.0 {
        return None;
    }
    // Every row is at most one row from where it ends up, so it is one of these three.
    let near = (y / row_h) as usize;
    (near.saturating_sub(1)..=near + 1).find(|&i| {
        let (top, height) = gap_span(i, row_h, gap);
        y >= top && y < top + height
    })
}

/// Where a list lost or gained exactly one row, and whether it gained it. Anything else (a move, a clear, a shuffle,
/// another list) is no gap: it changes at once.
pub fn one_changed(before: &[u64], after: &[u64]) -> Option<(usize, bool)> {
    let inserting = after.len() == before.len() + 1;
    let (short, long) = if inserting { (before, after) } else { (after, before) };
    if long.len() != short.len() + 1 {
        return None;
    }
    let at = short.iter().zip(long).take_while(|(a, b)| a == b).count();
    (short[at..] == long[at + 1..]).then_some((at, inserting))
}

/// What a row of a list does about the gap. The number is how far along the movement is (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gap {
    None,
    /// A row has gone from just above this one.
    Before(f32),
    /// A row has gone from just below this one (it was the last).
    After(f32),
    /// This row is the new one.
    Grow(f32),
}

/// Which row of those drawn (`rows`, their places in the list, in order) shows the gap, and how: the new row itself, or
/// else the first row after the one that went (the one before it, when it was the last).
pub fn gap_row(gap: Option<(usize, bool, f32)>, rows: impl Iterator<Item = usize>) -> Option<(usize, Gap)> {
    let (at, inserting, t) = gap?;
    if inserting {
        return Some((at, Gap::Grow(t)));
    }
    let mut last = None;
    for row in rows {
        if row >= at {
            return Some((row, Gap::Before(t)));
        }
        last = Some(row);
    }
    last.map(|row| (row, Gap::After(t)))
}

/// What the row at `row` does, given what `gap_row` found.
pub fn gap_of(found: Option<(usize, Gap)>, row: usize) -> Gap {
    match found {
        Some((of, gap)) if of == row => gap,
        _ => Gap::None,
    }
}

/// `content`, a row of a list, with the gap beside it or itself still growing. The gap is measured by this row's own
/// height, which its neighbours share.
pub fn gapped<'a, M: 'a>(gap: Gap, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Gapped { gap, content: content.into() })
}

struct Gapped<'a, Message> {
    gap: Gap,
    content: Element<'a, Message>,
}

/// The pointer, only where it is over what is not cut away.
fn seen(cursor: mouse::Cursor, bounds: Rectangle) -> mouse::Cursor {
    if cursor.is_over(bounds) { cursor } else { mouse::Cursor::Unavailable }
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Gapped<'a, Message> {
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
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let size = child.size();
        let (height, top) = match self.gap {
            Gap::None => (size.height, 0.0),
            Gap::Before(t) => {
                let gap = gap_height(t, size.height, false);
                (size.height + gap, gap)
            }
            Gap::After(t) => (size.height + gap_height(t, size.height, false), 0.0),
            Gap::Grow(t) => (gap_height(t, size.height, true), 0.0),
        };
        layout::Node::with_children(Size::new(size.width, height), vec![child.move_to(Point::new(0.0, top))])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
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
        let cursor = if matches!(self.gap, Gap::Grow(_)) { seen(cursor, layout.bounds()) } else { cursor };
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        let cursor = if matches!(self.gap, Gap::Grow(_)) { seen(cursor, layout.bounds()) } else { cursor };
        self.content.as_widget().mouse_interaction(&tree.children[0], layout.children().next().unwrap(), cursor, viewport, renderer)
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
        let child = layout.children().next().unwrap();
        let content = self.content.as_widget();
        match self.gap {
            Gap::Grow(t) if t < 1.0 => {
                let Some(area) = layout.bounds().intersection(viewport) else { return };
                renderer.with_layer(area, |renderer| content.draw(&tree.children[0], renderer, theme, style, child, cursor, &area));
            }
            _ => content.draw(&tree.children[0], renderer, theme, style, child, cursor, viewport),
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
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}

/// `content`, a section that opens and closes: it takes the share of its height it has reached and is cut off below it.
/// Closed and at rest it is neither laid out nor drawn; the caller builds nothing for it then.
pub fn reveal<'a, M: 'a>(open: bool, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Reveal { open, content: content.into() })
}

struct Reveal<'a, Message> {
    open: bool,
    content: Element<'a, Message>,
}

#[derive(Clone, Copy, Debug)]
struct State {
    /// 0 closed, 1 open.
    tween: Tween,
    /// The share of the height the layout uses: the last frame's. The layout never reads the clock itself, or a frame
    /// that asks for a new layout would ask again and again.
    shown: f32,
}

impl State {
    /// A new one is at rest: only a change moves it.
    fn new(open: bool) -> Self {
        let at = open as u8 as f32;
        State { tween: Tween::at(at), shown: at }
    }

    /// The wrapper is told whether it is open. `on` is the Animations switch.
    fn see(&mut self, on: bool, open: bool, now: Instant) {
        self.tween.go_if(on, open as u8 as f32, now, PAGE, if open { Curve::Out } else { Curve::In });
        if !on {
            self.shown = open as u8 as f32;
        }
    }

    /// Nothing of it is on screen or on the way there.
    fn closed(&self, open: bool) -> bool {
        !open && self.shown <= 0.0
    }
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Reveal<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(self.open))
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.state.downcast_mut::<State>().see(super::enabled(), self.open, Instant::now());
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let state = *tree.state.downcast_ref::<State>();
        let width = limits.max().width;
        if state.closed(self.open) {
            return layout::Node::new(Size::new(width, 0.0));
        }
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let height = child.size().height * state.shown;
        layout::Node::with_children(Size::new(width, height), vec![child])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        // What is closing cannot be found, so it cannot be given the keyboard.
        if let (true, Some(child)) = (self.open, layout.children().next()) {
            self.content.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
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
        if let Some(child) = layout.children().next() {
            // What is closing ignores the pointer; what is opening is hit only where it shows.
            let cursor = if !self.open {
                mouse::Cursor::Unavailable
            } else if tree.state.downcast_ref::<State>().shown < 1.0 {
                seen(cursor, layout.bounds())
            } else {
                cursor
            };
            self.content.as_widget_mut().update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
        }
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<State>();
            let shown = state.tween.value_if(super::enabled(), *now);
            if shown != state.shown {
                state.shown = shown;
                shell.invalidate_layout();
            }
            if state.tween.running_if(super::enabled(), *now) {
                shell.request_redraw();
            }
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        match layout.children().next() {
            Some(child) if self.open => self.content.as_widget().mouse_interaction(&tree.children[0], child, seen(cursor, layout.bounds()), viewport, renderer),
            _ => mouse::Interaction::None,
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
        let Some(child) = layout.children().next() else { return };
        let content = self.content.as_widget();
        if tree.state.downcast_ref::<State>().shown >= 1.0 {
            content.draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
        } else if let Some(area) = layout.bounds().intersection(viewport).filter(|a| a.height > 0.0) {
            renderer.with_layer(area, |renderer| content.draw(&tree.children[0], renderer, theme, style, child, cursor, &area));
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
        let child = layout.children().next()?;
        if !self.open {
            return None;
        }
        self.content.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gap_closes_or_opens() {
        assert_eq!(gap_height(0.0, 56.0, false), 56.0);
        assert_eq!(gap_height(1.0, 56.0, false), 0.0);
        assert_eq!(gap_height(1.0, 56.0, true), 56.0);
        assert_eq!(gap_height(0.0, 56.0, true), 0.0);
        assert_eq!(gap_height(0.5, 56.0, false), 28.0);
    }

    #[test]
    fn the_gap_is_shown_by_the_row_that_moves_into_it() {
        assert_eq!(gap_row(Some((1, false, 0.5)), [0, 1, 2].into_iter()), Some((1, Gap::Before(0.5))));
        // A filtered list: the next one drawn. The last one gone: under the one that is now last.
        assert_eq!(gap_row(Some((1, false, 0.5)), [0, 4].into_iter()), Some((4, Gap::Before(0.5))));
        assert_eq!(gap_row(Some((2, false, 0.5)), [0, 1].into_iter()), Some((1, Gap::After(0.5))));
        assert_eq!(gap_row(Some((0, false, 0.5)), std::iter::empty()), None);
        assert_eq!(gap_row(Some((3, true, 0.5)), [3].into_iter()), Some((3, Gap::Grow(0.5))));
        assert_eq!(gap_row(None, [0].into_iter()), None);
        assert_eq!(gap_of(Some((1, Gap::Grow(0.5))), 1), Gap::Grow(0.5));
        assert_eq!(gap_of(Some((1, Gap::Grow(0.5))), 2), Gap::None);
    }

    #[test]
    fn the_row_under_the_pointer_is_the_one_drawn_there() {
        // Half closed: the second row (now the song that was third) is still half a row lower than it will be.
        let gone = Some((1, false, 0.5));
        assert_eq!(gap_span(0, 56.0, gone), (0.0, 56.0));
        assert_eq!(gap_span(1, 56.0, gone), (84.0, 56.0));
        assert_eq!(gap_row_at(55.0, 56.0, gone), Some(0));
        assert_eq!(gap_row_at(60.0, 56.0, gone), None); // the space the row left
        assert_eq!(gap_row_at(130.0, 56.0, gone), Some(1)); // by the sums of its final place it would be the third
        assert_eq!(gap_row_at(140.0, 56.0, gone), Some(2));
        // Half open: the new row shows half, the ones after it are half a row higher than they will be.
        let come = Some((1, true, 0.5));
        assert_eq!(gap_span(1, 56.0, come), (56.0, 28.0));
        assert_eq!(gap_span(2, 56.0, come), (84.0, 56.0));
        assert_eq!(gap_row_at(83.0, 56.0, come), Some(1));
        assert_eq!(gap_row_at(84.0, 56.0, come), Some(2));
        assert_eq!(gap_row_at(140.0, 56.0, come), Some(3));
        // At rest.
        assert_eq!(gap_span(2, 56.0, None), (112.0, 56.0));
        assert_eq!(gap_row_at(112.0, 56.0, None), Some(2));
        assert_eq!(gap_row_at(-1.0, 56.0, gone), None);
    }

    #[test]
    fn a_section_opens_from_nothing_and_is_neither_there_closed_nor_off() {
        let t0 = Instant::now();
        let mut state = State::new(false);
        assert!(state.closed(false));
        state.see(true, true, t0);
        assert_eq!(state.shown, 0.0);
        assert!(state.tween.running_if(true, t0) && !state.closed(true));
        // Switched off: there at once, and gone at once.
        state.see(false, true, t0);
        assert_eq!(state.shown, 1.0);
        state.see(false, false, t0);
        assert!(state.closed(false));
    }

    #[test]
    fn only_one_row_leaving_or_coming_makes_a_gap() {
        assert_eq!(one_changed(&[1, 2, 3], &[1, 3]), Some((1, false)));
        assert_eq!(one_changed(&[1, 2, 3], &[1, 2]), Some((2, false)));
        assert_eq!(one_changed(&[1, 3], &[1, 2, 3]), Some((1, true)));
        assert_eq!(one_changed(&[], &[7]), Some((0, true)));
        // Nothing changed, a move, several at once, one swapped for another.
        assert_eq!(one_changed(&[1, 2], &[1, 2]), None);
        assert_eq!(one_changed(&[1, 2], &[2, 1]), None);
        assert_eq!(one_changed(&[1, 2, 3], &[1]), None);
        assert_eq!(one_changed(&[1, 2, 3], &[4, 5]), None);
    }
}
