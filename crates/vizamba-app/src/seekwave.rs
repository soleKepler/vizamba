use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::time::Instant;

use iced::advanced::image::{Image, Renderer as _};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{layout, mouse, renderer, Clipboard, Layout, Renderer as _, Shell};
use iced::widget::image::{FilterMethod, Handle};
use iced::{window, Background, Color, Element, Event, Length, Radians, Rectangle, Size};

use crate::ui::theme::{motion, seek_wave, stroke};

/// How many pieces the wave is worked out in, how many different pictures one roll has, and how finely the song's place
/// is told apart inside a pixel.
const POINTS: usize = 80;
const ROLL_STEPS: f32 = 600.0;
const PARTS: f32 = 32.0;

/// The wave's size where `done` logical pixels are played: (width, swing above and below the line). It grows out of the
/// line's start.
pub fn size(done: f32) -> (f32, f32) {
    let width = done.clamp(0.0, seek_wave::W);
    (width, seek_wave::SWING * width / seek_wave::W)
}

/// How high the wave still is, and how far the line has parted into bars, `t` of the way into the pointer's hover.
pub fn hover(t: f32) -> (f32, f32) {
    let flat = seek_wave::FLATTEN;
    ((1.0 - t / flat).clamp(0.0, 1.0), ((t - flat) / (1.0 - flat)).clamp(0.0, 1.0))
}

/// The wave's points: one smooth ripple rolling towards the song's place, `swing` above and below the line at `life` 1,
/// a straight line at `life` 0. It leaves the line and comes back to it without a corner (y grows downwards).
pub fn shape(width: f32, swing: f32, phase: f32, life: f32) -> Vec<(f32, f32)> {
    (0..=POINTS)
        .map(|i| {
            let u = i as f32 / POINTS as f32;
            let window = (PI * u).sin().powi(2);
            let turn = (TAU * (phase - u * seek_wave::CYCLES)).sin();
            (u * width, -swing * life * window * turn)
        })
        .collect()
}

/// Where the roll is `dt` seconds later: (`phase`, `life`). It moves only while `moving`, and flattens when not.
pub fn step(phase: f32, life: f32, moving: bool, dt: f32) -> (f32, f32) {
    let dt = dt.clamp(0.0, 0.1);
    let by = dt / motion::SEEK_SETTLE.as_secs_f32();
    let life = if moving { (life + by).min(1.0) } else { (life - by).max(0.0) };
    if life == 0.0 {
        return (0.0, 0.0);
    }
    ((phase + dt / motion::SEEK_ROLL.as_secs_f32()).fract(), life)
}

/// Where the line's end is drawn, one frame (`dt` seconds) after `shown`. The song's place (`target`) is only read a few
/// times a second, so the line moves on by itself at `rate` (of its length a second) and leans towards each reading. A
/// big difference is a seek or another song: it goes straight there. With no `rate` it is where the song is.
pub fn glide(shown: f32, target: f32, rate: f32, dt: f32) -> f32 {
    if rate <= 0.0 || (target - shown).abs() > rate * motion::SEEK_SNAP.as_secs_f32() {
        return target;
    }
    let next = shown + rate * dt;
    let next = next + (target - next) * (dt / motion::SEEK_CATCH.as_secs_f32()).min(1.0);
    next.min(target + rate * motion::SEEK_LEAD.as_secs_f32()).max(shown).min(1.0)
}

/// The end of the line as RGBA pixels, `width` across and `2 * half` high, its baseline in the middle, `thick` pixels
/// thick: the played part along `points` in `accent` up to `end`, and the rest of the line in `track`. `end` may fall
/// between two pixels.
pub fn picture(width: u32, half: u32, points: &[(f32, f32)], thick: u32, accent: [u8; 4], track: [u8; 4], end: f32) -> Vec<u8> {
    // The line's rows are `thick` whole pixels, so beside the flat line it is as sharp as that is.
    let top = half.saturating_sub(thick / 2);
    let centre = top as f32 + thick as f32 / 2.0;
    let mut pixels = Vec::with_capacity((width * half * 2 * 4) as usize);
    for row in 0..half * 2 {
        let line = row >= top && row < top + thick;
        for column in 0..width {
            let (x, y) = (column as f32 + 0.5, row as f32 + 0.5 - centre);
            let done = (end - column as f32).clamp(0.0, 1.0);
            let near = points.windows(2).fold(f32::MAX, |best, s| best.min(distance((x.min(end), y), s[0], s[1])));
            let played = (thick as f32 / 2.0 + 0.5 - near).clamp(0.0, 1.0) * done * accent[3] as f32 / 255.0;
            let left = if line { (1.0 - done) * track[3] as f32 / 255.0 } else { 0.0 };
            let cover = (played + left).min(1.0);
            let mix = |i: usize| if cover > 0.0 { ((accent[i] as f32 * played + track[i] as f32 * left) / (played + left)).round() as u8 } else { accent[i] };
            pixels.extend_from_slice(&[mix(0), mix(1), mix(2), (cover * 255.0).round() as u8]);
        }
    }
    pixels
}

