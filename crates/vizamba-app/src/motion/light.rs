use std::sync::atomic::{AtomicBool, Ordering};

use iced::advanced::graphics::color;
use iced::advanced::graphics::mesh::{self, Indexed, Mesh, SolidVertex2D};
use iced::advanced::{renderer, Renderer as _};
use iced::{border, gradient, Background, Color, Point, Radians, Rectangle, Renderer, Size, Transformation, Vector};

use crate::ui::theme::{glow, light as sizes, tint};

/// The Pointer light switch.
static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// The accent now (it follows the cover), as three bytes and 8 bits unused: the light takes it when the theme asks for it.
static ACCENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn set_accent(c: Color) {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    ACCENT.store(b(c.r) << 16 | b(c.g) << 8 | b(c.b), Ordering::Relaxed);
}

/// The Pointer light in the accent switch (Settings > Appearance > Colour and motion).
static ACCENT_WANTED: AtomicBool = AtomicBool::new(true);

pub fn set_accent_wanted(on: bool) {
    ACCENT_WANTED.store(on, Ordering::Relaxed);
}

/// The colour of the light: the accent while the switch Pointer light in the accent is on (it is, at first), else the theme's text colour.
pub fn colour() -> Color {
    let p = crate::ui::palette::pal();
    if ACCENT_WANTED.load(Ordering::Relaxed) {
        let v = ACCENT.load(Ordering::Relaxed);
        Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
    } else {
        p.text_primary
    }
}

