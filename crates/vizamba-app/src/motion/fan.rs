use std::collections::HashMap;
use std::sync::{mpsc, Arc, LazyLock, Mutex, MutexGuard};
use std::time::Instant;

use ::image::{imageops, DynamicImage, RgbaImage};
use iced::advanced::image as raster;
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::widget::image::{FilterMethod, Handle};
use iced::{window, Color, Element, Event, Length, Point, Radians, Rectangle, Renderer, Size, Theme, Vector};

use super::{Curve, Tween, ENTER, LEAVE};
use crate::ui::palette::pal;
use crate::ui::theme::{fan as f, size, space};

pub(super) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

// Where each cover goes.

/// The seats of `count` covers (three at most), left to right: -1, 0, 1 for three, -0.5, 0.5 for two, 0 for one.
pub fn seats(count: usize) -> Vec<f32> {
    let n = count.min(3);
    (0..n).map(|i| i as f32 - (n as f32 - 1.0) / 2.0).collect()
}

/// The order the covers are drawn in, the bottom one first: the one nearest the middle is on top (of two, the right one).
pub fn drawn(count: usize) -> Vec<usize> {
    let row = seats(count);
    let mut out: Vec<usize> = (0..row.len()).collect();
    out.sort_by(|&a, &b| row[b].abs().partial_cmp(&row[a].abs()).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Which of a card's covers is the front one, the upright one on top: the card's colour comes from it, so what is seen in front
/// and the colour of the card always agree (three: the second; two: the right one; one: that one; none: none). A card with more
/// covers than the fan holds (the mosaic's) uses the same one.
pub fn front(count: usize) -> Option<usize> {
    drawn(count).last().copied()
}

/// How wide (and high) a square of `side` is when tilted by `degrees`.
fn tilted(side: f32, degrees: f32) -> f32 {
    let r = degrees.to_radians();
    side * (r.cos() + r.sin())
}

/// The side of a cover for a picture part `w` by `h`: `fan::COVER_OF_HEIGHT` of its height, held back until the fan fits when
/// it is spread. Within `size::FAN_COVER_MIN` and `FAN_COVER_MAX`, on the 4 px grid.
pub fn side_for(w: f32, h: f32) -> f32 {
    let most = (w - 2.0 * space::S - 2.0 * space::XXS) / (1.0 + 2.0 * f::SPREAD_SHARE + f::TILT_ROOM_SHARE);
    let side = (h * f::COVER_OF_HEIGHT).min(most).clamp(size::FAN_COVER_MIN, size::FAN_COVER_MAX);
    (side / space::XXS).floor() * space::XXS
}

/// What the fan takes of a card: three covers of `side`, fully spread.
pub fn width(side: f32) -> f32 {
    ((side * (1.0 + 2.0 * f::SPREAD_SHARE + f::TILT_ROOM_SHARE) + 2.0 * space::XXS) / space::XXS).ceil() * space::XXS
}

/// Where a cover sits: its middle from the fan's middle line, its top from the fan's top, and its tilt in degrees
/// (clockwise).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f32,
    pub top: f32,
    pub tilt: f32,
}

/// The cover on `seat` of a fan of covers `side` wide, `spread` from 0 (at rest) to 1 (the pointer is on the card).
pub fn place(side: f32, seat: f32, spread: f32) -> Place {
    Place { x: seat * lerp(f::REST_SHARE, f::SPREAD_SHARE, spread) * side, top: space::XXS + seat.abs() * f::DROP_SHARE * side, tilt: seat * lerp(f::TILT, f::TILT_SPREAD, spread) }
}

// The cover's picture.

pub(super) fn rgb(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b]
}

/// How much of the pixel at (`x`, `y`) is inside the square of `card` pixels, `inset` from its edges, with corners of
/// `radius`: 0 to 1, soft over one pixel.
pub(super) fn coverage(x: f32, y: f32, card: f32, inset: f32, radius: f32) -> f32 {
    let half = card / 2.0 - inset;
    let radius = radius.clamp(0.0, half.max(0.0));
    let (qx, qy) = ((x - card / 2.0).abs() - (half - radius), (y - card / 2.0).abs() - (half - radius));
    let out = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
    (0.5 - out).clamp(0.0, 1.0)
}

/// The picture of a cover, square, `px` pixels across.
fn decode(handle: &Handle, px: u32) -> Option<RgbaImage> {
    let picture = match handle {
        Handle::Bytes(_, bytes) => crate::accent::decode_limited(bytes)?,
        Handle::Rgba { width, height, pixels, .. } => DynamicImage::ImageRgba8(RgbaImage::from_raw(*width, *height, pixels.to_vec())?),
        Handle::Path(_, path) => crate::accent::decode_limited(&std::fs::read(path).ok()?)?,
    };
    Some(picture.resize_to_fill(px, px, imageops::FilterType::Triangle).into_rgba8())
}

