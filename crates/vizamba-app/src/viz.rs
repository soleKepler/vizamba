use iced::widget::canvas::{self, gradient, stroke::LineCap, Cache, Fill, Frame, Geometry, Path, Stroke};
use iced::{mouse, Color, Point, Rectangle, Renderer, Size, Theme};

use crate::accent::second_colour;
use crate::theme::{alpha, pal};
use crate::ui::theme::{space, stroke, viz as v};
use vizamba_audio::visualizer::{self, Caps, Gain, BANDS};

mod viz3d;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Bars,
    Wave,
    Circle,
    Mirror,
    Aurora,
    Ripples,
    Spectrogram,
    Dots,
    Terrain,
    Particles,
    Horizon,
    Pool,
    Layers,
    Vortex,
}

impl Kind {
    pub const ALL: [Kind; 14] = [Kind::Bars, Kind::Wave, Kind::Circle, Kind::Mirror, Kind::Aurora, Kind::Ripples, Kind::Spectrogram, Kind::Dots,
        Kind::Terrain, Kind::Particles, Kind::Horizon, Kind::Pool, Kind::Layers, Kind::Vortex];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Bars => "Bars",
            Kind::Wave => "Wave",
            Kind::Circle => "Circle",
            Kind::Mirror => "Mirror",
            Kind::Aurora => "Aurora",
            Kind::Ripples => "Ripples",
            Kind::Spectrogram => "Spectrogram",
            Kind::Dots => "Dots",
            Kind::Terrain => "Terrain",
            Kind::Particles => "Particles",
            Kind::Horizon => "Horizon",
            Kind::Pool => "Pool",
            Kind::Layers => "Layers",
            Kind::Vortex => "Vortex",
        }
    }

    pub fn index(self) -> usize {
        Kind::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }

    /// The way at saved place `i`; one that does not exist (a later version's) is Bars.
    pub fn from_index(i: usize) -> Kind {
        Kind::ALL.get(i).copied().unwrap_or_default()
    }

    /// Whether it draws the wave itself; every other way draws the bands.
    pub fn needs_wave(self) -> bool {
        self == Kind::Wave
    }
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::i18n::tr(self.name()))
    }
}

/// What the drawing reads, kept between steps.
pub struct VizData {
    /// The bands as they are shown (smoothed), the wave, and how loud, how bassy and how far into a beat.
    pub bands: Vec<f32>,
    pub wave: Vec<f32>,
    pub level: f32,
    pub bass: f32,
    pub pulse: f32,
    /// A clock for what flows (stands still with Animations off).
    pub time: f32,
    /// The peak caps over the bands, and the slow gain that lifts a quiet song.
    pub caps: Caps,
    gain: Gain,
    lifted: Vec<f32>,
    /// Age in seconds of each ripple ring (`f32::MAX`: none).
    rings: [f32; v::RINGS],
    bass_avg: f32,
    /// The spectrogram's columns (newest at `head`), and the time since the last one.
    hist: Vec<f32>,
    head: usize,
    since: f32,
}

impl Default for VizData {
    fn default() -> Self {
        VizData { bands: vec![0.0; BANDS], wave: Vec::new(), level: 0.0, bass: 0.0, pulse: 0.0, time: 0.0, caps: Caps::default(), gain: Gain::default(), lifted: vec![0.0; BANDS], rings: [f32::MAX; v::RINGS], bass_avg: 0.0, hist: vec![0.0; v::COLS * v::ROWS], head: 0, since: 0.0 }
    }
}

impl VizData {
    /// Whether there is nothing to show (silence everywhere): then nothing needs drawing again.
    pub fn silent(&self) -> bool {
        self.level <= 0.0 && self.pulse <= 0.0 && self.caps.silent() && self.rings.iter().all(|r| *r == f32::MAX) && self.hist.iter().all(|c| *c <= 0.0)
    }

