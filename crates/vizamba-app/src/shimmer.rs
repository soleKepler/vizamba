use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use iced::advanced::image::{Image, Renderer as _};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{layout, mouse, renderer, Clipboard, Layout, Renderer as _, Shell};
use iced::widget::image::{FilterMethod, Handle};
use iced::{gradient, window, Background, Color, Element, Event, Length, Radians, Rectangle, Size};

use crate::ui::palette::pal;
use crate::ui::theme::{dots, motion, tint};

/// How far through a sweep of `period` every tile is now (0 to 1).
fn phase(period: Duration) -> f32 {
    static START: OnceLock<Instant> = OnceLock::new();
    let since = START.get_or_init(Instant::now).elapsed();
    (since.as_secs_f32() / period.as_secs_f32()).fract()
}

/// How lit the point (`u`, `v`) of a tile (0 to 1 each way, from its top left) is at `at` of a loop: 0 to 1.
fn wave(u: f32, v: f32, at: f32) -> f32 {
    let crest = -dots::RUN_IN + (1.0 + 2.0 * dots::RUN_IN) * at;
    let along = (u + v) * 0.5 + dots::BEND * ((u - v) * dots::BEND_TURNS).sin();
    (-((along - crest) / dots::WIDTH).powi(2)).exp()
}

/// How much of the point (`x`, `y`) is inside a box of `w` by `h` with these corners (top left, top right, bottom right,
/// bottom left): 0 to 1, soft over one unit.
fn inside(x: f32, y: f32, w: f32, h: f32, corners: [f32; 4]) -> f32 {
    let radius = match (x < w / 2.0, y < h / 2.0) {
        (true, true) => corners[0],
        (false, true) => corners[1],
        (false, false) => corners[2],
        (true, false) => corners[3],
    };
    let (qx, qy) = ((x - w / 2.0).abs() - (w / 2.0 - radius), (y - h / 2.0).abs() - (h / 2.0 - radius));
    let out = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
    (0.5 - out).clamp(0.0, 1.0)
}

/// How far a row of dots at height `y` of a tile `h` high starts in from a side, given that side's top and bottom corners.
fn inset(y: f32, h: f32, top: f32, bottom: f32) -> f32 {
    let (radius, into) = if y < top {
        (top, top - y)
    } else if y > h - bottom {
        (bottom, y - (h - bottom))
    } else {
        return 0.0;
    };
    radius - (radius * radius - into * into).max(0.0).sqrt()
}

/// The mask is drawn at this many pixels to a unit, so the holes stay sharp when the window is zoomed.
const MASK_SCALE: f32 = 2.0;

/// How opaque the mask is at its pixel (`px`, `py`): clear over a dot and outside the tile, else solid.
fn mask_alpha(px: u32, py: u32, w: f32, h: f32, corners: [f32; 4]) -> u8 {
    let (x, y) = ((px as f32 + 0.5) / MASK_SCALE, (py as f32 + 0.5) / MASK_SCALE);
    let start = (dots::PITCH - dots::SIDE) / 2.0;
    let hole = |v: f32, length: f32| {
        let cell = (v / dots::PITCH).floor();
        (cell + 1.0) * dots::PITCH <= length && (start..start + dots::SIDE).contains(&(v - cell * dots::PITCH))
    };
    let scaled = corners.map(|r| r * MASK_SCALE);
    let covered = inside(px as f32 + 0.5, py as f32 + 0.5, w * MASK_SCALE, h * MASK_SCALE, scaled);
    if hole(x, w) && hole(y, h) {
        0
    } else {
        (covered * 255.0).round() as u8
    }
}

