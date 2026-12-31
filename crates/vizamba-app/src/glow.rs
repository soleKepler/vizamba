//! The moving fill of the player bar: one mesh whose corners carry their own colour and opacity, so the graphics card blends
//! it smoothly in a single pass: no steps, no edges. (iced's software renderer cannot draw meshes: there it is not shown.)

use crate::ui::palette::{contrast, luminance, ICON_ON_FILL, WORDS_ON_FILL};
use crate::ui::theme::glow as g;
use iced::advanced::graphics::color;
use iced::advanced::graphics::mesh::{self, Indexed, Mesh, SolidVertex2D};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{layout, mouse, renderer, Layout, Renderer as _};
use iced::widget::button;
use iced::{Background, Color, Element, Length, Rectangle, Size, Transformation, Vector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarMotion {
    /// Soft bands of the two colours drifting across each other.
    Aurora,
    /// Two rounds of colour circling the bar.
    Orbit,
    /// Waves of colour travelling from left to right.
    Waves,
    /// One side swells while the other rests.
    Breathe,
}

impl std::fmt::Display for BarMotion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::i18n::tr(self.name()))
    }
}

impl BarMotion {
    pub const ALL: [BarMotion; 4] = [BarMotion::Aurora, BarMotion::Orbit, BarMotion::Waves, BarMotion::Breathe];

    pub fn name(self) -> &'static str {
        match self {
            BarMotion::Aurora => "Aurora",
            BarMotion::Orbit => "Orbit",
            BarMotion::Waves => "Waves",
            BarMotion::Breathe => "Breathe",
        }
    }
}

/// The player bar's fill at one moment.
#[derive(Debug, Clone, Copy)]
struct Fill {
    motion: BarMotion,
    first: Color,
    second: Color,
    turn: f32,
    /// How much of its opacity it keeps (less behind a whole screen of words).
    room: f32,
}

pub struct Glows {
    fill: Fill,
    /// Moves with the clock: it asks to be drawn again by itself, so nothing else has to be rebuilt for it.
    live: bool,
}

/// Where the slow drift is, 0 to a whole turn (one turn in 40 s), the same for everything that drifts.
pub fn clock() -> f32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let secs = START.get_or_init(std::time::Instant::now).elapsed().as_secs_f32();
    (secs / crate::ui::theme::motion::DRIFT.as_secs_f32()).fract() * std::f32::consts::TAU
}

/// How long a live glow waits before it is drawn again.
const LIVE_EVERY: std::time::Duration = std::time::Duration::from_millis(33);

/// A slow swing between 0 and 1.
fn wave(a: f32) -> f32 {
    0.5 + 0.5 * a.sin()
}

/// What the fill shows at (`x`, `y`) (shares of its box) at `turn` (it comes back to where it began after a whole turn): how
/// much of the second colour, and how strong it is, from 0 (the floor) to 1 (the peak).
fn field(motion: BarMotion, x: f32, y: f32, turn: f32) -> (f32, f32) {
    use std::f32::consts::{PI, TAU};
    // Whole numbers of cycles per turn, so nothing jumps where the turn starts again.
    match motion {
        BarMotion::Aurora => {
            let mix = wave(TAU * 0.8 * x + turn + 1.6 * (PI * y + 2.0 * turn).sin());
            let strength = 0.65 * wave(TAU * (1.3 * x + 0.25 * y) - 3.0 * turn) + 0.35 * wave(TAU * (0.7 * x - 0.3 * y) + 5.0 * turn);
            (mix, strength)
        }
        BarMotion::Orbit => {
            let near = |side: f32| {
                let dx = (x - 0.5 - side * g::ORBIT_X * turn.cos()) / g::ORBIT_REACH_X;
                let dy = (y - 0.5 - side * g::ORBIT_Y * turn.sin()) / g::ORBIT_REACH_Y;
                (-(dx * dx + dy * dy)).exp()
            };
            let (a, b) = (near(1.0), near(-1.0));
            (b / (a + b).max(f32::MIN_POSITIVE), a.max(b))
        }
        BarMotion::Waves => (wave(TAU * (1.1 * x + 0.15 * y) - 4.0 * turn), wave(TAU * (1.9 * x + 0.3 * y) - 7.0 * turn)),
        BarMotion::Breathe => {
            let side = x * x * (3.0 - 2.0 * x);
            let swell = wave(5.0 * turn);
            (side, swell + (1.0 - 2.0 * swell) * side)
        }
    }
}

/// The opacity of the colour `c` where the fill shows `strength` (0 the floor, 1 the peak), keeping `room` of it. A bright
/// colour is laid on thinner, so the words over it stay readable.
fn opacity(c: Color, strength: f32, room: f32) -> f32 {
    let lightness = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    let thin = (g::FILL_LIGHT / lightness.max(g::FILL_LIGHT)).max(g::FILL_LEAST);
    (g::FILL_FLOOR + (g::FILL_PEAK - g::FILL_FLOOR) * strength) * thin * room
}