/// Where the pointer is for the light. Debug builds: VIZAMBA_DEBUG_POINTER=x,y holds it there (for screenshots).
pub fn pointer(cursor: iced::advanced::mouse::Cursor) -> Option<Point> {
    #[cfg(debug_assertions)]
    {
        static HELD: std::sync::OnceLock<Option<Point>> = std::sync::OnceLock::new();
        let held = HELD.get_or_init(|| {
            let v = std::env::var("VIZAMBA_DEBUG_POINTER").ok()?;
            let (x, y) = v.split_once(',')?;
            Some(Point::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
        });
        if held.is_some() {
            return *held;
        }
    }
    cursor.position()
}

/// Whether the pointer is close enough to a button of these bounds to light any of it.
pub fn near(bounds: Rectangle, pointer: Point) -> bool {
    bounds.distance(pointer) < sizes::REACH
}

/// Whether the window has to be drawn again for a button's light as the pointer moves: it is within reach now, or was
/// when last looked at (`lit`, which this updates), so that the light also goes out.
pub fn relight(lit: &mut bool, bounds: Rectangle, pointer: Option<Point>) -> bool {
    let now = pointer.is_some_and(|pointer| near(bounds, pointer));
    std::mem::replace(lit, now) || now
}

/// 1 at no distance, falling smoothly to 0 at `reach`.
fn fall(distance: f32, reach: f32) -> f32 {
    let r = (distance / reach).clamp(0.0, 1.0);
    1.0 - r * r * (3.0 - 2.0 * r)
}

/// The radii as they are drawn: never more than half the shorter side.
fn fitted(radius: border::Radius, size: Size) -> border::Radius {
    let most = size.width.min(size.height) / 2.0;
    border::Radius { top_left: radius.top_left.min(most), top_right: radius.top_right.min(most), bottom_right: radius.bottom_right.min(most), bottom_left: radius.bottom_left.min(most) }
}

/// (Offset from 0 to 1 along a lit stretch, strength from 0 to 1), the offsets rising.
type Stops = Vec<(f32, f32)>;

/// The lit part of one edge: a thin strip and the gradient along it (left to right, or top to bottom).
#[derive(Debug, Clone)]
struct Edge {
    strip: Rectangle,
    flat: bool,
    stops: Stops,
}

/// The stretch lit of a straight part running from `start` to `end`, for a pointer `along` it and `across` away from
/// it, and the gradient over that stretch.
fn lit(start: f32, end: f32, along: f32, across: f32) -> Option<(f32, f32, Stops)> {
    if across >= sizes::REACH {
        return None;
    }
    let half = (sizes::REACH * sizes::REACH - across * across).sqrt();
    let (from, to) = (start.max(along - half), end.min(along + half));
    if to <= from {
        return None;
    }
    let mut stops = Stops::with_capacity(5);
    for at in [from, along - half / 2.0, along, along + half / 2.0, to] {
        let at = at.clamp(from, to);
        let offset = (at - from) / (to - from);
        if stops.last().is_none_or(|last| offset > last.0) {
            stops.push((offset, fall((at - along).hypot(across), sizes::REACH)));
        }
    }
    Some((from, to, stops))
}

/// Each edge of a button (top, right, bottom, left) as the pointer lights it: its straight part only, `width` thick,
/// just inside the bounds.
fn edges(bounds: Rectangle, radius: border::Radius, pointer: Point, width: f32) -> [Option<Edge>; 4] {
    let r = fitted(radius, bounds.size());
    let (left, top, right, bottom) = (bounds.x, bounds.y, bounds.x + bounds.width, bounds.y + bounds.height);
    let flat = |from: f32, to: f32, y: f32| {
        lit(from, to, pointer.x, (pointer.y - y - width / 2.0).abs()).map(|(from, to, stops)| Edge { strip: Rectangle { x: from, y, width: to - from, height: width }, flat: true, stops })
    };
    let upright = |from: f32, to: f32, x: f32| {
        lit(from, to, pointer.y, (pointer.x - x - width / 2.0).abs()).map(|(from, to, stops)| Edge { strip: Rectangle { x, y: from, width, height: to - from }, flat: false, stops })
    };
    [
        flat(left + r.top_left, right - r.top_right, top),
        upright(top + r.top_right, bottom - r.bottom_right, right - width),
        flat(left + r.bottom_left, right - r.bottom_right, bottom - width),
        upright(top + r.top_left, bottom - r.bottom_left, left),
    ]
}

/// `p`, moved onto the rounded box if it lies outside it.
fn inside(p: Point, bounds: Rectangle, radius: border::Radius) -> Point {
    let x = p.x.clamp(bounds.x, bounds.x + bounds.width);
    let y = p.y.clamp(bounds.y, bounds.y + bounds.height);
    let (west, north) = (x < bounds.center_x(), y < bounds.center_y());
    let r = match (north, west) {
        (true, true) => radius.top_left,
        (true, false) => radius.top_right,
        (false, false) => radius.bottom_right,
        (false, true) => radius.bottom_left,
    };
    let cx = if west { bounds.x + r } else { bounds.x + bounds.width - r };
    let cy = if north { bounds.y + r } else { bounds.y + bounds.height - r };
    if (if west { x < cx } else { x > cx }) && (if north { y < cy } else { y > cy }) {
        let (dx, dy) = (x - cx, y - cy);
        let distance = dx.hypot(dy);
        if distance > r {
            return Point::new(cx + dx * r / distance, cy + dy * r / distance);
        }
    }
    Point::new(x, y)
}

/// One rounded corner of a button: the arc it is made of (centre, radius, the angle it starts at, clockwise from the top left).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Arc {
    centre: Point,
    radius: f32,
    start: f32,
}

impl Arc {
    /// The point of the arc `turn` (0 to 1) of the way round it.
    fn at(&self, turn: f32) -> Point {
        let a = self.start + std::f32::consts::FRAC_PI_2 * turn;
        Point::new(self.centre.x + self.radius * a.cos(), self.centre.y + self.radius * a.sin())
    }

    /// The square the arc lies in, from the box's own corner to the arc's centre.
    fn square(&self) -> Rectangle {
        let half = std::f32::consts::FRAC_PI_2;
        // The quarter the arc covers decides which sides of the centre the square lies on.
        let (west, north) = (self.start == 2.0 * half || self.start == half, self.start == 2.0 * half || self.start == 3.0 * half);
        Rectangle { x: if west { self.centre.x - self.radius } else { self.centre.x }, y: if north { self.centre.y - self.radius } else { self.centre.y }, width: self.radius, height: self.radius }
    }