// Decoding happens on a worker, so that Home never waits for it.

/// One cover of a card: still being decoded, or what came of it (None: no cover, or one that cannot be read).
#[derive(Clone)]
pub(super) enum Picture {
    Pending,
    Ready(Option<Arc<RgbaImage>>),
}

type Key = (raster::Id, u32);

static DECODED: LazyLock<Mutex<HashMap<Key, Picture>>> = LazyLock::new(Default::default);

/// How many decoded covers are kept for a card that is made again (each card keeps its own besides).
const KEPT: usize = 96;

fn decoded() -> MutexGuard<'static, HashMap<Key, Picture>> {
    DECODED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The cover as far as it is: asked of the worker the first time.
fn picture(handle: &Handle, px: u32) -> Picture {
    static JOBS: LazyLock<mpsc::Sender<(Key, Handle)>> = LazyLock::new(|| {
        let (send, jobs) = mpsc::channel::<(Key, Handle)>();
        std::thread::spawn(move || {
            for (key, handle) in jobs {
                let picture = Picture::Ready(decode(&handle, key.1).map(Arc::new));
                decoded().insert(key, picture);
            }
        });
        send
    });
    let key = (handle.id(), px);
    let mut kept = decoded();
    if let Some(picture) = kept.get(&key) {
        return picture.clone();
    }
    if kept.len() >= KEPT {
        kept.retain(|_, p| matches!(p, Picture::Pending));
    }
    kept.insert(key, Picture::Pending);
    drop(kept);
    if JOBS.send((key, handle.clone())).is_err() {
        return Picture::Ready(None);
    }
    Picture::Pending
}

/// A card's covers, as they arrive from the worker.
#[derive(Default)]
pub(super) struct Pictures {
    keys: Vec<Option<Key>>,
    got: Vec<Option<Arc<RgbaImage>>>,
    /// The covers the worker still has to send (at this size).
    waiting: Vec<bool>,
}

impl Pictures {
    /// Take what has arrived. True when something is different from the last time.
    pub(super) fn update(&mut self, covers: &[Option<Handle>], px: u32) -> bool {
        let keys: Vec<Option<Key>> = covers.iter().map(|c| c.as_ref().map(|h| (h.id(), px))).collect();
        let mut changed = keys != self.keys;
        if changed {
            // A cover already here at another size stands in until the new one arrives.
            let old = |id: &raster::Id| self.keys.iter().position(|k| k.as_ref().is_some_and(|(old, _)| old == id)).and_then(|i| self.got[i].clone());
            self.got = keys.iter().map(|k| k.as_ref().and_then(|(id, _)| old(id))).collect();
            self.waiting = keys.iter().map(Option::is_some).collect();
            self.keys = keys;
        }
        for ((cover, got), waiting) in covers.iter().zip(&mut self.got).zip(&mut self.waiting) {
            let Some(handle) = cover.as_ref().filter(|_| *waiting) else { continue };
            if let Picture::Ready(picture) = picture(handle, px) {
                *got = picture;
                *waiting = false;
                changed = true;
            }
        }
        changed
    }

    pub(super) fn pending(&self) -> bool {
        self.waiting.contains(&true)
    }

    /// The covers in order; None where there is none (yet).
    pub(super) fn get(&self) -> impl Iterator<Item = Option<&RgbaImage>> {
        self.got.iter().map(|p| p.as_deref())
    }
}

/// What a cover's bitmap is made from.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    line: Color,
    line_w: f32,
    radius: f32,
    /// The picture of a cover that has not arrived.
    blank: Color,
}

