use std::time::Instant;

use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Renderer as _, Shell, Widget};
use iced::widget::button::{primary, StyleFn, DEFAULT_PADDING};
use iced::{border, gradient, touch, window, Background, Border, Color, Element, Event, Length, Padding, Point, Radians, Rectangle, Renderer, Shadow, Size, Theme, Transformation, Vector};

use super::{Curve, Tween, BUTTON, PRESS_SCALE};
use crate::ui::palette::{luminance, pal, Palette};
use crate::ui::theme::{stroke, tint};

pub use iced::widget::button::{Status, Style};

/// `content` as a button: iced's own, with washes, words and frames that fade between its states.
pub fn button<'a, M>(content: impl Into<Element<'a, M>>) -> Button<'a, M> {
    let content = content.into();
    let size = content.as_widget().size_hint();
    Button {
        content,
        on_press: None,
        width: size.width.fluid(),
        height: size.height.fluid(),
        padding: DEFAULT_PADDING,
        clip: false,
        link: false,
        feel: Feel::Flat,
        style: Box::new(primary),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Feel {
    /// A row, a tile, a card, a link: it does not give way and catches no light.
    Flat,
    /// A control: it gives way while pressed.
    Press,
    /// A control with a surface: it gives way, and catches the light along its top.
    Raised,
}

pub struct Button<'a, Message> {
    content: Element<'a, Message>,
    on_press: Option<OnPress<'a, Message>>,
    width: Length,
    height: Length,
    padding: Padding,
    clip: bool,
    link: bool,
    feel: Feel,
    style: StyleFn<'a, Theme>,
}

enum OnPress<'a, Message> {
    Direct(Message),
    Closure(Box<dyn Fn() -> Message + 'a>),
}

impl<Message: Clone> OnPress<'_, Message> {
    fn get(&self) -> Message {
        match self {
            OnPress::Direct(message) => message.clone(),
            OnPress::Closure(f) => f(),
        }
    }
}

impl<'a, Message> Button<'a, Message> {
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    pub fn padding<P: Into<Padding>>(mut self, padding: P) -> Self {
        self.padding = padding.into();
        self
    }

    /// Without one of the `on_press` calls the button is disabled.
    pub fn on_press(mut self, on_press: Message) -> Self {
        self.on_press = Some(OnPress::Direct(on_press));
        self
    }

    /// `on_press` with a message that is only made when the button is pressed.
    pub fn on_press_with(mut self, on_press: impl Fn() -> Message + 'a) -> Self {
        self.on_press = Some(OnPress::Closure(Box::new(on_press)));
        self
    }

    pub fn on_press_maybe(mut self, on_press: Option<Message>) -> Self {
        self.on_press = on_press.map(OnPress::Direct);
        self
    }

    /// A link or a tab is not a button: no pointer light over it.
    pub fn link(mut self) -> Self {
        self.link = true;
        self
    }

    /// A control (an icon button, a quiet button): it is a touch smaller while pressed.
    pub fn tactile(mut self) -> Self {
        self.feel = Feel::Press;
        self
    }

    /// A control with a surface (primary, secondary, toggle): as `tactile`, with the light on its top.
    pub fn raised(mut self) -> Self {
        self.feel = Feel::Raised;
        self
    }

    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    #[must_use]
    pub fn style(mut self, style: impl Fn(&Theme, Status) -> Style + 'a) -> Self {
        self.style = Box::new(style);
        self
    }

    fn status(&self, is_pressed: bool, bounds: Rectangle, cursor: mouse::Cursor) -> Status {
        if self.on_press.is_none() {
            Status::Disabled
        } else if !cursor.is_over(bounds) {
            Status::Active
        } else if is_pressed {
            Status::Pressed
        } else {
            Status::Hovered
        }
    }
}

#[derive(Default)]
struct State {
    is_pressed: bool,
    /// Whether the pointer light reached this button when it was last looked at.
    lit: bool,
    /// None until the first frame: a new button shows its state without fading into it.
    look: Option<Look>,
    /// How far the button has given way (1 pressed, 0 at rest): down at once, back on `BUTTON`.
    press: Option<Tween>,
}