    /// How far `p` is from the nearest point of the arc.
    fn distance(&self, p: Point) -> f32 {
        let half = std::f32::consts::FRAC_PI_2;
        let angle = (p.y - self.centre.y).atan2(p.x - self.centre.x).rem_euclid(std::f32::consts::TAU);
        let from_start = (angle - self.start).rem_euclid(std::f32::consts::TAU);
        if from_start <= half {
            // The pointer is out from the arc (or inside it): straight to it.
            (p.distance(self.centre) - self.radius).abs()
        } else {
            p.distance(self.at(0.0)).min(p.distance(self.at(1.0)))
        }
    }
}

/// The four arcs of a rounded box, clockwise from the top left; the ones with no radius are left out.
fn arcs(bounds: Rectangle, radius: border::Radius) -> Vec<Arc> {
    let r = fitted(radius, bounds.size());
    let (left, top, right, bottom) = (bounds.x, bounds.y, bounds.x + bounds.width, bounds.y + bounds.height);
    let half = std::f32::consts::FRAC_PI_2;
    [
        Arc { centre: Point::new(left + r.top_left, top + r.top_left), radius: r.top_left, start: 2.0 * half },
        Arc { centre: Point::new(right - r.top_right, top + r.top_right), radius: r.top_right, start: 3.0 * half },
        Arc { centre: Point::new(right - r.bottom_right, bottom - r.bottom_right), radius: r.bottom_right, start: 0.0 },
        Arc { centre: Point::new(left + r.bottom_left, bottom - r.bottom_left), radius: r.bottom_left, start: half },
    ]
    .into_iter()
    .filter(|arc| arc.radius > 0.0)
    .collect()
}

/// How far `p` is from the rounded box: 0 on it and inside it.
fn distance_to(bounds: Rectangle, radius: border::Radius, p: Point) -> f32 {
    p.distance(inside(p, bounds, fitted(radius, bounds.size())))
}

/// The rounded corners, which the straight edges leave out: each with the square it lies in and how brightly it is lit. The
/// strength is the average of the straight edges' own at the arc's two ends and its middle, so the light runs on from the
/// edge into the corner and out again with no step, and it follows the arc because the ring that is drawn there is the
/// button's own border (same radius, same width, same antialiasing).
fn corners(bounds: Rectangle, radius: border::Radius, pointer: Point) -> Vec<(Rectangle, f32)> {
    arcs(bounds, radius)
        .into_iter()
        .filter(|arc| arc.distance(pointer) < sizes::REACH)
        .filter_map(|arc| {
            let at = |turn: f32| fall(arc.at(turn).distance(pointer), sizes::REACH);
            let strength = (at(0.0) + 2.0 * at(0.5) + at(1.0)) / 4.0;
            (strength > 0.001).then(|| (arc.square(), strength))
        })
        .collect()
}

/// The soft round under the pointer, kept inside the button's rounded box: rings of corners, each with its own opacity,
/// as `glow.rs` draws its rounds. Positions are from the box's own corner.
fn spot(size: Size, radius: border::Radius, pointer: Point, colour: Color) -> Indexed<SolidVertex2D> {
    let (rings, segments) = (glow::RINGS as u32, glow::SEGMENTS as u32);
    let (bounds, radius) = (Rectangle::with_size(size), fitted(radius, size));
    let mut vertices = Vec::with_capacity(((rings + 1) * segments) as usize);
    for ring in 0..=rings {
        let out = sizes::SPOT * ring as f32 / rings as f32;
        for s in 0..segments {
            let a = s as f32 / segments as f32 * std::f32::consts::TAU;
            let at = inside(pointer + Vector::new(out * a.cos(), out * a.sin()), bounds, radius);
            let alpha = tint::LIGHT_FILL * fall(at.distance(pointer), sizes::SPOT);
            vertices.push(SolidVertex2D { position: [at.x, at.y], color: color::pack(Color { a: alpha, ..colour }) });
        }
    }
    let mut indices = Vec::with_capacity((rings * segments * 6) as usize);
    for ring in 0..rings {
        for s in 0..segments {
            let (inner, outer) = (ring * segments, (ring + 1) * segments);
            let next = (s + 1) % segments;
            indices.extend([inner + s, outer + s, outer + next, inner + s, outer + next, inner + next]);
        }
    }
    Indexed { vertices, indices }
}

