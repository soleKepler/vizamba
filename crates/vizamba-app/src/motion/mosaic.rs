use ::image::RgbaImage;
use iced::advanced::image as raster;
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::widget::image::{FilterMethod, Handle};
use iced::{window, Color, Element, Event, Length, Radians, Rectangle, Renderer, Size, Theme, Vector};

use super::fan::{coverage, lerp, rgb, Pictures};
use crate::ui::palette::pal;
use crate::ui::theme::fan as f;

/// What a card's bitmap is made from besides the covers and its size.
#[derive(Clone, Copy, PartialEq)]
struct Paint {
    raised: [u8; 3],
    /// The picture of a cover that has not arrived.
    blank: [u8; 3],
    /// The corners of a cover, in logical pixels.
    radius: f32,
}

/// The side of a cover in logical pixels, for a card of `w` by `h`.
pub fn tile_side(w: f32, h: f32) -> f32 {
    let short = w.min(h);
    (short * f::MOSAIC_TILE).max(f::MOSAIC_TILE_MIN).min(short).floor()
}

/// Bitmap pixels to a logical one for a card of `w` by `h`: sharp, but never more pixels than `MOSAIC_MAX_PX`.
pub fn scale_for(w: f32, h: f32) -> f32 {
    f::SHARP.min((f::MOSAIC_MAX_PX / (w * h).max(1.0)).sqrt())
}

fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [0, 1, 2].map(|i| lerp(a[i] as f32, b[i] as f32, t).round() as u8)
}

/// `v` as a whole number of `step`s and what is left over, also below zero.
fn split(v: f32, step: f32) -> (i32, f32) {
    let whole = (v / step).floor();
    (whole as i32, v - whole * step)
}

/// The card as RGBA pixels, `w` by `h` of them at `scale` to a logical pixel; `pictures` are the covers in order.
fn compose(w: u32, h: u32, scale: f32, tile: f32, pictures: &[Option<&RgbaImage>], paint: Paint) -> Vec<u8> {
    let (tile, gap) = (tile * scale, f::MOSAIC_GAP * scale);
    let pitch = tile + gap;
    let (sin, cos) = f::MOSAIC_ANGLE.to_radians().sin_cos();
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let n = pictures.len();
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        let y = row as f32 + 0.5;
        for col in 0..w {
            let x = col as f32 + 0.5;
            let mut under = paint.raised;
            if n > 0 {
                let (dx, dy) = (x - cx, y - cy);
                let (u, v) = (dx * cos + dy * sin, -dx * sin + dy * cos);
                // Every other column is a half tile lower, so the covers lie like bricks.
                let (c, cu) = split(u + pitch / 2.0, pitch);
                let shifted = if c.rem_euclid(2) == 1 { v + pitch / 2.0 } else { v };
                let (r, cv) = split(shifted + pitch / 2.0, pitch);
                let on = coverage(cu, cv, tile, 0.0, paint.radius * scale);
                if on > 0.0 && cu <= tile && cv <= tile {
                    let k = (c * 5 + r * 3).rem_euclid(n as i32) as usize;
                    let shown = pictures[k].as_ref().map_or(paint.blank, |p| {
                        let at = |v: f32, len: u32| (v.max(0.0) as u32).min(len - 1);
                        let [pr, pg, pb, pa] = p.get_pixel(at(cu * p.width() as f32 / tile, p.width()), at(cv * p.height() as f32 / tile, p.height())).0;
                        mix(paint.blank, [pr, pg, pb], pa as f32 / 255.0)
                    });
                    under = mix(paint.raised, shown, on * f::MOSAIC_DIM);
                }
            }
            let [r, g, b] = under;
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }
    pixels
}

/// What is kept of one card's bitmap.
#[derive(Default)]
struct Art {
    pictures: Pictures,
    key: Option<(u32, u32, Paint)>,
    bitmap: Option<Handle>,
}