/// What the button looks like: on its way from one style to another. It follows the style, not only the state, so a
/// button the app switches on (a toggle, a filter chip, a new accent) fades too.
#[derive(Clone, Copy, Debug)]
struct Look {
    /// What was on screen when the style last changed, and the style it is heading for.
    from: Style,
    to: Style,
    /// 0 at `from`, 1 at `to`.
    tween: Tween,
    /// The state, the place and the time of the last frame.
    status: Status,
    at: Point,
    now: Instant,
    /// The theme the styles were made in: a change of theme is instant, not a fade.
    palette: Palette,
}

impl Look {
    fn resting(palette: Palette, style: Style, status: Status, at: Point, now: Instant) -> Self {
        Look { from: style, to: style, tween: Tween::at(1.0), status, at, now, palette }
    }

    /// A frame: the button is at `at`, in the state `status`, and its style for that state is `target`. `on` is the
    /// Animations switch.
    fn see(&mut self, on: bool, palette: Palette, status: Status, target: Style, at: Point, now: Instant) {
        if !on || palette != self.palette || snaps(self.at, at, self.status, status) {
            *self = Look::resting(palette, target, status, at, now);
            return;
        }
        if target != self.to {
            // From what is on screen, so turning round or changing course never jumps. A target that changes at every
            // frame (the accent crossfade) is closed in on frame by frame.
            self.from = mix(self.from, self.to, self.tween.value_if(on, now));
            self.to = target;
            self.tween = Tween::at(0.0);
            // The pointer's changes take the button curve. A colour that moves by itself (the accent crossfade) restarts the
            // fade at every frame, and that curve starts too slowly to keep up with it.
            let curve = if status == self.status { Curve::Out } else { Curve::Standard };
            self.tween.go_if(on, 1.0, now, BUTTON, curve);
        }
        self.status = status;
        self.at = at;
        self.now = now;
    }

    /// The style on screen while a fade runs at the last frame; None at rest, when no more frames are needed.
    fn fading(&self, on: bool) -> Option<Style> {
        (self.from != self.to && self.tween.running_if(on, self.now)).then(|| mix(self.from, self.to, self.tween.value_if(on, self.now)))
    }
}

/// Whether the new style is shown at once: a press or a button switching off answers immediately, and a button that
/// has moved (a slide, something appearing above it) must not take its old shading along. It sees only the place: a
/// list of equal rows that loses one keeps its places, so there the rest of a fade stays in its slot.
fn snaps(was: Point, is: Point, from: Status, to: Status) -> bool {
    was != is || (from != to && matches!(to, Status::Pressed | Status::Disabled))
}

/// The style a part of the way (0 to 1) from `a` to `b`.
pub fn mix(a: Style, b: Style, t: f32) -> Style {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    Style {
        background: wash(a.background, b.background, t),
        text_color: colour(a.text_color, b.text_color, t),
        border: frame(a.border, b.border, t),
        shadow: Shadow {
            color: colour(a.shadow.color, b.shadow.color, t),
            offset: Vector::new(between(a.shadow.offset.x, b.shadow.offset.x, t), between(a.shadow.offset.y, b.shadow.offset.y, t)),
            blur_radius: between(a.shadow.blur_radius, b.shadow.blur_radius, t),
        },
        snap: b.snap,
    }
}