/// The ground of a tile with its dot holes: made once for each size, shape and theme.
fn mask(w: f32, h: f32, corners: [f32; 4], ground: Color) -> Handle {
    type Key = (u32, u32, [u32; 4], [u8; 4]);
    /// How many masks were asked for so far, and each one kept with the count when it was last asked for.
    type Made = (u64, HashMap<Key, (u64, Handle)>);
    thread_local! {
        static MADE: RefCell<Made> = RefCell::new((0, HashMap::new()));
    }
    /// Home loads several sizes and corner shapes at once; a tile that changes size makes passing ones. The one asked for
    /// longest ago leaves first.
    const KEPT: usize = 32;
    let (pw, ph) = ((w * MASK_SCALE).round() as u32, (h * MASK_SCALE).round() as u32);
    let colour = ground.into_rgba8();
    let key = (pw, ph, corners.map(f32::to_bits), colour);
    MADE.with_borrow_mut(|(asked, made)| {
        *asked += 1;
        if let Some((last, handle)) = made.get_mut(&key) {
            *last = *asked;
            return handle.clone();
        }
        if made.len() >= KEPT {
            if let Some(oldest) = made.iter().min_by_key(|(_, (last, _))| *last).map(|(k, _)| *k) {
                made.remove(&oldest);
            }
        }
        let mut pixels = Vec::with_capacity((pw * ph * 4) as usize);
        for py in 0..ph {
            for px in 0..pw {
                pixels.extend_from_slice(&[colour[0], colour[1], colour[2], mask_alpha(px, py, w, h, corners)]);
            }
        }
        let handle = Handle::from_rgba(pw, ph, pixels);
        made.insert(key, (*asked, handle.clone()));
        handle
    })
}

/// The dot wave: under the mask, a thin strip for every row of dots, lit along its length as the wave is there.
fn draw_dots(renderer: &mut iced::Renderer, bounds: Rectangle, seen: Rectangle, corners: iced::border::Radius) {
    let at = phase(motion::DOT_WAVE);
    let light = pal().text_primary;
    let corners = [corners.top_left, corners.top_right, corners.bottom_right, corners.bottom_left];
    let picture = mask(bounds.width, bounds.height, corners, pal().placeholder);
    renderer.with_layer(seen, |renderer| {
        let rows = (bounds.height / dots::PITCH) as usize;
        for row in 0..rows {
            let top = row as f32 * dots::PITCH + (dots::PITCH - dots::SIDE) / 2.0;
            if bounds.y + top > seen.y + seen.height || bounds.y + top + dots::SIDE < seen.y {
                continue;
            }
            let middle = top + dots::SIDE / 2.0;
            let left = inset(middle, bounds.height, corners[0], corners[3]);
            let width = bounds.width - left - inset(middle, bounds.height, corners[1], corners[2]);
            let mut across = gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2));
            // Eight stops are all a gradient takes, and they are enough for so soft a wave.
            for stop in 0..8 {
                let along = stop as f32 / 7.0;
                let lit = wave((left + width * along) / bounds.width, middle / bounds.height, at);
                across = across.add_stop(along, Color { a: tint::DOT_REST + (tint::DOT_LIT - tint::DOT_REST) * lit, ..light });
            }
            let strip = Rectangle { x: bounds.x + left, y: bounds.y + top, width, height: dots::SIDE };
            renderer.fill_quad(renderer::Quad { bounds: strip, ..Default::default() }, Background::Gradient(across.into()));
        }
        // Pictures are drawn after the quads of their layer, so the mask lies over the strips.
        let image = Image { handle: picture, filter_method: FilterMethod::Linear, rotation: Radians(0.0), border_radius: 0.0.into(), opacity: 1.0, snap: false };
        renderer.draw_image(image, bounds, seen);
    });
}

pub struct Shimmer {
    width: Length,
    height: f32,
    /// False while background motion is off: the box stays, nothing on it moves (or shows).
    moving: bool,
    /// Corners other than the theme's, for a tile that is one part of a bigger picture.
    corners: Option<iced::border::Radius>,
}

pub fn shimmer(width: impl Into<Length>, height: f32, moving: bool) -> Shimmer {
    Shimmer { width: width.into(), height, moving, corners: None }
}

impl Shimmer {
    pub fn corners(mut self, corners: iced::border::Radius) -> Self {
        self.corners = Some(corners);
        self
    }
}