impl Art {
    fn paint(&mut self, covers: &[Option<Handle>], (w, h): (f32, f32), paint: Paint) {
        let (scale, tile) = (scale_for(w, h), tile_side(w, h));
        let (wp, hp, px) = ((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32, (tile * scale).round().max(1.0) as u32);
        let arrived = self.pictures.update(covers, px);
        let same = self.key == Some((wp, hp, paint));
        // A large bitmap: made once with blank tiles, then once when the last cover has arrived.
        if same && (!arrived || self.pictures.pending()) {
            return;
        }
        let pictures: Vec<Option<&RgbaImage>> = self.pictures.get().collect();
        let pixels = compose(wp, hp, scale, tile, &pictures, paint);
        self.bitmap = Some(Handle::from_rgba(wp, hp, pixels));
        self.key = Some((wp, hp, paint));
    }
}

/// An ordinary card whose fill is a mosaic of covers.
pub struct Mosaic<'a, Message> {
    content: Element<'a, Message>,
    covers: Vec<Option<Handle>>,
    /// The colour laid over the covers while the card is pressed.
    press: Color,
    /// The card can be used; one that cannot shows no covers.
    enabled: bool,
    /// How high the card's foot is, with the line over it.
    foot: f32,
}

/// `content` (a card) with `covers` laid all over its picture part, down to its `foot`.
pub fn mosaic<'a, Message>(content: impl Into<Element<'a, Message>>, covers: Vec<Option<Handle>>, press: Color, enabled: bool, foot: f32) -> Mosaic<'a, Message> {
    Mosaic { content: content.into(), covers, press, enabled, foot }
}

#[derive(Default)]
struct State {
    art: Art,
    pressed: bool,
}