    /// One step `dt` long towards the new `target` bands. With `animate` off nothing flows by itself.
    pub fn step(&mut self, dt: f32, target: &[f32], animate: bool) {
        // A quiet song is lifted a little; the beat and the shown bands both follow the lifted bands.
        self.lifted.clear();
        self.lifted.extend_from_slice(target);
        self.gain.apply(&mut self.lifted, dt);
        visualizer::smooth(&mut self.bands, &self.lifted, dt);
        self.caps.step(&self.bands, dt);
        let n = self.bands.len().max(1) as f32;
        self.level = self.bands.iter().sum::<f32>() / n;
        let bass_n = v::BASS_BANDS.min(self.bands.len()).max(1);
        self.bass = self.bands[..bass_n].iter().sum::<f32>() / bass_n as f32;
        self.pulse = (self.pulse - dt * v::PULSE_FALL).max(0.0);
        if self.bass > self.bass_avg * v::BEAT_RISE && self.bass > v::BEAT_FLOOR && self.pulse < 0.5 {
            self.pulse = 1.0;
            if let Some(ring) = self.rings.iter_mut().find(|r| **r == f32::MAX) {
                *ring = 0.0;
            }
        }
        self.bass_avg += (self.bass - self.bass_avg) * v::BASS_AVG_RATE;
        for ring in &mut self.rings {
            if *ring != f32::MAX {
                *ring += dt;
                if *ring > v::RING_SECS {
                    *ring = f32::MAX;
                }
            }
        }
        self.since += dt;
        let every = 1.0 / v::COLS_PER_SEC;
        while self.since >= every {
            self.since -= every;
            self.head = (self.head + 1) % v::COLS;
            let col = &mut self.hist[self.head * v::ROWS..(self.head + 1) * v::ROWS];
            for (r, cell) in col.iter_mut().enumerate() {
                *cell = pooled(&self.bands, r, v::ROWS);
            }
        }
        if animate && !self.silent() {
            self.time = (self.time + dt) % v::WRAP;
        }
    }
}

/// The loudest of band group `i` of `count` (the groups share the bands evenly).
fn pooled(bands: &[f32], i: usize, count: usize) -> f32 {
    let n = bands.len();
    if n == 0 || count == 0 {
        return 0.0;
    }
    let from = i * n / count;
    let to = ((i + 1) * n / count).max(from + 1).min(n);
    bands[from.min(n - 1)..to].iter().cloned().fold(0.0, f32::max)
}

/// How many bars fit `w`: fewer when narrow.
pub fn bar_count(w: f32) -> usize {
    ((w / v::BAR_SLOT) as usize).clamp(v::BARS_MIN, v::BARS_MAX)
}

/// The static part of a picture is kept while its size and colours stay.
#[derive(Default)]
pub struct Statics {
    cache: Cache,
    key: std::cell::Cell<(Kind, [u32; 2])>,
}

pub struct VizCanvas<'a> {
    pub data: &'a VizData,
    pub kind: Kind,
    pub colour: Color,
}

fn bits(c: Color) -> u32 {
    (c.r.to_bits() ^ c.g.to_bits().rotate_left(7) ^ c.b.to_bits().rotate_left(14)) ^ c.a.to_bits().rotate_left(21)
}

/// How many dot columns and rows fit a picture `w` by `h`.
pub fn dot_grid(w: f32, h: f32) -> (usize, usize) {
    (((w / v::DOT_SLOT) as usize).clamp(v::BARS_MIN, v::DOTS_MAX), ((h / v::DOT_SLOT) as usize).clamp(v::DOT_ROWS_MIN, v::DOT_ROWS_MAX))
}

