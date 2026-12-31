use iced::advanced::image::{self as raster, FilterMethod, Handle};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::border::Radius;
use iced::{gradient, Background, Border, Color, Element, Event, Length, Radians, Rectangle, Renderer, Size, Theme, Vector};

pub use crate::nameplate::{inks, Inks};
use crate::nameplate::{mix, own};
use crate::ui::palette::{pal, readable_on, Palette, WORDS_ON_FILL};
use crate::ui::theme::{fan, namebox as b, nameplate as n, stroke};

/// Pixels of the dots' picture to a logical one. Without a graphics card one is enough: shrinking a picture costs more there
/// than the whole box.
fn scale_for(renderer: &Renderer) -> f32 {
    if matches!(renderer, iced_renderer::fallback::Renderer::Secondary(_)) { 1.0 } else { fan::SHARP }
}

/// The box turned dark, for the place that is open: the accent thinly over `ground`, its words the accent, held readable.
pub fn place_inks(ground: Color, accent: Color) -> Inks {
    let (left, right) = (mix(ground, accent, b::PLACE_FROM), mix(ground, accent, b::PLACE_TO));
    Inks { left, right, words: readable_on(accent, right, WORDS_ON_FILL) }
}

/// A box in a cover's colour; without one, the grey of an empty tile.
pub fn cover_inks(colour: Option<Color>) -> Inks {
    cover_inks_in(&pal(), colour)
}

fn cover_inks_in(p: &Palette, colour: Option<Color>) -> Inks {
    inks(p.bg_base, colour.unwrap_or(p.placeholder))
}

/// Dots belong to a theme with gradients and thin borders.
pub(crate) fn dotted(p: &Palette) -> bool {
    p.gradients && p.frame <= stroke::HAIRLINE
}

/// Is a dot centred at (`x`, `y`) inside a box of `size` with these corners?
fn inside(x: f32, y: f32, size: Size, corners: Radius) -> bool {
    let (w, h) = (size.width, size.height);
    [(x, y, corners.top_left), (w - x, y, corners.top_right), (w - x, h - y, corners.bottom_right), (x, h - y, corners.bottom_left)]
        .into_iter()
        .all(|(x, y, r)| x >= r || y >= r || (r - x).hypot(r - y) <= (r - n::DOT).max(0.0))
}

/// The dots of a box of `size`, clear between them: brighter towards the end, away from where the words start.
fn dots(size: Size, scale: f32, dot: Color, corners: Radius, mirrored: bool) -> Vec<u8> {
    let (w, h) = ((size.width * scale) as usize, (size.height * scale) as usize);
    let [r, g, blue, _] = dot.into_rgba8();
    let mut pixels = vec![0; w * h * 4];
    let side = (n::DOT * scale) as usize;
    let (cols, rows) = ((size.width / n::CELL) as usize, (size.height / n::CELL) as usize);
    for row in 0..rows {
        for col in (row % 2..cols).step_by(2) {
            let (x, y) = ((col as f32 + 0.5) * n::CELL, (row as f32 + 0.5) * n::CELL);
            if !inside(x, y, size, corners) {
                continue;
            }
            let across = if mirrored { 1.0 - x / size.width } else { x / size.width };
            let shine = 0.5 + 0.5 * (own(col, row) * n::SCATTER - across * std::f32::consts::TAU).sin();
            let alpha = (n::DOT_LIFT * (across + y / size.height) / 2.0 * shine * 255.0).round() as u8;
            let (left, top) = (((x - n::DOT / 2.0) * scale) as usize, ((y - n::DOT / 2.0) * scale) as usize);
            for py in top..(top + side).min(h) {
                for px in left..(left + side).min(w) {
                    pixels[(py * w + px) * 4..][..4].copy_from_slice(&[r, g, blue, alpha]);
                }
            }
        }
    }
    pixels
}

/// What the picture depends on: width, height, scale, colour, corners, and which way the window is read.
type Key = (u32, u32, u32, [u8; 4], [u32; 4], bool);

