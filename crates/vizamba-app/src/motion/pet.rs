use std::time::{Duration, Instant};

use iced::advanced::image::{self, Renderer as _};
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{layout, renderer, Clipboard, Layout, Shell, Widget};
use iced::widget::image::FilterMethod;
use iced::{mouse, window, Element, Event, Length, Point, Rectangle, Renderer, Rotation, Size, Theme, Vector};

pub use super::pet_art::{Anim, Art, Kind, ANIMS};
use crate::ui::theme::pet::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Arrived: the idle strip for a moment, then the still sitting frame.
    Sit,
    Walk,
    Run,
    /// A meow or a bark.
    Call,
    /// Lying down, before it sleeps.
    Lie,
    Sleep,
    Stretch,
}

/// When the next frame is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Frame,
    At(Instant),
    Never,
}

/// What the pet and the chosen settings make of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// The size of its frames as drawn.
    pub body: Size,
    /// The room between it and the pointer's side.
    pub gap: f32,
    /// How fast it goes, 1 is normal.
    pub speed: f32,
    /// How many frames each strip has.
    pub frames: [usize; ANIMS],
}

/// What to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// The point on the ground under its middle.
    pub at: Point,
    pub anim: Anim,
    pub frame: usize,
    /// Mirrored, to look left.
    pub left: bool,
}

/// The pet's own state. Positions are in the room it is given (its corner is 0, 0).
#[derive(Debug, Clone, Copy)]
pub struct Creature {
    /// Nowhere until the pointer has been seen once.
    at: Option<Point>,
    pointer: Option<Point>,
    /// When the pointer last moved or music last played.
    stirred: Instant,
    played: bool,
    /// The last step, when this mode began, and when it last arrived or called.
    last: Instant,
    since: Instant,
    called: Instant,
    mode: Mode,
    /// Sitting down, it has not yet stood idle.
    idles: bool,
    /// The pointer moved while it slept.
    woken: bool,
    left: bool,
    /// What it is after for now: the pointer, or a place of its own on top of a widget, until `mood_until`.
    focus: Focus,
    mood_until: Instant,
    /// A little generator for what it feels like doing (no clock, so it is the same in the tests).
    rng: u32,
}

/// What the pet goes after.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Focus {
    Pointer,
    /// A perch: the top corner of a widget on the right of the window.
    Perch(Point),
}

/// `v` kept between `low` and `high`, also in a room too small for both.
fn within(v: f32, low: f32, high: f32) -> f32 {
    v.min(high).max(low)
}

/// `at`, kept where the whole pet shows.
fn kept(at: Point, room: Size, shape: &Shape) -> Point {
    let side = shape.body.width / 2.0 + MARGIN;
    Point::new(within(at.x, side, room.width - side), within(at.y, shape.body.height + MARGIN, room.height - MARGIN))
}

/// Where it wants to sit: beside the pointer, on the side it is already on while there is room, never under it.
fn spot(at: Point, pointer: Point, room: Size, shape: &Shape) -> Point {
    let half = shape.body.width / 2.0;
    let beside = half + shape.gap;
    let side = if at.x < pointer.x { -beside } else { beside };
    let fits = |x: f32| x >= half + MARGIN && x <= room.width - half - MARGIN;
    let x = if fits(pointer.x + side) { pointer.x + side } else { pointer.x - side };
    kept(Point::new(x, pointer.y + BELOW), room, shape)
}

/// Whether the pointer is on it or about to be.
fn covering(at: Point, pointer: Point, shape: &Shape) -> bool {
    (pointer.x - at.x).abs() < shape.body.width / 2.0 + CLEAR && pointer.y > at.y - shape.body.height - CLEAR && pointer.y < at.y + CLEAR
}

/// Which frame of a strip has been reached, `every` apart, `since` then.
fn reached(since: Instant, now: Instant, every: Duration) -> usize {
    (now.saturating_duration_since(since).as_nanos() / every.as_nanos().max(1)) as usize
}

/// The moment the frame after `frame` begins.
fn after(since: Instant, frame: usize, every: Duration) -> Instant {
    since + every * (frame as u32 + 1)
}

impl Creature {
    pub fn new(now: Instant) -> Self {
        Creature::seeded(now, 0x9E37_79B9)
    }

    /// One whose moods are its own (`seed` is not zero).
    pub fn seeded(now: Instant, seed: u32) -> Self {
        Creature {
            at: None,
            pointer: None,
            stirred: now,
            played: false,
            last: now,
            since: now,
            called: now,
            mode: Mode::Sit,
            idles: true,
            woken: false,
            left: false,
            focus: Focus::Pointer,
            mood_until: now + Duration::from_secs_f32(FOLLOW_FOR.0),
            rng: seed.max(1),
        }
    }

