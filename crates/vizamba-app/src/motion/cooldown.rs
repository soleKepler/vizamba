use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{layout, mouse, renderer, Clipboard, Layout, Shell};
use iced::{window, Background, Color, Element, Event, Length, Rectangle, Size};

/// A line `height` high across the width it is given, less `inset` at both ends (the rounded corners).
pub struct Cooldown {
    /// What is left (0 to 1) of a line that stands still.
    left: f32,
    /// When the time started and how long it is, in milliseconds, for a line that is running.
    run: Option<(u64, u64)>,
    height: f32,
    inset: f32,
    accent: Color,
    rest: Color,
    /// The accent is at the right end, as in the rest of a right-to-left window.
    from_right: bool,
}

pub fn cooldown(left: f32, run: Option<(u64, u64)>, height: f32, inset: f32, accent: Color, rest: Color, from_right: bool) -> Cooldown {
    Cooldown { left, run, height, inset, accent, rest, from_right }
}

impl Cooldown {
    /// What is left at `now` (milliseconds).
    fn left_at(&self, now: u64) -> f32 {
        match self.run {
            Some((since, life)) => 1.0 - (now.saturating_sub(since) as f32 / life.max(1) as f32).min(1.0),
            None => self.left,
        }
    }

    /// Whether the line will look different in a moment.
    fn moving_at(&self, now: u64) -> bool {
        self.run.is_some() && self.left_at(now) > 0.0
    }

    /// The accent part and the rest of the line inside `bounds`, `left` of it being accent.
    fn parts(&self, bounds: Rectangle, left: f32) -> (Rectangle, Rectangle) {
        let inset = self.inset.min(bounds.width / 2.0);
        let (x, width) = (bounds.x + inset, bounds.width - 2.0 * inset);
        let accent = width * left.clamp(0.0, 1.0);
        let (accent_x, rest_x) = if self.from_right { (x + width - accent, x) } else { (x, x + accent) };
        (Rectangle { x: accent_x, width: accent, ..bounds }, Rectangle { x: rest_x, width: width - accent, ..bounds })
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl<Message, Theme, Renderer: iced::advanced::Renderer> Widget<Message, Theme, Renderer> for Cooldown {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fixed(self.height))
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        // With Animations off nothing asks for frames: the line then moves with whatever else redraws the window.
        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) && super::enabled() && self.moving_at(now_ms()) && viewport.intersects(&layout.bounds()) {
            shell.request_redraw();
        }
    }

    fn draw(&self, _tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let (accent, rest) = self.parts(layout.bounds(), self.left_at(now_ms()));
        for (bounds, colour) in [(accent, self.accent), (rest, self.rest)] {
            if bounds.width > 0.0 {
                renderer.fill_quad(renderer::Quad { bounds, ..Default::default() }, Background::Color(colour));
            }
        }
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: iced::advanced::Renderer + 'a> From<Cooldown> for Element<'a, Message, Theme, Renderer> {
    fn from(c: Cooldown) -> Self {
        Element::new(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(left: f32, run: Option<(u64, u64)>) -> Cooldown {
        cooldown(left, run, 2.0, 4.0, Color::WHITE, Color::BLACK, false)
    }

    #[test]
    fn a_running_line_shrinks_with_every_frame_not_only_when_the_view_is_built() {
        let running = line(1.0, Some((10_000, 3_600)));
        assert_eq!(running.left_at(10_000), 1.0);
        assert!((running.left_at(10_016) - (1.0 - 16.0 / 3_600.0)).abs() < 1e-6);
        assert!(running.left_at(10_033) < running.left_at(10_016));
        assert_eq!(running.left_at(13_600), 0.0);
        assert_eq!(running.left_at(20_000), 0.0);
        assert_eq!(running.left_at(9_000), 1.0, "a clock that steps back does not overflow the line");
    }

    #[test]
    fn frames_are_asked_for_only_while_the_line_still_moves() {
        assert!(line(1.0, Some((10_000, 3_600))).moving_at(11_000));
        assert!(!line(1.0, Some((10_000, 3_600))).moving_at(13_600), "run out");
        assert!(!line(1.0, None).moving_at(11_000), "held or hovered: it stands still");
        assert_eq!(line(0.4, None).left_at(11_000), 0.4);
    }

    #[test]
    fn the_accent_part_starts_at_the_side_the_language_does() {
        let bounds = Rectangle { x: 10.0, y: 5.0, width: 208.0, height: 2.0 };
        let ltr = line(0.25, None).parts(bounds, 0.25);
        assert_eq!((ltr.0.x, ltr.0.width, ltr.1.x, ltr.1.width), (14.0, 50.0, 64.0, 150.0));
        let mut rtl = line(0.25, None);
        rtl.from_right = true;
        let rtl = rtl.parts(bounds, 0.25);
        assert_eq!((rtl.0.x, rtl.0.width, rtl.1.x, rtl.1.width), (164.0, 50.0, 14.0, 150.0));
    }
}