/// A cover as RGBA pixels and their side: the picture (or the blank tile) with the theme's corners and a hairline,
/// `side_px` at `fan::SHARP` pixels to a logical one, inside a clear margin of `fan::BLEED` pixels so that a
/// tilted edge stays smooth.
fn tile(picture: Option<&RgbaImage>, look: Look, side_px: f32) -> (u32, Vec<u8>) {
    let card = (side_px * f::SHARP).round() as u32;
    let full = card + 2 * f::BLEED;
    let (side, line_w) = (card as f32, look.line_w * f::SHARP);
    let (line, blank) = (rgb(look.line), rgb(look.blank));
    let mix = |a: [u8; 3], b: [u8; 3], t: f32| [0, 1, 2].map(|i| lerp(a[i] as f32, b[i] as f32, t).round() as u8);
    let mut pixels = Vec::with_capacity((full * full * 4) as usize);
    for row in 0..full {
        for col in 0..full {
            let (x, y) = (col as f32 - f::BLEED as f32 + 0.5, row as f32 - f::BLEED as f32 + 0.5);
            let opacity = coverage(x, y, side, 0.0, look.radius * f::SHARP);
            let within = coverage(x, y, side, line_w, (look.radius * f::SHARP - line_w).max(0.0));
            let shown = picture.map_or(blank, |p| {
                let at = |v: f32| (v.floor().max(0.0) as u32).min(p.width() - 1);
                let [r, g, b, a] = p.get_pixel(at(x * p.width() as f32 / side), at(y * p.height() as f32 / side)).0;
                mix(blank, [r, g, b], a as f32 / 255.0)
            });
            let colour = mix(line, shown, within);
            pixels.extend_from_slice(&[colour[0], colour[1], colour[2], (opacity * 255.0).round() as u8]);
        }
    }
    (full, pixels)
}

/// What is kept of the covers of one card.
#[derive(Default)]
struct Art {
    pictures: Pictures,
    look: Option<(Look, u32)>,
    tiles: Vec<Handle>,
}

impl Art {
    /// Make the bitmaps again if a cover or the look changed (a cover still on its way is the blank tile).
    fn paint(&mut self, covers: &[Option<Handle>], look: Look, side: f32) {
        let arrived = self.pictures.update(covers, (side * f::SHARP).round() as u32);
        if !arrived && self.look == Some((look, side as u32)) && self.tiles.len() == covers.len() {
            return;
        }
        self.tiles = self
            .pictures
            .get()
            .map(|picture| {
                let (full, pixels) = tile(picture, look, side);
                Handle::from_rgba(full, full, pixels)
            })
            .collect();
        self.look = Some((look, side as u32));
    }
}

// The widget.

/// An ordinary card with a fan of covers standing on the line over its foot.
pub struct Fanned<'a, Message> {
    content: Element<'a, Message>,
    covers: Vec<Option<Handle>>,
    /// The card can be used: it spreads under the pointer. One that cannot shows no covers at all.
    enabled: bool,
    /// How high the card's foot is, with the line over it.
    foot: f32,
}

/// `content` (a card) with its first three `covers` fanned on the line over its foot.
pub fn fanned<'a, Message>(content: impl Into<Element<'a, Message>>, covers: Vec<Option<Handle>>, enabled: bool, foot: f32) -> Fanned<'a, Message> {
    Fanned { content: content.into(), covers: covers.into_iter().take(3).collect(), enabled, foot }
}

struct State {
    spread: Tween,
    /// What was last said about the pointer; None until something was.
    over: Option<bool>,
    art: Art,
}

impl Default for State {
    fn default() -> Self {
        State { spread: Tween::at(0.0), over: None, art: Art::default() }
    }
}

