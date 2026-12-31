//! Adapted from iced 0.14.2's `tooltip` widget (MIT): the same delay, place and gap, but the bubble fades in while it
//! rises into place. The bubble is drawn here, so that its fill and frame can fade with its words.

use std::time::{Duration, Instant};

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::widget::container;
use iced::widget::tooltip::Position;
use iced::{window, Background, Border, Color, Element, Event, Length, Padding, Point, Rectangle, Renderer, Size, Theme, Vector};

use super::{Curve, Tween, ENTER, POPUP_FROM, RISE};
use crate::ui::theme::size;

/// `content` with a bubble holding `words` on the side `position` while the pointer is on it. `look` is the bubble's
/// fill, frame and word colour (the words take no colour of their own).
pub fn tooltip<'a, M>(content: impl Into<Element<'a, M>>, words: impl Into<Element<'a, M>>, position: Position, look: container::Style) -> Tooltip<'a, M> {
    Tooltip { content: content.into(), words: words.into(), position, look, gap: 0.0, delay: Duration::ZERO }
}

pub struct Tooltip<'a, Message> {
    content: Element<'a, Message>,
    words: Element<'a, Message>,
    position: Position,
    look: container::Style,
    gap: f32,
    delay: Duration,
}

impl<Message> Tooltip<'_, Message> {
    /// The room between the content and the bubble.
    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// How long the pointer rests before the bubble shows.
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

#[derive(Debug, Clone, Copy, Default)]
enum State {
    #[default]
    Idle,
    Hovered {
        at: Instant,
    },
    /// Its content was pressed: what the press did is on screen now, so the bubble stays away until the pointer has left.
    Pressed,
    Open {
        cursor_position: Point,
        /// How far the bubble has faded in, 1 when it is all there.
        shown: Tween,
    },
}

thread_local! {
    /// Set by a tooltip that has the pointer, for the one it lies in (a link in a song row): only the innermost shows, so two
    /// bubbles never lie over each other.
    static INNER_HAS_IT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn open(cursor_position: Point, now: Instant) -> State {
    let mut shown = Tween::at(super::fade_from());
    shown.go(1.0, now, ENTER, Curve::Out);
    State::Open { cursor_position, shown }
}

/// How far below its place the bubble is when it has faded in this far (`shown`, from `POPUP_FROM` to 1).
fn drop_of(shown: f32) -> f32 {
    RISE * ((1.0 - shown) / (1.0 - POPUP_FROM)).clamp(0.0, 1.0)
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Tooltip<'a, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content), Tree::new(&self.words)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[self.content.as_widget(), self.words.as_widget()]);
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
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
        // What is inside goes first: it says whether a tooltip of its own has the pointer.
        let beside = INNER_HAS_IT.replace(false);
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        let inner = INNER_HAS_IT.get();
        let over = cursor.position_over(layout.bounds());
        INNER_HAS_IT.set(beside || inner || over.is_some());

        if let Event::Mouse(_) | Event::Window(window::Event::RedrawRequested(_)) = event {
            let state = tree.state.downcast_mut::<State>();
            let now = Instant::now();
            let cursor_position = over.filter(|_| !inner);

            let pressed = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)));
            match (*state, cursor_position) {
                (State::Open { .. }, Some(_)) if pressed => {
                    *state = State::Pressed;
                    shell.invalidate_layout();
                    shell.request_redraw();
                }
                (State::Idle | State::Hovered { .. }, Some(_)) if pressed => *state = State::Pressed,
                (State::Pressed, None) => *state = State::Idle,
                (State::Idle, Some(cursor_position)) => {
                    if self.delay == Duration::ZERO {
                        *state = open(cursor_position, now);
                        shell.invalidate_layout();
                    } else {
                        *state = State::Hovered { at: now };
                    }
                    shell.request_redraw_at(now + self.delay);
                }
                (State::Hovered { .. }, None) => {
                    *state = State::Idle;
                }
                (State::Hovered { at }, _) if at.elapsed() < self.delay => {
                    shell.request_redraw_at(now + self.delay - at.elapsed());
                }
                (State::Hovered { .. }, Some(cursor_position)) => {
                    *state = open(cursor_position, now);
                    shell.invalidate_layout();
                }
                (State::Open { cursor_position: last_position, shown }, Some(cursor_position))
                    if self.position == Position::FollowCursor && last_position != cursor_position =>
                {
                    *state = State::Open { cursor_position, shown };
                    shell.request_redraw();
                }
                (State::Open { .. }, None) => {
                    *state = State::Idle;
                    shell.invalidate_layout();
                    if !matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
                        shell.request_redraw();
                    }
                }
                (State::Open { .. } | State::Pressed, Some(_)) | (State::Idle, None) => (),
            }

            // Frames only while the bubble is on its way.
            if let State::Open { shown, .. } = *state {
                if shown.running(now) {
                    shell.request_redraw();
                }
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
        inherited_style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, inherited_style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let state = *tree.state.downcast_ref::<State>();
        let mut children = tree.children.iter_mut();

        let content = self.content.as_widget_mut().overlay(children.next().unwrap(), layout, renderer, viewport, translation);

        let bubble = if let State::Open { cursor_position, shown } = state {
            Some(overlay::Element::new(Box::new(Bubble {
                position: layout.position() + translation,
                words: &mut self.words,
                tree: children.next().unwrap(),
                cursor_position,
                content_bounds: layout.bounds(),
                positioning: self.position,
                gap: self.gap,
                look: self.look,
                shown,
            })))
        } else {
            None
        };

        if content.is_some() || bubble.is_some() {
            Some(overlay::Group::with_children(content.into_iter().chain(bubble).collect()).overlay())
        } else {
            None
        }
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        });
    }
}