impl<Message> Mosaic<'_, Message> {
    fn shown(&self) -> bool {
        self.enabled && !self.covers.is_empty()
    }

    /// The picture part of the card, inside its hairline, and its corners there.
    fn inner(&self, bounds: Rectangle) -> (Rectangle, iced::border::Radius) {
        let palette = pal();
        let line = palette.frame;
        let radius = (palette.soft - line).max(0.0);
        let inner = Rectangle { x: bounds.x + line, y: bounds.y + line, width: (bounds.width - 2.0 * line).max(0.0), height: (bounds.height - line - self.foot).max(0.0) };
        (inner, iced::border::Radius { top_left: radius, top_right: radius, bottom_right: 0.0, bottom_left: 0.0 })
    }

    fn paint_of(&self) -> Paint {
        let palette = pal();
        Paint { raised: rgb(palette.bg_raised), blank: rgb(palette.placeholder), radius: palette.soft }
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Mosaic<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.content]);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        if self.shown() {
            let (inner, _) = self.inner(Rectangle::with_size(child.size()));
            let state = tree.state.downcast_mut::<State>();
            // Made now, so that nothing has to wait for a frame.
            state.art.paint(&self.covers, (inner.width, inner.height), self.paint_of());
        }
        layout::Node::with_children(child.size(), vec![child])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
        }
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        let Some(child) = layout.children().next() else { return };
        self.content.as_widget_mut().update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
        let state = tree.state.downcast_mut::<State>();
        let over = cursor.position().filter(|&p| viewport.contains(p)).is_some_and(|p| layout.bounds().contains(p));
        let pressed = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if over => true,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => false,
            _ => state.pressed,
        };
        if pressed != state.pressed {
            state.pressed = pressed;
            shell.request_redraw();
        }
        // Frames are asked for until the worker has sent the covers.
        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) && state.art.pictures.pending() {
            let (inner, _) = self.inner(layout.bounds());
            state.art.paint(&self.covers, (inner.width, inner.height), self.paint_of());
            shell.request_redraw();
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        let Some(child) = layout.children().next() else { return mouse::Interaction::None };
        self.content.as_widget().mouse_interaction(&tree.children[0], child, cursor, viewport, renderer)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        use raster::Renderer as _;
        let Some(child) = layout.children().next() else { return };
        let state = tree.state.downcast_ref::<State>();
        if self.shown() {
            if let Some(bitmap) = &state.art.bitmap {
                // In the card's own layer: pictures are drawn after the quads (the card's hairline) and before the text, so
                // the covers lie under the words and inside the line.
                let (inner, radius) = self.inner(layout.bounds());
                let draw = |renderer: &mut Renderer, handle: Handle| {
                    let image = raster::Image { handle, filter_method: FilterMethod::Linear, rotation: Radians(0.0), border_radius: crate::theme::image_corners(radius), opacity: 1.0, snap: false };
                    renderer.draw_image(image, inner, inner);
                };
                draw(renderer, bitmap.clone());
                if state.pressed && cursor.is_over(layout.bounds()) {
                    // While pressed: a pixel of the card's colour, laid over the covers.
                    let [r, g, b, _] = self.press.into_rgba8();
                    let alpha = (f::MOSAIC_PRESSED * 255.0).round() as u8;
                    draw(renderer, Handle::from_rgba(1, 1, vec![r, g, b, alpha]));
                }
            }
        }
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<Mosaic<'a, Message>> for Element<'a, Message> {
    fn from(m: Mosaic<'a, Message>) -> Self {
        Element::new(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::size;

    fn paint() -> Paint {
        Paint { raised: [10, 10, 10], blank: [60, 60, 60], radius: 4.0 }
    }

    #[test]
    fn the_covers_lie_all_over_the_picture_part() {
        let (w, h, scale) = (208u32, 128u32, 1.0);
        let pictures: Vec<Option<RgbaImage>> = (0..6u8).map(|k| Some(RgbaImage::from_pixel(8, 8, ::image::Rgba([40 * k, 255 - 40 * k, 200, 255])))).collect();
        let lent: Vec<Option<&RgbaImage>> = pictures.iter().map(Option::as_ref).collect();
        let pixels = compose(w, h, scale, tile_side(w as f32, h as f32), &lent, paint());
        assert_eq!(pixels.len() as u32, w * h * 4);
        assert!(pixels.chunks(4).all(|p| p[3] == 255), "opaque: the renderer rounds the corners");
        // Covers of different colours show in different places: the card is not one flat colour.
        let mut seen = std::collections::HashSet::new();
        for y in (4..h - 4).step_by(5) {
            for x in (4..w - 4).step_by(5) {
                let i = ((y * w + x) * 4) as usize;
                seen.insert((pixels[i] / 16, pixels[i + 1] / 16, pixels[i + 2] / 16));
            }
        }
        assert!(seen.len() > 8, "{}", seen.len());
    }

    #[test]
    fn with_no_covers_it_is_the_raised_fill() {
        let pixels = compose(40, 40, 1.0, 12.0, &[], paint());
        assert_eq!(&pixels[(2 * 40 * 4) as usize..][..3], paint().raised);
    }

    #[test]
    fn a_big_card_is_made_at_fewer_pixels_and_a_small_one_sharp() {
        assert_eq!(scale_for(208.0, 128.0), f::SHARP);
        let (w, h) = (1000.0, 272.0);
        let s = scale_for(w, h);
        assert!(s < f::SHARP && (w * s) * (h * s) <= f::MOSAIC_MAX_PX + 1.0);
        // A cover is a share of the card's shorter side, so a wide card's covers do not grow with its width.
        assert_eq!(tile_side(208.0, 128.0), tile_side(2000.0, 128.0));
        assert!(tile_side(208.0, 128.0) >= size::ROW_COVER / 2.0);
        // A low card's covers stay large enough to tell apart, and never larger than the card.
        assert_eq!(tile_side(520.0, 126.0), f::MOSAIC_TILE_MIN);
        assert!(tile_side(1000.0, 270.0) > f::MOSAIC_TILE_MIN);
        assert_eq!(tile_side(520.0, 64.0), 64.0);
    }
}