impl<Message> canvas::Program<Message> for VizCanvas<'_> {
    type State = Statics;

    fn draw(&self, state: &Statics, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let (w, h) = (bounds.width, bounds.height);
        let key = (self.kind, [bits(self.colour), bits(pal().track)]);
        if state.key.get() != key {
            state.cache.clear();
            state.key.set(key);
        }
        let mut frame = Frame::new(renderer, bounds.size());
        let d = self.data;
        if w < v::SIMPLE_W || h < v::SIMPLE_H {
            // The simplified state: one line that is as long as the sound is loud.
            let (y, bar) = ((h - space::XS) / 2.0, space::XS);
            frame.fill_rectangle(Point::new(0.0, y), Size::new(w, bar), pal().track);
            frame.fill_rectangle(Point::new(0.0, y), Size::new(w * d.level.clamp(0.0, 1.0), bar), self.colour);
            return vec![frame.into_geometry()];
        }
        let second = second_colour(self.colour);
        // The software renderer takes a tenth of a second and more over a big picture made of many shapes: there the bars,
        // the mirror and the dots are each drawn as one (`at_once`).
        let plain = matches!(renderer, iced_renderer::fallback::Renderer::Secondary(_));
        let fixed = state.cache.draw(renderer, bounds.size(), |f| match self.kind {
            Kind::Wave | Kind::Mirror => f.fill_rectangle(Point::new(0.0, h / 2.0), Size::new(w, stroke::HAIRLINE), pal().track),
            Kind::Circle => {
                let hole = w.min(h) / 2.0 * v::HOLE;
                f.stroke(&Path::circle(Point::new(w / 2.0, h / 2.0), hole), Stroke::default().with_color(pal().track).with_width(stroke::HAIRLINE));
            }
            Kind::Bars | Kind::Aurora => f.fill_rectangle(Point::new(0.0, h - stroke::HAIRLINE), Size::new(w, stroke::HAIRLINE), pal().track),
            Kind::Dots => {
                // The dots that are not lit are part of the picture.
                let (cols, rows) = dot_grid(w, h);
                let (cw, ch) = (w / cols as f32, h / rows as f32);
                let radius = dot_radius(cw, ch);
                let grid = Path::new(|b| {
                    for c in 0..cols {
                        for r in 0..rows {
                            b.circle(Point::new((c as f32 + 0.5) * cw, h - (r as f32 + 0.5) * ch), radius);
                        }
                    }
                });
                f.fill(&grid, alpha(pal().track, 0.5));
            }
            _ => {}
        });
        match self.kind {
            Kind::Bars | Kind::Mirror | Kind::Dots if plain => at_once(&mut frame, d, self.kind, w, h, self.colour, second),
            Kind::Bars => bars(&mut frame, d, w, h, self.colour, second),
            Kind::Wave => wave(&mut frame, d, w, h, self.colour, second),
            Kind::Circle => circle(&mut frame, d, w, h, self.colour, second),
            Kind::Mirror => mirror(&mut frame, d, w, h, self.colour, second),
            Kind::Aurora => aurora(&mut frame, d, w, h, self.colour, second),
            Kind::Ripples => ripples(&mut frame, d, w, h, self.colour, second),
            Kind::Spectrogram => spectrogram(&mut frame, d, w, h, self.colour, second),
            Kind::Dots => dots(&mut frame, d, w, h, self.colour, second),
            Kind::Terrain | Kind::Horizon | Kind::Layers => wires(&mut frame, d, &viz3d::sheets(self.kind, d, w, h), self.colour, second),
            Kind::Particles => specks(&mut frame, d, &viz3d::sheets(self.kind, d, w, h), self.colour, second, false),
            Kind::Pool => specks(&mut frame, d, &viz3d::sheets(self.kind, d, w, h), self.colour, second, false),
            Kind::Vortex => specks(&mut frame, d, &viz3d::sheets(self.kind, d, w, h), self.colour, second, true),
        }
        vec![fixed, frame.into_geometry()]
    }
}

/// The colour of a peak cap: the accent turned towards the text colour, so it reads as part of the bar and stands out of it.
fn cap_colour(colour: Color) -> Color {
    mix(colour, pal().text_primary, v::CAP_MIX)
}

/// A rectangle with the theme's corners (Sharp: none), never rounder than half of its shorter side.
fn rounded(x: f32, y: f32, w: f32, h: f32) -> Path {
    Path::rounded_rectangle(Point::new(x, y), Size::new(w, h), pal().soft.min(w / 2.0).min(h / 2.0).max(0.0).into())
}

/// How far the colour of bar `i` has drifted from the accent towards the accent turned (0 to 1): neighbours differ a little and
/// the whole row drifts with `time`, as the old Gradient way's strips did.
pub fn drift(time: f32, i: usize) -> f32 {
    0.5 + 0.5 * (time * v::FLOW + i as f32 * v::FLOW_STEP).sin()
}

/// Bars with the theme's corners, each with a peak cap over it that holds, then falls with gravity. Each bar is a gradient up
/// its height (`BAR_FOOT_ALPHA` at the foot to `BAR_TIP_ALPHA` at the tip) in a colour that drifts between the accent and the
/// accent turned; the shape and the caps are plain.
fn bars(frame: &mut Frame, d: &VizData, w: f32, h: f32, colour: Color, second: Color) {
    let n = bar_count(w);
    let gap = space::XS;
    let bar_w = ((w - gap * (n as f32 - 1.0)) / n as f32).max(1.0);
    let cap = cap_colour(colour);
    // A cap at the very top still has its own thickness inside the picture.
    let room = h - stroke::RAIL;
    for i in 0..n {
        let value = pooled(&d.bands, i, n);
        let x = i as f32 * (bar_w + gap);
        let bar_h = (value * room).max(stroke::RAIL);
        let shape = rounded(x, h - bar_h, bar_w, bar_h);
        if value > 0.0 {
            let tone = mix(colour, second, drift(d.time, i));
            let fill = gradient::Linear::new(Point::new(0.0, h), Point::new(0.0, h - bar_h)).add_stop(0.0, alpha(tone, v::BAR_FOOT_ALPHA)).add_stop(1.0, alpha(tone, v::BAR_TIP_ALPHA));
            frame.fill(&shape, Fill::from(fill));
        } else {
            frame.fill(&shape, alpha(colour, 0.35));
        }
        let peak = pooled(&d.caps.level, i, n) * room;
        if peak > bar_h + 2.0 * stroke::RAIL {
            frame.fill_rectangle(Point::new(x, h - peak - stroke::RAIL), Size::new(bar_w, stroke::RAIL), cap);
        }
    }
}

