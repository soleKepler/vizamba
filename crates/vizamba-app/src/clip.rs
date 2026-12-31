//! A wrapper that really clips what it holds to its own bounds. (`Container::clip` only
//! narrows the viewport, so a partly visible cover or line of text would spill out.)
//!
//! With `overflow`, the content is laid out that much wider than the clip itself. Things
//! placed near the right edge keep their full size and are cut off, instead of being squeezed
//! into the room that is left (which is what iced's `pin` does to them).

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

pub struct Clip<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    overflow: f32,
}

/// Draw `content` inside a layer cut to its bounds.
pub fn clip<'a, Message, Theme, Renderer>(content: impl Into<Element<'a, Message, Theme, Renderer>>) -> Clip<'a, Message, Theme, Renderer> {
    Clip { content: content.into(), overflow: 0.0 }
}

impl<Message, Theme, Renderer> Clip<'_, Message, Theme, Renderer> {
    /// Lay the content out this much wider than the visible area.
    pub fn overflow(mut self, extra: f32) -> Self {
        self.overflow = extra;
        self
    }
}

/// Only the pointer inside the visible area counts: what sticks out is cut off, and must not
/// be clickable or react to hovering either.
fn visible(cursor: mouse::Cursor, bounds: Rectangle) -> mouse::Cursor {
    if cursor.is_over(bounds) { cursor } else { mouse::Cursor::Unavailable }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Clip<'_, Message, Theme, Renderer>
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
        let wide = layout::Limits::new(limits.min(), Size::new(limits.max().width + self.overflow, limits.max().height));
        let child = self.content.as_widget_mut().layout(tree, renderer, &wide);
        // Our own size is what the parent allows; the content may be wider.
        let declared = self.content.as_widget().size();
        let own = limits.resolve(declared.width, declared.height, Size::new(child.size().width.min(limits.max().width), child.size().height));
        layout::Node::with_children(own, vec![child])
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
        let Some(child) = layout.children().next() else { return };
        let cursor = visible(cursor, layout.bounds());
        self.content.as_widget_mut().update(tree, event, child, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        let Some(child) = layout.children().next() else { return mouse::Interaction::None };
        self.content.as_widget().mouse_interaction(tree, child, visible(cursor, layout.bounds()), viewport, renderer)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        // Only the part that is also inside whatever clips us (a scrolled page, say).
        let Some(bounds) = layout.bounds().intersection(viewport) else { return };
        let Some(child) = layout.children().next() else { return };
        let cursor = visible(cursor, layout.bounds());
        // The content gets the narrowed viewport too: widgets inside that start layers of their
        // own (a stack, say) would otherwise clip to the wider area and let things spill out.
        renderer.with_layer(bounds, |renderer| {
            self.content.as_widget().draw(tree, renderer, theme, style, child, cursor, &bounds);
        });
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

impl<'a, Message, Theme, Renderer> From<Clip<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(c: Clip<'a, Message, Theme, Renderer>) -> Self {
        Element::new(c)
    }
}