impl<'a, Message: 'a> From<Tooltip<'a, Message>> for Element<'a, Message> {
    fn from(tooltip: Tooltip<'a, Message>) -> Self {
        Element::new(tooltip)
    }
}

struct Bubble<'a, 'b, Message> {
    position: Point,
    words: &'b mut Element<'a, Message>,
    tree: &'b mut Tree,
    cursor_position: Point,
    content_bounds: Rectangle,
    positioning: Position,
    gap: f32,
    look: container::Style,
    shown: Tween,
}

/// `colour` this far (0 to 1) faded in.
fn faded(colour: Color, t: f32) -> Color {
    Color { a: colour.a * t, ..colour }
}

impl<Message> overlay::Overlay<Message, Theme, Renderer> for Bubble<'_, '_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let viewport = Rectangle::with_size(bounds);
        let padding = size::TIP_ROOM;

        let words = self.words.as_widget_mut().layout(self.tree, renderer, &layout::Limits::new(Size::ZERO, viewport.size()).shrink(Padding::new(padding)));

        let text_bounds = words.bounds();
        let x_center = self.position.x + (self.content_bounds.width - text_bounds.width) / 2.0;
        let y_center = self.position.y + (self.content_bounds.height - text_bounds.height) / 2.0;

        let offset = match self.positioning {
            Position::Top => Vector::new(x_center, self.position.y - text_bounds.height - self.gap - padding),
            Position::Bottom => Vector::new(x_center, self.position.y + self.content_bounds.height + self.gap + padding),
            Position::Left => Vector::new(self.position.x - text_bounds.width - self.gap - padding, y_center),
            Position::Right => Vector::new(self.position.x + self.content_bounds.width + self.gap + padding, y_center),
            Position::FollowCursor => {
                let translation = self.position - self.content_bounds.position();
                Vector::new(self.cursor_position.x, self.cursor_position.y - text_bounds.height) + translation
            }
        };
        let mut around = Rectangle { x: offset.x - padding, y: offset.y - padding, width: text_bounds.width + padding * 2.0, height: text_bounds.height + padding * 2.0 };

        // Kept inside the window.
        if around.x < viewport.x {
            around.x = viewport.x;
        } else if viewport.x + viewport.width < around.x + around.width {
            around.x = viewport.x + viewport.width - around.width;
        }
        if around.y < viewport.y {
            around.y = viewport.y;
        } else if viewport.y + viewport.height < around.y + around.height {
            around.y = viewport.y + viewport.height - around.height;
        }

        layout::Node::with_children(around.size(), vec![words.translate(Vector::new(padding, padding))]).translate(Vector::new(around.x, around.y))
    }

    fn draw(&self, renderer: &mut Renderer, theme: &Theme, inherited_style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor) {
        let t = self.shown.value(Instant::now());
        let words = layout.children().next().unwrap();
        let fill = match self.look.background {
            Some(Background::Color(colour)) => faded(colour, t),
            _ => Color::TRANSPARENT,
        };
        let border = Border { color: faded(self.look.border.color, t), ..self.look.border };
        let style = renderer::Style { text_color: faded(self.look.text_color.unwrap_or(inherited_style.text_color), t) };
        renderer.with_translation(Vector::new(0.0, drop_of(t)), |renderer| {
            renderer.fill_quad(renderer::Quad { bounds: words.bounds(), border, ..Default::default() }, fill);
            self.words.as_widget().draw(self.tree, renderer, theme, &style, words, cursor, &Rectangle::with_size(Size::INFINITE));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bubble_rises_into_place_as_it_fades_in() {
        assert_eq!(drop_of(POPUP_FROM), RISE);
        assert!((drop_of((1.0 + POPUP_FROM) / 2.0) - RISE / 2.0).abs() < 1e-5);
        assert_eq!(drop_of(1.0), 0.0); // also where it starts with the switch off
    }
}