/// Light the button at `bounds` for a pointer at `pointer`, cut to what is seen of it (`viewport`). It goes into a layer
/// of its own, so that it lies on the pictures a card is made of.
pub fn draw(renderer: &mut Renderer, bounds: Rectangle, viewport: &Rectangle, radius: border::Radius, pointer: Point, colour: Color) {
    use mesh::Renderer as _;
    let Some(area) = bounds.intersection(viewport) else { return };
    let width = crate::ui::palette::pal().frame;
    let edges = edges(bounds, radius, pointer, width);
    let corners = corners(bounds, radius, pointer);
    let over = bounds.contains(pointer);
    if !over && edges.iter().all(Option::is_none) && corners.is_empty() {
        return;
    }
    renderer.with_layer(area, |renderer| {
        if over {
            let size = bounds.size();
            let local = Point::new(pointer.x - bounds.x, pointer.y - bounds.y);
            renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
                renderer.draw_mesh(Mesh::Solid { buffers: spot(size, radius, local, colour), transformation: Transformation::IDENTITY, clip_bounds: Rectangle::with_size(size) });
            });
        }
        for edge in edges.into_iter().flatten() {
            let angle = if edge.flat { std::f32::consts::FRAC_PI_2 } else { std::f32::consts::PI };
            let along = edge.stops.iter().fold(gradient::Linear::new(Radians(angle)), |line, &(offset, strength)| line.add_stop(offset, Color { a: tint::LIGHT_EDGE * strength, ..colour }));
            renderer.fill_quad(renderer::Quad { bounds: edge.strip, ..Default::default() }, Background::Gradient(along.into()));
        }
        // A corner is the button's own border, lit: the same rounded frame drawn again over it, cut to the square the arc lies in.
        let fitted = fitted(radius, bounds.size());
        for (square, strength) in corners {
            let Some(cut) = square.intersection(&area) else { continue };
            renderer.with_layer(cut, |renderer| {
                let ring = border::Border { color: Color { a: tint::LIGHT_EDGE * strength, ..colour }, width, radius: fitted };
                renderer.fill_quad(renderer::Quad { bounds, border: ring, snap: false, ..Default::default() }, Color::TRANSPARENT);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: Rectangle = Rectangle { x: 100.0, y: 100.0, width: 320.0, height: 240.0 };
    const SMALL: Rectangle = Rectangle { x: 100.0, y: 100.0, width: 32.0, height: 32.0 };

    fn which(found: &[Option<Edge>; 4]) -> [bool; 4] {
        std::array::from_fn(|i| found[i].is_some())
    }

    #[test]
    fn far_away_lights_nothing() {
        let pointer = Point::new(SMALL.x - sizes::REACH - 1.0, SMALL.y);
        assert!(!near(SMALL, pointer));
        assert_eq!(which(&edges(SMALL, 4.0.into(), pointer, 1.0)), [false; 4]);
        assert!(near(SMALL, Point::new(SMALL.x - sizes::REACH + 1.0, SMALL.y)));
    }

    #[test]
    fn a_window_is_drawn_again_while_the_pointer_is_in_reach_and_once_when_it_goes() {
        let (mut lit, far) = (false, Point::new(0.0, 0.0));
        let close = Some(Point::new(SMALL.x - 8.0, SMALL.y));
        assert!(!relight(&mut lit, SMALL, Some(far)));
        assert!(relight(&mut lit, SMALL, close));
        assert!(relight(&mut lit, SMALL, close));
        assert!(relight(&mut lit, SMALL, None), "once more, to put it out");
        assert!(!relight(&mut lit, SMALL, None));
        assert!(relight(&mut lit, SMALL, close));
        assert!(relight(&mut lit, SMALL, Some(far)));
        assert!(!relight(&mut lit, SMALL, Some(far)));
    }

    #[test]
    fn near_one_edge_lights_that_edge_only() {
        let top = edges(WIDE, 4.0.into(), Point::new(WIDE.center_x(), WIDE.y - 8.0), 1.0);
        assert_eq!(which(&top), [true, false, false, false]);
        let left = edges(WIDE, 4.0.into(), Point::new(WIDE.x - 8.0, WIDE.center_y()), 1.0);
        assert_eq!(which(&left), [false, false, false, true]);
        let right = edges(WIDE, 4.0.into(), Point::new(WIDE.x + WIDE.width + 8.0, WIDE.center_y()), 1.0);
        assert_eq!(which(&right), [false, true, false, false]);
        let bottom = edges(WIDE, 4.0.into(), Point::new(WIDE.center_x(), WIDE.y + WIDE.height + 8.0), 1.0);
        assert_eq!(which(&bottom), [false, false, true, false]);
    }

    #[test]
    fn a_rounded_corner_lights_too() {
        let pointer = Point::new(WIDE.x - 4.0, WIDE.y - 4.0);
        let lit = corners(WIDE, 8.0.into(), pointer);
        // Only the corner within reach, as the square it lies in (the box's own corner to the arc's centre).
        assert_eq!(lit.len(), 1);
        let (square, strength) = lit[0];
        assert_eq!(square, Rectangle { x: WIDE.x, y: WIDE.y, width: 8.0, height: 8.0 });
        assert!(strength > 0.0 && strength <= 1.0);
        // A sharp box needs none: its straight edges already meet.
        assert!(corners(WIDE, 0.0.into(), pointer).is_empty());
        // Far away: nothing.
        assert!(corners(WIDE, 8.0.into(), Point::new(WIDE.x - 200.0, WIDE.y - 200.0)).is_empty());
    }

    #[test]
    fn every_corner_has_its_own_square_inside_the_box() {
        for radius in [4.0, 8.0, 16.0, 100.0] {
            let all = corners(SMALL, radius.into(), Point::new(SMALL.x + 16.0, SMALL.y + 16.0));
            assert_eq!(all.len(), 4, "{radius}");
            let mut seen = [false; 4];
            for (square, strength) in all {
                assert!(strength > 0.0 && strength <= 1.0);
                assert!(square.x >= SMALL.x - 1e-3 && square.y >= SMALL.y - 1e-3 && square.x + square.width <= SMALL.x + 32.001 && square.y + square.height <= SMALL.y + 32.001, "{square:?}");
                let at = (square.center_x() > SMALL.center_x(), square.center_y() > SMALL.center_y());
                seen[at.0 as usize * 2 + at.1 as usize] = true;
            }
            assert_eq!(seen, [true; 4], "one in each quarter of the box ({radius})");
        }
    }

    #[test]
    fn the_points_of_an_arc_are_on_it_and_in_the_box() {
        for radius in [4.0, 8.0, 12.0] {
            for arc in arcs(WIDE, radius.into()) {
                for step in 0..=10 {
                    let p = arc.at(step as f32 / 10.0);
                    assert!((p.distance(arc.centre) - radius).abs() < 1e-3);
                    // On the rounded box's own edge: nothing of the box is nearer than nothing, and nothing outside it.
                    assert!(distance_to(WIDE, radius.into(), p) < 1e-3, "{p:?}");
                    assert!(WIDE.contains(p) || (p.x - WIDE.x).abs() < 1e-3 || (p.y - WIDE.y).abs() < 1e-3 || (p.x - WIDE.x - WIDE.width).abs() < 1e-3 || (p.y - WIDE.y - WIDE.height).abs() < 1e-3);
                }
            }
        }
        // The arcs run on from the straight edges: the end of one is where the next edge begins.
        let top_left = arcs(WIDE, 8.0.into())[0];
        let (start, end) = (top_left.at(0.0), top_left.at(1.0));
        assert!((start.x - WIDE.x).abs() < 1e-3 && (start.y - (WIDE.y + 8.0)).abs() < 1e-3);
        assert!((end.x - (WIDE.x + 8.0)).abs() < 1e-3 && (end.y - WIDE.y).abs() < 1e-3);
    }

    #[test]
    fn the_distance_to_a_rounded_box_is_to_its_corner_not_to_the_square_one() {
        let r: border::Radius = 12.0.into();
        // Inside and on it: nothing.
        assert_eq!(distance_to(WIDE, r, WIDE.center()), 0.0);
        assert_eq!(distance_to(WIDE, r, Point::new(WIDE.x, WIDE.center_y())), 0.0);
        // Straight out from a side: the same as for the square box.
        assert!((distance_to(WIDE, r, Point::new(WIDE.x - 10.0, WIDE.center_y())) - 10.0).abs() < 1e-3);
        // Out from the corner along the diagonal: the rounded corner is further away than the square one.
        let diagonal = Point::new(WIDE.x - 10.0, WIDE.y - 10.0);
        let square_box = WIDE.distance(diagonal);
        let rounded = distance_to(WIDE, r, diagonal);
        assert!(rounded > square_box + 1.0, "{rounded} {square_box}");
        // And it is the distance to the arc's own point.
        let arc = arcs(WIDE, r)[0];
        assert!((rounded - arc.distance(diagonal)).abs() < 1e-3);
        assert!((arc.distance(diagonal) - (arc.centre.distance(diagonal) - 12.0)).abs() < 1e-3);
        // Past the arc's end it is the distance to the end.
        let beside = Point::new(WIDE.x + 100.0, WIDE.y - 5.0);
        assert!((arc.distance(beside) - beside.distance(arc.at(1.0))).abs() < 1e-3);
    }

    #[test]
    fn the_stops_rise_and_stay_on_the_straight_part() {
        for radius in [0.0, 4.0, 8.0, 100.0] {
            for x in (0..=200).step_by(7) {
                for y in (0..=200).step_by(9) {
                    let pointer = Point::new(x as f32, y as f32 + 0.3);
                    for edge in edges(SMALL, radius.into(), pointer, 1.0).into_iter().flatten() {
                        assert!(edge.stops.len() >= 2 && edge.stops.len() <= 8, "{edge:?}");
                        assert!(edge.stops.windows(2).all(|w| w[0].0 < w[1].0), "{edge:?}");
                        assert!(edge.stops.iter().all(|s| (0.0..=1.0).contains(&s.0) && (0.0..=1.0).contains(&s.1)), "{edge:?}");
                        let cut = radius.min(16.0);
                        let (from, to, first) = if edge.flat { (edge.strip.x, edge.strip.x + edge.strip.width, SMALL.x) } else { (edge.strip.y, edge.strip.y + edge.strip.height, SMALL.y) };
                        assert!(from >= first + cut - 1e-3 && to <= first + 32.0 - cut + 1e-3, "{edge:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn it_is_brightest_under_the_pointer_and_fades_with_distance() {
        let at = |away: f32| edges(WIDE, 0.0.into(), Point::new(WIDE.center_x(), WIDE.y - away), 1.0)[0].clone().unwrap();
        let brightest = |edge: &Edge| edge.stops.iter().fold(0.0_f32, |most, s| most.max(s.1));
        assert!(brightest(&at(4.0)) > brightest(&at(32.0)));
        let near = at(4.0);
        let peak = near.stops.iter().find(|s| s.1 == brightest(&near)).unwrap();
        assert!((near.strip.x + peak.0 * near.strip.width - WIDE.center_x()).abs() < 0.01);
        assert!(near.stops.first().unwrap().1 < 0.01 && near.stops.last().unwrap().1 < 0.01);
    }

    #[test]
    fn the_round_inside_never_leaves_the_rounded_box() {
        let size = Size::new(200.0, 40.0);
        let mesh = spot(size, 8.0.into(), Point::new(2.0, 3.0), Color::WHITE);
        assert_eq!(mesh.vertices.len(), (glow::RINGS + 1) * glow::SEGMENTS);
        assert!(mesh.indices.iter().all(|i| (*i as usize) < mesh.vertices.len()));
        for v in &mesh.vertices {
            let [x, y] = v.position;
            assert!((-1e-3..=200.001).contains(&x) && (-1e-3..=40.001).contains(&y), "{x} {y}");
            if x < 8.0 && y < 8.0 {
                assert!((x - 8.0).hypot(y - 8.0) <= 8.001, "{x} {y}");
            }
        }
    }
}