/// The colour of the `i`th thing along the picture: it drifts between the accent and the accent turned, as the bars do.
fn tone(time: f32, i: usize, colour: Color, second: Color) -> Color {
    mix(colour, second, drift(time, i))
}

/// A gradient from one point to another through the drifting colours, `strength` strong: for one path that spans the picture.
fn across(from: Point, to: Point, time: f32, strength: f32, colour: Color, second: Color) -> gradient::Linear {
    let mut fill = gradient::Linear::new(from, to);
    for stop in 0..4 {
        fill = fill.add_stop(stop as f32 / 3.0, alpha(tone(time, stop * v::TONE_STEP, colour, second), strength));
    }
    fill
}

fn painted(fill: gradient::Linear, width: f32) -> Stroke<'static> {
    Stroke { style: canvas::Style::Gradient(fill.into()), width, ..Stroke::default() }
}

/// Bars, Mirror or Dots as one shape and one for the caps, the drifting colour running across: for the software renderer.
fn at_once(frame: &mut Frame, d: &VizData, kind: Kind, w: f32, h: f32, colour: Color, second: Color) {
    let (n, rows) = if kind == Kind::Dots { dot_grid(w, h) } else { (bar_count(w), 0) };
    let gap = space::XS;
    let bar_w = ((w - gap * (n as f32 - 1.0)) / n as f32).max(1.0);
    let (cw, ch) = (w / n as f32, h / rows.max(1) as f32);
    let base = if kind == Kind::Mirror { h / 2.0 } else { h };
    let room = base - stroke::RAIL;
    let cap_at = |b: &mut iced::widget::canvas::path::Builder, x: f32, y: f32| b.rectangle(Point::new(x, y), Size::new(bar_w, stroke::RAIL));
    let lit = Path::new(|b| {
        for i in 0..n {
            let value = pooled(&d.bands, i, n);
            let x = i as f32 * (bar_w + gap);
            match kind {
                Kind::Dots => {
                    for r in 0..((value * rows as f32).round() as usize).min(rows) {
                        b.circle(Point::new((i as f32 + 0.5) * cw, h - (r as f32 + 0.5) * ch), dot_radius(cw, ch));
                    }
                }
                Kind::Mirror => {
                    let reach = (value * room).max(stroke::RAIL);
                    b.rectangle(Point::new(x, base - reach), Size::new(bar_w, 2.0 * reach));
                }
                _ => {
                    let bar_h = (value * room).max(stroke::RAIL);
                    b.rectangle(Point::new(x, h - bar_h), Size::new(bar_w, bar_h));
                }
            }
        }
    });
    frame.fill(&lit, Fill::from(across(Point::new(0.0, 0.0), Point::new(w, 0.0), d.time, v::BAR_FOOT_ALPHA, colour, second)));
    let caps = Path::new(|b| {
        for i in 0..n {
            let value = pooled(&d.bands, i, n);
            let peak = pooled(&d.caps.level, i, n);
            if kind == Kind::Dots {
                let (on, top) = ((value * rows as f32).round() as usize, (peak * rows as f32).round() as usize);
                if top > on && top > 0 {
                    b.circle(Point::new((i as f32 + 0.5) * cw, h - (top.min(rows) as f32 - 0.5) * ch), dot_radius(cw, ch));
                }
            } else if peak * room > value * room + 2.0 * stroke::RAIL {
                let x = i as f32 * (bar_w + gap);
                cap_at(b, x, base - peak * room - stroke::RAIL);
                if kind == Kind::Mirror {
                    cap_at(b, x, base + peak * room);
                }
            }
        }
    });
    frame.fill(&caps, cap_colour(colour));
}