impl<Message, Theme> Widget<Message, Theme, iced::Renderer> for Shimmer {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Fixed(self.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.width, Length::Fixed(self.height))
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if self.moving && matches!(event, Event::Window(window::Event::RedrawRequested(_))) && viewport.intersects(&layout.bounds()) {
            shell.request_redraw();
        }
    }

    fn draw(&self, _tree: &Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        let bounds = layout.bounds();
        let Some(seen) = bounds.intersection(viewport) else { return };
        let radius = self.corners.unwrap_or_else(|| pal().soft.into());
        let border = iced::Border { radius, ..Default::default() };
        renderer.fill_quad(renderer::Quad { bounds, border, ..Default::default() }, Background::Color(pal().placeholder));
        if !self.moving {
            return;
        }
        let card = !matches!(renderer, iced_renderer::fallback::Renderer::Secondary(_));
        if card && bounds.width >= dots::MIN_TILE && bounds.height >= dots::MIN_TILE {
            draw_dots(renderer, bounds, seen, radius);
            return;
        }
        // The band starts wholly left of the box and leaves wholly right of it.
        let band = bounds.width * tint::SHIMMER_BAND;
        let x = bounds.x - band + (bounds.width + band) * phase(motion::SHIMMER);
        // A lighter band on a dark theme, a darker one on a light theme.
        let band_of = if pal().light { Color::BLACK } else { Color::WHITE };
        let light = Color { a: tint::SHIMMER, ..band_of };
        let clear = Color { a: 0.0, ..band_of };
        let across = gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2)).add_stop(0.0, clear).add_stop(0.5, light).add_stop(1.0, clear);
        renderer.with_layer(seen, |renderer| {
            renderer.fill_quad(renderer::Quad { bounds: Rectangle { x, width: band, ..bounds }, ..Default::default() }, Background::Gradient(across.into()));
        });
    }
}

impl<'a, Message: 'a, Theme: 'a> From<Shimmer> for Element<'a, Message, Theme, iced::Renderer> {
    fn from(s: Shimmer) -> Self {
        Element::new(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points() -> impl Iterator<Item = (f32, f32)> {
        (0..=20).flat_map(|i| (0..=20).map(move |j| (i as f32 / 20.0, j as f32 / 20.0)))
    }

    #[test]
    fn the_wave_is_off_the_tile_where_the_loop_starts_and_ends() {
        for (u, v) in points() {
            assert!(wave(u, v, 0.0) < 0.05 && wave(u, v, 1.0) < 0.05, "({u}, {v})");
        }
    }

    #[test]
    fn the_wave_runs_from_the_top_left_to_the_bottom_right() {
        assert!(wave(0.25, 0.25, 0.37) > 0.8 && wave(0.75, 0.75, 0.37) < 0.2);
        assert!(wave(0.75, 0.75, 0.63) > 0.8 && wave(0.25, 0.25, 0.63) < 0.2);
    }

    #[test]
    fn the_mask_is_clear_over_a_dot_and_outside_the_tile_and_solid_between() {
        let corners = [8.0; 4];
        // Mask pixels are half units: the first dot covers units 1 to 3, the second 5 to 7.
        assert_eq!(mask_alpha(42, 42, 48.0, 48.0, corners), 0);
        assert_eq!(mask_alpha(40, 40, 48.0, 48.0, corners), 255);
        assert_eq!(mask_alpha(0, 0, 48.0, 48.0, corners), 0, "outside the rounded corner");
        // Square corners: the same pixel is ground.
        assert_eq!(mask_alpha(0, 0, 48.0, 48.0, [0.0; 4]), 255);
    }

    #[test]
    fn a_row_of_dots_starts_in_from_a_rounded_corner_only() {
        assert_eq!(inset(24.0, 48.0, 8.0, 8.0), 0.0);
        assert!(inset(2.0, 48.0, 8.0, 0.0) > 2.0);
        assert!(inset(46.0, 48.0, 0.0, 8.0) > 2.0);
        assert_eq!(inset(2.0, 48.0, 0.0, 8.0), 0.0);
    }
}