    /// A number from 0 up to 1.
    fn roll(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Whether it is time to change what it is after: now and then it sits on a widget's corner (or walks along to the
    /// next) instead of keeping by the pointer, and then goes back to the pointer.
    fn mood(&mut self, perches: &[Point], now: Instant) {
        if let Focus::Perch(here) = self.focus {
            // The window changed and the perch is not where it was.
            if !perches.iter().any(|q| q.distance(here) <= PERCH_EXACT) {
                self.focus = Focus::Pointer;
                self.mood_until = now;
            }
        }
        if now < self.mood_until {
            return;
        }
        let span = |range: (f32, f32), roll: f32| Duration::from_secs_f32(range.0 + (range.1 - range.0) * roll);
        let roll = self.roll();
        match self.focus {
            Focus::Pointer if !perches.is_empty() && roll < PERCH_CHANCE => {
                let pick = (self.roll() * perches.len() as f32) as usize;
                self.focus = Focus::Perch(perches[pick.min(perches.len() - 1)]);
                self.mood_until = now + span(PERCH_STAY, self.roll());
            }
            Focus::Perch(here) if roll < ALONG_CHANCE && perches.iter().any(|q| q.distance(here) > PERCH_EXACT) => {
                // Along the top to another corner.
                let others: Vec<Point> = perches.iter().copied().filter(|q| q.distance(here) > PERCH_EXACT).collect();
                let pick = (self.roll() * others.len() as f32) as usize;
                self.focus = Focus::Perch(others[pick.min(others.len() - 1)]);
                self.mood_until = now + span(PERCH_STAY, self.roll());
            }
            _ => {
                self.focus = Focus::Pointer;
                self.mood_until = now + span(FOLLOW_FOR, self.roll());
            }
        }
    }

    /// Where it wants to be.
    fn goal(&self, at: Point, room: Size, shape: &Shape) -> Option<Point> {
        match self.focus {
            Focus::Perch(here) => Some(kept(here, room, shape)),
            Focus::Pointer => self.pointer.map(|p| spot(at, p, room, shape)),
        }
    }

    /// The pointer is here now, or has left the window.
    pub fn pointer(&mut self, pointer: Option<Point>, now: Instant) {
        if pointer.is_some() && pointer != self.pointer {
            self.stirred = now;
            self.woken = self.mode == Mode::Sleep;
        }
        self.pointer = pointer;
    }

    /// Whether where the pointer now is changes what is shown, so that a frame is worth asking for. A pet that is going
    /// somewhere has one coming already.
    pub fn disturbed(&self, room: Size, shape: &Shape) -> bool {
        let Some(p) = self.pointer else { return false };
        let Some(at) = self.at else { return true };
        match self.mode {
            Mode::Sleep => self.woken,
            Mode::Lie => true,
            Mode::Sit | Mode::Call => {
                let at = kept(at, room, shape);
                self.goal(at, room, shape).is_some_and(|goal| self.sets_off(at, goal, shape)) || (p.x < at.x) != self.left
            }
            Mode::Walk | Mode::Run | Mode::Stretch => false,
        }
    }

    /// Whether it gets up and goes: its spot has moved away, or the pointer is on it.
    fn sets_off(&self, at: Point, goal: Point, shape: &Shape) -> bool {
        if matches!(self.focus, Focus::Perch(_)) {
            // On a perch the pointer is no concern: it goes there, exactly.
            return at.distance(goal) > PERCH_EXACT;
        }
        goal != at && (at.distance(goal) > NEAR || self.pointer.is_some_and(|p| covering(at, p, shape)))
    }

    fn enter(&mut self, mode: Mode, now: Instant) {
        self.mode = mode;
        self.since = now;
    }

    fn sit(&mut self, idles: bool, now: Instant) {
        self.enter(Mode::Sit, now);
        self.idles = idles;
        self.called = now;
    }

    fn every(mode: Mode, shape: &Shape) -> Duration {
        match mode {
            Mode::Sit => IDLE_FRAME,
            Mode::Walk => WALK_FRAME.div_f32(shape.speed),
            Mode::Run => RUN_FRAME.div_f32(shape.speed),
            Mode::Call => CALL_FRAME,
            Mode::Lie | Mode::Sleep => LIE_FRAME,
            Mode::Stretch => STRETCH_FRAME,
        }
    }

    /// The frame it is on of a strip played once or a few times over, or `None` when that is done.
    fn playing_frame(&self, anim: Anim, rounds: usize, shape: &Shape, now: Instant) -> Option<usize> {
        let frame = reached(self.since, now, Self::every(self.mode, shape));
        let count = shape.frames[anim as usize];
        (frame < count * rounds).then(|| frame % count.max(1))
    }

    fn next_frame(&self, shape: &Shape, now: Instant) -> Next {
        let every = Self::every(self.mode, shape);
        Next::At(after(self.since, reached(self.since, now, every), every))
    }

    /// Move time on to `now`, in a room of this size (with these `perches` in it), and say when to be asked again.
    pub fn step(&mut self, room: Size, shape: &Shape, perches: &[Point], playing: bool, now: Instant) -> Next {
        let next = self.step_on(room, shape, perches, playing, now);
        if self.at.is_none() || self.mode == Mode::Sleep {
            return next;
        }
        // Awake, it also wants asking again when it is time to feel differently.
        let mood = self.mood_until.max(now);
        match next {
            Next::Never => Next::At(mood),
            Next::At(when) => Next::At(when.min(mood)),
            Next::Frame => Next::Frame,
        }
    }

    fn step_on(&mut self, room: Size, shape: &Shape, perches: &[Point], playing: bool, now: Instant) -> Next {
        let passed = now.saturating_duration_since(self.last).min(MAX_STEP).as_secs_f32();
        self.last = now;
        // It counts the quiet from when the music stopped.
        if playing || self.played {
            self.stirred = now;
        }
        self.played = playing;
        let at = match (self.at, self.pointer) {
            (Some(at), _) => kept(at, room, shape),
            // First sight of the pointer: it is simply there, beside it.
            (None, Some(p)) => {
                self.sit(true, now);
                let at = spot(p, p, room, shape);
                self.left = p.x < at.x;
                at
            }
            (None, None) => return Next::Never,
        };
        self.at = Some(at);
        if self.mode != Mode::Sleep {
            self.mood(perches, now);
        }
        let goal = self.goal(at, room, shape);

        if self.mode == Mode::Sleep {
            if !playing && !self.woken {
                return Next::Never;
            }
            self.woken = false;
            // With the pointer on it there is no time to stretch.
            if self.pointer.is_some_and(|p| covering(at, p, shape)) {
                self.sit(false, now);
            } else {
                self.enter(Mode::Stretch, now);
            }
        }
        if self.mode == Mode::Stretch {
            if self.playing_frame(Anim::Stretch, 1, shape, now).is_some() {
                return self.next_frame(shape, now);
            }
            self.sit(false, now);
        }
        if self.mode == Mode::Lie && self.stirred > self.since {
            self.sit(false, now);
        }
        if !matches!(self.mode, Mode::Walk | Mode::Run) && goal.is_some_and(|goal| self.sets_off(at, goal, shape)) {
            self.enter(Mode::Walk, now);
        }
        if matches!(self.mode, Mode::Walk | Mode::Run) {
            // With the pointer gone it stops where it is.
            let goal = goal.unwrap_or(at);
            let distance = at.distance(goal);
            let pace = if distance > RUN_FROM { Mode::Run } else if distance < WALK_WITHIN { Mode::Walk } else { self.mode };
            if pace != self.mode {
                self.enter(pace, now);
            }
            let most = if pace == Mode::Run { RUN } else { WALK } * shape.speed * passed;
            if goal.x != at.x {
                self.left = goal.x < at.x;
            }
            let at = if distance <= most { goal } else { at + (goal - at) * (most / distance) };
            self.at = Some(at);
            if at != goal {
                return Next::Frame;
            }
            self.sit(true, now);
        }
        let at = self.at.unwrap_or(at);
        if self.mode != Mode::Lie {
            if let Some(p) = self.pointer {
                self.left = p.x < at.x;
            }
        }
        if self.mode == Mode::Call {
            if self.playing_frame(Anim::Call, CALL_ROUNDS, shape, now).is_some() {
                return self.next_frame(shape, now);
            }
            self.sit(false, now);
        }
        if self.mode == Mode::Sit {
            let asleep_at = self.stirred + REST;
            if !playing && now >= asleep_at {
                self.enter(Mode::Lie, now);
            } else {
                if self.idles && self.playing_frame(Anim::Idle, IDLE_ROUNDS, shape, now).is_some() {
                    return self.next_frame(shape, now);
                }
                self.idles = false;
                if !playing {
                    return Next::At(asleep_at);
                }
                if now < self.called + CALL_EVERY {
                    return Next::At(self.called + CALL_EVERY);
                }
                self.enter(Mode::Call, now);
                return self.next_frame(shape, now);
            }
        }
        // Lying down.
        if self.playing_frame(Anim::Lie, 1, shape, now).is_some() {
            return self.next_frame(shape, now);
        }
        self.mode = Mode::Sleep;
        Next::Never
    }

    #[cfg(test)]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// What to draw at the last step; nothing until it has somewhere to be.
    pub fn pose(&self, room: Size, shape: &Shape) -> Option<Pose> {
        let at = kept(self.at?, room, shape);
        let now = self.last;
        let played = |anim: Anim, rounds: usize| (anim, self.playing_frame(anim, rounds, shape, now).unwrap_or(0));
        let looped = |anim: Anim| {
            let count = shape.frames[anim as usize].max(1);
            (anim, reached(self.since, now, Self::every(self.mode, shape)) % count)
        };
        let (anim, frame) = match self.mode {
            Mode::Sit if self.idles && self.playing_frame(Anim::Idle, IDLE_ROUNDS, shape, now).is_some() => played(Anim::Idle, IDLE_ROUNDS),
            Mode::Sit => (Anim::Sit, 0),
            Mode::Walk => looped(Anim::Walk),
            Mode::Run => looped(Anim::Run),
            Mode::Call => played(Anim::Call, CALL_ROUNDS),
            Mode::Lie => played(Anim::Lie, 1),
            Mode::Sleep => (Anim::Sleep, 0),
            Mode::Stretch => played(Anim::Stretch, 1),
        };
        Some(Pose { at, anim, frame, left: self.left })
    }
}

/// The side of one art pixel as drawn, in the program's units: a whole number of the screen's pixels, so that nothing is
/// ever blurred or uneven. `scale` is how many of the screen's pixels one unit is (the system's scale times the zoom).
pub fn art_pixel(size: usize, scale: f32) -> f32 {
    let wanted = PIXEL[size.min(PIXEL.len() - 1)];
    (wanted * scale).round().max(1.0) / scale
}

/// The same for a picture that must not outgrow its box: the most whole screen pixels within `wanted`.
pub fn whole_pixels(wanted: f32, scale: f32) -> f32 {
    (wanted * scale).floor().max(1.0) / scale
}

/// Which pet and how: what Settings > Pets chooses, and the screen's scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    pub kind: Kind,
    pub size: usize,
    pub speed: usize,
    pub distance: usize,
    pub scale: f32,
}

