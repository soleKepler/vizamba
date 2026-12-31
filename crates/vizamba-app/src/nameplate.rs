use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Tree, Widget};
use iced::{gradient, mouse, Background, Border, Color, Element, Length, Radians, Rectangle, Size, Theme};

use crate::namebox::dotted;
use crate::ui::palette::{contrast, pal, WORDS_ON_FILL};
use crate::ui::theme::{nameplate as n, stroke};

pub(crate) fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a }
}

/// What the box is filled with (from its left to its right) and the colour of what lies on it.
#[derive(Debug, Clone, Copy)]
pub struct Inks {
    pub left: Color,
    pub right: Color,
    pub words: Color,
}

/// The fill of a box of `colour` over `base`, with white or black words: whichever reads better on it. Where one end of
/// the fill would be too close to the words, both ends draw together until they are read everywhere.
pub fn inks(base: Color, colour: Color) -> Inks {
    let (mut left, mut right) = (mix(base, colour, n::DIM), mix(base, colour, n::BRIGHT));
    let middle = mix(left, right, 0.5);
    // Of pure white and pure black, one always reaches the ratio on any colour.
    let words = if contrast(Color::WHITE, middle) >= contrast(Color::BLACK, middle) { Color::WHITE } else { Color::BLACK };
    for _ in 0..12 {
        if contrast(words, left) >= WORDS_ON_FILL && contrast(words, right) >= WORDS_ON_FILL {
            return Inks { left, right, words };
        }
        (left, right) = (mix(left, middle, 0.25), mix(right, middle, 0.25));
    }
    Inks { left: middle, right: middle, words }
}

/// Is a dot at (`x`, `y`) inside a box `w` by `h` whose bottom corners are rounded by `radius`?
fn inside(x: f32, y: f32, w: f32, h: f32, radius: f32) -> bool {
    let over_x = (radius - x).max(x - (w - radius)).max(0.0);
    let over_y = (y - (h - radius)).max(0.0);
    let room = (radius - n::DOT / 2.0).max(0.0);
    over_x == 0.0 || over_y == 0.0 || over_x * over_x + over_y * over_y <= room * room
}

/// A number from 0 to 1 that is the dot's own, so the dots do not shine all together.
pub(crate) fn own(col: usize, row: usize) -> f32 {
    let h = (col as u32).wrapping_mul(73_856_093) ^ (row as u32).wrapping_mul(19_349_663);
    (h % 1024) as f32 / 1024.0
}

pub struct Nameplate {
    inks: Inks,
    /// The radius of its bottom corners (the cover's).
    radius: f32,
    /// 0 to 1: the box comes and goes as the row slides.
    shown: f32,
    height: f32,
    /// False while Animations are off: the dots hold still.
    moving: bool,
}

/// A box in `inks`, `height` high and as wide as it is given.
pub fn nameplate(inks: Inks, radius: f32, height: f32, shown: f32, moving: bool) -> Nameplate {
    Nameplate { inks, radius, shown, height, moving }
}

/// Seconds since the first box was drawn.
fn clock() -> f32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f32()
}