impl<Message> Fanned<'_, Message> {
    fn shown(&self) -> bool {
        self.enabled && !self.covers.is_empty()
    }

    fn look() -> Look {
        let palette = pal();
        Look { line: palette.border_strong, line_w: palette.frame, radius: palette.soft, blank: palette.placeholder }
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Fanned<'_, Message> {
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
        let state = tree.state.downcast_mut::<State>();
        // The first bitmaps are made when the card comes on screen (`update`): a grid may hold a hundred cards.
        if state.art.look.is_some() {
            let covers: Vec<Option<Handle>> = if self.shown() { self.covers.clone() } else { Vec::new() };
            state.art.paint(&covers, Self::look(), side_for(child.size().width, child.size().height - self.foot));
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

        let redraw = match event {
            Event::Window(window::Event::RedrawRequested(now)) => Some(*now),
            _ => None,
        };
        let now = redraw.unwrap_or_else(Instant::now);
        let state = tree.state.downcast_mut::<State>();
        let over = self.shown() && cursor.position().filter(|&p| viewport.contains(p)).is_some_and(|p| layout.bounds().contains(p));
        if state.over != Some(over) {
            state.over = Some(over);
            let was = state.spread.value(now);
            state.spread.go(if over { 1.0 } else { 0.0 }, now, if over { ENTER } else { LEAVE }, Curve::Out);
            // With Animations off it is there at once and nothing runs: one frame shows it.
            if state.spread.running(now) || state.spread.value(now) != was {
                shell.request_redraw();
            }
        }
        if redraw.is_some() && state.spread.running(now) {
            shell.request_redraw();
        }
        // Frames are asked for until the worker has sent the covers.
        let bounds = layout.bounds();
        let waits = state.art.look.is_none() || state.art.pictures.pending();
        if redraw.is_some() && self.shown() && waits && bounds.intersection(viewport).is_some() {
            state.art.paint(&self.covers, Self::look(), side_for(bounds.width, bounds.height - self.foot));
            if state.art.pictures.pending() {
                shell.request_redraw();
            }
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        let Some(child) = layout.children().next() else { return mouse::Interaction::None };
        self.content.as_widget().mouse_interaction(&tree.children[0], child, cursor, viewport, renderer)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        use raster::Renderer as _;
        let Some(child) = layout.children().next() else { return };
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
        if !self.shown() {
            return;
        }
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let Some(area) = bounds.intersection(viewport) else { return };
        let spread = state.spread.value(Instant::now());
        let seats = seats(state.art.tiles.len());
        // In the middle of the picture part, so low that `f::HIDDEN` of the middle cover is under its line.
        let side = side_for(bounds.width, bounds.height - self.foot);
        let line = bounds.y + bounds.height - self.foot;
        let middle = Point::new(bounds.x + bounds.width / 2.0, line - side * (1.0 - f::HIDDEN) - space::XXS);
        let Some(area) = area.intersection(&Rectangle { height: bounds.height - self.foot, ..bounds }) else { return };
        // The bitmap is the cover and its clear margin.
        let all = ((side * f::SHARP).round() + 2.0 * f::BLEED as f32) / f::SHARP;
        for i in drawn(seats.len()) {
            let at = place(side, seats[i], spread);
            let image = raster::Image { handle: state.art.tiles[i].clone(), filter_method: FilterMethod::Linear, rotation: Radians(at.tilt.to_radians()), border_radius: Default::default(), opacity: 1.0, snap: false };
            // Each cover in a layer of its own: within one layer every picture would be drawn over every box.
            renderer.with_layer(area, |renderer| {
                renderer.draw_image(
                    image,
                    Rectangle { x: middle.x + at.x - all / 2.0, y: middle.y + at.top + (side - all) / 2.0, width: all, height: all },
                    area,
                );
            });
        }
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        self.content.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<Fanned<'a, Message>> for Element<'a, Message> {
    fn from(fan: Fanned<'a, Message>) -> Self {
        Element::new(fan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_front_cover_is_the_one_drawn_last_whatever_the_count() {
        assert_eq!(front(0), None);
        assert_eq!(front(1), Some(0));
        assert_eq!(front(2), Some(1));
        assert_eq!(front(3), Some(1));
        // More covers than the fan holds (the mosaic's): the same one.
        assert_eq!(front(14), Some(1));
        for n in 1..=14 {
            let drawn_last = drawn(n).last().copied();
            assert_eq!(front(n), drawn_last);
            // It sits nearest the middle seat.
            let row = seats(n);
            let best = row.iter().map(|s| s.abs()).fold(f32::MAX, f32::min);
            assert_eq!(row[front(n).unwrap()].abs(), best, "{n}");
        }
    }

    #[test]
    fn three_covers_are_held_like_cards_and_the_middle_one_is_on_top() {
        assert_eq!(seats(3), vec![-1.0, 0.0, 1.0]);
        assert_eq!(*drawn(3).last().unwrap(), 1);
        let mut all = drawn(3);
        all.sort();
        assert_eq!(all, vec![0, 1, 2]);
    }

    #[test]
    fn fewer_covers_are_fanned_as_they_are_and_none_is_nothing() {
        assert_eq!(seats(1), vec![0.0]);
        assert_eq!(seats(2), vec![-0.5, 0.5]);
        assert!(seats(0).is_empty());
        assert_eq!(seats(9).len(), 3);
        assert_eq!(drawn(1), vec![0]);
        // Of two, the right one is on top.
        assert_eq!(drawn(2), vec![0, 1]);
        assert!(drawn(0).is_empty());
    }

    #[test]
    fn the_outer_covers_slide_out_and_straighten_and_the_middle_one_stays() {
        let side = 100.0;
        let (rest, open) = (place(side, 1.0, 0.0), place(side, 1.0, 1.0));
        assert_eq!((rest.x, rest.tilt, rest.top), (f::REST_SHARE * side, f::TILT, space::XXS + f::DROP_SHARE * side));
        assert_eq!((open.x, open.tilt), (f::SPREAD_SHARE * side, f::TILT_SPREAD));
        assert_eq!((place(side, -1.0, 0.0).x, place(side, -1.0, 0.0).tilt), (-f::REST_SHARE * side, -f::TILT));
        assert_eq!(place(side, 0.0, 1.0), Place { x: 0.0, top: space::XXS, tilt: 0.0 });
        // Two covers sit half a seat out.
        assert_eq!(place(side, 0.5, 1.0).x, f::SPREAD_SHARE * side / 2.0);
    }

    #[test]
    fn a_spread_fan_stays_inside_its_box() {
        for side in [72.0, 128.0, 204.0] {
            for spread in [0.0, 0.5, 1.0] {
                for seat in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    let at = place(side, seat, spread);
                    let over = (tilted(side, at.tilt.abs()) - side) / 2.0;
                    assert!(at.x.abs() + side / 2.0 + over <= width(side) / 2.0 + 0.01, "{seat} at {spread}");
                }
            }
            assert_eq!(width(side) % space::XXS, 0.0);
        }
    }

    #[test]
    fn the_covers_are_sized_from_the_picture_part_and_fit_in_it() {
        use crate::home_view::shuffle_plan;
        assert_eq!(side_for(40.0, 40.0), size::FAN_COVER_MIN);
        assert_eq!(side_for(4000.0, 4000.0), size::FAN_COVER_MAX);
        let mut cards = vec![(208.0, size::SHUFFLE_CARD_H), (141.0, size::SHUFFLE_CARD_H), (size::SHUFFLE_PREVIEW_W, size::SHUFFLE_PREVIEW_H)];
        for content_w in [298.0, 360.0, 440.0, 600.0, 720.0, 1000.0, 1600.0] {
            let plan = shuffle_plan(content_w);
            cards.extend([plan.lead, plan.side].map(|(w, h, _)| (w, h)));
        }
        for (w, card_h) in cards {
            let h = card_h - size::KIND_FOOT_H;
            let side = side_for(w, h);
            assert_eq!(side % space::XXS, 0.0);
            assert!(width(side) <= w, "{w} x {h}: the spread fan is inside the card, {side}");
            // The middle cover's top and the corners the tilt lifts are under the card's top edge.
            let rise = (tilted(side, f::TILT) - side) / 2.0;
            assert!(side * (1.0 - f::HIDDEN) + space::XXS + rise - f::DROP_SHARE * side < h, "{w} x {h}: {side}");
            assert!(side * (1.0 - f::HIDDEN) >= h / 2.0, "{w} x {h}: the covers fill the picture part, {side}");
        }
    }

    #[test]
    fn a_cover_is_decoded_on_the_worker_and_arrives() {
        let cover = Some(Handle::from_rgba(8, 8, vec![200; 8 * 8 * 4]));
        let covers = [cover, None];
        let mut pictures = Pictures::default();
        assert!(pictures.update(&covers, 16));
        let start = Instant::now();
        while pictures.pending() {
            assert!(start.elapsed().as_secs() < 10, "the worker never answered");
            std::thread::sleep(std::time::Duration::from_millis(1));
            pictures.update(&covers, 16);
        }
        let got: Vec<Option<u32>> = pictures.get().map(|p| p.map(RgbaImage::width)).collect();
        assert_eq!(got, vec![Some(16), None]);
        assert!(!pictures.update(&covers, 16), "nothing new the second time");
        // Another size: the picture that is here stays until the new one arrives.
        assert!(pictures.update(&covers, 32));
        assert!(pictures.get().next().flatten().is_some());
        while pictures.pending() {
            assert!(start.elapsed().as_secs() < 10, "the worker never answered");
            std::thread::sleep(std::time::Duration::from_millis(1));
            pictures.update(&covers, 32);
        }
        assert_eq!(pictures.get().next().flatten().map(RgbaImage::width), Some(32));
    }

    #[test]
    fn a_cover_tile_is_clear_at_its_corners_and_whole_in_the_middle() {
        let look = Look { line: Color::from_rgb8(90, 90, 90), line_w: 1.0, radius: 4.0, blank: Color::from_rgb8(50, 50, 50) };
        let (full, pixels) = tile(None, look, 72.0);
        assert_eq!(full, (72.0 * f::SHARP) as u32 + 2 * f::BLEED);
        assert_eq!(pixels.len() as u32, full * full * 4);
        let alpha = |x: u32, y: u32| pixels[((y * full + x) * 4 + 3) as usize];
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(full / 2, full / 2), 255);
        // With a picture the picture shows.
        let picture = RgbaImage::from_pixel(8, 8, ::image::Rgba([200, 10, 10, 255]));
        let (_, with) = tile(Some(&picture), look, 72.0);
        let middle = ((full / 2 * full + full / 2) * 4) as usize;
        assert_eq!(&with[middle..middle + 3], &[200, 10, 10]);
    }

}