impl Choice {
    fn shape(&self) -> Shape {
        let art: &Art = self.kind.art();
        let pixel = art_pixel(self.size, self.scale);
        Shape {
            body: Size::new(art.width as f32 * pixel, art.height as f32 * pixel),
            gap: GAPS[self.distance.min(GAPS.len() - 1)],
            speed: SPEEDS[self.speed.min(SPEEDS.len() - 1)],
            frames: art.counts(),
        }
    }
}

/// The layer over the window that holds and draws the pet. Hidden, it still knows where the pointer is and where it was.
pub struct Layer {
    shown: bool,
    playing: bool,
    choice: Choice,
    /// Where it may sit on top of a widget (in the layer's own room).
    perches: Vec<Point>,
}

/// The places a pet of this `choice` may sit on: the top corners of the widgets that begin past `PERCH_FROM` of the
/// window's width (the right-hand ones), on the top edge, a little in from the sides. A widget too narrow for two has
/// one place in its middle.
pub fn perches(choice: Choice, window_width: f32, widgets: &[Rectangle]) -> Vec<Point> {
    let shape = choice.shape();
    let half = shape.body.width / 2.0;
    let mut spots = Vec::new();
    for r in widgets.iter().filter(|r| r.x >= window_width * PERCH_FROM) {
        let (left, right) = (r.x + half + PERCH_INSET, r.x + r.width - half - PERCH_INSET);
        if right - left >= half {
            spots.push(Point::new(left, r.y));
            spots.push(Point::new(right, r.y));
        } else {
            spots.push(Point::new(r.x + r.width / 2.0, r.y));
        }
    }
    spots
}