/// The same bars, growing both ways from the middle line, each with a cap at both ends.
fn mirror(frame: &mut Frame, d: &VizData, w: f32, h: f32, colour: Color, second: Color) {
    let n = bar_count(w);
    let gap = space::XS;
    let bar_w = ((w - gap * (n as f32 - 1.0)) / n as f32).max(1.0);
    let cap = cap_colour(colour);
    let half = h / 2.0;
    let room = half - stroke::RAIL;
    for i in 0..n {
        let value = pooled(&d.bands, i, n);
        let x = i as f32 * (bar_w + gap);
        let reach = (value * room).max(stroke::RAIL);
        let shape = rounded(x, half - reach, bar_w, 2.0 * reach);
        if value > 0.0 {
            let t = tone(d.time, i, colour, second);
            let fill = gradient::Linear::new(Point::new(0.0, half - reach), Point::new(0.0, half + reach))
                .add_stop(0.0, alpha(t, v::BAR_TIP_ALPHA))
                .add_stop(0.5, alpha(t, v::BAR_FOOT_ALPHA))
                .add_stop(1.0, alpha(t, v::BAR_TIP_ALPHA));
            frame.fill(&shape, Fill::from(fill));
        } else {
            frame.fill(&shape, alpha(colour, 0.35));
        }
        let peak = pooled(&d.caps.level, i, n) * room;
        if peak > reach + 2.0 * stroke::RAIL {
            frame.fill_rectangle(Point::new(x, half - peak - stroke::RAIL), Size::new(bar_w, stroke::RAIL), cap);
            frame.fill_rectangle(Point::new(x, half + peak), Size::new(bar_w, stroke::RAIL), cap);
        }
    }
}

/// The wave as a ribbon: the line, the area between it and the middle in a faint fill, and its mirror image fainter still.
fn wave(frame: &mut Frame, d: &VizData, w: f32, h: f32, colour: Color, second: Color) {
    let n = d.wave.len();
    if n < 3 {
        return;
    }
    let at = |i: usize, sign: f32| Point::new(w * i as f32 / (n - 1) as f32, h / 2.0 - sign * d.wave[i] * h / 2.0);
    let curve = |sign: f32, close: bool| {
        Path::new(|b| {
            let first = at(0, sign);
            if close {
                b.move_to(Point::new(0.0, h / 2.0));
                b.line_to(first);
            } else {
                b.move_to(first);
            }
            // Quadratic curves between the middles of neighbouring points: smooth, never overshooting a point.
            for i in 1..n - 1 {
                let (p, q) = (at(i, sign), at(i + 1, sign));
                b.quadratic_curve_to(p, Point::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0));
            }
            b.line_to(at(n - 1, sign));
            if close {
                b.line_to(Point::new(w, h / 2.0));
                b.close();
            }
        })
    };
    let line = |strength: f32| across(Point::new(0.0, 0.0), Point::new(w, 0.0), d.time, strength, colour, second);
    frame.fill(&curve(1.0, true), Fill::from(line(v::WAVE_FILL)));
    frame.stroke(&curve(-1.0, false), painted(line(v::WAVE_ECHO), stroke::RAIL));
    frame.stroke(&curve(1.0, false), painted(line(1.0), stroke::RAIL).with_line_cap(LineCap::Round));
}

/// Bars round a circle: the bands run round once, mirrored, so the two halves match; the ring turns slowly by itself and
/// the middle swells with the beat.
fn circle(frame: &mut Frame, d: &VizData, w: f32, h: f32, colour: Color, second: Color) {
    let (cx, cy) = (w / 2.0, h / 2.0);
    let radius = w.min(h) / 2.0;
    let hole = radius * v::HOLE;
    let half = v::SPOKES / 2;
    let spoke_w = (std::f32::consts::TAU * hole / v::SPOKES as f32 * 0.55).max(stroke::RAIL);
    let spin = d.time * v::SPIN;
    let path = Path::new(|b| {
        for k in 0..v::SPOKES {
            let band = if k < half { k } else { v::SPOKES - 1 - k };
            let value = pooled(&d.bands, band, half);
            let angle = std::f32::consts::TAU * k as f32 / v::SPOKES as f32 - std::f32::consts::FRAC_PI_2 + spin;
            let reach = hole + (radius - hole - spoke_w) * value.max(stroke::RAIL / radius);
            let (s, c) = angle.sin_cos();
            b.move_to(Point::new(cx + c * (hole + spoke_w / 2.0), cy + s * (hole + spoke_w / 2.0)));
            b.line_to(Point::new(cx + c * reach, cy + s * reach));
        }
    });
    let over = |strength: f32| across(Point::new(cx - radius, cy - radius), Point::new(cx + radius, cy + radius), d.time, strength, colour, second);
    frame.stroke(&path, painted(over(v::BAR_FOOT_ALPHA), spoke_w).with_line_cap(LineCap::Round));
    // The middle swells with the beat.
    frame.fill(&Path::circle(Point::new(cx, cy), hole * (0.5 + 0.35 * d.pulse)), Fill::from(over(0.5 + 0.3 * d.pulse)));
}

