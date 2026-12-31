use iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use iced::widget::{column, row};

use super::*;
use crate::look_view::{LookEdit, LookPage};
use crate::ui::palette::{self, Corners, Face, Own, Palette, Style};

/// The colours of an own theme that are picked, in the order of the pickers' memory.
const PARTS: [&str; 3] = ["Background", "Text", "Accent"];

/// The editor's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub(super) enum Tab {
    #[default]
    Colours,
    Type,
    Shape,
    Effects,
}

/// What the gallery shows: every theme, or those with one trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Filter {
    #[default]
    All,
    Rounded,
    Soft,
    Sharp,
    Serif,
    Thick,
    Yours,
}

impl Filter {
    const ALL: [Filter; 7] = [Filter::All, Filter::Rounded, Filter::Soft, Filter::Sharp, Filter::Serif, Filter::Thick, Filter::Yours];

    /// Its words, in English (for `tr`).
    fn name(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Rounded => "Rounded",
            Filter::Soft => "Soft corners",
            Filter::Sharp => "Sharp",
            Filter::Serif => "Serif titles",
            Filter::Thick => "Thick borders",
            Filter::Yours => "Yours",
        }
    }

    /// Whether a theme made of `own` (one of the user's own when `yours`) is shown.
    fn takes(self, own: &Own, yours: bool) -> bool {
        match self {
            Filter::All => true,
            Filter::Rounded => own.corners == Corners::Round,
            Filter::Soft => own.corners == Corners::Soft,
            Filter::Sharp => own.corners == Corners::Sharp,
            Filter::Serif => own.title == Face::Fraunces,
            Filter::Thick => own.heavy,
            Filter::Yours => yours,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    Filter(Filter),
    Built(Style),
    Own(usize),
    New,
    Rename(String),
    Delete,
    Tab(Tab),
    /// Open or close a colour's picker.
    Picker(usize),
    /// The picker moved: hue, saturation, value.
    Picked(usize, (f32, f32, f32)),
    Title(Face),
    Body(Face),
    Corners(Corners),
    Heavy,
    Gradients,
}

fn colour_of(own: &Own, part: usize) -> [u8; 3] {
    [own.bg, own.text, own.accent][part.min(2)]
}

fn set_colour(own: &mut Own, part: usize, c: [u8; 3]) {
    match part {
        0 => own.bg = c,
        1 => own.text = c,
        _ => own.accent = c,
    }
}

fn bytes(c: Color) -> [u8; 3] {
    let [r, g, b, _] = c.into_rgba8();
    [r, g, b]
}

fn code(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// "#1a2b3c" or "1A2B3C" as a colour.
fn parse_code(words: &str) -> Option<[u8; 3]> {
    let hex = words.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let at = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([at(0)?, at(2)?, at(4)?])
}

/// Hue (0..360), saturation and value (0..1) as a colour.
fn hsv(h: f32, s: f32, v: f32) -> Color {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Color::from_rgb(r + m, g + m, b + m)
}

fn to_hsv(c: Color) -> (f32, f32, f32) {
    let (max, min) = (c.r.max(c.g).max(c.b), c.r.min(c.g).min(c.b));
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == c.r {
        60.0 * ((c.g - c.b) / d).rem_euclid(6.0)
    } else if max == c.g {
        60.0 * ((c.b - c.r) / d + 2.0)
    } else {
        60.0 * ((c.r - c.g) / d + 4.0)
    };
    (h, if max == 0.0 { 0.0 } else { d / max }, max)
}

/// A box of one colour, framed so a colour like the page's own still shows.
fn filled(colour: Color, frame: Color, radius: f32) -> container::Style {
    container::Style { background: Some(Background::Color(colour)), border: iced::Border { color: frame, width: stroke::HAIRLINE, radius: radius.into() }, ..Default::default() }
}

fn swatch<'a>(colour: Color, side: f32) -> Element<'a, Message> {
    container(Space::new().width(Length::Fixed(side)).height(Length::Fixed(side))).style(move |_| filled(colour, pal().border_strong, RADIUS)).into()
}

/// The colour picker: the shade square (saturation across, value down) and, under it, the hue strip.
struct Picker {
    part: usize,
    hsv: (f32, f32, f32),
}

#[derive(Default)]
struct Drag(Option<bool>);

impl Picker {
    fn at(&self, bounds: Rectangle, p: Point, square: bool) -> (f32, f32, f32) {
        let x = ((p.x - bounds.x) / bounds.width).clamp(0.0, 1.0);
        let (h, s, v) = self.hsv;
        if square {
            let y = ((p.y - bounds.y) / size::PICKER_SV_H).clamp(0.0, 1.0);
            (h, x, 1.0 - y)
        } else {
            (x * 359.0, s, v)
        }
    }
}

impl canvas::Program<Message> for Picker {
    type State = Drag;

    fn update(&self, state: &mut Drag, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        let send = |to| Some(canvas::Action::publish(Message::Theme(Msg::Picked(self.part, to))).and_capture());
        match event {
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(bounds).map(|p| Point::new(p.x + bounds.x, p.y + bounds.y))?;
                let square = p.y - bounds.y < size::PICKER_SV_H;
                state.0 = Some(square);
                send(self.at(bounds, p, square))
            }
            iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let square = state.0?;
                send(self.at(bounds, *position, square))
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.0 = None;
                None
            }
            _ => None,
        }
    }

    fn draw(&self, _state: &Drag, renderer: &iced::Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let (h, s, v) = self.hsv;
        let sv = Size::new(w, size::PICKER_SV_H);
        // White to the full hue across, then clear to black down over it.
        let across = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(w, 0.0)).add_stop(0.0, Color::WHITE).add_stop(1.0, hsv(h, 1.0, 1.0));
        frame.fill_rectangle(Point::ORIGIN, sv, canvas::Fill { style: canvas::Style::Gradient(across.into()), ..Default::default() });
        let down = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, size::PICKER_SV_H)).add_stop(0.0, Color::TRANSPARENT).add_stop(1.0, Color::BLACK);
        frame.fill_rectangle(Point::ORIGIN, sv, canvas::Fill { style: canvas::Style::Gradient(down.into()), ..Default::default() });
        // The hue strip, the whole circle of hues.
        let top = size::PICKER_SV_H + space::S;
        let mut hues = canvas::gradient::Linear::new(Point::new(0.0, top), Point::new(w, top));
        for (i, at) in [0.0, 60.0, 120.0, 180.0, 240.0, 300.0, 359.0].iter().enumerate() {
            hues = hues.add_stop(i as f32 / 6.0, hsv(*at, 1.0, 1.0));
        }
        frame.fill_rectangle(Point::new(0.0, top), Size::new(w, size::PICKER_HUE_H), canvas::Fill { style: canvas::Style::Gradient(hues.into()), ..Default::default() });
        // Where it stands: a ring on the square, a bar on the strip (dark on light, light on dark).
        let mark = if v > 0.6 && s < 0.5 { Color::BLACK } else { Color::WHITE };
        frame.stroke(&Path::circle(Point::new(s * w, (1.0 - v) * size::PICKER_SV_H), size::PICKER_MARK), Stroke::default().with_color(mark).with_width(stroke::RAIL));
        frame.stroke(&Path::rectangle(Point::new(h / 359.0 * w - stroke::RAIL, top - stroke::RAIL), Size::new(2.0 * stroke::RAIL, size::PICKER_HUE_H + 2.0 * stroke::RAIL)), Stroke::default().with_color(Color::WHITE).with_width(stroke::RAIL));
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, _state: &Drag, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if cursor.is_over(bounds) { mouse::Interaction::Crosshair } else { mouse::Interaction::default() }
    }
}