/// How far `p` is from the straight piece from `a` to `b`.
fn distance(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let long = dx * dx + dy * dy;
    let t = if long > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / long).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

/// Everything a picture depends on: its size, its thickness and colours, and, in parts of a pixel, where the played part
/// ends, how long the wave is and how far it swings; then where the roll is.
type Key = (u32, u32, u32, [u8; 4], [u8; 4], u32, u32, u32, u32);

/// The last few pictures are kept, so a line at rest is not drawn again.
fn cached(key: Key) -> Handle {
    thread_local!(static KEPT: RefCell<HashMap<Key, Handle>> = RefCell::new(HashMap::new()));
    KEPT.with_borrow_mut(|kept| {
        if let Some(handle) = kept.get(&key) {
            return handle.clone();
        }
        if kept.len() >= 64 {
            kept.clear();
        }
        let (width, half, thick, accent, track, end, wave, swing, phase) = key;
        let (end, wave) = (end as f32 / PARTS, wave as f32 / PARTS);
        // Straight up to where the wave starts, then the wave to the song's place.
        let mut points = vec![(0.0, 0.0)];
        points.extend(shape(wave, swing as f32 / PARTS, phase as f32 / ROLL_STEPS, 1.0).into_iter().map(|(x, y)| (end - wave + x, y)));
        let handle = Handle::from_rgba(width, half * 2, picture(width, half, &points, thick, accent, track, end));
        kept.insert(key, handle.clone());
        handle
    })
}

/// A line `height` high, played up to `frac` in `accent`, the rest in `track`; at its bottom edge with `low`, else in its
/// middle. `ppx` is the screen's pixels in one of the program's. While the song plays it moves on by `rate` of its length
/// a second, and with `rolling` the wave rolls at its end (`raised` 1, or 0 lying flat under the pointer).
pub struct SeekWave {
    pub frac: f32,
    pub rate: f32,
    pub rolling: bool,
    pub raised: f32,
    pub low: bool,
    pub accent: Color,
    pub track: Color,
    pub ppx: f32,
    pub height: f32,
}

/// Where the line's end and the roll are, kept with the line.
struct Roll {
    shown: f32,
    phase: f32,
    life: f32,
    last: Option<Instant>,
}

/// Whether a line `height` high has room for the wave; a lower one stays straight.
pub fn fits(height: f32) -> bool {
    height >= seek_wave::ROOM
}

impl<Message, Theme> Widget<Message, Theme, iced::Renderer> for SeekWave {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Roll>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Roll { shown: self.frac, phase: 0.0, life: 0.0, last: None })
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else { return };
        if !viewport.intersects(&layout.bounds()) {
            return;
        }
        // Frames are asked for only while it moves, one for every frame of the screen: a timer would stutter.
        let roll = tree.state.downcast_mut::<Roll>();
        let dt = roll.last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32());
        let rolling = self.rolling && self.raised > 0.0;
        (roll.phase, roll.life) = step(roll.phase, roll.life, rolling, dt);
        roll.shown = glide(roll.shown, self.frac, self.rate, dt);
        let going = rolling || roll.life > 0.0 || self.rate > 0.0;
        roll.last = going.then_some(*now);
        if going {
            shell.request_redraw();
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(self.height))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fixed(self.height))
    }

    fn draw(&self, tree: &Tree, renderer: &mut iced::Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let bounds = layout.bounds();
        let ppx = self.ppx;
        let roll = tree.state.downcast_ref::<Roll>();
        let shown = if self.rate > 0.0 { roll.shown } else { self.frac }.clamp(0.0, 1.0);
        let thick = (stroke::SEEK_BAR * ppx).round().max(1.0);
        let spare = if self.low { bounds.height - stroke::SEEK_BAR } else { (bounds.height - stroke::SEEK_BAR) / 2.0 };
        let top = ((bounds.y + spare) * ppx).round();
        // All in the screen's pixels: the picture stands on whole ones, the end and the wave fall where they fall in it.
        let (left, right) = (bounds.x * ppx, (bounds.x + bounds.width) * ppx);
        let end = left + bounds.width * shown * ppx;
        let (wave, swing) = size(bounds.width * shown);
        let (wave, swing) = (wave * ppx, swing * self.raised * roll.life * ppx);
        let from = (end - wave).floor();
        let across = (end.ceil() - from).max(1.0);
        let mut flat = |a: f32, b: f32, colour: Color| {
            if b > a {
                let quad = Rectangle { x: a / ppx, y: top / ppx, width: (b - a) / ppx, height: thick / ppx };
                renderer.fill_quad(renderer::Quad { bounds: quad, ..Default::default() }, Background::Color(colour));
            }
        };
        flat(left, from, self.accent);
        flat(from + across, right, self.track);
        let half = ((seek_wave::SWING + stroke::SEEK_BAR) * ppx).ceil() as u32;
        let part = |v: f32| (v * PARTS).round() as u32;
        let flat_wave = part(swing) == 0;
        // At rest every phase is the same picture.
        let phase = if flat_wave { 0 } else { (roll.phase * ROLL_STEPS).round() as u32 % ROLL_STEPS as u32 };
        let key = (across as u32, half, thick as u32, self.accent.into_rgba8(), self.track.into_rgba8(), part(end - from), part(wave), part(swing), phase);
        let above = half.saturating_sub(thick as u32 / 2) as f32;
        let place = Rectangle { x: from / ppx, y: (top - above) / ppx, width: across / ppx, height: (half * 2) as f32 / ppx };
        let image = Image { handle: cached(key), filter_method: FilterMethod::Linear, rotation: Radians(0.0), border_radius: 0.0.into(), opacity: 1.0, snap: false };
        renderer.draw_image(image, place, bounds);
    }
}

