use std::cell::Cell;
use std::rc::Rc;

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

/// What the app and the wrapper tell each other. The app sets `target` (where the shortcut rests), `room` (the area it may
/// occupy: the page without its margins), `toward` (which way it slides: -1 or +1 on each axis, away from its corner) and
/// `max_shift` (how far, on each axis); the wrapper writes `shift` (how far to slide, 0 when nothing is in the way or no free
/// place was found within reach).
#[derive(Default)]
pub struct Probe {
    pub target: Cell<Option<Rectangle>>,
    /// The page's own rectangle in the app's frame: the wrapper's layout may sit lower (below the title bar), and the difference is taken off.
    pub page: Cell<Rectangle>,
    pub room: Cell<Rectangle>,
    pub toward: Cell<Vector>,
    pub max_shift: Cell<Vector>,
    pub shift: Cell<Vector>,
    /// The last `shift` the app was told about (with `on_change`).
    pub seen: Cell<Vector>,
}

/// How far apart the points that are asked about are.
const STEP: f32 = 4.0;
/// How much free room, beside the shortcut itself, a free place needs on each side.
const MARGIN: f32 = 8.0;

/// How far a `width` wide button has to slide to be over nothing clickable: `blocked[i]` says whether the column `i` (a point
/// every `STEP`) has something clickable in the button's rows; the list runs from the furthest place to the button's own
/// trailing edge (so its last `width / STEP` entries are the button's own place). `Some(0.0)` when nothing is in the way, `None`
/// when no free place lies within `max_shift`. Pure, so it is tested.
pub fn free_shift(blocked: &[bool], width: f32, max_shift: f32) -> Option<f32> {
    let need = ((width + 2.0 * MARGIN) / STEP).ceil() as usize;
    let margin = (MARGIN / STEP).round() as usize;
    let cols = blocked.len();
    let own = (width / STEP).round() as usize;
    if cols < own {
        return None;
    }
    // A window of `need` free columns, its end `shift` columns before the button's trailing edge plus the margin.
    let mut shift_cols = 0usize;
    loop {
        let right = cols as isize - shift_cols as isize + margin as isize; // exclusive end, with the margin beyond the edge
        let left = right - need as isize;
        if left < 0 || (shift_cols as f32 * STEP) > max_shift {
            return None;
        }
        let end = right.min(cols as isize);
        if (left..end).all(|i| !blocked[i as usize]) {
            return Some(shift_cols as f32 * STEP);
        }
        shift_cols += 1;
    }
}

/// The place on screen of a point the app worked out in its own, unmirrored frame: in a right-to-left window the page's boxes are
/// already on the opposite side when the page is asked, so the point goes there too.
fn seen_x(x: f32, page: Rectangle, mirrored: bool) -> f32 {
    if mirrored {
        2.0 * page.x + page.width - x
    } else {
        x
    }
}

pub struct Avoid<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    probe: Rc<Probe>,
    /// Sent when the place to slide to has changed, so the app (whose animation runs only when something moves) wakes up.
    on_change: Option<Message>,
}

pub fn avoid<'a, Message, Theme, Renderer>(content: impl Into<Element<'a, Message, Theme, Renderer>>, probe: Rc<Probe>, on_change: Message) -> Avoid<'a, Message, Theme, Renderer> {
    Avoid { content: content.into(), probe, on_change: Some(on_change) }
}

impl<Message, Theme, Renderer> Avoid<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    /// Where the shortcut has to slide to, found by asking the page what the pointer would do at points around the shortcut's place.
    fn find_shift(&self, tree: &Tree, child: Layout<'_>, viewport: &Rectangle, renderer: &Renderer) -> Vector {
        let Some(target) = self.probe.target.get() else {
            return Vector::ZERO;
        };
        let (toward, reach) = (self.probe.toward.get(), self.probe.max_shift.get());
        // The app measures from below the title bar; the wrapper's own layout may start lower: move everything by the difference.
        let (origin, page) = (child.bounds().position(), self.probe.page.get());
        let off = Vector::new(origin.x - page.x, origin.y - page.y);
        let (target, room) = (target + off, self.probe.room.get() + off);
        let (seen, mirrored) = (child.bounds(), crate::i18n::is_rtl());
        let hit = |x: f32, y: f32| {
            let x = seen_x(x, seen, mirrored);
            !matches!(
                self.content.as_widget().mouse_interaction(tree, child, mouse::Cursor::Available(Point::new(x, y)), viewport, renderer),
                mouse::Interaction::None | mouse::Interaction::Idle
            )
        };
        // Sideways: three rows through the button (top, middle, bottom), a point every `STEP` from the furthest place to the button's own edge.
        let dir = if toward.x < 0.0 { -1.0 } else { 1.0 };
        let (edge, far) = if dir < 0.0 { (target.x + target.width, (target.x - reach.x.max(0.0)).max(room.x)) } else { (target.x, (target.x + target.width + reach.x.max(0.0)).min(room.x + room.width)) };
        let cols = (((far - edge).abs() / STEP).ceil() as usize).max(1);
        let rows = [target.y + MARGIN, target.y + target.height / 2.0, target.y + target.height - MARGIN];
        let blocked: Vec<bool> = (0..cols).map(|i| rows.iter().any(|&y| hit(edge + dir * ((cols - i) as f32 * STEP - STEP / 2.0), y))).collect();
        let sideways = free_shift(&blocked, target.width, reach.x.max(0.0));
        // Up or down (away from the corner), through three columns, when the way sideways is blocked.
        let vdir = if toward.y < 0.0 { -1.0 } else { 1.0 };
        let (vedge, vfar) = if vdir > 0.0 { (target.y, (target.y + target.height + reach.y.max(0.0)).min(room.y + room.height)) } else { (target.y + target.height, (target.y - reach.y.max(0.0)).max(room.y)) };
        let vrows = (((vfar - vedge).abs() / STEP).ceil() as usize).max(1);
        let xs = [target.x + MARGIN, target.x + target.width / 2.0, target.x + target.width - MARGIN];
        let vblocked: Vec<bool> = (0..vrows).map(|i| xs.iter().any(|&x| hit(x, vedge + vdir * ((vrows - i) as f32 * STEP - STEP / 2.0)))).collect();
        let vertical = if sideways == Some(0.0) { None } else { free_shift(&vblocked, target.height, reach.y.max(0.0)) };
        // The nearer free place wins; sideways when they tie.
        match (sideways, vertical) {
            (Some(h), Some(v)) if v < h => Vector::new(0.0, vdir * v),
            (Some(h), _) => Vector::new(dir * h, 0.0),
            (None, Some(v)) => Vector::new(0.0, vdir * v),
            (None, None) => Vector::ZERO,
        }
    }
}

