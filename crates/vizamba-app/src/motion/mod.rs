// The tokens share this module's name, and `main.rs` gets them through `use theme::*`, which this module shadows:
// so `motion::DRAG` and the rest are found here too.
pub use crate::ui::theme::motion::*;

pub mod appear;
pub use appear::{appear, gone, hands_over, key, leave, stay};
pub mod button;
pub use button::button;
pub mod light;
pub mod switch;
pub use switch::toggler;
pub mod tooltip;
pub mod marker;
pub mod pet;
mod pet_art;
pub mod pet_custom;
pub use marker::{sliding_line, sliding_place};
pub mod cooldown;
pub mod reveal;
pub use cooldown::cooldown;
pub mod cover;
pub use cover::cover_fade;
pub mod fan;
pub mod mosaic;
pub mod size;
pub mod place;
pub use place::{placed, placed_at};
pub use size::{gap_of, gap_row, gap_row_at, gap_span, gapped, one_changed, reveal, Gap};

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The Animations switch. Off, every tween is at its goal and nothing asks for frames.
static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Where a fade-in starts: part-way, or already there with the switch off, so no veiled frame is drawn.
pub fn fade_from() -> f32 {
    if enabled() { POPUP_FROM } else { 1.0 }
}

/// A popup `t` (0 to 1) of its time into coming in: how much of it is seen, and how much of its rise is still to go.
pub fn coming(t: f32) -> (f32, f32) {
    let there = ease(Curve::Out, t);
    (POPUP_FROM + (1.0 - POPUP_FROM) * there, 1.0 - there)
}

/// Which way something is going: `Out` to appear and settle, `In` to leave.
#[derive(Clone, Copy, Debug)]
pub enum Curve {
    Out,
    In,
    /// Buttons: quick off the mark, a soft landing (`cubic-bezier(.2, 0, 0, 1)`).
    Standard,
}

/// How far along a movement is (0 to 1) when this much of its time has passed (0 to 1).
pub fn ease(curve: Curve, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    // The two inner points of a cubic bezier that runs from (0, 0) to (1, 1).
    let (x1, y1, x2, y2) = match curve {
        Curve::Out => (0.1, 0.9, 0.2, 1.0),
        Curve::In => (0.4, 0.0, 1.0, 1.0),
        Curve::Standard => (0.2, 0.0, 0.0, 1.0),
    };
    let at = |a: f32, b: f32, s: f32| {
        let r = 1.0 - s;
        3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s
    };
    // x only ever rises, so bisection finds the point of the curve where x is the time passed.
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..20 {
        let mid = (low + high) / 2.0;
        if at(x1, x2, mid) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    at(y1, y2, (low + high) / 2.0)
}

/// A value on its way somewhere. It is worked out from the clock, so a movement nobody drew (a hidden window) is
/// simply finished when it is next looked at.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    length: Duration,
    curve: Curve,
}

impl Tween {
    /// Resting at `value`.
    pub fn at(value: f32) -> Self {
        Tween { from: value, to: value, start: Instant::now(), length: Duration::ZERO, curve: Curve::Out }
    }

    /// Head for `to` from wherever it is now. Asking again for where it is already heading changes nothing, so this
    /// can be called on every event.
    pub fn go(&mut self, to: f32, now: Instant, length: Duration, curve: Curve) {
        self.go_if(enabled(), to, now, length, curve);
    }

    /// `go`, with the switch passed in: off, it is there at once.
    pub fn go_if(&mut self, on: bool, to: f32, now: Instant, length: Duration, curve: Curve) {
        if !on {
            *self = Tween { from: to, to, start: now, length: Duration::ZERO, curve };
        } else if to != self.to {
            *self = Tween { from: self.value_if(on, now), to, start: now, length, curve };
        }
    }

    pub fn value(&self, now: Instant) -> f32 {
        self.value_if(enabled(), now)
    }

    /// Whether another frame is needed.
    pub fn running(&self, now: Instant) -> bool {
        self.running_if(enabled(), now)
    }

    fn value_if(&self, on: bool, now: Instant) -> f32 {
        if !self.running_if(on, now) {
            return self.to;
        }
        let t = now.saturating_duration_since(self.start).as_secs_f32() / self.length.as_secs_f32();
        self.from + (self.to - self.from) * ease(self.curve, t)
    }

    fn running_if(&self, on: bool, now: Instant) -> bool {
        on && self.from != self.to && now.saturating_duration_since(self.start) < self.length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_start_and_end_on_the_spot() {
        for c in [Curve::Out, Curve::In, Curve::Standard] {
            assert_eq!(ease(c, 0.0), 0.0);
            assert_eq!(ease(c, 1.0), 1.0);
            assert_eq!(ease(c, 2.0), 1.0);
        }
        assert!(ease(Curve::Out, 0.25) > 0.6); // strong ease out
        assert!(ease(Curve::In, 0.25) < 0.2);
    }

    #[test]
    fn a_popup_comes_from_faint_and_low_to_whole_and_in_place() {
        assert_eq!(coming(0.0), (POPUP_FROM, 1.0));
        assert_eq!(coming(1.0), (1.0, 0.0));
        let (seen, left) = coming(0.25);
        assert!(seen > POPUP_FROM && seen < 1.0 && left > 0.0 && left < 1.0);
    }

    #[test]
    fn a_tween_arrives_and_stops() {
        let t0 = Instant::now();
        let d = Duration::from_millis(100);
        let mut t = Tween::at(0.0);
        t.go_if(true, 1.0, t0, d, Curve::Out);
        assert!(t.running(t0 + d / 2));
        assert!(!t.running(t0 + d));
        assert_eq!(t.value(t0 + d * 50), 1.0); // hidden for a long time: finished, not stuck
    }

    #[test]
    fn turning_round_starts_from_where_it_is() {
        let t0 = Instant::now();
        let d = Duration::from_millis(100);
        let mut t = Tween::at(0.0);
        t.go_if(true, 1.0, t0, d, Curve::Out);
        let mid = t.value(t0 + d / 4);
        t.go_if(true, 0.0, t0 + d / 4, d, Curve::In);
        assert!((t.value(t0 + d / 4) - mid).abs() < 1e-6);
    }

    #[test]
    fn switched_off_it_is_there_at_once() {
        let t0 = Instant::now();
        let mut t = Tween::at(0.0);
        t.go_if(false, 1.0, t0, Duration::from_millis(100), Curve::Out);
        assert_eq!(t.value(t0), 1.0);
        assert!(!t.running(t0));
    }

    #[test]
    fn switched_off_in_the_middle_it_settles() {
        let t0 = Instant::now();
        let d = Duration::from_millis(100);
        let mut t = Tween::at(0.0);
        t.go_if(true, 1.0, t0, d, Curve::Out);
        assert_eq!(t.value_if(false, t0 + d / 2), 1.0);
        assert!(!t.running_if(false, t0 + d / 2));
    }

    #[test]
    fn asking_for_the_same_place_again_does_not_start_over() {
        let t0 = Instant::now();
        let d = Duration::from_millis(100);
        let mut t = Tween::at(0.0);
        t.go_if(true, 1.0, t0, d, Curve::Out);
        t.go_if(true, 1.0, t0 + d / 2, d, Curve::Out);
        assert!(!t.running(t0 + d)); // still the first movement: it ends when that one does
    }
}