impl<'a, Message: 'a, Theme: 'a> From<SeekWave> for Element<'a, Message, Theme, iced::Renderer> {
    fn from(line: SeekWave) -> Self {
        Element::new(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The small lyrics window's line has no room for the wave, however low the wave is; the tall bar's has.
    #[test]
    fn a_thin_line_stays_straight() {
        assert!(!fits(crate::ui::theme::space::M));
        assert!(fits(crate::ui::theme::size::SEEK_BARS_H));
    }

    #[test]
    fn the_wave_grows_out_of_the_start_of_the_line() {
        assert_eq!(size(0.0), (0.0, 0.0));
        assert_eq!(size(16.0), (16.0, 1.5));
        assert_eq!(size(300.0), (32.0, 3.0));
    }

    #[test]
    fn under_the_pointer_the_wave_lies_down_before_the_bars_come_up() {
        assert_eq!(hover(0.0), (1.0, 0.0));
        assert_eq!(hover(0.125), (0.5, 0.0));
        assert_eq!(hover(0.25), (0.0, 0.0));
        assert_eq!(hover(1.0), (0.0, 1.0));
    }

    #[test]
    fn when_nothing_plays_it_is_a_straight_line() {
        for i in 0..20 {
            assert!(shape(32.0, 3.0, i as f32 / 20.0, 0.0).iter().all(|p| p.1 == 0.0));
        }
    }

    #[test]
    fn the_roll_stays_within_its_swing_and_ends_on_the_line() {
        for i in 0..100 {
            for life in [0.3, 1.0] {
                let points = shape(32.0, 3.0, i as f32 / 100.0, life);
                assert!(points.iter().all(|p| p.1.abs() <= 3.001 * life), "at {i} {life}");
                let (first, last) = (points[0], points[points.len() - 1]);
                assert!(first.0.abs() < 0.01 && first.1.abs() < 0.01, "{first:?}");
                assert!((last.0 - 32.0).abs() < 0.01 && last.1.abs() < 0.01, "{last:?}");
                // It leaves the line and comes back to it without a corner.
                assert!(points[1].1.abs() < 0.02 && points[points.len() - 2].1.abs() < 0.02);
            }
        }
    }

    /// One wave moving through, never a row of small bumps: at most a crest, a trough and the start of the next.
    #[test]
    fn the_roll_is_smooth_with_no_small_bumps() {
        for i in 0..200 {
            let points = shape(32.0, 3.0, i as f32 / 200.0, 1.0);
            let slopes: Vec<f32> = points.windows(2).map(|p| p[1].1 - p[0].1).filter(|d| d.abs() > 0.001).collect();
            let turns = slopes.windows(2).filter(|d| (d[0] > 0.0) != (d[1] > 0.0)).count();
            assert!(turns <= 3, "{turns} turns at {i}");
        }
    }

    #[test]
    fn the_picture_meets_the_flat_line_at_both_ends() {
        let (w, half, thick) = (64u32, 20u32, 6u32);
        let px = picture(w, half, &shape(w as f32, 8.0, 0.75, 1.0), thick, [1, 2, 3, 255], [9, 9, 9, 255], w as f32);
        assert_eq!(px.len(), (w * half * 2 * 4) as usize);
        let alpha = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize];
        // At both ends exactly the line: `thick` solid rows round the middle, nothing else.
        for x in [0, w - 1] {
            let solid: Vec<u32> = (0..half * 2).filter(|y| alpha(x, *y) > 230).collect();
            assert_eq!(solid, (half - thick / 2..half + thick / 2).collect::<Vec<_>>(), "column {x}");
            assert!((0..half * 2).filter(|y| !solid.contains(y)).all(|y| alpha(x, y) < 30), "column {x}");
        }
        // The wave rises off the line in between.
        assert!((0..w).any(|x| alpha(x, half - 8) > 200));
        assert_eq!(&px[((half * w) * 4) as usize..((half * w) * 4 + 3) as usize], &[1, 2, 3]);
    }

    /// The song's place falls between two pixels: that column is part played and part not, so the end can move by less
    /// than a pixel at a time.
    #[test]
    fn the_end_of_the_line_lies_between_pixels() {
        let (w, half, thick) = (16u32, 8u32, 4u32);
        let px = picture(w, half, &[(0.0, 0.0), (10.25, 0.0)], thick, [200, 0, 0, 255], [0, 0, 100, 255], 10.25);
        let at = |x: u32| px[((half * w + x) * 4) as usize..((half * w + x) * 4 + 4) as usize].to_vec();
        assert_eq!(at(9), [200, 0, 0, 255]);
        assert_eq!(at(10), [50, 0, 75, 255]);
        assert_eq!(at(11), [0, 0, 100, 255]);
    }

    const FRAME: f32 = 1.0 / 165.0;

    /// A song of 200 s, its place read every tenth of a second, drawn 165 times a second.
    #[test]
    fn between_readings_the_line_moves_evenly() {
        let rate = 1.0 / 200.0;
        let mut shown = 0.2;
        let mut steps = Vec::new();
        for frame in 0..165 * 4 {
            let now = frame as f32 * FRAME;
            let read = 0.2 + rate * (now * 10.0).floor() / 10.0;
            let next = glide(shown, read, rate, FRAME);
            steps.push((next - shown) / (rate * FRAME));
            shown = next;
        }
        let settled = &steps[165..];
        let (least, most) = settled.iter().fold((f32::MAX, f32::MIN), |m, s| (m.0.min(*s), m.1.max(*s)));
        assert!(least > 0.9 && most < 1.1, "steps between {least} and {most} of an even one");
        assert!((shown - (0.2 + rate * 4.0)).abs() < rate * 0.2);
    }

    #[test]
    fn a_seek_jumps_and_a_still_line_is_where_the_song_is() {
        assert_eq!(glide(0.1, 0.5, 0.005, FRAME), 0.5);
        assert_eq!(glide(0.5, 0.1, 0.005, FRAME), 0.1);
        assert_eq!(glide(0.3, 0.301, 0.0, FRAME), 0.301);
    }

    /// A song still loading does not move; the line waits a little way past it and never steps back.
    #[test]
    fn a_stalled_song_does_not_run_away_or_step_back() {
        let rate = 0.005;
        let mut shown = 0.4;
        for _ in 0..165 * 5 {
            let next = glide(shown, 0.4, rate, FRAME);
            assert!(next >= shown && next <= 0.4 + rate * 1.3, "{next}");
            shown = next;
        }
    }

    /// The fastest screens draw 165 times a second: each frame of the roll is a different picture.
    #[test]
    fn the_roll_has_a_picture_for_every_frame_of_a_fast_screen() {
        assert!(ROLL_STEPS >= 165.0 * motion::SEEK_ROLL.as_secs_f32());
    }

    #[test]
    fn it_rolls_towards_the_songs_place_and_comes_round() {
        let crest = |phase| shape(32.0, 3.0, phase, 1.0).into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0;
        assert!(crest(0.75) > crest(0.65) + 1.0, "{} {}", crest(0.65), crest(0.75));
        let (a, b) = (shape(32.0, 3.0, 0.0, 1.0), shape(32.0, 3.0, 1.0, 1.0));
        assert!(a.iter().zip(&b).all(|(a, b)| (a.1 - b.1).abs() < 0.01));
    }

    #[test]
    fn it_rolls_only_while_the_song_plays_and_flattens_when_it_stops() {
        assert_eq!(step(0.0, 0.0, false, 0.1), (0.0, 0.0));
        let (phase, life) = step(0.0, 0.0, true, 0.1);
        assert!(life > 0.0 && life < 1.0 && phase > 0.0);
        let (mut phase, mut life) = (0.2, 1.0);
        for _ in 0..30 {
            (phase, life) = step(phase, life, false, 0.033);
        }
        assert_eq!((phase, life), (0.0, 0.0));
    }
}