/// Two soft curtains of colour over the spectrum: the accent, and the accent turned, a little lower and drifting sideways.
fn aurora(frame: &mut Frame, d: &VizData, w: f32, h: f32, first: Color, second: Color) {
    let points = (bar_count(w) + 1).clamp(v::BARS_MIN, v::AURORA_POINTS_MAX);
    let layer = |shift: f32, scale: f32, colour: Color, strength: f32, frame: &mut Frame| {
        let values: Vec<f32> = (0..points)
            .map(|i| {
                // The curve's value between two bands, so the drift is smooth.
                let x = (i as f32 + shift).clamp(0.0, points as f32 - 1.0);
                let (a, b) = (x.floor() as usize, (x.floor() as usize + 1).min(points - 1));
                let t = x.fract();
                (pooled(&d.bands, a, points) * (1.0 - t) + pooled(&d.bands, b, points) * t) * scale
            })
            .collect();
        let tallest = values.iter().cloned().fold(0.0, f32::max).max(0.05);
        let pts: Vec<Point> = values.iter().enumerate().map(|(i, val)| Point::new(w * i as f32 / (points - 1) as f32, h - val * h)).collect();
        let area = Path::new(|b| {
            b.move_to(Point::new(0.0, h));
            b.line_to(pts[0]);
            for i in 1..points - 1 {
                let (p, q) = (pts[i], pts[i + 1]);
                b.quadratic_curve_to(p, Point::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0));
            }
            b.line_to(pts[points - 1]);
            b.line_to(Point::new(w, h));
            b.close();
        });
        let top = (1.0 - tallest).clamp(0.0, 1.0);
        let fill = gradient::Linear::new(Point::new(0.0, h), Point::new(0.0, top * h))
            .add_stop(0.0, alpha(colour, 0.0))
            .add_stop(0.35, alpha(colour, strength * 0.5))
            .add_stop(1.0, alpha(colour, strength));
        frame.fill(&area, Fill::from(fill));
    };
    let drift = (d.time * v::AURORA_SPEED).sin() * v::AURORA_DRIFT;
    layer(drift, v::AURORA_SECOND, second, v::AURORA_ALPHA * 0.8, frame);
    layer(0.0, 1.0, first, v::AURORA_ALPHA, frame);
}

/// A dot matrix: every column lights as many dots as its band is loud, with one brighter dot for its peak.
fn dots(frame: &mut Frame, d: &VizData, w: f32, h: f32, colour: Color, second: Color) {
    let (cols, rows) = dot_grid(w, h);
    let (cw, ch) = (w / cols as f32, h / rows as f32);
    let radius = dot_radius(cw, ch);
    let cap = cap_colour(colour);
    for c in 0..cols {
        let x = (c as f32 + 0.5) * cw;
        let on = (pooled(&d.bands, c, cols) * rows as f32).round() as usize;
        if on > 0 {
            let lit = Path::new(|b| {
                for r in 0..on.min(rows) {
                    b.circle(Point::new(x, h - (r as f32 + 0.5) * ch), radius);
                }
            });
            let t = tone(d.time, c, colour, second);
            let fill = gradient::Linear::new(Point::new(0.0, h), Point::new(0.0, 0.0)).add_stop(0.0, t).add_stop(1.0, alpha(t, v::BAR_TIP_ALPHA));
            frame.fill(&lit, Fill::from(fill));
        }
        let peak = (pooled(&d.caps.level, c, cols) * rows as f32).round() as usize;
        if peak > on && peak > 0 {
            frame.fill(&Path::circle(Point::new(x, h - (peak.min(rows) as f32 - 0.5) * ch), radius), cap);
        }
    }
}

/// The radius of one dot in a cell `cw` by `ch`: a little under half of the shorter side, with room between neighbours.
pub fn dot_radius(cw: f32, ch: f32) -> f32 {
    ((cw.min(ch) - space::XXS) / 2.0).max(1.0)
}