pub(super) fn between(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Blended with the alpha multiplied in, so fading to or from nothing keeps the colour (no grey half-way).
pub(super) fn colour(a: Color, b: Color, t: f32) -> Color {
    let alpha = between(a.a, b.a, t);
    if alpha <= 0.0 {
        return Color { a: 0.0, ..b };
    }
    let channel = |x: f32, y: f32| between(x * a.a, y * b.a, t) / alpha;
    Color { r: channel(a.r, b.r), g: channel(a.g, b.g), b: channel(a.b, b.b), a: alpha }
}

pub(super) fn wash(a: Option<Background>, b: Option<Background>, t: f32) -> Option<Background> {
    let plain = |background: Option<Background>| match background {
        None => Some(Color::TRANSPARENT),
        Some(Background::Color(color)) => Some(color),
        Some(Background::Gradient(_)) => None,
    };
    match (a, b, plain(a), plain(b)) {
        (None, None, ..) => None,
        (_, _, Some(from), Some(to)) => Some(Background::Color(colour(from, to, t))),
        // A gradient cannot be blended: it changes half-way.
        _ if t < 0.5 => a,
        _ => b,
    }
}

fn frame(a: Border, b: Border, t: f32) -> Border {
    // A side with no frame has nothing to blend from: the other's line fades in or out at its own width.
    let (width, from, to) = if a.width == 0.0 {
        (b.width, Color::TRANSPARENT, b.color)
    } else if b.width == 0.0 {
        (a.width, a.color, Color::TRANSPARENT)
    } else {
        (between(a.width, b.width, t), a.color, b.color)
    };
    let (r, s) = (a.radius, b.radius);
    let radius = border::Radius {
        top_left: between(r.top_left, s.top_left, t),
        top_right: between(r.top_right, s.top_right, t),
        bottom_right: between(r.bottom_right, s.bottom_right, t),
        bottom_left: between(r.bottom_left, s.bottom_left, t),
    };
    Border { color: colour(from, to, t), width, radius }
}

impl<'a, Message> Widget<Message, Theme, Renderer> for Button<'a, Message>
where
    Message: 'a + Clone,
{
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
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size { width: self.width, height: self.height }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::padded(limits, self.width, self.height, self.padding, |limits| {
            self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
        })
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            self.content.as_widget_mut().operate(&mut tree.children[0], layout.children().next().unwrap(), renderer, operation);
        });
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
        // The pointer light follows the pointer, so the button asks for the window to be drawn again as it moves in
        // reach: no update of the program, and nothing else in the small window would draw it.
        if super::light::enabled() && matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) | Event::Window(window::Event::RedrawRequested(_))) {
            let pointer = cursor.position().filter(|_| self.on_press.is_some() && !self.link);
            let again = super::light::relight(&mut tree.state.downcast_mut::<State>().lit, layout.bounds(), pointer);
            // What is being drawn now only has to be remembered.
            if again && matches!(event, Event::Mouse(_)) {
                shell.request_redraw();
            }
        }

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        if shell.is_event_captured() {
            return;
        }

        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) | Event::Touch(touch::Event::FingerPressed { .. }) => {
                if self.on_press.is_some() && cursor.is_over(bounds) {
                    tree.state.downcast_mut::<State>().is_pressed = true;
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Touch(touch::Event::FingerLifted { .. }) => {
                if let Some(on_press) = &self.on_press {
                    let state = tree.state.downcast_mut::<State>();
                    if state.is_pressed {
                        state.is_pressed = false;
                        if cursor.is_over(bounds) {
                            shell.publish(on_press.get());
                        }
                        shell.capture_event();
                    }
                }
            }
            Event::Touch(touch::Event::FingerLost { .. }) => {
                tree.state.downcast_mut::<State>().is_pressed = false;
            }
            _ => {}
        }

        let state = tree.state.downcast_mut::<State>();
        let status = self.status(state.is_pressed, bounds, cursor);

        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            // There is no theme here, only in `draw`. The app's style functions ignore it (they read its own palette),
            // so any theme gives the style that will be drawn.
            let target = (self.style)(&Theme::Dark, status);
            let at = bounds.position();
            let on = super::enabled();
            let palette = pal();
            let look = state.look.get_or_insert_with(|| Look::resting(palette, target, status, at, *now));
            look.see(on, palette, status, target, at, *now);
            if look.fading(on).is_some() {
                shell.request_redraw();
            }
            if self.feel != Feel::Flat && give(&mut state.press, on, status, *now) {
                shell.request_redraw();
            }
        } else if state.look.is_some_and(|look| look.status != status) {
            shell.request_redraw();
        }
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
        let bounds = layout.bounds();
        let content_layout = layout.children().next().unwrap();
        let style = match tree.state.downcast_ref::<State>().look {
            None => (self.style)(theme, Status::Disabled),
            Some(look) => look.fading(super::enabled()).unwrap_or_else(|| (self.style)(theme, look.status)),
        };

        let state = tree.state.downcast_ref::<State>();
        let status = state.look.map_or(Status::Disabled, |look| look.status);
        let scale = scale(state.press, self.feel, super::enabled(), state.look.map(|look| look.now));
        let face = |renderer: &mut Renderer| {
            if style.background.is_some() || style.border.width > 0.0 || style.shadow.color.a > 0.0 {
                renderer.fill_quad(
                    // Not snapped to the pixel grid while it is giving way, so that it does not jump by whole pixels.
                    renderer::Quad { bounds, border: style.border, shadow: style.shadow, snap: style.snap && scale >= 1.0 },
                    style.background.unwrap_or(Background::Color(Color::TRANSPARENT)),
                );
            }

            if self.feel == Feel::Raised && style.background.is_some() && matches!(status, Status::Active | Status::Hovered) {
                let palette = pal();
                // Heavy borders and "no gradients" are flat looks: they stay flat.
                if palette.gradients && palette.frame <= stroke::HAIRLINE {
                    let pale = match style.background {
                        Some(Background::Color(fill)) => pale(fill, palette.bg_base),
                        _ => palette.light,
                    };
                    sheen(renderer, bounds, style.border, pale);
                }
            }

            let content_viewport = if self.clip { bounds.intersection(viewport).unwrap_or(*viewport) } else { *viewport };

            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                &renderer::Style { text_color: style.text_color },
                content_layout,
                cursor,
                &content_viewport,
            );

            // The pointer light, over everything the button holds. A covered pointer (a menu, a dialog) has no position.
            if super::light::enabled() && self.on_press.is_some() && !self.link {
                if let Some(pointer) = super::light::pointer(cursor).filter(|&pointer| super::light::near(bounds, pointer)) {
                    super::light::draw(renderer, bounds, viewport, style.border.radius, pointer, super::light::colour());
                }
            }
        };
        if scale < 1.0 {
            let centre = bounds.center();
            renderer.with_transformation(Transformation::translate(centre.x, centre.y) * Transformation::scale(scale) * Transformation::translate(-centre.x, -centre.y), face);
        } else {
            face(renderer);
        }
    }

    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) && self.on_press.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout.children().next().unwrap(), renderer, viewport, translation)
    }
}

