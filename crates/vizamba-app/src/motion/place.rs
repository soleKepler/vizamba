//! A row of a hand-drawn list at its own height (`placed`). iced's `pin` lays its child out in the room left below and
//! beside its place, so a row drawn near the bottom of the view was squeezed to what remained: its cover and words were
//! squashed while the list scrolled. This one gives the child its full width and the room of the view and only moves it.

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// `content` with its top edge `y` below the top of the box this fills (`y` may be negative: partly scrolled away).
pub fn placed<'a, M: 'a>(y: f32, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    placed_at(0.0, y, content)
}

/// `content` with its top left corner `x` and `y` from the top left of the box this fills (either may be negative, or
/// reach past the box: it is only moved, never squeezed).
pub fn placed_at<'a, M: 'a>(x: f32, y: f32, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Placed { x, y, content: content.into() })
}

struct Placed<'a, Message> {
    x: f32,
    y: f32,
    content: Element<'a, Message>,
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Placed<'a, Message> {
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
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        // The child has the whole box to size itself in, whatever `y` is.
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &layout::Limits::new(Size::ZERO, size));
        layout::Node::with_children(size, vec![child.move_to(Point::new(self.x, self.y))])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout.children().next().unwrap(), cursor, viewport, renderer)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let child = layout.children().next().unwrap();
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next().unwrap();
        self.content.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}