impl App {
    pub(super) fn theme_update(&mut self, m: Msg) {
        let edit = |app: &mut App, change: &dyn Fn(&mut Own)| {
            let mut own = app.look().own;
            change(&mut own);
            app.prefs_update(prefs_view::Msg::Look(LookEdit::Own(own)));
        };
        // Another own theme is not taken up, made or deleted while the colours of this one wait for APPLY: they would be lost.
        if matches!(m, Msg::New | Msg::Delete) || matches!(m, Msg::Own(i) if i != self.own_index) {
            if let Some(name) = self.own_edits_wait() {
                self.notify(i18n::trf("Apply or discard the changes to “{}” first.", &[name]));
                return;
            }
        }
        // A code left half typed is dropped: the field shows the colour there is.
        self.hex_typed = None;
        match m {
            Msg::Filter(f) => self.theme_filter = f,
            Msg::Built(style) => self.prefs_update(prefs_view::Msg::Look(LookEdit::Theme(style))),
            Msg::Own(i) => {
                let Some(t) = self.own_themes.get(i) else { return };
                let own = t.own;
                self.own_index = i;
                self.picker_open = None;
                self.prefs_update(prefs_view::Msg::Look(LookEdit::Theme(Style::Mine)));
                self.prefs_update(prefs_view::Msg::Look(LookEdit::Own(own)));
            }
            Msg::New => {
                // A new theme starts as a copy of what is shown now (a built-in one in its brightness, or an own one).
                let look = self.look();
                let own = if look.theme == Style::Mine { look.own } else { Own::from_built_in(look.theme, look.theme_light) };
                let n = self.own_themes.len() + 1;
                let name = i18n::trf("Theme {}", &[n.to_string()]);
                self.own_themes.push(settings::NamedOwn { name: name.clone(), own });
                self.theme_update(Msg::Own(self.own_themes.len() - 1));
                self.theme_tab = Tab::Colours;
                self.notify(i18n::trf("Added “{}”. Press APPLY to use it.", &[name]));
            }
            Msg::Rename(name) => {
                if let Some(t) = self.own_themes.get_mut(self.own_index) {
                    t.name = name.chars().take(40).collect();
                }
            }
            Msg::Delete => {
                if self.own_themes.len() < 2 {
                    return;
                }
                let at = self.own_index;
                let gone = self.own_themes.remove(at);
                let was_used = self.theme == Style::Mine && self.own_applied == at;
                if self.own_applied > at {
                    self.own_applied -= 1;
                }
                let next = at.saturating_sub(1);
                self.own_index = next;
                self.theme_update(Msg::Own(next));
                // The theme in use is gone: its neighbour is used at once, so what shows is always a theme in the list.
                if was_used {
                    self.own_applied = next;
                    self.settle_look(LookPage::Theme, true);
                }
                self.notify_undo(i18n::trf("Deleted the theme “{}”.", &[gone.name.clone()]), UndoAction::OwnTheme(at, Box::new(gone)));
            }
            Msg::Tab(t) => {
                self.theme_tab = t;
                self.picker_open = None;
            }
            Msg::Picker(part) => {
                self.picker_open = if self.picker_open == Some(part) { None } else { Some(part) };
                if let Some(p) = self.picker_open {
                    let now = palette::colour(colour_of(&self.look().own, p));
                    // A grey keeps the hue it was given last.
                    let (h, s, v) = to_hsv(now);
                    let kept = self.picker_hsv[p];
                    self.picker_hsv[p] = if s == 0.0 || v == 0.0 { (kept.0, s, v) } else { (h, s, v) };
                }
            }
            Msg::Picked(part, (h, s, v)) => {
                self.picker_hsv[part.min(2)] = (h, s, v);
                let c = bytes(hsv(h, s, v));
                edit(self, &move |o| set_colour(o, part, c));
            }
            Msg::Title(f) => edit(self, &move |o| o.title = f),
            Msg::Body(f) => edit(self, &move |o| o.body = f),
            Msg::Corners(c) => edit(self, &move |o| o.corners = c),
            Msg::Heavy => edit(self, &|o| o.heavy = !o.heavy),
            Msg::Gradients => edit(self, &|o| o.gradients = !o.gradients),
        }
    }