/// Rings that leave the middle on every beat, and a dot that swells with it.
fn ripples(frame: &mut Frame, d: &VizData, w: f32, h: f32, colour: Color, second: Color) {
    let c = Point::new(w / 2.0, h / 2.0);
    let room = w.min(h) / 2.0;
    let over = |strength: f32| across(Point::new(c.x - room, c.y - room), Point::new(c.x + room, c.y + room), d.time, strength, colour, second);
    for age in d.rings.iter().filter(|a| **a != f32::MAX) {
        let t = (age / v::RING_SECS).clamp(0.0, 1.0);
        frame.stroke(&Path::circle(c, room * t), painted(over((1.0 - t) * (1.0 - t)), stroke::RAIL));
    }
    let dot = room * (0.08 + 0.06 * d.pulse + 0.05 * d.level);
    frame.fill(&Path::circle(c, dot), Fill::from(over(1.0)));
}

/// The last seconds of the sound as a picture: time runs left to right, low pitches at the bottom.
fn spectrogram(frame: &mut Frame, d: &VizData, w: f32, h: f32, colour: Color, second: Color) {
    let (cw, ch) = (w / v::COLS as f32, h / v::ROWS as f32);
    for col in 0..v::COLS {
        let at = (d.head + 1 + col) % v::COLS;
        for row in 0..v::ROWS {
            let value = d.hist[at * v::ROWS + row];
            if value > 0.04 {
                // Low pitches in the accent, high ones towards the accent turned.
                let t = mix(colour, second, row as f32 / (v::ROWS - 1) as f32);
                frame.fill_rectangle(Point::new(col as f32 * cw, h - (row as f32 + 1.0) * ch), Size::new(cw - stroke::HAIRLINE, ch - stroke::HAIRLINE), alpha(t, value.powf(1.3)));
            }
        }
    }
}

/// How the `i`th of `n` rows of a sheet shows: its drifting colour, stronger the nearer it is.
fn row_colour(d: &VizData, i: usize, n: usize, strength: f32, colour: Color, second: Color) -> (Color, f32) {
    let near = i as f32 / (n.max(2) - 1) as f32;
    (alpha(tone(d.time, i, colour, second), (v::MESH_FAR + (v::MESH_NEAR - v::MESH_FAR) * near) * strength), near)
}

/// Sheets as wire: every row a line, joined to the next one by struts and diagonals. One path a row.
fn wires(frame: &mut Frame, d: &VizData, sheets: &[viz3d::Sheet], colour: Color, second: Color) {
    for sheet in sheets {
        let n = sheet.rows.len();
        for (i, row) in sheet.rows.iter().enumerate() {
            let next = sheet.rows.get(i + 1);
            let path = Path::new(|b| {
                b.move_to(row[0]);
                for p in &row[1..] {
                    b.line_to(*p);
                }
                if let Some(next) = next {
                    for j in 0..row.len() {
                        b.move_to(row[j]);
                        b.line_to(next[j]);
                        if j + 1 < row.len() {
                            b.line_to(row[j + 1]);
                        }
                    }
                }
            });
            let (c, near) = row_colour(d, i, n, sheet.strength, colour, second);
            frame.stroke(&path, Stroke::default().with_color(c).with_width(stroke::HAIRLINE + near * v::MESH_THICKEN));
        }
    }
}

