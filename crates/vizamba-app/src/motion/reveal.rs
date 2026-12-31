use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{image, layout, mouse, overlay, renderer, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::{window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

use super::{Curve, Tween, ENTER, LEAVE, RISE};

thread_local! { static SHOWN: Cell<f32> = const { Cell::new(1.0) }; }

/// How much of a button being revealed is there (0 to 1), for its style while it is drawn; 1 anywhere else.
pub fn shown() -> f32 {
    SHOWN.get()
}

/// The fade under the buttons: its picture, which has the cover's corners cut into it, and how high it is.
pub struct Fade {
    /// None: something else already darkens the picture there.
    pub picture: Option<image::Handle>,
    pub high: f32,
}

/// `tile` (a cover `side` wide at its top left) with `buttons` (a box `side` wide and `fade.high` high) along the cover's
/// foot while the pointer is on the tile.
pub fn reveal_on_hover<'a, M: 'a>(tile: impl Into<Element<'a, M>>, side: f32, fade: Fade, buttons: impl Into<Element<'a, M>>) -> Element<'a, M> {
    reveal_at_foot(tile, Size::new(side, side), fade, buttons)
}

/// The same for a picture of any shape.
pub fn reveal_at_foot<'a, M: 'a>(tile: impl Into<Element<'a, M>>, picture: Size, fade: Fade, buttons: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(Reveal { tile: tile.into(), buttons: buttons.into(), picture, fade })
}

struct Reveal<'a, M> {
    tile: Element<'a, M>,
    buttons: Element<'a, M>,
    picture: Size,
    fade: Fade,
}

/// Something that is there while the pointer is on its place: 0 gone, 1 there.
#[derive(Clone, Copy, Debug)]
pub struct Hovering(Tween);

impl Default for Hovering {
    fn default() -> Self {
        Hovering(Tween::at(0.0))
    }
}

impl Hovering {
    /// The pointer is on the place or not, and how long the way there and back takes. True when that changes where this
    /// is heading. `on` is the Animations switch.
    pub fn see(&mut self, on: bool, over: bool, now: Instant, (into, out): (Duration, Duration)) -> bool {
        let before = self.0;
        if over {
            self.0.go_if(on, 1.0, now, into, Curve::Out);
        } else {
            self.0.go_if(on, 0.0, now, out, Curve::In);
        }
        before.value_if(on, now) != self.0.value_if(on, now) || before.running_if(on, now) != self.0.running_if(on, now)
    }

    pub fn there(&self, on: bool, now: Instant) -> f32 {
        self.0.value_if(on, now)
    }

    /// Follow the pointer and ask for the frames that are needed: the body of a widget's `update`.
    pub fn follow<M>(&mut self, event: &Event, over: bool, times: (Duration, Duration), shell: &mut Shell<'_, M>) {
        let now = Instant::now();
        let turned = self.see(super::enabled(), over, now, times);
        let moving = matches!(event, Event::Window(window::Event::RedrawRequested(_))) && self.0.running_if(super::enabled(), now);
        if turned || moving {
            shell.request_redraw();
        }
    }
}

