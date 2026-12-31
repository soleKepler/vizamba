use std::time::Instant;

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::{window, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

use super::{Curve, Tween, PAGE};
use crate::namebox::{Look, Still};
use crate::ui::palette::pal;

/// The rectangle `t` (0 to 1) of the way from `a` to `b`.
pub fn between(a: Rectangle, b: Rectangle, t: f32) -> Rectangle {
    let mix = |x: f32, y: f32| x + (y - x) * t;
    Rectangle { x: mix(a.x, b.x), y: mix(a.y, b.y), width: mix(a.width, b.width), height: mix(a.height, b.height) }
}

/// `content` with a line `height` high along the foot of the one at `active` (the tabs), its place in the layout: the child's
/// number at every level down.
pub fn sliding_line<'a, M: 'a>(content: impl Into<Element<'a, M>>, active: Option<Vec<usize>>, colour: Color, height: f32) -> Element<'a, M> {
    Element::new(Marker { active, wash: colour, line: Some(height), look: None, content: content.into() })
}

pub fn sliding_place<'a, M: 'a>(content: impl Into<Element<'a, M>>, active: Option<Vec<usize>>, look: Look) -> Element<'a, M> {
    Element::new(Marker { active, wash: look.dot, line: None, look: Some(look), content: content.into() })
}

/// What is drawn for the chosen row: all of it, or a line `height` high along its foot.
fn drawn(row: Rectangle, line: Option<f32>) -> Rectangle {
    match line {
        Some(height) => Rectangle { y: row.y + row.height - height, height, ..row },
        None => row,
    }
}

struct Marker<'a, Message> {
    active: Option<Vec<usize>>,
    wash: Color,
    /// Only a line this high along the foot, not the whole row.
    line: Option<f32>,
    /// A name box in place of the wash.
    look: Option<Look>,
    content: Element<'a, Message>,
}

#[derive(Debug)]
struct State {
    path: Option<Vec<usize>>,
    from: Rectangle,
    to: Rectangle,
    /// 0 at `from`, 1 at `to`.
    tween: Tween,
    dots: Still,
}

impl Default for State {
    fn default() -> Self {
        State { path: None, from: Rectangle::default(), to: Rectangle::default(), tween: Tween::at(1.0), dots: Still::default() }
    }
}

impl State {
    fn current(&self, on: bool, now: Instant) -> Rectangle {
        between(self.from, self.to, self.tween.value_if(on, now))
    }

    /// The row at `path` is at `place`. Another row than before: slide from where the wash is. The same row in another
    /// place, or the first one there is: jump. `on` is the Animations switch.
    fn see(&mut self, on: bool, path: Option<&[usize]>, place: Option<Rectangle>, now: Instant) {
        let (Some(path), Some(place)) = (path, place) else {
            self.path = None;
            return;
        };
        match &self.path {
            Some(was) if was != path => {
                self.from = self.current(on, now);
                self.tween = Tween::at(0.0);
                self.tween.go_if(on, 1.0, now, PAGE, Curve::Out);
            }
            Some(_) if self.to == place => return,
            _ => {
                self.from = place;
                self.tween = Tween::at(1.0);
            }
        }
        self.to = place;
        self.path = Some(path.to_vec());
    }
}

/// Where the row at `path` lies, from the corner of `layout`. (The layout as it is drawn, so a mirrored window too.)
fn row(layout: Layout<'_>, path: &[usize]) -> Option<Rectangle> {
    let mut at = layout;
    for &i in path {
        at = at.children().nth(i)?;
    }
    let origin = layout.position();
    let bounds = at.bounds();
    Some(Rectangle { x: bounds.x - origin.x, y: bounds.y - origin.y, ..bounds })
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Marker<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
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
            let path = self.active.as_deref();
            let state = tree.state.downcast_mut::<State>();
            state.see(super::enabled(), path, path.and_then(|p| row(layout, p)), *now);
            if let (Some(look), true) = (&self.look, state.path.is_some()) {
                look.prepare(&mut state.dots, state.to.size(), renderer);
            }
            if state.tween.running_if(super::enabled(), *now) {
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
        if let Some((path, place)) = self.active.as_deref().and_then(|p| Some((p, row(layout, p)?))) {
            let state = tree.state.downcast_ref::<State>();
            let same = state.path.as_deref() == Some(path) && state.to == place;
            let at = if same { state.current(super::enabled(), Instant::now()) } else { place };
            let bounds = drawn(at, self.line) + Vector::new(layout.position().x, layout.position().y);
            if let Some(look) = &self.look {
                look.draw(renderer, bounds, &state.dots);
                self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
                return;
            }
            let border = iced::Border { radius: if self.line.is_some() { 0.0.into() } else { pal().soft.into() }, ..Default::default() };
            renderer.fill_quad(renderer::Quad { bounds, border, ..Default::default() }, self.wash);
        }
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_lies_along_the_foot_of_the_row() {
        let row = Rectangle { x: 10.0, y: 4.0, width: 90.0, height: 56.0 };
        assert_eq!(drawn(row, None), row);
        assert_eq!(drawn(row, Some(3.0)), Rectangle { x: 10.0, y: 57.0, width: 90.0, height: 3.0 });
    }

    fn at(y: f32) -> Rectangle {
        Rectangle { x: 8.0, y, width: 192.0, height: 40.0 }
    }

    #[test]
    fn the_marker_travels_between_rows() {
        assert_eq!(between(at(0.0), at(80.0), 0.0), at(0.0));
        assert_eq!(between(at(0.0), at(80.0), 1.0), at(80.0));
        assert_eq!(between(at(0.0), at(80.0), 0.5), at(40.0));
    }

    #[test]
    fn another_row_slides_and_a_moved_row_jumps() {
        let t0 = Instant::now();
        let mut state = State::default();
        state.see(true, Some(&[0]), Some(at(0.0)), t0);
        assert_eq!(state.current(true, t0), at(0.0));
        // Another place in the list: it sets off from the old one.
        state.see(true, Some(&[1]), Some(at(80.0)), t0);
        assert_eq!(state.current(true, t0), at(0.0));
        assert_eq!(state.current(true, t0 + PAGE), at(80.0));
        // The same row, pushed down: there at once.
        state.see(true, Some(&[1]), Some(at(96.0)), t0);
        assert_eq!(state.current(true, t0), at(96.0));
        // Switched off: no travelling.
        state.see(false, Some(&[0]), Some(at(0.0)), t0);
        assert_eq!(state.current(false, t0), at(0.0));
        assert!(!state.tween.running_if(false, t0));
    }

    #[test]
    fn the_place_slides_with_its_dots() {
        let (start, row) = (Instant::now(), |y: f32| Rectangle { x: 8.0, y, width: 192.0, height: 48.0 });
        let mut state = State::default();
        state.see(true, Some(&[0]), Some(row(0.0)), start);
        state.see(true, Some(&[2]), Some(row(104.0)), start);
        let on_the_way = state.current(true, start + PAGE / 4);
        assert!(on_the_way.y > 0.0 && on_the_way.y < 104.0, "{on_the_way:?}");
        assert_eq!(on_the_way.size(), row(0.0).size(), "the box keeps its size, so its dots are not made again");
        assert!(state.dots.paint(state.to.size(), 1.0, Color::WHITE, 4.0.into(), false));
        assert!(!state.dots.paint(on_the_way.size(), 1.0, Color::WHITE, 4.0.into(), false));
    }
}