pub fn words_on_fill(want: Color, ground: Color, first: Color, second: Color, room: f32) -> Color {
    held(want, ground, hardest_ground(want, ground, first, second, room), WORDS_ON_FILL)
}

/// The same for a glyph: 3 : 1, what WCAG asks of an icon.
pub fn icon_on_fill(want: Color, ground: Color, first: Color, second: Color, room: f32) -> Color {
    held(want, ground, hardest_ground(want, ground, first, second, room), ICON_ON_FILL)
}

/// The song's name on the bar, never harder to read than the quiet words under it.
pub fn title_on_fill(title: Color, quiet: Color, ground: Color, first: Color, second: Color, room: f32) -> Color {
    let hardest = hardest_ground(title, ground, first, second, room);
    held(title, ground, hardest, contrast(words_on_fill(quiet, ground, first, second, room), hardest))
}

/// Black for what is darker than the bar's ground, white for what is lighter: the way `want` moves to stand out further.
fn away(want: Color, ground: Color) -> Color {
    if luminance(want) < luminance(ground) { Color::BLACK } else { Color::WHITE }
}

/// What the fill makes of `ground` at its strongest, at the point between its two colours that leaves `want` the least room.
fn hardest_ground(want: Color, ground: Color, first: Color, second: Color, room: f32) -> Color {
    let end = away(want, ground);
    let washed = |step: u8| {
        let t = f32::from(step) / 8.0;
        let between = |a: f32, b: f32| a + (b - a) * t;
        let c = Color::from_rgb(between(first.r, second.r), between(first.g, second.g), between(first.b, second.b));
        let a = opacity(c, 1.0, room).min(1.0);
        let on = |under: f32, over: f32| under + (over - under) * a;
        Color::from_rgb(on(ground.r, c.r), on(ground.g, c.g), on(ground.b, c.b))
    };
    // Every point from one colour to the other: halfway between two hues can be harder than either end.
    (0..=8).map(washed).min_by(|a, b| contrast(end, *a).total_cmp(&contrast(end, *b))).unwrap_or(ground)
}

/// `want` moved further from `ground` until it reaches `least` on `on`, and stands on the far side of it. It never turns back
/// towards the ground: a pale grey on a light bar gets darker, not white.
fn held(want: Color, ground: Color, on: Color, least: f32) -> Color {
    let end = away(want, ground);
    let mut out = want;
    for _ in 0..20 {
        if away(out, on) == end && contrast(out, on) >= least {
            return out;
        }
        out = Color::from_rgb(out.r + (end.r - out.r) * 0.1, out.g + (end.g - out.g) * 0.1, out.b + (end.b - out.b) * 0.1);
    }
    end
}

/// A bar button's `look` with its glyph changed by `ink`. A button that is disabled stays faint, one that is hidden stays
/// hidden, and one with a ground of its own (the star while it is on) is already read on that.
pub fn inked(mut look: button::Style, status: button::Status, ink: impl Fn(Color) -> Color) -> button::Style {
    let own_ground = matches!(look.background, Some(Background::Color(c)) if c.a >= 1.0);
    if !matches!(status, button::Status::Disabled) && !own_ground && look.text_color.a > 0.0 {
        look.text_color = ink(look.text_color);
    }
    look
}

/// The colour and opacity of the fill at one place.
fn shade(fill: &Fill, x: f32, y: f32) -> Color {
    let (mix, strength) = field(fill.motion, x, y, fill.turn);
    let (mix, strength) = (mix.clamp(0.0, 1.0), strength.clamp(0.0, 1.0));
    let between = |a: f32, b: f32| a + (b - a) * mix;
    let (r, green, b) = (between(fill.first.r, fill.second.r), between(fill.first.g, fill.second.g), between(fill.first.b, fill.second.b));
    Color { r, g: green, b, a: opacity(Color::from_rgb(r, green, b), strength, fill.room) }
}

/// The fill as a grid of corners over a box of `size`.
fn grid(fill: &Fill, size: Size) -> Indexed<SolidVertex2D> {
    let (cols, rows) = (g::FILL_COLS as u32, g::FILL_ROWS as u32);
    let mut vertices = Vec::with_capacity(((cols + 1) * (rows + 1)) as usize);
    for row in 0..=rows {
        let y = row as f32 / rows as f32;
        for col in 0..=cols {
            let x = col as f32 / cols as f32;
            vertices.push(SolidVertex2D { position: [x * size.width, y * size.height], color: color::pack(shade(fill, x, y)) });
        }
    }
    let mut indices = Vec::with_capacity((cols * rows * 6) as usize);
    for row in 0..rows {
        for col in 0..cols {
            let at = row * (cols + 1) + col;
            let below = at + cols + 1;
            indices.extend([at, at + 1, below + 1, at, below + 1, below]);
        }
    }
    Indexed { vertices, indices }
}