impl<M> Widget<M, Theme, Renderer> for Reveal<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Hovering>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Hovering::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.tile), Tree::new(&self.buttons)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.tile, &self.buttons]);
    }

    fn size(&self) -> Size<Length> {
        self.tile.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let tile = self.tile.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let room = layout::Limits::new(Size::ZERO, Size::new(self.picture.width, self.fade.high));
        let buttons = self.buttons.as_widget_mut().layout(&mut tree.children[1], renderer, &room).move_to(Point::new(0.0, self.picture.height - self.fade.high));
        layout::Node::with_children(tile.size(), vec![tile, buttons])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        let mut parts = layout.children();
        if let (Some(tile), Some(buttons)) = (parts.next(), parts.next()) {
            self.tile.as_widget_mut().operate(&mut tree.children[0], tile, renderer, operation);
            self.buttons.as_widget_mut().operate(&mut tree.children[1], buttons, renderer, operation);
        }
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle) {
        let mut parts = layout.children();
        let (Some(tile), Some(buttons)) = (parts.next(), parts.next()) else { return };
        tree.state.downcast_mut::<Hovering>().follow(event, cursor.is_over(layout.bounds()), (ENTER, LEAVE), shell);
        self.buttons.as_widget_mut().update(&mut tree.children[1], event, buttons, cursor, renderer, clipboard, shell, viewport);
        if !shell.is_event_captured() {
            self.tile.as_widget_mut().update(&mut tree.children[0], event, tile, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        let mut parts = layout.children();
        let (Some(tile), Some(buttons)) = (parts.next(), parts.next()) else { return mouse::Interaction::None };
        match self.buttons.as_widget().mouse_interaction(&tree.children[1], buttons, cursor, viewport, renderer) {
            mouse::Interaction::None => self.tile.as_widget().mouse_interaction(&tree.children[0], tile, cursor, viewport, renderer),
            over_a_button => over_a_button,
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let mut parts = layout.children();
        let (Some(tile), Some(buttons)) = (parts.next(), parts.next()) else { return };
        self.tile.as_widget().draw(&tree.children[0], renderer, theme, style, tile, cursor, viewport);
        let t = tree.state.downcast_ref::<Hovering>().there(super::enabled(), Instant::now());
        if t <= 0.0 {
            return;
        }
        let at = layout.bounds();
        let Some(seen) = at.intersection(viewport) else { return };
        // The foot is the cover's own (`y + height`), so both end on the same pixel.
        let foot = at.y + self.picture.height;
        let under = Rectangle { x: at.x, y: foot - self.fade.high, width: self.picture.width, height: self.fade.high };
        if let Some(handle) = &self.fade.picture {
            renderer.with_layer(seen, |renderer| {
            let picture = image::Image { handle: handle.clone(), filter_method: image::FilterMethod::Nearest, rotation: iced::Radians(0.0), border_radius: iced::border::Radius::default(), opacity: t, snap: true };
            image::Renderer::draw_image(renderer, picture, under, under);
            });
        }
        // In a layer of their own: their washes lie on the fade, not under it.
        let cursor = if cursor.is_over(at) { cursor } else { mouse::Cursor::Unavailable };
        renderer.with_layer(seen, |renderer| {
            renderer.with_translation(Vector::new(0.0, RISE * (1.0 - t)), |renderer| {
                SHOWN.set(t);
                self.buttons.as_widget().draw(&tree.children[1], renderer, theme, style, buttons, cursor, viewport);
                SHOWN.set(1.0);
            });
        });
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let mut parts = layout.children();
        let (tile, buttons) = (parts.next()?, parts.next()?);
        let (first, second) = tree.children.split_at_mut(1);
        let over: Vec<_> = [
            self.tile.as_widget_mut().overlay(&mut first[0], tile, renderer, viewport, translation),
            self.buttons.as_widget_mut().overlay(&mut second[0], buttons, renderer, viewport, translation),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!over.is_empty()).then(|| overlay::Group::with_children(over).overlay())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_hovering_shows_comes_and_goes_over_time() {
        let start = Instant::now();
        let times = (ENTER, LEAVE);
        let mut hover = Hovering::default();
        assert!(!hover.see(true, false, start, times), "nothing moves while the pointer is elsewhere");
        assert!(hover.see(true, true, start, times));
        assert_eq!(hover.there(true, start), 0.0, "not there at once");
        let halfway = hover.there(true, start + ENTER / 4);
        assert!(halfway > 0.0 && halfway < 1.0, "{halfway}");
        assert_eq!(hover.there(true, start + ENTER), 1.0);
        let later = start + ENTER;
        assert!(hover.see(true, false, later, times));
        assert_eq!(hover.there(true, later), 1.0, "it does not vanish at once");
        assert_eq!(hover.there(true, later + LEAVE), 0.0);
        // With Animations off it is simply there, and gone.
        let mut still = Hovering::default();
        assert!(still.see(false, true, start, times));
        assert_eq!(still.there(false, start), 1.0);
    }
}
