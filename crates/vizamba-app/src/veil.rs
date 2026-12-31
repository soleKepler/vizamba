//! A wrapper that lays a faint accent wash over its content while the pointer is on it, easing in and out. A tile's cover is an opaque
//! picture, so a wash drawn behind it (a button's background) would not show; this one is drawn on top.

use std::time::Instant;

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{Background, Color, Element, Event, Length, Rectangle, Size, Vector};

use crate::motion::{self, reveal::Hovering, HOVER};

pub struct Veil<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    wash: Color,
    /// The wash's corners, when they are not the theme's (a tile with a large cover has rounder ones).
    radius: Option<f32>,
}

/// Draw `content` and, while the pointer is over it, `wash` on top of it.
pub fn veil<'a, Message, Theme, Renderer>(content: impl Into<Element<'a, Message, Theme, Renderer>>, wash: Color) -> Veil<'a, Message, Theme, Renderer> {
    Veil { content: content.into(), wash, radius: None }
}

impl<Message, Theme, Renderer> Veil<'_, Message, Theme, Renderer> {
    pub fn rounded(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for Veil<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Hovering>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Hovering::default())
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

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(child.size(), vec![child])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        if let Some(child) = layout.children().next() {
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
            self.content.as_widget_mut().update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
            tree.state.downcast_mut::<Hovering>().follow(event, cursor.is_over(child.bounds()), (HOVER, HOVER), shell);
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        match layout.children().next() {
            Some(child) => self.content.as_widget().mouse_interaction(&tree.children[0], child, cursor, viewport, renderer),
            None => mouse::Interaction::None,
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
            let there = tree.state.downcast_ref::<Hovering>().there(motion::enabled(), Instant::now());
            if there > 0.0 {
                let border = iced::Border { radius: self.radius.unwrap_or_else(|| crate::ui::palette::pal().soft).into(), ..Default::default() };
                renderer.fill_quad(renderer::Quad { bounds: child.bounds(), border, ..Default::default() }, Background::Color(Color { a: self.wash.a * there, ..self.wash }));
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
        let child = layout.children().next()?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}

impl<'a, Message, Theme, Renderer> From<Veil<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    fn from(p: Veil<'a, Message, Theme, Renderer>) -> Self {
        Element::new(p)
    }
}