impl<Message, Theme> Widget<Message, Theme, iced::Renderer> for Glows {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(&mut self, _tree: &mut Tree, event: &iced::Event, layout: Layout<'_>, _cursor: mouse::Cursor, _renderer: &iced::Renderer, _clipboard: &mut dyn iced::advanced::Clipboard, shell: &mut iced::advanced::Shell<'_, Message>, viewport: &Rectangle) {
        if self.live {
            if let iced::Event::Window(iced::window::Event::RedrawRequested(now)) = event {
                // Only while some of it is on screen.
                if layout.bounds().intersection(viewport).is_some() {
                    shell.request_redraw_at(*now + LIVE_EVERY);
                }
            }
        }
    }

    fn draw(&self, _tree: &Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        use mesh::Renderer as _;
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 || bounds.intersection(viewport).is_none() {
            return;
        }
        let size = bounds.size();
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            let turn = if self.live { self.fill.turn + clock() } else { self.fill.turn };
            let buffers = grid(&Fill { turn, ..self.fill }, size);
            renderer.draw_mesh(Mesh::Solid { buffers, transformation: Transformation::IDENTITY, clip_bounds: Rectangle::with_size(size) });
        });
    }
}

impl<'a, Message: 'a, Theme: 'a> From<Glows> for Element<'a, Message, Theme, iced::Renderer> {
    fn from(w: Glows) -> Self {
        Element::new(w)
    }
}