/// The picture of the dots, made again only when what it depends on has changed.
#[derive(Default, Debug)]
pub struct Still {
    key: Option<Key>,
    picture: Option<Handle>,
}

impl Still {
    /// Make the dots for a box of `size`; true when they were made anew.
    pub fn paint(&mut self, size: Size, scale: f32, dot: Color, corners: Radius, mirrored: bool) -> bool {
        let size = Size::new(size.width.floor(), size.height.floor());
        if size.width < 1.0 || size.height < 1.0 {
            return false;
        }
        let key = (size.width as u32, size.height as u32, scale.to_bits(), dot.into_rgba8(), <[f32; 4]>::from(corners).map(f32::to_bits), mirrored);
        if self.key == Some(key) {
            return false;
        }
        let pixels = dots(size, scale, dot, corners, mirrored);
        self.picture = Some(Handle::from_rgba((size.width * scale) as u32, (size.height * scale) as u32, pixels));
        self.key = Some(key);
        true
    }
}

/// How a box is drawn: its fill, the colour of its dots and its corners.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub inks: Inks,
    pub dot: Color,
    pub corners: Radius,
}

impl Look {
    /// The dots for a box of this size, if the theme has any.
    pub fn prepare(&self, still: &mut Still, size: Size, renderer: &Renderer) {
        if dotted(&pal()) {
            still.paint(size, scale_for(renderer), self.dot, self.corners, crate::i18n::is_rtl());
        }
    }

    /// The box at `bounds`: rising to its end, one flat colour with Gradients off, a solid line where borders are heavy.
    pub fn draw(&self, renderer: &mut Renderer, bounds: Rectangle, still: &Still) {
        use raster::Renderer as _;
        let p = pal();
        let (from, to) = if crate::i18n::is_rtl() { (self.inks.right, self.inks.left) } else { (self.inks.left, self.inks.right) };
        let fill: Background = if p.gradients {
            gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2)).add_stop(0.0, from).add_stop(1.0, to).into()
        } else {
            self.inks.right.into()
        };
        let line = if p.frame > stroke::HAIRLINE { p.frame } else { 0.0 };
        renderer.fill_quad(Quad { bounds, border: Border { color: p.border_strong, width: line, radius: self.corners }, ..Default::default() }, fill);
        if !dotted(&p) {
            return;
        }
        if let (Some(handle), Some((w, h, ..))) = (&still.picture, still.key) {
            let at = Rectangle { width: w as f32, height: h as f32, ..bounds };
            let image = raster::Image { handle: handle.clone(), filter_method: if scale_for(renderer) > 1.0 { FilterMethod::Linear } else { FilterMethod::Nearest }, rotation: Radians(0.0), border_radius: 0.0.into(), opacity: 1.0, snap: true };
            renderer.draw_image(image, at, bounds);
        }
    }
}

/// `content` on a box of its own size. What the content washes (a button under the pointer) lies under the dots.
pub fn still_box<'a, M: 'a>(inks: Inks, dot: Color, corners: Radius, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(NameBox { look: Look { inks, dot, corners }, content: content.into() })
}

struct NameBox<'a, Message> {
    look: Look,
    content: Element<'a, Message>,
}