impl<Message: Clone, Theme, Renderer> Widget<Message, Theme, Renderer> for Avoid<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let child = self.content.as_widget_mut().layout(tree, renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().operate(tree, child, renderer, operation);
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
            self.content.as_widget_mut().update(tree, event, child, cursor, renderer, clipboard, shell, viewport);
            if matches!(event, Event::Window(iced::window::Event::RedrawRequested(_))) {
                let shift = self.find_shift(tree, child, viewport, renderer);
                self.probe.shift.set(shift);
                if shift != self.probe.seen.get() {
                    self.probe.seen.set(shift);
                    if let Some(message) = self.on_change.clone() {
                        shell.publish(message);
                    }
                }
            }
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        match layout.children().next() {
            Some(child) => self.content.as_widget().mouse_interaction(tree, child, cursor, viewport, renderer),
            None => mouse::Interaction::None,
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let Some(child) = layout.children().next() else { return };
        self.content.as_widget().draw(tree, renderer, theme, style, child, cursor, viewport);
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
        self.content.as_widget_mut().overlay(tree, child, renderer, viewport, translation)
    }
}

impl<'a, Message, Theme, Renderer> From<Avoid<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(p: Avoid<'a, Message, Theme, Renderer>) -> Self {
        Element::new(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirrored_page_is_asked_on_its_other_side() {
        let page = Rectangle { x: 100.0, y: 0.0, width: 400.0, height: 300.0 };
        assert_eq!(seen_x(480.0, page, false), 480.0);
        assert_eq!(seen_x(480.0, page, true), 120.0); // 20 from the right edge becomes 20 from the left one
        assert_eq!(seen_x(300.0, page, true), 300.0);
    }

    #[test]
    fn nothing_in_the_way_means_no_shift() {
        assert_eq!(free_shift(&[false; 30], 40.0, 200.0), Some(0.0));
    }

    #[test]
    fn something_under_the_button_slides_it_to_the_first_free_place() {
        // 30 columns of 4 px; the button is the last 10. A clickable thing under its far half.
        let mut blocked = vec![false; 30];
        for b in blocked.iter_mut().skip(25) {
            *b = true;
        }
        let shift = free_shift(&blocked, 40.0, 200.0).expect("a free place");
        assert!(shift > 0.0, "it has to move");
        // After moving, the button's columns (and the margin) are free.
        let cols = 30 - (shift / STEP) as usize;
        let own_and_margin = (cols - 10 - 2)..(cols + 2).min(30);
        assert!(own_and_margin.clone().all(|i| !blocked[i]), "free at {shift}: {own_and_margin:?}");
    }

    #[test]
    fn it_never_slides_further_than_allowed_and_stays_put_when_nowhere_is_free() {
        assert_eq!(free_shift(&[true; 60], 40.0, 120.0), None, "everything is clickable: stay in the corner");
        let mut some = vec![true; 60];
        for b in some.iter_mut().take(20) {
            *b = false; // a free stretch, but 170 px away
        }
        assert_eq!(free_shift(&some, 40.0, 100.0), None, "too far");
        assert!(free_shift(&some, 40.0, 240.0).is_some(), "in reach");
    }

    #[test]
    fn a_wide_row_of_buttons_is_crossed_when_the_reach_allows() {
        // A search field and a pencil: 360 px of clickable columns right under the button, free room beyond.
        let mut blocked = vec![false; 120];
        for b in blocked.iter_mut().skip(120 - 90) {
            *b = true;
        }
        assert!(free_shift(&blocked, 40.0, 240.0).is_none(), "240 px is not enough to cross it");
        assert!(free_shift(&blocked, 40.0, 400.0).is_some(), "400 px is");
    }
}