pub fn layer<'a, Message: 'a>(shown: bool, playing: bool, choice: Choice, perches: Vec<Point>) -> Element<'a, Message> {
    Element::new(Layer { shown, playing, choice, perches })
}

impl<Message> Widget<Message, Theme, Renderer> for Layer {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Creature>()
    }

    fn state(&self) -> tree::State {
        // Its moods differ from one run to the next.
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos() | 1);
        tree::State::new(Creature::seeded(Instant::now(), seed))
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    // Nothing is captured and `mouse_interaction` is left at None, so everything reaches what lies under it.
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let creature = tree.state.downcast_mut::<Creature>();
        let bounds = layout.bounds();
        match event {
            // The event's own position is where the pointer really is, in a mirrored window too, and under any layer.
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                creature.pointer(Some(*position - Vector::new(bounds.x, bounds.y)), Instant::now());
                if self.shown && creature.disturbed(bounds.size(), &self.choice.shape()) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => creature.pointer(None, Instant::now()),
            Event::Window(window::Event::RedrawRequested(now)) if self.shown => match creature.step(bounds.size(), &self.choice.shape(), &self.perches, self.playing, *now) {
                Next::Frame => shell.request_redraw(),
                Next::At(when) => shell.request_redraw_at(window::RedrawRequest::At(when)),
                Next::Never => {}
            },
            _ => {}
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        if !self.shown {
            return;
        }
        let shape = self.choice.shape();
        let Some(pose) = tree.state.downcast_ref::<Creature>().pose(layout.bounds().size(), &shape) else { return };
        let Some(picture) = self.choice.kind.art().frame(pose.anim, pose.frame, pose.left) else { return };
        // On the screen's own pixels, so no art pixel comes out wider than its neighbour.
        let scale = self.choice.scale;
        let onto = |v: f32| (v * scale).round() / scale;
        let origin = layout.position();
        let bounds = Rectangle {
            x: onto(origin.x + pose.at.x - shape.body.width / 2.0),
            y: onto(origin.y + pose.at.y - shape.body.height),
            width: shape.body.width,
            height: shape.body.height,
        };
        let image = image::Image { handle: picture.clone(), filter_method: FilterMethod::Nearest, rotation: Rotation::default().radians(), border_radius: 0.0.into(), opacity: 1.0, snap: true };
        renderer.draw_image(image, bounds, *viewport);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Size = Size::new(900.0, 600.0);

    fn stroke_width() -> f32 {
        crate::ui::theme::stroke::SELECTED
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn shape() -> Shape {
        Choice { kind: Kind::CatGinger, size: 1, speed: 1, distance: 1, scale: 1.0 }.shape()
    }

    /// Frames of 16 ms until it stops asking for the next one at once; the time it got to.
    fn walk(c: &mut Creature, playing: bool, mut now: Instant) -> Instant {
        for _ in 0..2000 {
            now += ms(16);
            if c.step(ROOM, &shape(), &[], playing, now) != Next::Frame {
                return now;
            }
        }
        panic!("never stops");
    }

    /// One that has seen the pointer at `p` and is sitting still beside it.
    fn seen(p: Point) -> (Creature, Instant) {
        let t = Instant::now();
        let mut c = Creature::new(t);
        c.pointer(Some(p), t);
        let t = walk(&mut c, false, t);
        let t = t + ms(3_000);
        c.step(ROOM, &shape(), &[], false, t);
        (c, t)
    }

    fn pose(c: &Creature) -> Pose {
        c.pose(ROOM, &shape()).unwrap()
    }

    #[test]
    fn until_the_pointer_is_seen_there_is_nothing() {
        let t = Instant::now();
        let mut c = Creature::new(t);
        assert_eq!(c.step(ROOM, &shape(), &[], true, t), Next::Never);
        assert_eq!(c.pose(ROOM, &shape()), None);
    }

    #[test]
    fn every_pet_of_every_size_sits_beside_the_pointer_never_under_it_and_stays_in_the_window() {
        let room = Size::new(900.0, 560.0);
        let spots = [Point::new(450.0, 280.0), Point::new(0.0, 0.0), Point::new(899.0, 559.0), Point::new(880.0, 10.0), Point::new(10.0, 550.0), Point::new(450.0, -40.0)];
        for kind in Kind::ALL {
            for (size, distance) in (0..3).flat_map(|s| (0..3).map(move |d| (s, d))) {
                let shape = Choice { kind, size, speed: 1, distance, scale: 1.25 }.shape();
                for p in spots {
                    let at = spot(p, p, room, &shape);
                    let which = (kind.id(), size, distance, p, at);
                    assert!(!covering(at, p, &shape), "{which:?}");
                    assert_eq!(at, kept(at, room, &shape), "{which:?}");
                    assert!(at.x - shape.body.width / 2.0 >= 0.0 && at.x + shape.body.width / 2.0 <= room.width, "{which:?}");
                    assert!(at.y - shape.body.height >= 0.0 && at.y <= room.height, "{which:?}");
                }
            }
        }
    }

    #[test]
    fn an_art_pixel_is_a_whole_number_of_screen_pixels() {
        for scale in [0.6, 0.75, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            for size in 0..3 {
                let device = art_pixel(size, scale) * scale;
                assert!((device - device.round()).abs() < 0.001 && device.round() >= 1.0, "{size} {scale} {device}");
            }
            assert!(art_pixel(0, scale) <= art_pixel(1, scale) && art_pixel(1, scale) <= art_pixel(2, scale));
        }
        assert_eq!(art_pixel(1, 1.0), PIXEL[1]);
        // The widest sitting dog stays inside its tile at any scale.
        let widest = Kind::ALL.iter().map(|k| k.art().sit.1).max().unwrap() as f32;
        for scale in [0.6, 1.0, 1.25, 1.5, 2.2] {
            assert!(widest * whole_pixels(TILE_PIXEL, scale) <= TILE - 2.0 * stroke_width(), "{scale}");
        }
        // A third size up from 3.3 screen pixels: 3 of them, never 3.3.
        assert!((art_pixel(1, 1.1) * 1.1 - 3.0).abs() < 0.001);
    }

    #[test]
    fn arrived_it_stands_idle_for_a_moment_then_sits_still_and_asks_for_no_frames_till_it_lies_down() {
        let t = Instant::now();
        let mut c = Creature::new(t);
        c.pointer(Some(Point::new(450.0, 300.0)), t);
        assert_eq!(c.step(ROOM, &shape(), &[], false, t), Next::At(t + IDLE_FRAME));
        assert_eq!(pose(&c).anim, Anim::Idle);
        c.step(ROOM, &shape(), &[], false, t + IDLE_FRAME);
        assert_eq!(pose(&c).frame, 1);
        let later = t + ms(3_000);
        assert_eq!(c.step(ROOM, &shape(), &[], false, later), Next::At(t + REST));
        assert_eq!((c.mode(), pose(&c).anim), (Mode::Sit, Anim::Sit));
    }

    #[test]
    fn it_walks_when_a_little_away_and_runs_when_far_no_faster_than_its_speed() {
        let (mut c, t) = seen(Point::new(100.0, 300.0));
        let from = pose(&c).at;
        c.pointer(Some(Point::new(330.0, 300.0)), t);
        assert_eq!(c.step(ROOM, &shape(), &[], false, t + ms(5_000)), Next::Frame);
        assert_eq!((c.mode(), pose(&c).anim, pose(&c).left), (Mode::Walk, Anim::Walk, false));
        let moved = pose(&c).at.distance(from);
        assert!(moved > 0.0 && moved <= WALK * MAX_STEP.as_secs_f32() + 0.01, "{moved}");
        c.pointer(Some(Point::new(800.0, 300.0)), t + ms(5_000));
        c.step(ROOM, &shape(), &[], false, t + ms(5_016));
        assert_eq!((c.mode(), pose(&c).anim), (Mode::Run, Anim::Run));
        walk(&mut c, false, t + ms(5_016));
        let at = pose(&c).at;
        assert_eq!(c.mode(), Mode::Sit);
        assert_eq!((at.x - 800.0).abs(), shape().body.width / 2.0 + shape().gap);
        // It looks at the pointer.
        assert_eq!(pose(&c).left, 800.0 < at.x);
    }

    #[test]
    fn going_left_it_is_mirrored() {
        let (mut c, t) = seen(Point::new(800.0, 300.0));
        c.pointer(Some(Point::new(100.0, 300.0)), t);
        c.step(ROOM, &shape(), &[], false, t + ms(16));
        assert!(pose(&c).left);
    }

    #[test]
    fn a_nudge_disturbs_nothing_and_a_pointer_on_it_moves_it_aside() {
        let (mut c, t) = seen(Point::new(450.0, 300.0));
        let at = pose(&c).at;
        c.pointer(Some(Point::new(455.0, 300.0)), t);
        assert!(!c.disturbed(ROOM, &shape()));
        assert!(matches!(c.step(ROOM, &shape(), &[], false, t + ms(16)), Next::At(_)));
        assert_eq!(pose(&c).at, at);
        let over = Point::new(at.x - 4.0, at.y - 20.0);
        c.pointer(Some(over), t + ms(20));
        assert!(c.disturbed(ROOM, &shape()));
        assert_eq!(c.step(ROOM, &shape(), &[], false, t + ms(32)), Next::Frame);
        walk(&mut c, false, t + ms(32));
        assert!(!covering(pose(&c).at, over, &shape()));
    }

    #[test]
    fn resting_it_lies_down_then_sleeps_and_moving_the_pointer_wakes_it_with_a_stretch() {
        let p = Point::new(450.0, 300.0);
        let (mut c, t) = seen(p);
        let lie = t + REST;
        assert_eq!(c.step(ROOM, &shape(), &[], false, lie), Next::At(lie + LIE_FRAME));
        assert_eq!((c.mode(), pose(&c).anim, pose(&c).frame), (Mode::Lie, Anim::Lie, 0));
        let asleep = lie + ms(2_000);
        assert_eq!(c.step(ROOM, &shape(), &[], false, asleep), Next::Never);
        assert_eq!((c.mode(), pose(&c).anim), (Mode::Sleep, Anim::Sleep));
        // Told the same place again (a redraw, not a movement): still asleep.
        c.pointer(Some(p), asleep + ms(10));
        assert!(!c.disturbed(ROOM, &shape()));
        assert_eq!(c.step(ROOM, &shape(), &[], false, asleep + ms(20)), Next::Never);
        c.pointer(Some(Point::new(455.0, 300.0)), asleep + ms(30));
        assert!(c.disturbed(ROOM, &shape()));
        let woke = asleep + ms(40);
        assert_eq!(c.step(ROOM, &shape(), &[], false, woke), Next::At(woke + STRETCH_FRAME));
        assert_eq!((c.mode(), pose(&c).anim), (Mode::Stretch, Anim::Stretch));
        c.step(ROOM, &shape(), &[], false, woke + ms(3_000));
        assert_eq!((c.mode(), pose(&c).anim), (Mode::Sit, Anim::Sit));
    }

    #[test]
    fn moving_the_pointer_while_it_lies_down_gets_it_up() {
        let (mut c, t) = seen(Point::new(450.0, 300.0));
        c.step(ROOM, &shape(), &[], false, t + REST);
        c.pointer(Some(Point::new(455.0, 300.0)), t + REST + ms(100));
        assert!(c.disturbed(ROOM, &shape()));
        c.step(ROOM, &shape(), &[], false, t + REST + ms(116));
        assert_eq!((c.mode(), pose(&c).anim), (Mode::Sit, Anim::Sit));
    }

    #[test]
    fn while_music_plays_it_stays_awake_and_calls_now_and_then_and_music_wakes_it() {
        let (mut c, t) = seen(Point::new(450.0, 300.0));
        let start = t + ms(100);
        let Next::At(call) = c.step(ROOM, &shape(), &[], true, start) else { panic!("no timer") };
        assert_eq!(call, c.called + CALL_EVERY);
        let now = start + REST * 3;
        assert_eq!(c.step(ROOM, &shape(), &[], true, now), Next::At(now + CALL_FRAME));
        assert_eq!((c.mode(), pose(&c).anim), (Mode::Call, Anim::Call));
        let done = now + ms(3_000);
        assert_eq!(c.step(ROOM, &shape(), &[], true, done), Next::At(done + CALL_EVERY));
        assert_eq!(pose(&c).anim, Anim::Sit);
        // The quiet is counted from when the music stops.
        assert_eq!(c.step(ROOM, &shape(), &[], false, done + ms(16)), Next::At(done + ms(16) + REST));
        c.step(ROOM, &shape(), &[], false, done + ms(16) + REST);
        assert_eq!(c.step(ROOM, &shape(), &[], false, done + REST + ms(2_000)), Next::Never);
        assert_eq!(c.mode(), Mode::Sleep);
        assert!(matches!(c.step(ROOM, &shape(), &[], true, done + REST + ms(3_000)), Next::At(_)));
        assert_eq!(c.mode(), Mode::Stretch);
    }

    #[test]
    fn with_the_pointer_gone_it_stops_where_it_is() {
        let (mut c, t) = seen(Point::new(100.0, 300.0));
        c.pointer(Some(Point::new(800.0, 300.0)), t);
        c.step(ROOM, &shape(), &[], false, t + ms(16));
        let at = pose(&c).at;
        c.pointer(None, t + ms(20));
        walk(&mut c, false, t + ms(20));
        assert_eq!(pose(&c).at, at);
        assert_eq!(c.mode(), Mode::Sit);
    }

    /// Frames of 16 ms for `secs` seconds; where it was last.
    fn live(c: &mut Creature, perches: &[Point], mut now: Instant, secs: u64, mut each: impl FnMut(&Creature, Instant)) -> Instant {
        for _ in 0..secs * 62 {
            now += ms(16);
            c.step(ROOM, &shape(), perches, true, now);
            each(c, now);
        }
        now
    }

    fn corners() -> Vec<Point> {
        // The queue's top corners, in a 900 wide window, and the page's (which is too far left to count).
        let choice = Choice { kind: Kind::CatGinger, size: 1, speed: 1, distance: 1, scale: 1.0 };
        perches(choice, 900.0, &[Rectangle::new(Point::new(200.0, 0.0), Size::new(400.0, 500.0)), Rectangle::new(Point::new(640.0, 0.0), Size::new(260.0, 500.0))])
    }

    #[test]
    fn only_the_widgets_far_to_the_right_have_corners_to_sit_on() {
        let spots = corners();
        assert_eq!(spots.len(), 2);
        assert!(spots.iter().all(|s| s.x > 640.0 && s.x < 900.0 && s.y == 0.0), "{spots:?}");
        assert!(spots[0].x < spots[1].x);
        let choice = Choice { kind: Kind::CatGinger, size: 1, speed: 1, distance: 1, scale: 1.0 };
        assert!(perches(choice, 900.0, &[Rectangle::new(Point::new(620.0, 0.0), Size::new(280.0, 500.0))]).is_empty(), "620 is under 70% of 900 (630)");
        // A widget too narrow for two corners has one place, in its middle.
        assert_eq!(perches(choice, 900.0, &[Rectangle::new(Point::new(700.0, 0.0), Size::new(100.0, 500.0))]), vec![Point::new(750.0, 0.0)]);
    }

    #[test]
    fn without_perches_it_only_ever_keeps_by_the_pointer() {
        let (mut c, t) = seen(Point::new(300.0, 300.0));
        live(&mut c, &[], t, 300, |c, _| assert!(matches!(c.focus, Focus::Pointer)));
    }

    #[test]
    fn now_and_then_it_sits_on_a_corner_and_then_goes_back_to_the_pointer() {
        let perches = corners();
        let (mut c, t) = seen(Point::new(300.0, 300.0));
        let (mut perched, mut followed_after, mut on_corner) = (false, false, false);
        live(&mut c, &perches, t, 900, |c, _| {
            match c.focus {
                Focus::Perch(here) => {
                    perched = true;
                    assert!(perches.contains(&here));
                    if let Some(pose) = c.pose(ROOM, &shape()) {
                        on_corner |= pose.at.distance(kept(here, ROOM, &shape())) <= PERCH_EXACT;
                    }
                }
                Focus::Pointer => followed_after |= perched,
            }
        });
        assert!(perched && followed_after && on_corner, "{perched} {followed_after} {on_corner}");
    }

    #[test]
    fn on_a_corner_the_pointer_does_not_pull_it_away() {
        let perches = corners();
        let (mut c, t) = seen(Point::new(300.0, 300.0));
        let mut now = t;
        // Until it has chosen a corner.
        for _ in 0..40_000 {
            now += ms(16);
            c.step(ROOM, &shape(), &perches, true, now);
            if matches!(c.focus, Focus::Perch(_)) {
                break;
            }
        }
        let Focus::Perch(here) = c.focus else { panic!("never perched") };
        let until = c.mood_until;
        while now + ms(200) < until {
            now += ms(16);
            c.pointer(Some(Point::new(100.0 + (now.elapsed().as_nanos() % 7) as f32, 300.0)), now);
            c.step(ROOM, &shape(), &perches, true, now);
        }
        assert_eq!(c.focus, Focus::Perch(here));
    }

    #[test]
    fn while_it_sits_on_a_corner_it_asks_for_no_frames_before_its_next_mood() {
        let perches = corners();
        let (mut c, t) = seen(Point::new(300.0, 300.0));
        let mut now = t;
        for _ in 0..40_000 {
            now += ms(16);
            c.step(ROOM, &shape(), &perches, false, now);
            if matches!(c.focus, Focus::Perch(_)) && c.mode == Mode::Sit {
                break;
            }
        }
        // Settled: the only thing it asks for is a time, never every frame.
        let mut asked = 0;
        for _ in 0..200 {
            now += ms(16);
            if c.step(ROOM, &shape(), &perches, false, now) == Next::Frame {
                asked += 1;
            }
        }
        assert!(asked < 150, "{asked}");
    }
}
