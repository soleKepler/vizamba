//! A wrapper that notes where its content was drawn, so something else (a popover) can be put
//! next to it. It changes nothing about how the content looks or behaves.

use std::cell::Cell;

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

/// What is told where the content was drawn: its bounds and the pointer in the content's own frame.
type OnDraw<'a> = Box<dyn Fn(Rectangle, Option<iced::Point>) + 'a>;

pub struct Probe<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    seen: Option<&'a Cell<Rectangle>>,
    on_draw: Option<OnDraw<'a>>,
}

/// Draw `content` as it is and write its bounds (in the window, as drawn) into `seen`.
pub fn probe<'a, Message, Theme, Renderer>(content: impl Into<Element<'a, Message, Theme, Renderer>>, seen: &'a Cell<Rectangle>) -> Probe<'a, Message, Theme, Renderer> {
    Probe { content: content.into(), seen: Some(seen), on_draw: None }
}

/// The same, but tells `on_draw` where the content was drawn and where the pointer is in the content's own frame
/// (inside a scrolling area that frame is shifted, which is how the shift is found).
pub fn probe_with<'a, Message, Theme, Renderer>(content: impl Into<Element<'a, Message, Theme, Renderer>>, on_draw: impl Fn(Rectangle, Option<iced::Point>) + 'a) -> Probe<'a, Message, Theme, Renderer> {
    Probe { content: content.into(), seen: None, on_draw: Some(Box::new(on_draw)) }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Probe<'_, Message, Theme, Renderer>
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
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        match layout.children().next() {
            Some(child) => self.content.as_widget().mouse_interaction(tree, child, cursor, viewport, renderer),
            None => mouse::Interaction::None,
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        if let Some(seen) = self.seen {
            seen.set(layout.bounds());
        }
        if let Some(f) = &self.on_draw {
            f(layout.bounds(), cursor.position());
        }
        if let Some(child) = layout.children().next() {
            self.content.as_widget().draw(tree, renderer, theme, style, child, cursor, viewport);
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
        self.content.as_widget_mut().overlay(tree, child, renderer, viewport, translation)
    }
}

impl<'a, Message, Theme, Renderer> From<Probe<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(p: Probe<'a, Message, Theme, Renderer>) -> Self {
        Element::new(p)
    }
}