/// Sheets as points, bigger the nearer; with `arms`, lines wind from ring to ring as well.
fn specks(frame: &mut Frame, d: &VizData, sheets: &[viz3d::Sheet], colour: Color, second: Color, arms: bool) {
    for sheet in sheets {
        let n = sheet.rows.len();
        for (i, row) in sheet.rows.iter().enumerate() {
            let (c, near) = row_colour(d, i, n, sheet.strength, colour, second);
            let radius = v::SPECK.0 + (v::SPECK.1 - v::SPECK.0) * near * near;
            let points = Path::new(|b| {
                for p in row {
                    // Squares are far cheaper than circles, and at this size they look the same.
                    if radius < v::SPECK_ROUND {
                        b.rectangle(Point::new(p.x - radius, p.y - radius), Size::new(2.0 * radius, 2.0 * radius));
                    } else {
                        b.circle(*p, radius);
                    }
                }
            });
            frame.fill(&points, c);
            if let (true, Some(next)) = (arms, sheet.rows.get(i + 1)) {
                let lines = Path::new(|b| {
                    for j in (0..row.len()).step_by(v::ARM_EVERY) {
                        b.move_to(row[j]);
                        b.line_to(next[j]);
                    }
                });
                frame.stroke(&lines, Stroke::default().with_color(alpha(c, c.a * v::ARM_ALPHA)).with_width(stroke::HAIRLINE));
            }
        }
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_means_fewer_bars_and_never_outside_the_limits() {
        assert_eq!(bar_count(0.0), v::BARS_MIN);
        assert!(bar_count(200.0) < bar_count(340.0));
        assert_eq!(bar_count(5000.0), v::BARS_MAX);
    }

    #[test]
    fn the_ways_keep_their_saved_places_and_an_unknown_place_is_bars() {
        // Saved as an index: Bars, Wave, Circle kept theirs; Mirror took Breathe's, Aurora Gradient's.
        assert_eq!([Kind::Bars, Kind::Wave, Kind::Circle].map(Kind::index), [0, 1, 2]);
        assert_eq!([Kind::Ripples, Kind::Spectrogram].map(Kind::index), [5, 6]);
        for (i, k) in Kind::ALL.iter().enumerate() {
            assert_eq!(Kind::from_index(i), *k);
            assert_eq!(k.index(), i);
        }
        assert_eq!(Kind::from_index(99), Kind::Bars);
        // Only the wave needs the wave; every name is a different word.
        assert_eq!(Kind::ALL.iter().filter(|k| k.needs_wave()).count(), 1);
        let mut names: Vec<_> = Kind::ALL.iter().map(|k| k.name()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), Kind::ALL.len());
    }

    #[test]
    fn the_bar_colours_drift_between_the_accent_and_the_turned_accent_and_differ_by_bar() {
        for i in 0..40 {
            for t in [0.0, 1.0, 50.0] {
                assert!((0.0..=1.0).contains(&drift(t, i)));
            }
        }
        assert_ne!(drift(0.0, 0), drift(0.0, 3), "neighbours differ");
        assert_ne!(drift(0.0, 2), drift(1.0, 2), "and the row drifts with time");
        const { assert!(v::BAR_FOOT_ALPHA > v::BAR_TIP_ALPHA && v::BAR_TIP_ALPHA > 0.0) };
    }

    #[test]
    fn the_dot_grid_stays_inside_its_limits_and_the_dots_fit_their_cells() {
        for (w, h) in [(100.0, 70.0), (328.0, 200.0), (2000.0, 2000.0), (96.0, 64.0)] {
            let (cols, rows) = dot_grid(w, h);
            assert!((v::BARS_MIN..=v::DOTS_MAX).contains(&cols) && (v::DOT_ROWS_MIN..=v::DOT_ROWS_MAX).contains(&rows), "{w} x {h}");
            let (cw, ch) = (w / cols as f32, h / rows as f32);
            let r = dot_radius(cw, ch);
            assert!(r >= 1.0 && 2.0 * r <= cw.min(ch).max(2.0), "{w} x {h}: {r} in {cw} x {ch}");
        }
    }

    #[test]
    fn a_loud_burst_sets_a_cap_that_outlasts_the_bar_and_a_quiet_song_is_lifted() {
        let mut d = VizData::default();
        d.step(0.025, &[0.9; BANDS], true);
        let cap = d.caps.level[3];
        assert!(cap > 0.4);
        for _ in 0..6 {
            d.step(0.025, &[0.0; BANDS], true);
        }
        assert!(d.bands[3] < cap && d.caps.level[3] == cap, "the cap is held while the bar drops");
        for _ in 0..300 {
            d.step(0.025, &[0.0; BANDS], true);
        }
        assert!(d.silent());
        let mut quiet = VizData::default();
        for _ in 0..1500 {
            quiet.step(0.025, &[0.3; BANDS], true);
        }
        assert!(quiet.bands[0] > 0.5, "lifted: {}", quiet.bands[0]);
    }

    #[test]
    fn a_beat_starts_one_ring_and_the_rings_die() {
        let mut d = VizData::default();
        let loud = vec![1.0; BANDS];
        d.step(0.025, &loud, true);
        assert_eq!(d.pulse, 1.0);
        assert_eq!(d.rings.iter().filter(|r| **r != f32::MAX).count(), 1);
        let quiet = vec![0.0; BANDS];
        for _ in 0..200 {
            d.step(0.025, &quiet, true);
        }
        assert!(d.silent(), "everything has died away");
    }

    #[test]
    fn nothing_flows_without_animation() {
        let mut d = VizData::default();
        d.step(0.025, &[0.8; BANDS], false);
        assert_eq!(d.time, 0.0);
        d.step(0.025, &[0.8; BANDS], true);
        assert!(d.time > 0.0);
    }

    #[test]
    fn the_spectrogram_scrolls_one_column_at_a_time() {
        let mut d = VizData::default();
        d.step(1.0 / v::COLS_PER_SEC + 0.001, &[0.9; BANDS], true);
        assert_eq!(d.head, 1);
        assert!(d.hist[v::ROWS..2 * v::ROWS].iter().all(|c| *c > 0.0));
    }
}