    /// The name of the own theme whose colours wait for APPLY, if any.
    pub(super) fn own_edits_wait(&self) -> Option<String> {
        let look = self.look();
        let t = self.own_themes.get(self.own_index)?;
        (look.theme == Style::Mine && t.own != look.own).then(|| t.name.clone())
    }

    /// What a card calls an own theme: its name, or "Theme 2" while the name is empty.
    pub(super) fn own_name(&self, i: usize) -> String {
        let name = self.own_themes.get(i).map(|t| t.name.trim().to_string()).unwrap_or_default();
        if name.is_empty() { i18n::trf("Theme {}", &[(i + 1).to_string()]) } else { name }
    }

    pub(super) fn type_colour(&mut self, part: usize, words: String) {
        if words.chars().count() > 7 || !words.chars().all(|c| c == '#' || c.is_ascii_hexdigit()) {
            return;
        }
        if let Some(colour) = parse_code(&words) {
            self.change_look(|l| set_colour(&mut l.own, part, colour));
            self.picker_hsv[part.min(2)] = to_hsv(palette::colour(colour));
        }
        self.hex_typed = Some((part, words));
    }

    /// The palette of the theme being tried, with the accent it would show now.
    fn tried(&self) -> (Palette, Color) {
        let look = self.look();
        let p: Palette = palette::of(look.theme, look.theme_light, &look.own);
        let cover = self.queue.current().and_then(|id| self.queue.meta(id)).and_then(|m| m.cover_art.as_deref()).and_then(|c| self.cover_accents.get(c)).copied();
        let accent = match cover.filter(|_| look.accent_from_cover) {
            Some(c) if p != palette::VIZAMBA => palette::shown_on(c, p.bg_base),
            Some(c) => c,
            None => p.accent,
        };
        (p, accent)
    }

    fn studio_width(&self) -> f32 {
        self.settings_room().min(size::SETTINGS_CONTENT_W)
    }