impl<'a, Message: Clone + 'a> From<Button<'a, Message>> for Element<'a, Message> {
    fn from(button: Button<'a, Message>) -> Self {
        Element::new(button)
    }
}

/// Follows the press: all the way down the moment it is pressed, back on `motion::BUTTON`. True while frames are needed.
fn give(press: &mut Option<Tween>, on: bool, status: Status, now: Instant) -> bool {
    if status == Status::Pressed {
        *press = Some(Tween::at(1.0));
        return false;
    }
    let Some(tween) = press else { return false };
    tween.go_if(on, 0.0, now, BUTTON, Curve::Standard);
    tween.running(now)
}

/// The size a button is drawn at: its own, or `PRESS_SCALE` while it has given way. With Animations off it keeps its size.
fn scale(press: Option<Tween>, feel: Feel, on: bool, now: Option<Instant>) -> f32 {
    match (press, now) {
        (Some(press), Some(now)) if on && feel != Feel::Flat => 1.0 - (1.0 - PRESS_SCALE) * press.value(now),
        _ => 1.0,
    }
}

/// Whether a button's fill is pale as it lies on `under`: a pale one takes a brighter line of light and hardly any
/// shade. It goes by the fill, not the theme, so a strong accent button in a light theme does not turn glossy.
fn pale(fill: Color, under: Color) -> bool {
    luminance(crate::theme::layer(fill, under)) > tint::SHEEN_PALE
}

/// `fill` with a raised button's light already mixed into it: for a picture of a button drawn without one (the theme
/// studio's preview). `under` is what the button lies on.
pub fn lit(fill: Color, under: Color) -> Background {
    let (top, shade) = if pale(fill, under) { (tint::SHEEN_TOP_LIGHT, tint::SHEEN_SHADE_LIGHT) } else { (tint::SHEEN_TOP, tint::SHEEN_SHADE) };
    let over = |a: f32, c: Color| crate::theme::layer(Color { a, ..c }, fill);
    let fall = gradient::Linear::new(Radians(std::f32::consts::PI)).add_stop(0.0, over(top, Color::WHITE)).add_stop(0.5, fill).add_stop(1.0, over(shade, Color::BLACK));
    Background::Gradient(fall.into())
}