/// The player bar's fill: the two colours over all of it, moving as `motion` says (`live`: with the clock, drawing itself
/// again by itself; else standing still); `room` is how much of its opacity it keeps.
pub fn bar(motion: BarMotion, first: Color, second: Color, live: bool, room: f32) -> Glows {
    // Gradients off: the bar is one quiet wash of the accent, standing still.
    if !crate::ui::palette::pal().gradients {
        return Glows { fill: Fill { motion: BarMotion::Breathe, first, second: first, turn: 0.0, room: room * 0.5 }, live: false };
    }
    Glows { fill: Fill { motion, first, second, turn: if live { 0.0 } else { g::STILL }, room }, live }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fill runs from one colour to the other, so what lies between them counts too.
    fn along(first: Color, second: Color) -> impl Iterator<Item = Color> {
        (0..=4).map(move |i| {
            let t = i as f32 / 4.0;
            let between = |a: f32, b: f32| a + (b - a) * t;
            Color::from_rgb(between(first.r, second.r), between(first.g, second.g), between(first.b, second.b))
        })
    }

    #[test]
    fn the_bars_quiet_words_read_on_the_strongest_the_wash_gets() {
        use crate::ui::palette::{of, shown_on, Own, Style};
        for style in Style::BUILT_IN {
            for light in [false, true] {
                let p = of(style, light, &Own::default());
                let covers = (0..12).map(|i| shown_on(crate::theme::hsl(i as f32 * 30.0, 0.6, 0.6), p.bg_base));
                for accent in std::iter::once(p.accent).chain(covers) {
                    let second = crate::accent::second_colour(accent);
                    for room in [1.0, g::STRENGTH_MOST as f32 / 100.0] {
                        let ink = words_on_fill(p.text_secondary, p.bg_base, accent, second, room);
                        for c in along(accent, second) {
                            for strength in [0.0, 1.0] {
                                let a = opacity(c, strength, room);
                                let on = |under: f32, over: f32| under + (over - under) * a;
                                let ground = Color::from_rgb(on(p.bg_base.r, c.r), on(p.bg_base.g, c.g), on(p.bg_base.b, c.b));
                                assert!(contrast(ink, ground) >= WORDS_ON_FILL, "{style:?} light={light} room={room}: {}", contrast(ink, ground));
                                let title = title_on_fill(p.text_primary, p.text_secondary, p.bg_base, accent, second, room);
                                assert!(contrast(title, ground) >= contrast(ink, ground) - 0.001, "{style:?} light={light} room={room}: the title {} under the words {}", contrast(title, ground), contrast(ink, ground));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_bars_icons_are_seen_on_the_strongest_the_wash_gets() {
        use crate::ui::palette::{of, shown_on, Own, Style};
        for style in Style::BUILT_IN {
            for light in [false, true] {
                let p = of(style, light, &Own::default());
                let covers = (0..12).map(|i| shown_on(crate::theme::hsl(i as f32 * 30.0, 0.6, 0.6), p.bg_base));
                for accent in std::iter::once(p.accent).chain(covers) {
                    let second = crate::accent::second_colour(accent);
                    for room in [1.0, g::STRENGTH_MOST as f32 / 100.0] {
                        // Resting, muted, and switched on (the accent; play too).
                        for want in [p.text_secondary, p.text_muted, accent] {
                            let ink = icon_on_fill(want, p.bg_base, accent, second, room);
                            for c in along(accent, second) {
                                for strength in [0.0, 1.0] {
                                    let a = opacity(c, strength, room);
                                    let on = |under: f32, over: f32| under + (over - under) * a;
                                    let ground = Color::from_rgb(on(p.bg_base.r, c.r), on(p.bg_base.g, c.g), on(p.bg_base.b, c.b));
                                    assert!(contrast(ink, ground) >= ICON_ON_FILL, "{style:?} light={light} room={room}: {}", contrast(ink, ground));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_bar_button_that_is_off_hidden_or_on_its_own_tile_keeps_its_ink() {
        let white = |_| Color::WHITE;
        let look = |text_color, background| button::Style { text_color, background, ..button::Style::default() };
        let grey = Color::from_rgb(0.5, 0.5, 0.5);
        let active = button::Status::Active;
        assert_eq!(inked(look(grey, None), active, white).text_color, Color::WHITE);
        // The wash under the pointer is see-through, so the glyph is still on the bar's colour.
        assert_eq!(inked(look(grey, Some(Background::Color(Color { a: 0.12, ..grey }))), button::Status::Hovered, white).text_color, Color::WHITE);
        assert_eq!(inked(look(grey, None), button::Status::Disabled, white).text_color, grey);
        assert_eq!(inked(look(Color::TRANSPARENT, None), active, white).text_color, Color::TRANSPARENT);
        assert_eq!(inked(look(grey, Some(Background::Color(Color::BLACK))), active, white).text_color, grey);
    }

    #[test]
    fn a_bright_colour_lies_thinner_under_the_words() {
        let at = |c| shade(&Fill { motion: BarMotion::Aurora, first: c, second: c, turn: 0.0, room: 1.0 }, 0.3, 0.5).a;
        let (dark, bright) = (at(Color::from_rgb(0.5, 0.1, 0.6)), at(Color::from_rgb(1.0, 0.9, 0.4)));
        assert!(bright < dark * 0.7 && bright >= g::FILL_FLOOR * g::FILL_LEAST - 1e-6, "{dark} {bright}");
    }

    #[test]
    fn the_bar_is_filled_to_its_corners_in_every_motion_at_every_moment() {
        use std::f32::consts::TAU;
        for motion in BarMotion::ALL {
            let fill = |turn| Fill { motion, first: Color::from_rgb(1.0, 0.0, 0.0), second: Color::from_rgb(0.0, 0.0, 1.0), turn, room: 1.0 };
            for step in 0..400 {
                let now = fill(step as f32 / 400.0 * TAU);
                let mesh = grid(&now, Size::new(1900.0, 96.0));
                assert_eq!(mesh.vertices.len(), (g::FILL_COLS + 1) * (g::FILL_ROWS + 1));
                assert!(mesh.indices.iter().all(|i| (*i as usize) < mesh.vertices.len()));
                for row in 0..=g::FILL_ROWS {
                    let mut before: Option<(f32, f32)> = None;
                    for col in 0..=g::FILL_COLS {
                        let (x, y) = (col as f32 / g::FILL_COLS as f32, row as f32 / g::FILL_ROWS as f32);
                        let c = shade(&now, x, y);
                        assert!(c.a >= g::FILL_FLOOR - 1e-6 && c.a <= g::FILL_PEAK + 1e-6, "{motion:?} {step} {x} {y}: {}", c.a);
                        // Neighbouring corners stay close: no line or edge shows.
                        if let Some((r, a)) = before {
                            assert!((c.r - r).abs() < 0.2 && (c.a - a).abs() < 0.05, "{motion:?} {step} {x} {y}");
                        }
                        before = Some((c.r, c.a));
                    }
                }
            }
            // It comes round without a jump, and it does move.
            for (x, y) in [(0.0, 0.0), (0.3, 1.0), (1.0, 0.5)] {
                assert!((shade(&fill(0.0), x, y).a - shade(&fill(TAU), x, y).a).abs() < 1e-3, "{motion:?}");
                assert!((shade(&fill(0.0), x, y).r - shade(&fill(TAU), x, y).r).abs() < 1e-3, "{motion:?}");
            }
            let moved = (0..=10).any(|i| {
                let (was, now) = (shade(&fill(0.0), i as f32 / 10.0, 0.5), shade(&fill(1.2), i as f32 / 10.0, 0.5));
                (was.a - now.a).abs() > 0.02 || (was.r - now.r).abs() > 0.05
            });
            assert!(moved, "{motion:?}");
        }
    }
}