    /// The preview: a small Vizamba window in the theme being tried (its fonts, colours, corners, borders, buttons of
    /// every role, a switch, a notice, a song row, and the player bar with or without its glow).
    fn studio_preview(&self) -> Element<'_, Message> {
        let (p, accent) = self.tried();
        let (title_f, body_f, bold_f) = (p.title.font(true), p.body.font(false), p.body.font(true));
        let w = self.studio_width();
        let narrow = w < 2.0 * size::STUDIO_SIDEBAR_W + size::THEME_CARD_MIN_W;
        let words = |s: &str, size: f32, c: Color, f: iced::Font, room: f32| text(fit(s, room, size)).size(size).color(c).font(f).wrapping(iced::widget::text::Wrapping::None);
        let nav = |glyph: char, name: &'static str, on: bool| -> Element<'_, Message> {
            container(row![icon(glyph, icon_size::S).color(if on { accent } else { p.text_secondary }), words(i18n::tr(name), ty::CAPTION, if on { accent } else { p.text_secondary }, body_f, size::STUDIO_SIDEBAR_W - 3.0 * space::S - icon_size::S)].spacing(space::XS).align_y(Alignment::Center))
                .width(Length::Fill)
                .padding([space::XXS, space::XS])
                .style(move |_| container::Style { background: on.then_some(Background::Color(alpha(accent, tint::CURRENT))), border: iced::Border { radius: p.soft.into(), ..Default::default() }, ..Default::default() })
                .into()
        };
        let sidebar = container(column![nav(ph::HOUSE, "Home", true), nav(ph::MICROPHONE_STAGE, "Artists", false), nav(ph::VINYL_RECORD, "Albums", false), nav(ph::PLAYLIST, "Playlists", false)].spacing(space::XXS))
            .width(Length::Fixed(size::STUDIO_SIDEBAR_W))
            .height(Length::Fill)
            .padding(space::XS)
            .style(move |_| container::Style { background: Some(Background::Color(p.bg_raised)), ..Default::default() });
        let page_room = if narrow { w - 2.0 * space::S } else { w - size::STUDIO_SIDEBAR_W - 2.0 * space::S };
        let raised = p.gradients && p.frame <= stroke::HAIRLINE;
        let button_look = move |fill: Option<Color>, frame: Color| container::Style {
            background: fill.map(|f| if raised { crate::motion::button::lit(f, p.bg_base) } else { Background::Color(f) }),
            border: iced::Border { color: frame, width: p.frame, radius: p.soft.into() },
            ..Default::default()
        };
        let line = move |fill: Color| if p.frame <= stroke::HAIRLINE { layer(alpha(p.text_primary, tint::EDGE), fill) } else { p.border_strong };
        let face = alpha(p.text_primary, tint::SURFACE);
        let small = |label: &'static str, fill: Option<Color>, frame: Color, ink: Color| container(words(i18n::tr(label), ty::CAPTION, ink, p.body.medium(), size::THEME_CARD_MIN_W)).padding([space::XXS, space::S]).style(move |_| button_look(fill, frame));
        let switch = container(container(Space::new().width(Length::Fixed(size::SWITCH - space::XXS)).height(Length::Fixed(size::SWITCH - space::XXS))).style(move |_| filled(palette::ink(&p, accent, 1.0), Color::TRANSPARENT, p.soft)))
            .width(Length::Fixed(2.0 * size::SWITCH))
            .padding(stroke::RAIL)
            .align_x(Alignment::End)
            .style(move |_| filled(accent, accent, p.soft));
        let controls = row![
            small("PRIMARY", Some(alpha(accent, tint::EDIT_ON)), if p.frame <= stroke::HAIRLINE { line(alpha(accent, tint::EDIT_ON)) } else { accent }, palette::ink(&p, accent, tint::EDIT_ON)),
            small("SECONDARY", Some(face), line(face), p.text_primary),
            small("QUIET", None, Color::TRANSPARENT, p.text_secondary),
            switch,
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center)
        .wrap();
        let song = container(
            row![
                container(icon(ph::MUSIC_NOTES, icon_size::S).color(p.text_secondary)).center(Length::Fixed(size::TARGET)).style(move |_| filled(p.placeholder, Color::TRANSPARENT, p.soft)),
                column![words(i18n::tr("Example song"), ty::BODY, accent, body_f, page_room - 3.0 * size::TARGET), words(i18n::tr("Example artist"), ty::CAPTION, p.text_secondary, body_f, page_room - 3.0 * size::TARGET)].width(Length::Fill),
                icon(ph::STAR, icon_size::S).color(accent),
            ]
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .padding([space::XXS, space::XS])
        .style(move |_| container::Style { background: Some(Background::Color(alpha(accent, tint::CURRENT))), border: iced::Border { radius: p.soft.into(), ..Default::default() }, ..Default::default() });
        let notice = container(column![
            container(row![icon(ph::INFO, icon_size::S).color(p.text_secondary), words(i18n::tr("A notice on a floating surface"), ty::CAPTION, p.text_primary, body_f, page_room - 4.0 * space::M)].spacing(space::XS).align_y(Alignment::Center)).padding([space::XS, space::S]),
            row![container(Space::new().height(Length::Fixed(stroke::RAIL))).width(Length::FillPortion(2)).style(move |_| filled(accent, accent, 0.0)), Space::new().width(Length::FillPortion(1))],
        ])
        .style(move |_| container::Style { background: Some(Background::Color(p.bg_overlay)), border: iced::Border { color: p.border_strong, width: p.frame, radius: p.soft.into() }, ..Default::default() });
        let page = container(
            column![
                text(fit(i18n::tr("Home"), page_room, ty::TITLE)).size(ty::TITLE).font(title_f).color(p.text_primary),
                words(&format!("{} · {}", p.title.name(), p.body.name()), ty::CAPTION, p.text_secondary, body_f, page_room),
                song,
                controls,
            ]
            .push(if narrow { Element::from(Space::new()) } else { notice.into() })
            .spacing(space::S),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(space::S)
        .clip(true)
        .style(move |_| container::Style { background: Some(Background::Color(p.bg_base)), ..Default::default() });
        // The player bar: the two colours drifting across it (or, with gradients off, one quiet wash), and its play button.
        // The player bar: the two colours drifting across it as the real bar draws them, or a quiet wash with gradients off.
        let bar_fill: Element<'_, Message> = if p.gradients {
            glow::bar(self.look().bar_motion, accent, accent::second_colour(accent), self.look().motion, self.look().glow_strength as f32 / 100.0).into()
        } else {
            container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| filled(alpha(accent, tint::CURRENT), Color::TRANSPARENT, 0.0)).into()
        };
        let bar = container(
            row![
                words(i18n::tr("Example song"), ty::CAPTION, p.text_primary, bold_f, w / 3.0),
                Space::new().width(Length::Fill),
                icon(ph::SKIP_BACK, icon_size::S).color(glow::icon_on_fill(p.text_secondary, p.bg_base, accent, accent::second_colour(accent), self.look().glow_strength as f32 / 100.0)),
                icon(ph::PLAY, icon_size::M).color(glow::icon_on_fill(accent, p.bg_base, accent, accent::second_colour(accent), self.look().glow_strength as f32 / 100.0)),
                icon(ph::SKIP_FORWARD, icon_size::S).color(glow::icon_on_fill(p.text_secondary, p.bg_base, accent, accent::second_colour(accent), self.look().glow_strength as f32 / 100.0)),
                Space::new().width(Length::Fill),
                words("0:42", ty::CAPTION, glow::words_on_fill(p.text_secondary, p.bg_base, accent, accent::second_colour(accent), self.look().glow_strength as f32 / 100.0), body_f, size::TIME_W),
            ]
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(size::STUDIO_BAR_H))
        .align_y(Alignment::Center)
        .padding([0.0, space::S]);
        let bar = container(iced::widget::stack![bar].push_under(bar_fill)).height(Length::Fixed(size::STUDIO_BAR_H));
        let top: Element<'_, Message> = if narrow { page.into() } else { row![sidebar, page].into() };
        let window = container(column![container(top).height(Length::Fill), bar])
            .width(Length::Fill)
            .height(Length::Fixed(size::STUDIO_PREVIEW_H))
            .clip(true)
            .style(move |_| container::Style { background: Some(Background::Color(p.bg_base)), border: iced::Border { color: p.border_line, width: stroke::HAIRLINE, radius: RADIUS.into() }, ..Default::default() });
        window.into()
    }

    /// One theme in the gallery: a band in its colours with "Aa" in its title font, its name, and what it is made of.
    pub(super) fn theme_card(&self, p: Palette, name: &str, detail: String, chosen: bool, msg: Message, card_w: f32) -> Element<'_, Message> {
        let accent = self.accent;
        let dots = row![swatch(p.text_primary, size::THEME_DOT), swatch(p.accent, size::THEME_DOT), swatch(p.bg_raised, size::THEME_DOT)].spacing(space::XXS);
        let band = container(row![text("Aa").size(ty::TITLE).font(p.title.font(true)).color(p.text_primary), Space::new().width(Length::Fill), dots].align_y(Alignment::Center))
            .width(Length::Fill)
            .height(Length::Fixed(size::THEME_CARD_BAND_H))
            .padding(space::S)
            .style(move |_| container::Style { background: Some(Background::Color(p.bg_base)), border: iced::Border { color: p.accent, width: if p.frame > 1.0 { stroke::RAIL } else { 0.0 }, radius: p.soft.into() }, ..Default::default() });
        let room = card_w - 2.0 * space::S - icon_size::S - space::XS;
        let mut title = row![text(fit(name, room, ty::BODY)).size(ty::BODY).font(body_bold()).wrapping(iced::widget::text::Wrapping::None).width(Length::Fill)].align_y(Alignment::Center);
        // The check's room is always there, so choosing a theme moves nothing.
        title = title.push(icon(ph::CHECK, icon_size::S).color(if chosen { accent } else { Color::TRANSPARENT }));
        let shown = fit(&detail, card_w - 2.0 * space::S, ty::CAPTION);
        let inside = column![band, title, cut_tip(&detail, &shown, text(shown.clone()).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None))].spacing(space::XS);
        tip(
            button(inside)
                .width(Length::Fixed(card_w))
                .height(Length::Fixed(size::THEME_CARD_H))
                .padding(space::S)
                .style(tile_button(accent, chosen))
                .on_press(msg),
            &i18n::trf("Use {}", &[name.to_string()]),
        )
    }

    fn gallery(&self) -> Element<'_, Message> {
        let look = self.look();
        let w = self.studio_width();
        let cols = ((w + space::S) / (size::THEME_CARD_MIN_W + space::S)).floor().clamp(1.0, 3.0);
        let card_w = (w - (cols - 1.0) * space::S) / cols;
        let corners = |c: Corners| i18n::tr(c.name()).to_string();
        let mut cards: Vec<Element<'_, Message>> = Vec::new();
        let filter = self.theme_filter;
        for style in Style::BUILT_IN {
            let p = palette::of(style, look.theme_light, &look.own);
            let own = Own::from_built_in(style, look.theme_light);
            let name = i18n::tr(style.name());
            self.note_setting(name, "");
            if !filter.takes(&own, false) {
                continue;
            }
            cards.push(self.theme_card(p, name, format!("{} · {}", own.title.name(), corners(own.corners)), look.theme == style, Message::Theme(Msg::Built(style)), card_w));
        }
        for (i, t) in self.own_themes.iter().enumerate() {
            // The one being edited shows the draft.
            let own = if look.theme == Style::Mine && i == self.own_index { look.own } else { t.own };
            if !filter.takes(&own, true) {
                continue;
            }
            let name = self.own_name(i);
            cards.push(self.theme_card(palette::derive(&own), &name, format!("{} · {}", own.title.name(), corners(own.corners)), look.theme == Style::Mine && i == self.own_index, Message::Theme(Msg::Own(i)), card_w));
        }
        let accent = self.accent;
        let new_card = tip(
            button(container(column![icon(ph::PLUS, icon_size::L).color(pal().text_secondary), text(i18n::tr("New theme")).size(ty::BODY).color(pal().text_secondary)].spacing(space::XS).align_x(Alignment::Center)).center(Length::Fill))
                .width(Length::Fixed(card_w))
                .height(Length::Fixed(size::THEME_CARD_H))
                .style(add_tile_button(accent))
                .on_press(Message::Theme(Msg::New)),
            i18n::tr("A new theme of your own, starting from the one shown"),
        );
        let shown = cards.len();
        // A new theme is offered where it would show: with every theme, or with the user's own.
        if matches!(filter, Filter::All | Filter::Yours) {
            cards.push(container(new_card).center_y(Length::Shrink).into());
        }
        let mut grid = column![].spacing(space::S);
        let mut line = row![].spacing(space::S);
        for (n, card) in cards.into_iter().enumerate() {
            line = line.push(card);
            if (n + 1) % cols as usize == 0 {
                grid = grid.push(line);
                line = row![].spacing(space::S);
            }
        }
        grid = grid.push(line);
        // Chips while they fit in a line or two; on a narrow page one drop-down says the same.
        let filters: Element<'_, Message> = if w < bp::COMPACT_W {
            let options: Vec<prefs_view::Opt> = Filter::ALL.iter().enumerate().map(|(i, f)| prefs_view::Opt(i, i18n::tr(f.name()).to_string())).collect();
            let chosen = Filter::ALL.iter().position(|f| *f == filter).and_then(|i| options.get(i).cloned());
            iced::widget::pick_list(options, chosen, |o: prefs_view::Opt| Message::Theme(Msg::Filter(Filter::ALL[o.0])))
                .text_size(ty::BODY)
                .width(Length::Fill)
                .padding(pick_padding())
                .style(pick_style(self.accent))
                .menu_style(pick_menu_style(self.accent))
                .into()
        } else {
            let mut chips = row![].spacing(space::XS);
            for f in Filter::ALL {
                chips = chips.push(text_button(i18n::upper(i18n::tr(f.name())), self.accent, f == filter).on_press(Message::Theme(Msg::Filter(f))));
            }
            chips.wrap().vertical_spacing(space::XS).into()
        };
        let mut out = column![filters].spacing(space::M);
        if shown == 0 {
            let all = self.empty_way(i18n::tr("SHOW ALL"), Message::Theme(Msg::Filter(Filter::All)));
            out = out.push(self.empty_compact(ph::PALETTE, i18n::tr("No theme has that yet."), i18n::tr("Choose another filter, or show them all."), all));
        }
        out.push(grid).into()
    }

    /// The editor's tabs, under its name.
    fn studio_tabs(&self) -> Element<'_, Message> {
        let tabs = [(Tab::Colours, ph::PALETTE, "Colours"), (Tab::Type, ph::TEXT_AA, "Type"), (Tab::Shape, ph::SQUARE, "Shape"), (Tab::Effects, ph::SPARKLE, "Effects")];
        let tabs = tabs.into_iter().map(|(t, glyph, name)| (glyph, name, self.theme_tab == t, Message::Theme(Msg::Tab(t)))).collect();
        self.tab_bar(tabs, self.studio_width(), widget_views::TabLook::Studio)
    }

    /// A contrast badge: the ratio and whether it holds up for what the colour is for.
    fn contrast_badge(&self, ratio: f32, least: f32) -> Element<'_, Message> {
        let ok = ratio >= least;
        let words = format!("{:.1} : 1", ratio);
        let colour = if ok { pal().text_secondary } else { self.accent };
        tip(
            row![icon(if ok { ph::CHECK } else { ph::WARNING }, icon_size::XS).color(colour), text(words).size(ty::CAPTION).color(colour)].spacing(space::XXS).align_y(Alignment::Center),
            &if ok { i18n::trf("Readable: at least {} : 1 is needed here.", &[format!("{least:.1}")]) } else { i18n::trf("Too faint: at least {} : 1 is needed here.", &[format!("{least:.1}")]) },
        )
    }

    fn colours_tab(&self, own: &Own) -> Element<'_, Message> {
        boxed_group(None, vec![box_cell(self.colour_rows(own))])
    }

    fn colour_rows(&self, own: &Own) -> Element<'_, Message> {
        let own = *own;
        let p = palette::derive(&own);
        let mut col = column![].spacing(space::XS);
        let w = self.studio_width() - 2.0 * space::M;
        for (part, part_name) in PARTS.iter().enumerate() {
            let name = i18n::tr(part_name);
            self.note_setting(name, "");
            let c = palette::colour(colour_of(&own, part));
            let open = self.picker_open == Some(part);
            let typed = self.hex_typed.as_ref().filter(|(at, _)| *at == part).map(|(_, words)| words.clone()).unwrap_or_else(|| code(colour_of(&own, part)));
            let field = text_input("#000000", &typed)
                .on_input(move |words| Message::Prefs(prefs_view::Msg::HexTyped(part, words)))
                .padding(field_padding())
                .size(ty::BODY)
                .line_height(field_line())
                .style(input_style(self.accent))
                .width(Length::Fixed(size::HEX_FIELD_W));
            let badge: Element<'_, Message> = match part {
                1 => self.contrast_badge(palette::contrast(c, p.bg_base), palette::TEXT_CONTRAST),
                2 => self.contrast_badge(palette::contrast(c, p.bg_base), palette::ACCENT_CONTRAST),
                _ => Space::new().into(),
            };
            let chip = tip(
                button(swatch(c, size::TARGET - 2.0 * stroke::RAIL)).padding(stroke::RAIL).style(outline_button(self.accent, open)).tactile().on_press(Message::Theme(Msg::Picker(part))),
                if open { i18n::tr("Close the picker") } else { i18n::tr("Pick a colour") },
            );
            // On a narrow page the code and its contrast go under the name, in the words' column.
            if w < bp::COMPACT_W {
                col = col.push(row![chip, column![row![text(name).size(ty::BODY).width(Length::Fill), badge].spacing(space::S).align_y(Alignment::Center), field].spacing(space::XS)].spacing(space::S).align_y(Alignment::Start));
            } else {
                col = col.push(row![chip, text(name).size(ty::BODY).width(Length::Fill), badge, field].spacing(space::S).align_y(Alignment::Center));
            }
            if open {
                let picker = canvas::Canvas::new(Picker { part, hsv: self.picker_hsv[part] }).width(Length::Fill).height(Length::Fixed(size::PICKER_SV_H + space::S + size::PICKER_HUE_H));
                col = col.push(container(picker).padding(Padding { top: space::XS, bottom: space::S, ..Padding::ZERO }));
            }
        }
        // What is worked out from the three, with its contrast too.
        col = col.push(container(label(i18n::tr("Worked out from them"))).padding(Padding { top: space::S, ..Padding::ZERO }));
        let derived = [
            ("Panels", p.bg_raised, None),
            ("Floating surfaces", p.bg_overlay, None),
            ("Supporting text", p.text_secondary, Some((palette::contrast(p.text_secondary, p.bg_base), palette::SECONDARY_CONTRAST))),
            ("Faint text", p.text_muted, None),
            ("Borders", p.border_strong, None),
        ];
        for (name, colour, ratio) in derived {
            let badge: Element<'_, Message> = match ratio {
                Some((r, least)) => self.contrast_badge(r, least),
                None => Space::new().into(),
            };
            col = col.push(row![container(swatch(colour, size::SWATCH)).width(Length::Fixed(size::TARGET)), text(i18n::tr(name)).size(ty::BODY).color(pal().text_secondary).width(Length::Fill), badge].spacing(space::S).align_y(Alignment::Center));
        }
        if let Some(why) = palette::unreadable(&own) {
            col = col.push(text(i18n::tr(why)).size(ty::CAPTION).color(self.accent));
        }
        col.into()
    }

    fn type_tab(&self, own: &Own) -> Element<'_, Message> {
        let own = *own;
        let faces = |body: bool| -> Vec<prefs_view::Opt> { Face::ALL.iter().filter(|f| !body || f.for_body()).enumerate().map(|(i, f)| prefs_view::Opt(i, f.name().to_string())).collect() };
        let pick = |body: bool, now: Face| -> Element<'_, Message> {
            let options = faces(body);
            let list: Vec<Face> = Face::ALL.iter().copied().filter(|f| !body || f.for_body()).collect();
            let chosen = list.iter().position(|f| *f == now).and_then(|i| options.get(i).cloned());
            iced::widget::pick_list(options, chosen, move |o: prefs_view::Opt| Message::Theme(if body { Msg::Body(list[o.0]) } else { Msg::Title(list[o.0]) }))
                .text_size(ty::BODY)
                .width(Length::Fixed(size::SYNC_PICK_W))
                .padding(pick_padding())
                .style(pick_style(self.accent))
                .menu_style(pick_menu_style(self.accent))
                .into()
        };
        let sample = |f: iced::Font, size: f32, words: &str| -> Element<'_, Message> {
            container(text(fit(words, self.studio_width() - 4.0 * space::M, size)).size(size).font(f).wrapping(iced::widget::text::Wrapping::None))
                .width(Length::Fill)
                .padding([space::S, space::M])
                .style(|_| panel_card_style())
                .into()
        };
        let rows = vec![
            with_note(self.setting_row(i18n::tr("Title font"), i18n::tr("Page names and the names of albums, artists and playlists."), pick(false, own.title)),
            sample(own.title.font(true), if self.studio_width() < bp::COMPACT_W { ty::TITLE } else { ty::DISPLAY }, i18n::tr("Midnight Radio"))),
            with_note(self.setting_row(i18n::tr("Body font"), i18n::tr("Everything else: lists, buttons, settings."), pick(true, own.body)),
            sample(own.body.font(false), ty::BODY, "The quick brown fox · İstanbul ığüşöç · Ñandú, ¿qué?")),
        ];
        let mut col = column![boxed_group(None, rows)].spacing(space::S);
        if own.body != started_body() {
            col = col.push(self.settings_note(i18n::tr("A new body font takes over when Vizamba starts again; titles change at once."), pal().text_secondary));
        }
        col = col.push(self.settings_note(i18n::tr("Fonts: Inter, Fraunces, Baloo 2, Space Grotesk and IBM Plex Sans, all free (SIL Open Font License)."), pal().text_secondary));
        col.into()
    }

    fn shape_tab(&self, own: &Own) -> Element<'_, Message> {
        let own = *own;
        let accent = self.accent;
        let p = palette::derive(&own);
        let mut tiles = row![].spacing(space::S);
        for c in Corners::ALL {
            let on = own.corners == c;
            let shape = container(Space::new().width(Length::Fixed(size::CORNER_SHAPE_W)).height(Length::Fixed(size::CORNER_SHAPE_H)))
                .style(move |_| container::Style { background: Some(Background::Color(alpha(p.accent, tint::EDIT_ON))), border: iced::Border { color: p.accent, width: if own.heavy { stroke::RAIL } else { stroke::HAIRLINE }, radius: c.radius().into() }, ..Default::default() });
            let inside = column![container(shape).center(Length::Fixed(size::CORNER_SHAPE_BOX)), text(i18n::tr(c.name())).size(ty::CAPTION).font(body_bold()).color(if on { accent } else { pal().text_secondary })].spacing(space::XS).align_x(Alignment::Center);
            tiles = tiles.push(
                button(inside)
                    .width(Length::Fixed(size::CORNER_TILE))
                    .padding(space::S)
                    .style(tile_button(accent, on))
                    .on_press(Message::Theme(Msg::Corners(c))),
            );
        }
        self.note_setting(i18n::tr("Corners"), "");
        boxed_group(None, vec![
            box_cell(column![text(i18n::tr("Corners")).size(ty::BODY), tiles.wrap()].spacing(space::XS)),
            self.setting_switch_row(i18n::tr("Thick borders"), i18n::tr("Frames and outlines twice as thick, as Brutalist has them."), own.heavy, Message::Theme(Msg::Heavy)),
        ])
    }

    fn effects_tab(&self, own: &Own) -> Element<'_, Message> {
        let own = *own;
        column![
            boxed_group(None, vec![self.setting_switch_row(i18n::tr("Gradients"), i18n::tr("The glow behind page headers and the colours drifting over the player bar. Off: flat surfaces and a quiet wash on the bar."), own.gradients, Message::Theme(Msg::Gradients))]),
            self.settings_note(i18n::tr("How strongly they glow and whether they move is in Appearance > Colour and motion."), pal().text_secondary),
        ]
        .spacing(space::S)
        .into()
    }

    /// The editor of an own theme: its name (and Delete), the tabs, and the chosen tab.
    fn studio_editor(&self) -> Element<'_, Message> {
        let own = self.look().own;
        let name = self.own_themes.get(self.own_index).map(|t| t.name.clone()).unwrap_or_default();
        let field = text_input(i18n::tr("Name of the theme"), &name)
            .on_input(|w| Message::Theme(Msg::Rename(w)))
            .padding(field_padding())
            .size(ty::BODY)
            .line_height(field_line())
            .style(input_style(self.accent))
            .width(Length::Fill);
        // The last one stays: the button is there, faded, and its tooltip says why.
        let more = self.own_themes.len() > 1;
        let delete: Element<'_, Message> = tip(
            icon_button(ph::TRASH, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press_maybe(more.then_some(Message::Theme(Msg::Delete))),
            if more { i18n::tr("Delete this theme") } else { i18n::tr("The last theme cannot be deleted.") },
        );
        let body = match self.theme_tab {
            Tab::Colours => self.colours_tab(&own),
            Tab::Type => self.type_tab(&own),
            Tab::Shape => self.shape_tab(&own),
            Tab::Effects => self.effects_tab(&own),
        };
        let body = motion::appear(motion::key(self.theme_tab), pal().bg_base, body).settled().length(motion::PAGE);
        column![
            row![field, delete].spacing(space::S).align_y(Alignment::Center),
            self.studio_tabs(),
            container(body).padding([space::XS, 0.0]),
        ]
        .spacing(space::S)
        .into()
    }

    pub(super) fn themes_page(&self) -> Element<'_, Message> {
        let look = self.look();
        let mine = look.theme == Style::Mine;
        let dark_light = vec![i18n::tr("Dark").to_string(), i18n::tr("Light").to_string()];
        let brightness: Element<'_, Message> = if mine {
            self.setting_faded_row(i18n::tr("Brightness"), i18n::tr("Your own theme is as bright as the background you pick."), text(if palette::derive(&look.own).light { i18n::tr("Light") } else { i18n::tr("Dark") }).size(ty::BODY).color(pal().text_disabled))
        } else {
            self.choice_row(i18n::tr("Brightness"), "", dark_light, look.theme_light as usize, size::SYNC_PICK_W, |i| Message::Prefs(prefs_view::Msg::Look(LookEdit::ThemeLight(i == 1))))
        };
        let mut page = column![
            self.studio_preview(),
            label(i18n::tr("Themes")),
            self.gallery(),
            boxed_group(None, vec![brightness]),
        ]
        .spacing(space::M);
        if mine {
            page = page.push(container(label(i18n::tr("Your theme"))).padding(Padding { top: space::S, ..Padding::ZERO }));
            page = page.push(self.studio_editor());
        } else {
            page = page.push(self.settings_note(i18n::tr("Built-in themes keep their own fonts and colours. To change them, press New theme: it starts as a copy of the one shown."), pal().text_secondary));
        }
        page = page.push(self.settings_note(i18n::tr("With Accent from the cover on (Appearance > Colour and motion), the accent follows the song; off, it is the theme's."), pal().text_secondary));
        page.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_code_is_read_with_or_without_its_mark() {
        assert_eq!(parse_code("#1a2B3c"), Some([26, 43, 60]));
        assert_eq!(parse_code("FFFFFF"), Some([255, 255, 255]));
        assert_eq!((parse_code("#fff"), parse_code("zzzzzz"), parse_code("")), (None, None, None));
        assert_eq!(parse_code(&code([1, 2, 255])), Some([1, 2, 255]));
    }

    #[test]
    fn hue_saturation_and_value_go_there_and_back() {
        for c in [[204, 87, 232], [0, 0, 0], [255, 255, 255], [18, 200, 40], [255, 225, 0]] {
            let colour = palette::colour(c);
            let (h, s, v) = to_hsv(colour);
            assert_eq!(bytes(hsv(h, s, v)), c, "{c:?}");
        }
    }
}
