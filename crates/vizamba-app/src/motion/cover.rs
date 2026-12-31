use std::time::Instant;

use iced::advanced::widget::{tree, Tree};
use iced::advanced::{image, layout, mouse, renderer, Clipboard, Layout, Shell, Widget};
use iced::widget::image::{FilterMethod, Handle};
use iced::{window, ContentFit, Element, Event, Length, Rectangle, Renderer, Rotation, Size, Theme};

use super::{Curve, Tween, PAGE};

/// The picture `handle`, `side` square with `corners`.
pub fn cover_fade<'a, M: 'a>(handle: Handle, side: f32, corners: impl Into<iced::border::Radius>) -> Element<'a, M> {
    Element::new(CoverFade { handle, side, corners: corners.into() })
}

struct CoverFade {
    handle: Handle,
    side: f32,
    corners: iced::border::Radius,
}

#[derive(Debug)]
struct State {
    shown: Handle,
    /// What it fades in over, while it does.
    under: Option<Handle>,
    tween: Tween,
}

impl State {
    fn new(shown: Handle) -> Self {
        State { shown, under: None, tween: Tween::at(1.0) }
    }

    /// The widget is given `handle`. `on` is the Animations switch.
    fn see(&mut self, on: bool, handle: &Handle, now: Instant) {
        if self.shown.id() == handle.id() {
            if !self.tween.running_if(on, now) {
                self.under = None;
            }
            return;
        }
        // Changed again before the last one was half in: what is mostly on screen is still the one under it.
        let early = self.tween.running_if(on, now) && self.tween.value_if(on, now) < 0.5;
        let old = std::mem::replace(&mut self.shown, handle.clone());
        if !early {
            self.under = Some(old);
        }
        self.tween = Tween::at(0.0);
        self.tween.go_if(on, 1.0, now, PAGE, Curve::Out);
        if !on {
            self.under = None;
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for CoverFade {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(self.handle.clone()))
    }

    fn diff(&self, tree: &mut Tree) {
        tree.state.downcast_mut::<State>().see(super::enabled(), &self.handle, Instant::now());
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.side), Length::Fixed(self.side))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.side, self.side)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<State>();
            if state.tween.running_if(super::enabled(), *now) {
                shell.request_redraw();
            } else {
                state.under = None;
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let t = state.tween.value_if(super::enabled(), Instant::now());
        let corners = crate::theme::image_corners(self.corners);
        let mut picture = |handle: &Handle, opacity: f32| {
            iced::widget::image::draw::<Renderer, <Renderer as image::Renderer>::Handle>(
                renderer,
                layout,
                handle,
                None,
                corners,
                ContentFit::Cover,
                FilterMethod::default(),
                Rotation::default(),
                opacity,
                1.0,
            );
        };
        match &state.under {
            Some(under) if t < 1.0 => {
                picture(under, 1.0);
                picture(&state.shown, t);
            }
            _ => picture(&state.shown, 1.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(shade: u8) -> Handle {
        Handle::from_rgba(1, 1, vec![shade; 4])
    }

    #[test]
    fn a_new_picture_fades_in_over_the_old_one() {
        let t0 = Instant::now();
        let (a, b, c) = (picture(1), picture(2), picture(3));
        let mut state = State::new(a.clone());
        state.see(true, &a, t0);
        assert!(state.under.is_none() && !state.tween.running_if(true, t0));
        state.see(true, &b, t0);
        assert_eq!(state.under.as_ref().map(Handle::id), Some(a.id()));
        assert_eq!(state.tween.value_if(true, t0), 0.0);
        // Skipped on at once: the first one is what is still on screen.
        state.see(true, &c, t0);
        assert_eq!(state.under.as_ref().map(Handle::id), Some(a.id()));
        assert_eq!(state.shown.id(), c.id());
        // Over: nothing is kept under it.
        state.see(true, &c, t0 + PAGE);
        assert!(state.under.is_none());
        // Switched off: the new one, at once.
        state.see(false, &b, t0 + PAGE);
        assert!(state.under.is_none() && !state.tween.running_if(false, t0 + PAGE));
    }
}