impl<Message> Widget<Message, Theme, iced::Renderer> for Nameplate {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fixed(self.height))
    }

    fn update(&mut self, _tree: &mut Tree, event: &iced::Event, layout: Layout<'_>, _cursor: mouse::Cursor, renderer: &iced::Renderer, _clipboard: &mut dyn iced::advanced::Clipboard, shell: &mut iced::advanced::Shell<'_, Message>, viewport: &Rectangle) {
        // Without a graphics card it holds still: drawing it again ten times a second is work such a computer cannot spare.
        if !self.moving || self.shown <= 0.0 || !dotted(&pal()) || matches!(renderer, iced_renderer::fallback::Renderer::Secondary(_)) {
            return;
        }
        if let iced::Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            if layout.bounds().intersection(viewport).is_some() {
                shell.request_redraw_at(*now + n::FRAME);
            }
        }
    }

    fn draw(&self, _tree: &Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        use iced::advanced::Renderer as _;
        let bounds = layout.bounds();
        if self.shown <= 0.0 || bounds.width < 1.0 || bounds.intersection(viewport).is_none() {
            return;
        }
        let (w, h) = (bounds.width, bounds.height);
        let faded = |c: Color| Color { a: self.shown, ..c };
        let p = pal();
        let across: Background = if p.gradients {
            gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2)).add_stop(0.0, faded(self.inks.left)).add_stop(1.0, faded(self.inks.right)).into()
        } else {
            faded(self.inks.right).into()
        };
        let line = if p.frame > stroke::HAIRLINE { p.frame } else { 0.0 };
        let mut corners = iced::border::Radius::default();
        (corners.bottom_left, corners.bottom_right) = (self.radius, self.radius);
        renderer.fill_quad(Quad { bounds, border: Border { color: faded(p.border_strong), width: line, radius: corners }, ..Default::default() }, across);
        if !dotted(&p) {
            return;
        }
        let time = if self.moving { clock() * n::TWINKLE } else { 0.0 };
        let (cols, rows) = ((w / n::CELL) as usize, (h / n::CELL) as usize);
        for row in 0..rows {
            for col in (row % 2..cols).step_by(2) {
                let (x, y) = ((col as f32 + 0.5) * n::CELL, (row as f32 + 0.5) * n::CELL);
                if !inside(x, y, w, h, self.radius) {
                    continue;
                }
                // Brighter towards the bottom right, away from where the words start.
                let along = (x / w + y / h) / 2.0;
                // A soft wave travels from left to right, and each dot is a little off it, so they shine as it passes.
                let shine = 0.5 + 0.5 * (time - x / w * std::f32::consts::TAU + own(col, row) * n::SCATTER).sin();
                let dot = mix(mix(self.inks.left, self.inks.right, x / w), Color::WHITE, n::DOT_LIFT * along * shine);
                let at = Rectangle { x: bounds.x + x - n::DOT / 2.0, y: bounds.y + y - n::DOT / 2.0, width: n::DOT, height: n::DOT };
                renderer.fill_quad(Quad { bounds: at, ..Default::default() }, Background::Color(faded(dot)));
            }
        }
    }
}

impl<'a, Message: 'a> From<Nameplate> for Element<'a, Message> {
    fn from(plate: Nameplate) -> Self {
        Element::new(plate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_read_on_any_colour_over_dark_and_light_themes() {
        // A sweep of the colour cube, over black and over white.
        let steps = [0, 40, 90, 128, 170, 215, 255];
        for r in steps {
            for g in steps {
                for b in steps {
                    for base in [Color::BLACK, Color::WHITE] {
                        let i = inks(base, Color::from_rgb8(r, g, b));
                        let least = contrast(i.words, i.left).min(contrast(i.words, i.right));
                        assert!(least >= WORDS_ON_FILL, "{r} {g} {b} on {base:?}: {least}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_dark_cover_gets_light_words_and_a_bright_one_dark_words() {
        assert_eq!(inks(Color::BLACK, Color::from_rgb8(20, 40, 160)).words, Color::WHITE);
        assert_eq!(inks(Color::BLACK, Color::from_rgb8(250, 220, 90)).words, Color::BLACK);
    }

    #[test]
    fn no_dot_pokes_out_of_the_rounded_corners() {
        let (w, h, r) = (220.0, 52.0, 8.0);
        assert!(!inside(1.0, h - 1.0, w, h, r) && !inside(w - 1.0, h - 1.0, w, h, r));
        // The top is square and the middle of the bottom edge is whole.
        assert!(inside(1.0, 1.0, w, h, r) && inside(w - 1.0, 1.0, w, h, r) && inside(w / 2.0, h - 1.0, w, h, r));
    }
}