impl<Message> Widget<Message, Theme, Renderer> for NameBox<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Still>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Still::default())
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

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let node = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        self.look.prepare(tree.state.downcast_mut::<Still>(), node.size(), renderer);
        node
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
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
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if layout.bounds().intersection(viewport).is_none() {
            return;
        }
        self.look.draw(renderer, layout.bounds(), tree.state.downcast_ref::<Still>());
        // Words and icons that say no colour of their own take the box's.
        let style = renderer::Style { text_color: self.look.inks.words };
        self.content.as_widget().draw(&tree.children[0], renderer, theme, &style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::palette::{self, contrast, Own, Style};

    fn themes() -> impl Iterator<Item = Palette> {
        Style::ALL.into_iter().filter(|s| *s != Style::Mine).flat_map(|s| [false, true].map(|light| palette::of(s, light, &Own::default())))
    }

    fn least(i: Inks) -> f32 {
        contrast(i.words, i.left).min(contrast(i.words, i.right))
    }

    #[test]
    fn place_words_read_on_every_built_in_theme() {
        for p in themes() {
            for accent in [p.accent, Color::from_rgb8(230, 180, 60), Color::from_rgb8(90, 60, 200), Color::from_rgb8(128, 128, 128)] {
                for ground in [p.bg_base, p.bg_raised] {
                    let i = place_inks(ground, accent);
                    assert!(least(i) >= WORDS_ON_FILL, "{accent:?} on {ground:?}: {}", least(i));
                    assert_ne!(i.left, i.right, "it grows towards the end");
                }
            }
        }
    }

    #[test]
    fn grey_and_missing_covers_get_readable_boxes() {
        for p in themes() {
            for colour in [None, Some(Color::from_rgb8(128, 128, 128)), Some(Color::from_rgb8(254, 254, 254)), Some(Color::from_rgb8(1, 1, 1))] {
                assert!(least(cover_inks_in(&p, colour)) >= WORDS_ON_FILL, "{colour:?}");
            }
            assert_eq!(cover_inks_in(&p, None).right, inks(p.bg_base, p.placeholder).right, "no cover: a grey box");
        }
    }

    const SCALE: f32 = fan::SHARP;
    const BOX: Size = Size { width: 240.0, height: 72.0 };

    /// The opacity of the dots at a place in the picture (0 to 255).
    fn at(pixels: &[u8], x: f32, y: f32) -> u8 {
        let (px, py) = ((x * SCALE) as usize, (y * SCALE) as usize);
        pixels[(py * (BOX.width * SCALE) as usize + px) * 4 + 3]
    }

    #[test]
    fn dots_grow_towards_the_strong_end() {
        let light = |from: f32, pixels: &[u8]| -> u64 {
            (0..(BOX.height as usize)).flat_map(|y| (0..60).map(move |x| (x, y))).map(|(x, y)| at(pixels, from + x as f32, y as f32) as u64).sum()
        };
        let read = dots(BOX, SCALE, Color::WHITE, 0.0.into(), false);
        assert!(light(180.0, &read) > 2 * light(0.0, &read));
        // In a window read from the right the strong end is at the left.
        let mirrored = dots(BOX, SCALE, Color::WHITE, 0.0.into(), true);
        assert!(light(0.0, &mirrored) > 2 * light(180.0, &mirrored));
    }

    #[test]
    fn no_dot_stands_outside_a_corner() {
        for r in [0.0, 4.0, 8.0, 12.0] {
            let corners = iced::border::Radius { top_left: r, top_right: 0.0, bottom_right: r, bottom_left: 0.0 };
            let pixels = dots(BOX, SCALE, Color::WHITE, corners, false);
            for y in 0..BOX.height as usize {
                for x in 0..BOX.width as usize {
                    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                    let out = |cx: f32, cy: f32, beyond: bool| beyond && (x - cx).hypot(y - cy) > r + 0.5;
                    let outside = out(r, r, x < r && y < r) || out(BOX.width - r, BOX.height - r, x > BOX.width - r && y > BOX.height - r);
                    assert!(!outside || at(&pixels, x, y) == 0, "{r}: a dot at {x}, {y}");
                }
            }
        }
        // The square corners keep theirs.
        let pixels = dots(BOX, SCALE, Color::WHITE, 0.0.into(), false);
        let last = n::CELL * ((BOX.width / n::CELL).floor() - 1.0) + n::CELL / 2.0;
        assert!((0..4).any(|k| at(&pixels, last - k as f32 * n::CELL, n::CELL / 2.0) > 0));
    }

    #[test]
    fn a_flat_or_heavy_theme_has_no_dots() {
        let p = palette::of(Style::Vizamba, false, &Own::default());
        assert!(dotted(&p));
        assert!(!dotted(&Palette { gradients: false, ..p }));
        assert!(!dotted(&palette::of(Style::Brutalist, true, &Own::default())));
    }

    #[test]
    fn the_same_box_is_made_once() {
        let mut still = Still::default();
        assert!(still.paint(BOX, SCALE, Color::WHITE, 4.0.into(), false));
        assert!(!still.paint(BOX, SCALE, Color::WHITE, 4.0.into(), false));
        assert!(still.paint(Size { width: 244.0, ..BOX }, SCALE, Color::WHITE, 4.0.into(), false));
        assert!(still.paint(Size { width: 244.0, ..BOX }, SCALE, Color::BLACK, 4.0.into(), false));
        assert!(!still.paint(Size::new(0.0, 72.0), SCALE, Color::WHITE, 4.0.into(), false), "nothing to draw");
    }

    /// What a page-wide box adds to a frame, at rest and while the window is being resized (see the plan: under 0.5 ms and
    /// 2 ms). `cargo test -p vizamba-app page_wide_box -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn a_page_wide_box_costs_no_frame() {
        use iced::advanced::renderer::Headless;
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        for backend in ["wgpu", "tiny-skia"] {
            let Some(mut renderer) = runtime.block_on(<Renderer as Headless>::new(iced::Font::DEFAULT, iced::Pixels(14.0), Some(backend))) else {
                println!("{backend}: not here");
                continue;
            };
            let mut time = |boxed: u8, resizing: bool| -> f64 {
                let mut tree: Option<Tree> = None;
                let whole = Rectangle::with_size(Size::new(1600.0, 200.0));
                let mut run = |frames: usize| {
                    for f in 0..frames {
                        let width = 1392.0 - if resizing { (f % 90) as f32 } else { 0.0 };
                        let inner = iced::widget::container(iced::widget::Space::new()).width(Length::Fixed(width)).height(Length::Fixed(b::WIDE_H));
                        let (two, flat) = (inks(Color::BLACK, Color::from_rgb8(200, 120, 60)), Background::Color(Color::from_rgb8(200, 120, 60)));
                        let across = gradient::Linear::new(Radians(std::f32::consts::FRAC_PI_2)).add_stop(0.0, two.left).add_stop(1.0, two.right);
                        let mut element: Element<'_, ()> = match boxed {
                            0 => inner.into(),
                            1 => inner.style(move |_| iced::widget::container::Style { background: Some(flat), ..Default::default() }).into(),
                            2 => inner.style(move |_| iced::widget::container::Style { background: Some(across.into()), ..Default::default() }).into(),
                            3 => still_box(two, Color::WHITE, 8.0.into(), inner),
                            _ => crate::nameplate::nameplate(two, 8.0, b::WIDE_H, 1.0, true).into(),
                        };
                        let tree = tree.get_or_insert_with(|| Tree::new(&element));
                        let node = element.as_widget_mut().layout(tree, &renderer, &layout::Limits::new(Size::ZERO, whole.size()));
                        renderer.reset(whole);
                        element.as_widget().draw(tree, &mut renderer, &Theme::Dark, &renderer::Style { text_color: Color::WHITE }, Layout::new(&node), mouse::Cursor::Unavailable, &whole);
                        std::hint::black_box(renderer.screenshot(Size::new(1600, 200), 1.0, Color::BLACK));
                    }
                };
                run(20);
                let start = std::time::Instant::now();
                run(200);
                start.elapsed().as_secs_f64() * 1000.0 / 200.0
            };
            let bare = time(0, false);
            let [flat, rising, box_, moving] = [1, 2, 3, 4].map(|k| time(k, false) - bare);
            println!("{backend}: bare {bare:.2} ms; more: one colour {flat:.2}, a gradient {rising:.2}, the box {box_:.2}, resized {:.2}, a box with a quad for each dot {moving:.2}", time(3, true) - bare);
        }
    }
}