/// The light on a raised button, inside its hairline: a bright line along the top, a little light under it and a little
/// shade at the foot.
fn sheen(renderer: &mut Renderer, bounds: Rectangle, frame: Border, pale: bool) {
    let inside = bounds.shrink(frame.width);
    if inside.height <= stroke::HAIRLINE || inside.width <= 0.0 {
        return;
    }
    let (line, top, shade) = if pale {
        (tint::SHEEN_LINE_LIGHT, tint::SHEEN_TOP_LIGHT, tint::SHEEN_SHADE_LIGHT)
    } else {
        (tint::SHEEN_LINE, tint::SHEEN_TOP, tint::SHEEN_SHADE)
    };
    let white = |a: f32| Color { a, ..Color::WHITE };
    let black = |a: f32| Color { a, ..Color::BLACK };
    let at = stroke::HAIRLINE / inside.height;
    // Top to bottom.
    let fall = gradient::Linear::new(Radians(std::f32::consts::PI))
        .add_stop(0.0, white(line))
        .add_stop(at, white(line))
        .add_stop((at + f32::EPSILON * 8.0).min(0.5), white(top))
        .add_stop(0.5, white(0.0))
        .add_stop(0.501, black(0.0))
        .add_stop(1.0, black(shade));
    let inner = |r: f32| (r - frame.width).max(0.0);
    let r = frame.radius;
    let radius = border::Radius { top_left: inner(r.top_left), top_right: inner(r.top_right), bottom_right: inner(r.bottom_right), bottom_left: inner(r.bottom_left) };
    renderer.fill_quad(renderer::Quad { bounds: inside, border: Border { radius, ..Border::default() }, ..renderer::Quad::default() }, Background::Gradient(fall.into()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::palette::VIZAMBA;
    use std::time::Duration;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    fn same(a: Color, b: Color) -> bool {
        close(a.r, b.r) && close(a.g, b.g) && close(a.b, b.b) && close(a.a, b.a)
    }

    #[test]
    fn a_wash_fades_in_from_nothing() {
        let wash = Color::from_rgba(0.8, 0.3, 0.9, 0.4);
        let a = Style { background: None, ..Style::default() };
        let b = Style { background: Some(wash.into()), ..Style::default() };
        let Some(Background::Color(half)) = mix(a, b, 0.5).background else { panic!("no wash half-way") };
        assert!(same(half, Color { a: 0.2, ..wash }), "{half:?}");
        let Some(Background::Color(back)) = mix(b, a, 0.5).background else { panic!("no wash on the way out") };
        assert!(same(back, half), "{back:?}");
    }

    #[test]
    fn words_and_frame_blend() {
        let mut a = Style { text_color: Color::BLACK, ..Style::default() };
        a.border.width = 1.0;
        a.border.color = Color::from_rgb(0.2, 0.0, 0.4);
        let mut b = Style { text_color: Color::WHITE, ..Style::default() };
        b.border.width = 1.0;
        b.border.color = Color::from_rgb(0.6, 1.0, 0.0);
        let half = mix(a, b, 0.5);
        assert!(same(half.text_color, Color::from_rgb(0.5, 0.5, 0.5)));
        assert!(same(half.border.color, Color::from_rgb(0.4, 0.5, 0.2)));
    }

    #[test]
    fn a_frame_that_appears_fades_in_at_its_own_width() {
        let a = Style::default();
        let mut b = Style::default();
        b.border.width = 2.0;
        b.border.color = Color::from_rgb(1.0, 0.5, 0.0);
        let half = mix(a, b, 0.5);
        assert_eq!(half.border.width, 2.0);
        assert!(same(half.border.color, Color::from_rgba(1.0, 0.5, 0.0, 0.5)), "{:?}", half.border.color);
    }

    #[test]
    fn ends_are_exact() {
        let a = Style { background: None, text_color: Color::from_rgb(0.1, 0.2, 0.3), ..Style::default() };
        let mut b = Style { background: Some(Color::from_rgba(0.7, 0.1, 0.3, 0.3).into()), text_color: Color::from_rgb(0.9, 0.7, 0.1), ..Style::default() };
        b.border.width = 1.0;
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Words in a grey of this much, standing for a whole style.
    fn grey(level: f32) -> Style {
        Style { text_color: Color::from_rgb(level, level, level), ..Style::default() }
    }

    fn level(style: Style) -> f32 {
        style.text_color.r
    }

    /// A style function like the app's: every state has its own look.
    fn look_of(status: Status) -> Style {
        match status {
            Status::Active => grey(0.0),
            Status::Hovered => grey(0.4),
            Status::Pressed => grey(1.0),
            Status::Disabled => grey(0.2),
        }
    }

    /// A button that has been drawn once, at rest.
    fn resting(status: Status) -> (Look, Instant) {
        let t0 = Instant::now();
        (Look::resting(VIZAMBA, look_of(status), status, Point::ORIGIN, t0), t0)
    }

    fn frame(look: &mut Look, status: Status, now: Instant) {
        look.see(true, VIZAMBA, status, look_of(status), Point::ORIGIN, now);
    }

    /// What is on screen at `now`, in a button whose state is `status`.
    fn shown(look: &Look, now: Instant) -> f32 {
        let later = Look { now, ..*look };
        level(later.fading(true).unwrap_or(look_of(look.status)))
    }

    #[test]
    fn the_first_frame_does_not_fade() {
        let (look, _) = resting(Status::Hovered);
        assert_eq!(look.to, look_of(Status::Hovered));
        assert_eq!(look.fading(true), None);
    }

    #[test]
    fn the_pointer_fades_in_and_out() {
        let (mut look, t0) = resting(Status::Active);
        frame(&mut look, Status::Hovered, t0);
        assert_eq!(shown(&look, t0), 0.0);
        let half = shown(&look, t0 + BUTTON / 2);
        assert!(half > 0.0 && half < 0.4, "{half}");
        assert_eq!(look.status, Status::Hovered);
        assert_eq!(shown(&look, t0 + BUTTON), 0.4);
        let later = t0 + ms(1000);
        frame(&mut look, Status::Active, later);
        assert!(close(shown(&look, later), 0.4));
        assert!(shown(&look, later + BUTTON / 2) < 0.4);
        assert_eq!(shown(&look, later + BUTTON), 0.0);
    }

    #[test]
    fn turning_round_mid_way_starts_from_what_is_shown() {
        let (mut look, t0) = resting(Status::Active);
        frame(&mut look, Status::Hovered, t0);
        let turn = t0 + ms(30);
        let before = shown(&look, turn);
        assert!(before > 0.0 && before < 0.4);
        frame(&mut look, Status::Active, turn);
        assert!(close(shown(&look, turn), before));
        assert_eq!(shown(&look, turn + BUTTON), 0.0);
    }

    #[test]
    fn a_press_is_at_once_and_its_release_fades() {
        let (mut look, t0) = resting(Status::Hovered);
        frame(&mut look, Status::Pressed, t0);
        assert_eq!(look.fading(true), None);
        assert_eq!(shown(&look, t0), 1.0);
        let up = t0 + ms(80);
        frame(&mut look, Status::Hovered, up);
        assert_eq!(shown(&look, up), 1.0);
        let half = shown(&look, up + BUTTON / 2);
        assert!(half > 0.4 && half < 1.0, "{half}");
    }

    #[test]
    fn disabled_is_at_once() {
        let (mut look, t0) = resting(Status::Active);
        frame(&mut look, Status::Disabled, t0);
        assert_eq!(look.fading(true), None);
        assert_eq!(shown(&look, t0), 0.2);
    }

    #[test]
    fn a_toggle_that_flips_fades() {
        let (mut look, t0) = resting(Status::Active);
        // Same state, another style: the app switched the button on.
        look.see(true, VIZAMBA, Status::Active, grey(0.8), Point::ORIGIN, t0);
        let half = Look { now: t0 + BUTTON / 2, ..look }.fading(true).map(level);
        assert!(half.is_some_and(|l| l > 0.0 && l < 0.8), "{half:?}");
        assert_eq!(Look { now: t0 + BUTTON, ..look }.fading(true), None);
        // Seeing the same style again does not start over.
        look.see(true, VIZAMBA, Status::Active, grey(0.8), Point::ORIGIN, t0 + BUTTON / 2);
        assert_eq!(Look { now: t0 + BUTTON, ..look }.fading(true), None);
    }

    #[test]
    fn it_follows_a_colour_that_keeps_changing() {
        let (mut look, t0) = resting(Status::Active);
        // The accent on its way to the next song's: a new style at every frame for 800 ms.
        let mut last = 0.0;
        for n in 1..=50u64 {
            let now = t0 + ms(16 * n);
            let target = n as f32 / 50.0;
            look.see(true, VIZAMBA, Status::Active, grey(target), Point::ORIGIN, now);
            let seen = level(look.fading(true).expect("on its way"));
            assert!(n == 1 || seen > last, "stuck at frame {n}: {seen}");
            // Never more than a few frames' worth behind.
            assert!(target - seen < 0.1, "frame {n}: {seen} for {target}");
            last = seen;
        }
        // The target stands still: it arrives, and no more frames are asked for.
        let end = t0 + ms(16 * 50) + BUTTON;
        look.see(true, VIZAMBA, Status::Active, grey(1.0), Point::ORIGIN, end);
        assert_eq!(look.fading(true), None);
    }

    #[test]
    fn a_moved_button_does_not_keep_its_shading() {
        let here = Point::new(0.0, 40.0);
        let there = Point::new(0.0, 80.0);
        assert!(!snaps(here, here, Status::Active, Status::Hovered));
        assert!(snaps(here, there, Status::Active, Status::Active));
        assert!(snaps(here, there, Status::Hovered, Status::Hovered));

        let (mut look, t0) = resting(Status::Active);
        frame(&mut look, Status::Hovered, t0);
        look.see(true, VIZAMBA, Status::Hovered, look_of(Status::Hovered), there, t0 + ms(30));
        assert_eq!(look.fading(true), None);
    }

    #[test]
    fn a_new_theme_is_at_once() {
        // Another theme than the one the button was drawn in: at rest, then in the middle of a fade.
        let other = Palette { light: true, ..VIZAMBA };
        let (mut look, t0) = resting(Status::Active);
        look.see(true, other, Status::Active, grey(0.8), Point::ORIGIN, t0);
        assert_eq!(look.fading(true), None);
        assert_eq!(look.to, grey(0.8));
        let (mut look, t0) = resting(Status::Active);
        frame(&mut look, Status::Hovered, t0);
        look.see(true, other, Status::Hovered, grey(0.8), Point::ORIGIN, t0 + ms(30));
        assert_eq!(look.fading(true), None);
        assert_eq!(look.to, grey(0.8));
        // In the new theme the pointer fades again.
        look.see(true, other, Status::Active, grey(0.0), Point::ORIGIN, t0 + ms(60));
        assert!(look.fading(true).is_some());
    }

    #[test]
    fn a_press_gives_way_at_once_and_comes_back_over_a_moment() {
        let t0 = Instant::now();
        let mut press = None;
        assert!(!give(&mut press, true, Status::Pressed, t0));
        assert_eq!(scale(press, Feel::Raised, true, Some(t0)), PRESS_SCALE);
        let up = t0 + ms(90);
        assert!(give(&mut press, true, Status::Hovered, up));
        let half = scale(press, Feel::Press, true, Some(up + BUTTON / 4));
        assert!(half > PRESS_SCALE && half < 1.0, "{half}");
        assert_eq!(scale(press, Feel::Press, true, Some(up + BUTTON)), 1.0);
        assert!(!give(&mut press, true, Status::Hovered, up + BUTTON));
    }

    #[test]
    fn a_row_or_a_switched_off_animation_keeps_its_size() {
        let t0 = Instant::now();
        let mut press = None;
        give(&mut press, true, Status::Pressed, t0);
        assert_eq!(scale(press, Feel::Flat, true, Some(t0)), 1.0);
        assert_eq!(scale(press, Feel::Raised, false, Some(t0)), 1.0);
        assert_eq!(scale(None, Feel::Raised, true, Some(t0)), 1.0);
    }

    #[test]
    fn switched_off_nothing_fades() {
        let (mut look, t0) = resting(Status::Active);
        look.see(false, VIZAMBA, Status::Hovered, look_of(Status::Hovered), Point::ORIGIN, t0);
        assert_eq!(look.fading(true), None);
        // Switched off in the middle of a fade.
        let (mut look, t0) = resting(Status::Active);
        frame(&mut look, Status::Hovered, t0);
        assert_eq!(Look { now: t0 + ms(30), ..look }.fading(false), None);
    }
}
