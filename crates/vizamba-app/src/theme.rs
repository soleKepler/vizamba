use iced::widget::{container, pick_list, scrollable, slider, text_editor, toggler, tooltip, Space};
use iced::{overlay, Background, Border, Color, Element, Length, Padding, Shadow, Theme};
use crate::mirror::{text, text_input};
use crate::motion::button;

pub use crate::ui::theme::{
    color::*, icon_size, motion, size, space, stroke, tint, type_size as ty, COVER_LARGE_FROM, body_bold, body_font, body_medium, set_body, started_body, title_font, PHOSPHOR, RADIUS, RADIUS_COVER_MORE,
};
pub use crate::ui::palette::pal;

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

/// Small tracked-out uppercase label. Iced has no letter-spacing, so hair
/// spaces are inserted between the letters.
pub fn label<'a>(s: &str) -> text::Text<'a> {
    text(spaced_caps(s)).size(ty::CAPTION).font(body_bold()).color(pal().text_secondary)
}

/// The letters of a `label`: capitals, pulled apart.
pub fn spaced_caps(s: &str) -> String {
    let upper = crate::i18n::upper(s);
    // Letters that join (Arabic script) are never pulled apart.
    let spaced: String = if crate::i18n::joins_letters() { upper } else { upper.chars().flat_map(|c| [c, '\u{200A}', '\u{200A}']).collect() };
    spaced.trim_end_matches('\u{200A}').to_owned()
}

/// How wide `content` is drawn on one line, laid out by the toolkit's own text engine. For the few places where an
/// estimate is not close enough; a width once measured is kept.
pub fn drawn_width(content: &str, size: f32, font: iced::Font) -> f32 {
    use iced::advanced::graphics::text::Paragraph;
    use iced::advanced::text::{Alignment, LineHeight, Paragraph as _, Shaping, Text, Wrapping};
    thread_local!(static KEPT: std::cell::RefCell<std::collections::HashMap<(String, u32, iced::Font), f32>> = Default::default());
    let key = (content.to_owned(), size.to_bits(), font);
    if let Some(width) = KEPT.with_borrow(|kept| kept.get(&key).copied()) {
        return width;
    }
    let width = Paragraph::with_text(Text {
        content,
        bounds: iced::Size::INFINITE,
        size: size.into(),
        line_height: LineHeight::default(),
        font,
        align_x: Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: Shaping::default(),
        wrapping: Wrapping::None,
    })
    .min_width();
    KEPT.with_borrow_mut(|kept| {
        // Typing in a filtered list would otherwise keep every width ever asked for.
        if kept.len() >= KEPT_WIDTHS {
            kept.clear();
        }
        kept.insert(key, width);
    });
    width
}

/// How many measured widths are kept before they are forgotten.
const KEPT_WIDTHS: usize = 4096;

pub fn hairline_h<'a, M: 'a>() -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(stroke::HAIRLINE))
        .style(|_| container::Style { background: Some(Background::Color(pal().border_line)), ..Default::default() })
        .into()
}

pub fn hairline_v<'a, M: 'a>() -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fixed(stroke::HAIRLINE))
        .height(Length::Fill)
        .style(|_| container::Style { background: Some(Background::Color(pal().border_line)), ..Default::default() })
        .into()
}

pub fn hsl(h: f32, s: f32, l: f32) -> Color {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    Color::from_rgb(r + m, g + m, b + m)
}

/// The accent of the moment, for the styles that cannot be handed it (the icon buttons' hover wash). The app sets it
/// before every frame is built.
static ACCENT_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn set_accent(c: Color) {
    let b = c.into_rgba8();
    ACCENT_BITS.store(u32::from_be_bytes(b), std::sync::atomic::Ordering::Relaxed);
}

pub fn current_accent() -> Color {
    let [r, g, b, a] = ACCENT_BITS.load(std::sync::atomic::Ordering::Relaxed).to_be_bytes();
    Color::from_rgba8(r, g, b, a as f32 / 255.0)
}

/// The corner radius of a cover or other picture `side` wide, in the theme in use.
pub fn cover_radius(side: f32) -> f32 {
    let soft = pal().soft;
    if soft > 0.0 && side >= COVER_LARGE_FROM {
        soft + RADIUS_COVER_MORE
    } else {
        soft
    }
}

/// Corners as an image takes them. The toolkit's image shader (iced_wgpu 0.14.0) measures them mirrored through the middle,
/// unlike its boxes, so each is given the one across from it. Only matters where the four differ (a mosaic's parts); look at
/// a playlist's picture again when the toolkit is updated.
pub fn image_corners(c: iced::border::Radius) -> iced::border::Radius {
    iced::border::Radius { top_left: c.bottom_right, top_right: c.bottom_left, bottom_right: c.top_left, bottom_left: c.top_right }
}

/// Border with the app's single shape rule (sharp corners).
fn outline(color: Color, width: f32) -> Border {
    // A hairline is as heavy as the theme draws its borders.
    let width = if width == stroke::HAIRLINE { pal().frame } else { width };
    Border { color, width, radius: RADIUS.into() }
}

/// Transparent button with an accent-tinted hover, rounded like the theme's controls. `active` keeps the tint.
pub fn row_button(accent: Color, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let tint = match status {
            button::Status::Pressed => Some(alpha(accent, tint::SOFT_PRESSED)),
            button::Status::Hovered => Some(alpha(accent, tint::HOVER)),
            _ if active => Some(alpha(accent, tint::CURRENT)),
            _ => None,
        };
        button::Style {
            background: tint.map(Background::Color),
            text_color: pal().text_primary,
            border: Border { radius: pal().soft.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn tab_button(on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: None,
        text_color: if on || matches!(status, button::Status::Hovered | button::Status::Pressed) { pal().text_primary } else { pal().text_secondary },
        border: Border::default(),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Sidebar entry: muted text, accent when active.
pub fn nav_button(accent: Color, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let wash = if matches!(status, button::Status::Pressed) { Some(tint::SOFT_PRESSED) } else if hovered { Some(tint::HOVER) } else if active { Some(tint::CURRENT) } else { None };
        button::Style {
            background: wash.map(|a| Background::Color(alpha(accent, a))),
            text_color: if active { accent } else if hovered { pal().text_primary } else { pal().text_secondary },
            border: Border { radius: pal().soft.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// The button of a song card, whose face and washes are the card's (`song_card`): only the press is its own.
pub fn row_press(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: (status == button::Status::Pressed).then(|| Background::Color(alpha(accent, tint::SOFT_PRESSED))),
        text_color: pal().text_primary,
        border: Border { radius: cover_radius(size::SONG_CARD_H).into(), ..Border::default() },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// A card that is one button: a song card's face, washed under the pointer.
pub fn card_button(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(Background::Color(match status {
            button::Status::Pressed => alpha(accent, tint::SOFT_PRESSED),
            button::Status::Hovered => alpha(accent, tint::HOVER),
            _ => alpha(pal().text_primary, tint::SURFACE),
        })),
        text_color: pal().text_primary,
        border: Border { color: alpha(pal().text_primary, tint::EDGE_OFF), width: stroke::HAIRLINE, radius: cover_radius(size::SONG_CARD_H).into() },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// The row of the current place where the dimmed name box lies behind it (`motion::sliding_place`): the box's words, and a
/// wash of them under the pointer.
pub fn place_button(words: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match status {
            button::Status::Pressed => Some(Background::Color(alpha(words, tint::SOFT_PRESSED))),
            button::Status::Hovered => Some(Background::Color(alpha(words, tint::HOVER))),
            _ => None,
        },
        text_color: words,
        border: Border { radius: pal().soft.into(), ..Border::default() },
        shadow: Shadow::default(),
        snap: true,
    }
}

/// Icon-like button with no background at all; only the glyph colour changes.
pub fn bare_button(color: Color, hover: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    bare_tile_button(color, hover, pal().soft)
}

/// `bare_button` for a tile whose picture is rounded by `radius` (`cover_radius`): the button draws nothing of its own, but its
/// corners are what the pointer light follows, so they are the picture's.
pub fn bare_tile_button(color: Color, hover: Color, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: None,
        text_color: match status {
            button::Status::Hovered | button::Status::Pressed => hover,
            button::Status::Disabled => pal().text_disabled,
            _ => color,
        },
        border: Border { radius: radius.into(), ..Border::default() },
        shadow: Shadow::default(),
        snap: true,
    }
}

pub fn ghost_button(color: Color, hover: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let accent = current_accent();
        let wash = match status {
            button::Status::Pressed => Some(tint::SOFT_PRESSED),
            button::Status::Hovered => Some(tint::HOVER),
            _ => None,
        };
        button::Style {
            background: wash.map(|a| Background::Color(alpha(accent, a))),
            text_color: match status {
                button::Status::Hovered | button::Status::Pressed => hover,
                button::Status::Disabled => pal().text_disabled,
                _ => color,
            },
            border: Border { radius: pal().soft.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

pub fn mark_button(accent: Color, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let ghost = ghost_button(pal().text_secondary, pal().text_primary)(theme, status);
        if !on || matches!(status, button::Status::Disabled) {
            return ghost;
        }
        let wash = match status {
            button::Status::Pressed => tint::SOFT_PRESSED,
            button::Status::Hovered => tint::MARK + tint::HOVER,
            _ => tint::MARK,
        };
        let base = pal().bg_base;
        let tile = Color::from_rgb(base.r + (accent.r - base.r) * wash, base.g + (accent.g - base.g) * wash, base.b + (accent.b - base.b) * wash);
        // The edge keeps the tile's shape visible whatever the bar's moving colour is behind it.
        let border = Border { color: alpha(accent, tint::MARK_EDGE), width: stroke::HAIRLINE, radius: pal().soft.into() };
        button::Style { background: Some(Background::Color(tile)), text_color: crate::ui::palette::readable_on(accent, tile, crate::ui::palette::ICON_ON_FILL), border, ..ghost }
    }
}

/// An icon button that lies on a box of a cover's colour: the glyph in the colour read on it, a wash of the same under
/// the pointer.
pub fn plate_button(ink: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let wash = match status {
            button::Status::Pressed => Some(tint::SOFT_PRESSED),
            button::Status::Hovered => Some(tint::ON),
            _ => None,
        };
        button::Style { background: wash.map(|a| Background::Color(alpha(ink, a))), text_color: ink, border: Border { radius: pal().soft.into(), ..Border::default() }, shadow: Shadow::default(), snap: true }
    }
}

pub fn box_button(ink: Color, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let plain = plate_button(ink)(theme, status);
        if matches!(status, button::Status::Disabled) {
            return button::Style { text_color: alpha(ink, crate::ui::theme::namebox::ICON_OFF), ..plain };
        }
        if !on {
            return plain;
        }
        let wash = match status {
            button::Status::Pressed => tint::SOFT_PRESSED,
            button::Status::Hovered => crate::ui::theme::namebox::ICON_WASH + tint::HOVER,
            _ => crate::ui::theme::namebox::ICON_WASH,
        };
        let border = Border { color: alpha(ink, crate::ui::theme::namebox::ICON_EDGE), width: stroke::HAIRLINE, radius: pal().soft.into() };
        button::Style { background: Some(Background::Color(alpha(ink, wash))), border, ..plain }
    }
}

/// Volume slider: a hairline rail with accent progress and no handle; the rail widens
/// while the pointer is over it (the percentage is shown by the caller).
pub fn slider_style(accent: Color) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |_, status| {
        let width = match status {
            slider::Status::Active => stroke::RAIL,
            _ => stroke::RAIL_HOVER,
        };
        slider::Style {
            rail: slider::Rail {
                backgrounds: (Background::Color(accent), Background::Color(pal().track)),
                width,
                border: Border::default(),
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Rectangle { width: 0, border_radius: RADIUS.into() },
                background: Background::Color(Color::TRANSPARENT),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
        }
    }
}

/// The same rail with a small round knob, as on the phone: the equalizer's bands, whose place says more than their length.
pub fn knob_slider_style(accent: Color) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    let plain = slider_style(accent);
    move |theme, status| slider::Style {
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: size::SLIDER_KNOB },
            background: Background::Color(accent),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
        ..plain(theme, status)
    }
}

pub fn scroll_style(accent: Color) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    scroll_style_when(accent, false)
}

/// The same, but with `quiet` (the narrowest, icon-only widgets) the bar is not drawn at rest: it shows while the
/// pointer is on the widget and while it is dragged.
pub fn scroll_style_when(accent: Color, quiet: bool) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |theme, status| {
        let mut s = scrollable::default(theme, status);
        s.container = container::Style::default();
        let (v_colour, h_colour) = match status {
            scrollable::Status::Active { .. } if quiet => (Color::TRANSPARENT, Color::TRANSPARENT),
            scrollable::Status::Active { .. } => (alpha(pal().text_muted, tint::SCROLL_REST), alpha(pal().text_muted, tint::SCROLL_REST)),
            scrollable::Status::Hovered { .. } => (pal().text_secondary, pal().text_secondary),
            scrollable::Status::Dragged { is_vertical_scrollbar_dragged, is_horizontal_scrollbar_dragged, .. } => (
                if is_vertical_scrollbar_dragged { accent } else { pal().text_secondary },
                if is_horizontal_scrollbar_dragged { accent } else { pal().text_secondary },
            ),
        };
        for (rail, colour) in [(&mut s.vertical_rail, v_colour), (&mut s.horizontal_rail, h_colour)] {
            rail.background = None;
            rail.border = Border::default();
            rail.scroller = scrollable::Scroller { background: Background::Color(colour), border: Border::default() };
        }
        s
    }
}

fn edge(share: f32) -> Color {
    let p = pal();
    if p.frame <= stroke::HAIRLINE {
        alpha(p.text_primary, share)
    } else if share > tint::EDGE {
        p.border_hover
    } else if share < tint::EDGE {
        p.border_line
    } else {
        p.border_strong
    }
}

/// The surface of a secondary button: raised a step from whatever it lies on.
fn surface() -> Color {
    alpha(pal().text_primary, tint::SURFACE)
}

/// `top` laid over `under`, either or both translucent: the colour and opacity the two make together.
pub fn layer(top: Color, under: Color) -> Color {
    let a = top.a + under.a * (1.0 - top.a);
    if a <= 0.0 {
        return Color { a: 0.0, ..top };
    }
    let channel = |t: f32, u: f32| (t * top.a + u * under.a * (1.0 - top.a)) / a;
    Color { r: channel(top.r, under.r), g: channel(top.g, under.g), b: channel(top.b, under.b), a }
}

/// The hairline of a button with this `fill`: the edge laid over the fill, so it never shows as a gap round a strong one. A
/// theme with heavy borders draws its solid line as it is.
fn edged(share: f32, fill: Color) -> Color {
    if pal().frame <= stroke::HAIRLINE {
        layer(edge(share), fill)
    } else {
        edge(share)
    }
}

/// A control that belongs to Edit Mode (EAT, the corner x, DONE...). It sits over content, so it is always filled:
/// at rest the floating-surface fill with the control frame, under the pointer a step lighter with the lifted frame
/// and a faint accent wash, pressed a stronger wash; "on" is the primary look (accent fill). Soft corners like every
/// button; disabled is dark with dim words.
pub fn edit_button(accent: Color, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let (background, share, text_color) = if disabled {
            (pal().bg_base, tint::EDGE_OFF, pal().text_disabled)
        } else if on {
            let fill = if pressed { accent } else if hovered { alpha(accent, tint::EDIT_ON_HOVER) } else { alpha(accent, tint::EDIT_ON) };
            let share = if pressed { 1.0 } else if hovered { tint::EDIT_ON_HOVER } else { tint::EDIT_ON };
            (fill, if hovered || pressed { tint::EDGE_HOVER } else { tint::EDGE }, if pressed && pal() == crate::ui::palette::VIZAMBA { pal().bg_base } else { words_on_accent(accent, share) })
        } else if pressed {
            (wash(pal().bg_overlay, accent, tint::SOFT_PRESSED), tint::EDGE_HOVER, pal().text_primary)
        } else if hovered {
            (wash(pal().bg_hover, accent, tint::HOVER), tint::EDGE_HOVER, pal().text_primary)
        } else {
            (layer(surface(), pal().bg_overlay), tint::EDGE, pal().text_primary)
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color,
            border: Border { radius: pal().soft.into(), ..outline(edged(share, background), stroke::HAIRLINE) },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// A words button of Edit Mode: `size::BUTTON_H` high like every words button, with the edit look.
pub fn edit_words<'a, M: Clone + 'a>(label: impl Into<String>, accent: Color, on: bool) -> button::Button<'a, M> {
    words_button(label, edit_button(accent, on)).raised()
}

/// A switch: a softly rounded track that fills with the accent while it is on.
pub fn switch_style(accent: Color) -> impl Fn(&Theme, toggler::Status) -> toggler::Style {
    move |_, status| {
        let (on, disabled) = match status {
            toggler::Status::Active { is_toggled } | toggler::Status::Hovered { is_toggled } => (is_toggled, false),
            toggler::Status::Disabled { is_toggled } => (is_toggled, true),
        };
        let hovered = matches!(status, toggler::Status::Hovered { .. });
        toggler::Style {
            background: Background::Color(if on && !disabled { alpha(accent, tint::ON) } else { pal().track }),
            background_border_width: stroke::HAIRLINE,
            background_border_color: if disabled { pal().text_disabled } else if on { accent } else { pal().border_strong },
            foreground: Background::Color(if disabled { pal().text_disabled } else if on { accent } else if hovered { pal().text_primary } else { pal().text_secondary }),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(if disabled { pal().text_disabled } else { pal().text_primary }),
            border_radius: Some(pal().soft.into()),
            padding_ratio: 0.2,
        }
    }
}

pub fn outline_button(accent: Color, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let pressed = matches!(status, button::Status::Pressed);
        let disabled = matches!(status, button::Status::Disabled);
        let wash = if pressed { Some(tint::SOFT_PRESSED) } else if on && hovered { Some(tint::ON) } else if on { Some(tint::CURRENT) } else if hovered { Some(tint::HOVER) } else { None };
        let fill = match wash {
            _ if disabled => None,
            Some(a) => Some(layer(alpha(accent, a), surface())),
            None => Some(surface()),
        };
        let line = if disabled {
            edged(tint::EDGE_OFF, Color::TRANSPARENT)
        } else if on {
            if pal().frame > stroke::HAIRLINE { accent } else { layer(alpha(accent, tint::EDGE_ON), surface()) }
        } else {
            edged(if hovered || pressed { tint::EDGE_HOVER } else { tint::EDGE }, surface())
        };
        button::Style {
            background: fill.map(Background::Color),
            text_color: if disabled { pal().text_disabled } else if on { accent } else { pal().text_primary },
            border: Border { radius: pal().soft.into(), ..outline(line, stroke::HAIRLINE) },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// A picture to choose from (a corner shape, a pet): a framed tile on the panel colour, the chosen one in the accent.
pub fn tile_button(accent: Color, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| tile_face(accent, status, Some(pal().bg_raised), if on { accent } else { pal().border_line }, if on { stroke::SELECTED } else { stroke::HAIRLINE })
}

/// The empty tile that adds one more: a frame on the page, with the tiles' washes.
pub fn add_tile_button(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| tile_face(accent, status, None, pal().border_strong, stroke::HAIRLINE)
}

fn tile_face(accent: Color, status: button::Status, rest: Option<Color>, line: Color, width: f32) -> button::Style {
    let ground = match status {
        button::Status::Pressed => Some(alpha(accent, tint::SOFT_PRESSED)),
        button::Status::Hovered => Some(alpha(accent, tint::HOVER)),
        _ => rest,
    };
    button::Style { background: ground.map(Background::Color), text_color: pal().text_primary, border: Border { color: line, width, radius: pal().soft.into() }, ..Default::default() }
}

/// How much of the theme's background lies over a cover, `from_bottom` pixels up it, behind a tile's buttons.
pub fn tile_scrim_at(from_bottom: f32) -> f32 {
    let glyph_top = space::XS + (size::TARGET + icon_size::S) / 2.0;
    if from_bottom >= size::TILE_SCRIM_H {
        0.0
    } else if from_bottom >= glyph_top {
        tint::TILE_SCRIM_MID * (size::TILE_SCRIM_H - from_bottom) / (size::TILE_SCRIM_H - glyph_top)
    } else {
        tint::TILE_SCRIM_MID + (tint::TILE_SCRIM - tint::TILE_SCRIM_MID) * (glyph_top - from_bottom) / glyph_top
    }
}

/// The ground of the buttons on a cover, as a picture of the pixels it covers: a short fade up from the cover's foot in the
/// theme's ground colour (a flat band without gradients), for a cover `side` wide with `radius` corners on a screen of
/// `scale` pixels to a point.
///
/// The corners are cut here, pixel by pixel, not rounded by the toolkit: a cover and a fade that each smooth the same curve
/// let the cover's edge pixels through, brighter than the fade around them.
pub fn scrim_pixels(base: Color, gradients: bool, side: f32, radius: f32, scale: f32) -> (u32, u32, Vec<u8>) {
    let high = if gradients { size::TILE_SCRIM_H } else { size::TILE_BAND_H };
    foot_pixels(base, (side, high), radius, scale, |from_bottom| if gradients { tile_scrim_at(from_bottom) } else { tint::TILE_SCRIM_MID })
}

/// `scrim_pixels` for a ground `wide` by `high`, as strong as `strength` says so many pixels up from its foot.
fn foot_pixels(base: Color, (wide, high): (f32, f32), radius: f32, scale: f32, strength: impl Fn(f32) -> f32) -> (u32, u32, Vec<u8>) {
    let (wide, rows) = ((wide * scale).round() as u32, (high * scale).round() as u32);
    let r = radius * scale;
    let ground = [base.r, base.g, base.b].map(|c| (c * 255.0).round() as u8);
    let mut pixels = Vec::with_capacity((wide * rows * 4) as usize);
    for row in 0..rows {
        let from_bottom = (rows - row) as f32 - 0.5;
        let strength = strength(from_bottom / scale);
        for column in 0..wide {
            // The most of this pixel the cover may paint: all of it, but for the two corners at its foot. The toolkit smooths a
            // picture up to a pixel past its curve, and half a pixel further out where it does not start on a whole pixel.
            let (dx, dy) = (r - (column.min(wide - 1 - column) as f32 + 0.5), r - from_bottom);
            let covered = if dx > 0.0 && dy > 0.0 { (tint::COVER_REACH - (dx.hypot(dy) - r)).clamp(0.0, 1.0) } else { 1.0 };
            // More of the fade than that share: the cover is bright over a dark ground, so what little of it there is shows.
            let times = tint::COVER_OVER_GROUND;
            let cut = times * covered / (1.0 + (times - 1.0) * covered);
            pixels.extend_from_slice(&[ground[0], ground[1], ground[2], (strength * cut * 255.0).round() as u8]);
        }
    }
    (wide, rows, pixels)
}

/// The picture of a ground at a cover's foot, kept: a new picture every frame would be sent to the graphics card every
/// frame. `kind` tells apart grounds of one size.
fn kept_foot(kind: u8, (wide, high): (f32, f32), radius: f32, scale: f32, make: impl Fn(Color, bool) -> (u32, u32, Vec<u8>)) -> iced::advanced::image::Handle {
    use iced::advanced::image::Handle;
    type Look = (u8, u32, u32, u32, u32, [u8; 3], bool);
    thread_local! { static MADE: std::cell::RefCell<Vec<(Look, Handle)>> = const { std::cell::RefCell::new(Vec::new()) }; }
    let (gradients, base) = (pal().gradients, pal().bg_base);
    let ground = [base.r, base.g, base.b].map(|c| (c * 255.0) as u8);
    let look: Look = (kind, (wide * scale).round() as u32, (high * scale).round() as u32, (radius * scale).to_bits(), scale.to_bits(), ground, gradients);
    MADE.with_borrow_mut(|made| {
        if let Some((_, picture)) = made.iter().find(|(of, _)| *of == look) {
            return picture.clone();
        }
        let (wide, rows, pixels) = make(base, gradients);
        let picture = Handle::from_rgba(wide, rows, pixels);
        // A grid has one size; more than a few means the window is being resized.
        if made.len() >= size::SCRIMS_KEPT {
            made.remove(0);
        }
        made.push((look, picture.clone()));
        picture
    })
}

/// The fade for a cover `side` wide with `radius` corners.
pub fn tile_fade(side: f32, radius: f32, scale: f32) -> crate::motion::reveal::Fade {
    let high = if pal().gradients { size::TILE_SCRIM_H } else { size::TILE_BAND_H };
    let picture = kept_foot(0, (side, high), radius, scale, |base, gradients| scrim_pixels(base, gradients, side, radius, scale));
    crate::motion::reveal::Fade { picture: Some(picture), high }
}

/// How much of the theme's background lies over a picture, `from_bottom` pixels up it, under the words at its foot.
pub fn picture_veil_at(from_bottom: f32, gradients: bool) -> f32 {
    let words = size::PICTURE_WORDS_H;
    if !gradients {
        if from_bottom <= words + space::XS { tint::PICTURE_FOOT } else { 0.0 }
    } else if from_bottom >= words {
        tint::PICTURE_WORDS * (1.0 - (from_bottom - words) / (size::PICTURE_VEIL_H - words)).max(0.0)
    } else {
        tint::PICTURE_WORDS + (tint::PICTURE_FOOT - tint::PICTURE_WORDS) * (1.0 - from_bottom / words)
    }
}

/// The veil under the words on a picture `wide` with `radius` corners, `size::PICTURE_VEIL_H` high.
pub fn picture_veil(wide: f32, radius: f32, scale: f32) -> iced::advanced::image::Handle {
    let area = (wide, size::PICTURE_VEIL_H);
    kept_foot(1, area, radius, scale, |base, gradients| foot_pixels(base, area, radius, scale, |up| picture_veil_at(up, gradients)))
}

/// A button on a cover: bright words on the fade, and the player bar's small tile while what it toggles is on (an accent
/// glyph alone does not read over a picture).
pub fn cover_button(accent: Color, on: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let style = if on {
            mark_button(accent, true)(theme, status)
        } else {
            ghost_button(pal().text_primary, pal().text_primary)(theme, status)
        };
        // As much of it as there is while the tile's buttons come in or go out.
        faded(style, crate::motion::reveal::shown())
    }
}

/// `style` with everything it draws at `a` of its strength.
fn faded(mut style: button::Style, a: f32) -> button::Style {
    if a < 1.0 {
        style.text_color.a *= a;
        style.border.color.a *= a;
        if let Some(Background::Color(ground)) = &mut style.background {
            ground.a *= a;
        }
    }
    style
}

fn words_on_accent(accent: Color, share: f32) -> Color {
    use crate::ui::palette::{ink, readable_on, WORDS_ON_FILL};
    let base = pal().bg_base;
    let fill = Color::from_rgb(base.r + (accent.r - base.r) * share, base.g + (accent.g - base.g) * share, base.b + (accent.b - base.b) * share);
    let words = ink(&pal(), accent, share);
    let lit = layer(alpha(Color::WHITE, tint::SHEEN_TOP), fill);
    // A flat button has no light on it, and on a pale one the light only helps the words: they are moved only where they
    // would not read.
    let raised = pal().gradients && pal().frame <= stroke::HAIRLINE && crate::ui::palette::luminance(fill) <= tint::SHEEN_PALE;
    readable_on(words, if raised { lit } else { fill }, WORDS_ON_FILL)
}

/// The primary words button: the answer the box is asking for. An accent fill (`tint.edit_on`), a hairline of light and
/// bright words; stronger under the pointer, solid while pressed. At most one in a box.
pub fn primary_style(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let fill = match status {
            button::Status::Pressed => accent,
            button::Status::Hovered => alpha(accent, tint::EDIT_ON_HOVER),
            _ => alpha(accent, tint::EDIT_ON),
        };
        let line = if disabled {
            edged(tint::EDGE_OFF, Color::TRANSPARENT)
        } else if pal().frame > stroke::HAIRLINE {
            accent
        } else {
            edged(if matches!(status, button::Status::Hovered | button::Status::Pressed) { tint::EDGE_HOVER } else { tint::EDGE }, fill)
        };
        button::Style {
            background: (!disabled).then_some(Background::Color(fill)),
            text_color: if disabled {
                pal().text_disabled
            } else if matches!(status, button::Status::Pressed) && pal() == crate::ui::palette::VIZAMBA {
                pal().bg_base
            } else {
                let share = match status {
                    button::Status::Pressed => 1.0,
                    button::Status::Hovered => tint::EDIT_ON_HOVER,
                    _ => tint::EDIT_ON,
                };
                words_on_accent(accent, share)
            },
            border: Border { radius: pal().soft.into(), ..outline(line, stroke::HAIRLINE) },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// The quiet words button (LATER, DECLINE, DISMISS): no frame and no wash at rest, softer words; the wash and bright
/// words come with the pointer.
pub fn quiet_style(accent: Color) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let wash = match status {
            button::Status::Pressed => Some(tint::SOFT_PRESSED),
            button::Status::Hovered => Some(tint::HOVER),
            _ => None,
        };
        button::Style {
            background: wash.map(|a| Background::Color(alpha(accent, a))),
            text_color: match status {
                button::Status::Disabled => pal().text_disabled,
                button::Status::Hovered | button::Status::Pressed => pal().text_primary,
                _ => pal().text_secondary,
            },
            border: Border { radius: pal().soft.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// A words button (CAPTION, medium, upper case by the caller): always `size::BUTTON_H` high with
/// `space.m` at its sides and the words centred, whatever its text. Give it `.on_press(..)`.
pub fn text_button<'a, M: Clone + 'a>(label: impl Into<String>, accent: Color, on: bool) -> button::Button<'a, M> {
    words_button(label, outline_button(accent, on)).raised()
}

pub fn primary_button<'a, M: Clone + 'a>(label: impl Into<String>, accent: Color) -> button::Button<'a, M> {
    words_button(label, primary_style(accent)).raised()
}

pub fn quiet_button<'a, M: Clone + 'a>(label: impl Into<String>, accent: Color) -> button::Button<'a, M> {
    words_button(label, quiet_style(accent)).tactile()
}

/// A words button whose label changes while it works (CONNECTING…, SAVING…): as wide as the widest of `others` too, so
/// nothing beside it moves when the words change.
pub fn holding_button<'a, M: Clone + 'a>(label: impl Into<String>, others: impl IntoIterator<Item = String>, accent: Color, primary: bool) -> button::Button<'a, M> {
    let label = label.into();
    let words = |words: String| text(words).size(ty::CAPTION).font(body_medium()).wrapping(text::Wrapping::None);
    // The other labels take no height and draw nothing: they only give the button its width.
    let room = others.into_iter().filter(|o| *o != label).map(|o| Element::from(container(words(o).color(Color::TRANSPARENT)).height(Length::Fixed(0.0)).clip(true)));
    let held = iced::widget::Column::with_children(std::iter::once(Element::from(words(label.clone()))).chain(room)).align_x(iced::Alignment::Center);
    let made = button(container(held).center_y(Length::Fill)).height(Length::Fixed(size::BUTTON_H)).padding([0.0, space::M]);
    if primary { made.style(primary_style(accent)).raised() } else { made.style(outline_button(accent, false)).raised() }
}

fn words_button<'a, M: Clone + 'a>(label: impl Into<String>, style: impl Fn(&Theme, button::Status) -> button::Style + 'a) -> button::Button<'a, M> {
    button(container(text(label.into()).size(ty::CAPTION).font(body_medium()).wrapping(text::Wrapping::None)).center_y(Length::Fill))
        .height(Length::Fixed(size::BUTTON_H))
        .padding([0.0, space::M])
        .style(style)
}

/// The player bar's buttons: no frame, a faint accent wash only under the pointer (a stronger
/// one while pressed); a button that is on turns its icon accent and has no background. `fade` (1 = fully visible) lets a button fade out.
pub fn soft_button(accent: Color, on: bool, fade: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let disabled = matches!(status, button::Status::Disabled);
        let pressed = matches!(status, button::Status::Pressed);
        // Being on shows in the icon's colour only: no background stays behind it.
        let wash = if pressed { Some(tint::SOFT_PRESSED) } else if hovered { Some(tint::HOVER) } else { None };
        let ink = if disabled { pal().text_disabled } else if on { accent } else if hovered { pal().text_primary } else { pal().text_secondary };
        button::Style {
            background: wash.map(|a| Background::Color(alpha(accent, a * fade))),
            text_color: alpha(ink, ink.a * fade),
            border: Border { radius: pal().soft.into(), ..Border::default() },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

/// Outline drawn around a section while editing the layout. The same look frames the
/// drop indicator and dialogs, so "this box" always reads the same.
pub fn frame_style(accent: Color, selected: bool, lifted: bool) -> container::Style {
    let line = if selected { accent } else { pal().border_strong };
    container::Style {
        background: Some(Background::Color(if lifted { pal().bg_lifted } else { pal().bg_raised })),
        border: outline(if lifted { alpha(line, tint::LIFTED) } else { line }, if selected { stroke::SELECTED } else { stroke::HAIRLINE }),
        ..Default::default()
    }
}

/// The padding that makes a drop-down box as high as a words button (`size::BUTTON_H`) around one line of body text.
pub fn pick_padding() -> Padding {
    Padding { top: (size::BUTTON_H - ty::BODY * 1.3) / 2.0, bottom: (size::BUTTON_H - ty::BODY * 1.3) / 2.0, left: space::M, right: space::M }
}

/// How wide a drop-down is: `least`, or what its longest choice needs in the language shown, so a choice is never cut.
pub fn pick_width<T: std::fmt::Display>(choices: impl IntoIterator<Item = T>, least: f32) -> f32 {
    let pad = pick_padding();
    // The arrow is as wide as a letter is high.
    let around = pad.left + pad.right + space::XS + ty::BODY;
    let longest = choices.into_iter().map(|c| drawn_width(&c.to_string(), ty::BODY, body_font())).fold(0.0, f32::max);
    (((longest + around) / space::XXS).ceil() * space::XXS).max(least)
}

/// A drop-down box looks like a words button, as high as one (`pick_padding`): the faint accent wash at rest, the frame, words and arrow
/// turning accent under the pointer, the stronger wash while it is open.
pub fn pick_style(accent: Color) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, status| {
        let opened = matches!(status, pick_list::Status::Opened { .. });
        let hovered = matches!(status, pick_list::Status::Hovered);
        pick_list::Style {
            text_color: if opened { accent } else { pal().text_primary },
            placeholder_color: pal().text_secondary,
            handle_color: if opened { accent } else if hovered { pal().text_primary } else { pal().text_secondary },
            background: Background::Color(if opened { layer(alpha(accent, tint::CURRENT), surface()) } else if hovered { layer(alpha(accent, tint::HOVER), surface()) } else { surface() }),
            border: Border { radius: pal().soft.into(), ..outline(if opened { accent } else { edged(if hovered { tint::EDGE_HOVER } else { tint::EDGE }, surface()) }, stroke::HAIRLINE) },
        }
    }
}

pub fn pick_menu_style(accent: Color) -> impl Fn(&Theme) -> overlay::menu::Style {
    move |_| overlay::menu::Style {
        background: Background::Color(pal().bg_overlay),
        border: Border { radius: pal().soft.into(), ..outline(pal().border_strong, stroke::HAIRLINE) },
        text_color: pal().text_primary,
        selected_text_color: pal().text_primary,
        selected_background: Background::Color(alpha(accent, tint::HOVER)),
        shadow: Shadow::default(),
    }
}

pub fn edit_outline(accent: Color, selected: bool, lifted: bool) -> container::Style {
    let line = if selected { accent } else { pal().border_strong };
    // The selected widget also carries a faint accent wash over its whole area, so it reads as picked up from far away.
    container::Style {
        background: if lifted { Some(Background::Color(alpha(pal().bg_lifted, tint::LIFTED_FILL))) } else if selected { Some(Background::Color(alpha(accent, tint::CURRENT))) } else { None },
        border: outline(if lifted { alpha(line, tint::LIFTED) } else { line }, if selected { stroke::SELECTED } else { stroke::HAIRLINE }),
        ..Default::default()
    }
}

/// A structural card in the flow of a page (the changelog, update notes, the Now playing label): sharp, on the panel
/// fill, with a hairline.
pub fn panel_card_style() -> container::Style {
    frame_style(pal().border_line, false, false)
}

/// A floating surface (menu, popover, dialog, notice, tooltip card): the lighter overlay fill, the control frame
/// colour and the soft corner, so it lifts off the page without a shadow.
pub fn card_style() -> container::Style {
    container::Style {
        background: Some(Background::Color(pal().bg_overlay)),
        border: Border { radius: pal().soft.into(), ..outline(pal().border_strong, stroke::HAIRLINE) },
        ..Default::default()
    }
}

/// Text field: dark, square, accent outline while typing.
pub fn input_style(accent: Color) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        let hovered = matches!(status, text_input::Status::Hovered);
        text_input::Style {
            background: Background::Color(if hovered || focused { pal().bg_field_hover } else { pal().bg_field }),
            border: Border { radius: pal().soft.into(), ..outline(if focused { accent } else if hovered { pal().border_hover } else { pal().border_line }, stroke::HAIRLINE) },
            icon: pal().text_secondary,
            placeholder: pal().text_secondary,
            value: pal().text_primary,
            selection: alpha(accent, tint::SELECTION),
        }
    }
}

/// A text field that is a row of a box: no face of its own at rest, the accent's line round it while it has the keyboard.
pub fn boxed_input_style(accent: Color, corners: iced::border::Radius) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    let own = input_style(accent);
    move |theme, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        let resting = !focused && !matches!(status, text_input::Status::Hovered);
        let base = own(theme, status);
        text_input::Style {
            background: if resting { Background::Color(Color::TRANSPARENT) } else { base.background },
            border: Border { radius: corners, ..outline(if focused { accent } else { Color::TRANSPARENT }, stroke::HAIRLINE) },
            ..base
        }
    }
}

/// A text field of several lines: the same box as `input_style`'s.
pub fn editor_style(accent: Color) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style {
    move |_, status| {
        let focused = matches!(status, text_editor::Status::Focused { .. });
        let hovered = matches!(status, text_editor::Status::Hovered);
        text_editor::Style {
            background: Background::Color(if hovered || focused { pal().bg_field_hover } else { pal().bg_field }),
            border: Border { radius: pal().soft.into(), ..outline(if focused { accent } else if hovered { pal().border_hover } else { pal().border_line }, stroke::HAIRLINE) },
            placeholder: pal().text_secondary,
            value: pal().text_primary,
            selection: alpha(accent, tint::SELECTION),
        }
    }
}

fn wash(base: Color, accent: Color, t: f32) -> Color {
    Color { r: base.r + (accent.r - base.r) * t, g: base.g + (accent.g - base.g) * t, b: base.b + (accent.b - base.b) * t, a: 1.0 }
}

/// The search field: a soft fill a little lighter than what is around it, with no frame; only
/// while it has the keyboard does a hairline in the accent show where the text goes.
pub fn search_style(accent: Color) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        let hovered = matches!(status, text_input::Status::Hovered);
        text_input::Style {
            // The soft fill carries the accent like the outlined buttons do (a faint wash, more under the pointer and while typing).
            background: Background::Color(wash(if hovered || focused { pal().bg_field_hover } else { pal().bg_field }, accent, if hovered || focused { tint::HOVER } else { tint::CURRENT })),
            border: iced::Border { color: if focused { accent } else { Color::TRANSPARENT }, width: if focused { stroke::HAIRLINE } else { 0.0 }, radius: pal().soft.into() },
            icon: pal().text_secondary,
            placeholder: pal().text_secondary,
            value: pal().text_primary,
            selection: alpha(accent, tint::SELECTION),
        }
    }
}

// ---- Phosphor icons (https://phosphoricons.com, MIT) ----

/// Glyphs of the Phosphor font (the "regular" and "fill" weights share these codes).
pub mod ph {
    pub const STOP_CIRCLE: char = '\u{e46e}';
    pub const INTERSECT: char = '\u{e2d2}';
    pub const WAVEFORM: char = '\u{e802}';
    /// The Radio page (internet radio stations). `RADIO` below is Start radio, from a song: another thing.
    pub const BROADCAST: char = '\u{e0f2}';
    /// Start radio from a song (similar songs).
    pub const RADIO: char = '\u{e77e}';
    /// Share a link to a song, album or playlist.
    pub const SHARE: char = '\u{e406}';
    pub const MAGIC_WAND: char = '\u{e6b6}';
    /// A smart playlist: a list that is made by a search.
    pub const LIST_MAGNIFYING_GLASS: char = '\u{ebe0}';
    pub const LINK: char = '\u{e2e2}';
    pub const CLOUD_CHECK: char = '\u{e1b0}';
    pub const FILES: char = '\u{e710}';
    pub const TRANSLATE: char = '\u{e4a2}';
    pub const SPARKLE: char = '\u{e6a2}';
    pub const MAGNIFYING_GLASS_PLUS: char = '\u{e310}';
    pub const PULSE: char = '\u{e000}';
    pub const CLOUD_ARROW_DOWN: char = '\u{e1ac}';
    pub const HARD_DRIVES: char = '\u{e2a0}';
    pub const DATABASE: char = '\u{e1de}';
    pub const NEWSPAPER: char = '\u{e344}';
    pub const ARROW_SQUARE_OUT: char = '\u{e5de}';
    pub const ARROW_LINE_DOWN: char = '\u{e05c}';
    pub const HOURGLASS_SIMPLE: char = '\u{e2ba}';
    pub const IMAGES: char = '\u{e836}';
    pub const SPEAKER_HIFI: char = '\u{ea08}';
    pub const HEADPHONES: char = '\u{e2a6}';
    pub const HEADSET: char = '\u{e584}';
    pub const ARROW_UP: char = '\u{e08e}'; // one step more
    pub const SWATCHES: char = '\u{e5b8}'; // themes
    pub const ARROW_DOWN: char = '\u{e03e}'; // one step less
    pub const WRENCH: char = '\u{e5d4}';
    pub const BUG: char = '\u{e5f4}';
    pub const BROOM: char = '\u{ec54}';
    pub const PLAY: char = '\u{e3d0}';
    pub const PAUSE: char = '\u{e39e}';
    pub const SKIP_BACK: char = '\u{e5a4}';
    pub const SKIP_FORWARD: char = '\u{e5a6}';
    pub const SPEAKER_HIGH: char = '\u{e44a}';
    pub const STAR: char = '\u{e46a}';
    pub const SHUFFLE: char = '\u{e422}';
    pub const DICE_FIVE: char = '\u{e1ee}'; // surprise me
    pub const CLOUD_SLASH: char = '\u{e1b6}'; // let a kept-offline album go
    pub const BELL: char = '\u{e0ce}'; // the notifications
    pub const ARROWS_CLOCKWISE: char = '\u{e094}';
    pub const SPEAKER_X: char = '\u{e45c}'; // muted
    pub const LIGHTNING: char = '\u{e2de}'; // volume boost
    pub const SLIDERS_HORIZONTAL: char = '\u{e432}'; // settings: playback
    pub const PLUGS_CONNECTED: char = '\u{eb5a}'; // settings: server
    pub const PALETTE: char = '\u{e6c8}'; // settings: appearance
    pub const PAW_PRINT: char = '\u{e648}'; // settings: pets
    pub const HEART: char = '\u{e2a8}'; // settings: support Vizamba
    pub const BOOKS: char = '\u{e758}'; // settings: library
    pub const DESKTOP: char = '\u{e560}'; // settings: window
    pub const KEYBOARD: char = '\u{e2d8}'; // settings: shortcuts
    pub const REPEAT: char = '\u{e3f6}';
    pub const REPEAT_ONCE: char = '\u{e3f8}';
    pub const HOUSE: char = '\u{e2c2}';
    pub const MICROPHONE_STAGE: char = '\u{e75c}';
    pub const VINYL_RECORD: char = '\u{ecac}';
    pub const MUSIC_NOTES: char = '\u{e340}';
    pub const PLAYLIST: char = '\u{e6aa}';
    pub const TAG: char = '\u{e478}';
    pub const GEAR: char = '\u{e270}';
    pub const DOTS_THREE: char = '\u{e1fe}'; // the player bar's overflow menu
    pub const FOLDER_OPEN: char = '\u{e256}'; // local music
    pub const X: char = '\u{e4f6}';
    pub const LIST_PLUS: char = '\u{e2f8}';
    pub const PUSH_PIN: char = '\u{e3e2}';
    pub const QUOTES: char = '\u{e660}'; // lyrics
    pub const CHART_BAR: char = '\u{e150}'; // the visualizer
    pub const GLOBE: char = '\u{e288}'; // settings: online
    pub const ARROWS_OUT: char = '\u{e0a2}'; // full screen
    pub const ARROWS_IN: char = '\u{e09a}'; // leave full screen
    pub const DOWNLOAD_SIMPLE: char = '\u{e20c}'; // keep offline
    pub const TRASH: char = '\u{e4a6}'; // delete
    pub const CARET_LEFT: char = '\u{e138}'; // back, previous
    pub const CARET_RIGHT: char = '\u{e13a}'; // next
    pub const CARET_DOWN: char = '\u{e136}'; // open
    pub const CARET_UP: char = '\u{e13c}'; // close (a list opened with a down caret)
    pub const PLUS: char = '\u{e3d4}'; // add back
    pub const ARROWS_IN_LINE_VERTICAL: char = '\u{e532}'; // back to the current lyric line
    pub const MAGNIFYING_GLASS: char = '\u{e30c}'; // search
    pub const USER: char = '\u{e4c2}'; // an artist without a picture
    pub const USER_GEAR: char = '\u{e4cc}'; // who may add to the DJ's queue
    pub const USER_PLUS: char = '\u{e4d0}'; // follow someone
    pub const USER_MINUS: char = '\u{e4ce}'; // stop following
    pub const SMILEY: char = '\u{e436}'; // react: laugh
    pub const SHARE_NETWORK: char = '\u{e408}'; // suggest to someone
    pub const CROWN: char = '\u{e614}'; // the DJ of a party
    pub const USERS_THREE: char = '\u{e68e}'; // a party; invite to the party
    pub const SIGN_OUT: char = '\u{e42a}'; // leave the party
    pub const SCISSORS: char = '\u{eae0}'; // cut text
    pub const CLIPBOARD_TEXT: char = '\u{e198}'; // paste text
    pub const SELECTION_ALL: char = '\u{e746}'; // select all the text
    pub const LOCK_SIMPLE: char = '\u{e308}'; // keep in place (pinned position)
    pub const PENCIL_SIMPLE: char = '\u{e3b4}'; // edit the layout
    pub const NOTE_PENCIL: char = '\u{e34c}'; // edit a text
    pub const IMAGE: char = '\u{e2ca}'; // choose a picture
    pub const ARROWS_OUT_CARDINAL: char = '\u{e0a4}'; // auto-scroll marker
    pub const CHECK: char = '\u{e182}'; // already there
    pub const INFO: char = '\u{e2ce}'; // details about a song; a notice that only informs
    pub const WARNING: char = '\u{e4e0}'; // a notice that reports an error
    pub const QR_CODE: char = '\u{e3e6}'; // sign in with a code
    pub const DEVICE_MOBILE: char = '\u{e1e0}'; // your phone
    pub const LAPTOP: char = '\u{e586}'; // a computer
    /// Casting to speakers and screens (Phosphor's `screencast`). `BROADCAST` is the Radio page: another thing.
    pub const SCREENCAST: char = '\u{e404}';
    /// A player with a screen (a TV, a Chromecast).
    pub const TELEVISION: char = '\u{e754}';
    pub const DEVICES: char = '\u{eba4}'; // your devices: play somewhere else
    pub const SHIELD_CHECK: char = '\u{e40c}'; // sealed, only for the other device
    pub const CHECK_CIRCLE: char = '\u{e184}'; // the last step
    pub const BACKSPACE: char = '\u{e0ae}'; // clear a text field
    pub const TEXT_AA: char = '\u{e6ee}'; // how text looks (the lyrics options)
    pub const CLOCK_COUNTER_CLOCKWISE: char = '\u{e1a0}'; // history: what was played
    pub const QUEUE: char = '\u{e6ac}'; // add to the queue
    pub const PROHIBIT: char = '\u{e3de}'; // avoid: never suggest it
    pub const PICTURE_IN_PICTURE: char = '\u{e64c}'; // the lyrics in a window of their own
    pub const MINUS: char = '\u{e32a}'; // minimize the window
    pub const SQUARE: char = '\u{e45e}'; // maximize the window
    pub const COPY: char = '\u{e1ca}'; // bring a maximized window back
    pub const CROSSHAIR: char = '\u{e1d6}'; // focus mode
    pub const ARROWS_DOWN_UP: char = '\u{e098}'; // swap places
    pub const STACK_SIMPLE: char = '\u{e468}'; // take a widget out of a stack
    pub const ARROW_COUNTER_CLOCKWISE: char = '\u{e038}'; // reset to the default
    pub const ARROW_CLOCKWISE: char = '\u{e036}'; // try a song that could not be played again
    pub const ARROW_ELBOW_DOWN_RIGHT: char = '\u{e046}'; // play next: right after this song

    pub fn caret_start() -> char {
        caret(false, crate::i18n::is_rtl())
    }

    /// The caret towards where a line ends: into a page, next, a closed disclosure. It points left in a mirrored window.
    pub fn caret_end() -> char {
        caret(true, crate::i18n::is_rtl())
    }

    pub(super) fn caret(end: bool, rtl: bool) -> char {
        if end != rtl { CARET_RIGHT } else { CARET_LEFT }
    }
}

/// An icon as text: put it in a button or a row like any other text.
pub fn icon<'a>(glyph: char, size: f32) -> text::Text<'a> {
    text(glyph.to_string()).font(PHOSPHOR).size(size)
}

pub fn icon_button<'a, M: Clone + 'a>(glyph: char, px: f32) -> button::Button<'a, M> {
    icon_button_of(icon(glyph, px))
}

/// `icon_button` holding something that draws the icon (one that fades in when it changes).
pub fn icon_button_of<'a, M: Clone + 'a>(glyph: impl Into<Element<'a, M>>) -> button::Button<'a, M> {
    button(container(glyph).center(Length::Fill)).width(Length::Fixed(size::TARGET)).height(Length::Fixed(size::TARGET)).padding(0.0).tactile()
}

/// A square icon button `side` pixels wide and tall (the same height as a text field, say).
pub fn icon_box<'a, M: Clone + 'a>(glyph: char, px: f32, side: f32) -> button::Button<'a, M> {
    button(container(icon(glyph, px)).center(Length::Fill)).width(Length::Fixed(side)).height(Length::Fixed(side)).padding(0.0).tactile()
}

pub fn field_padding() -> Padding {
    Padding { top: space::XS, bottom: space::XS, left: space::S, right: space::S }
}

/// The same for the login's fields, which are the rows of a box.
pub fn login_padding() -> Padding {
    let line = size::FIELD_H - 2.0 * space::XS;
    Padding::from([(size::LOGIN_FIELD_H - line) / 2.0, space::M])
}

pub fn field_line() -> text::LineHeight {
    text::LineHeight::Absolute((size::FIELD_H - 2.0 * space::XS).into())
}

pub fn line_beside_body() -> text::LineHeight {
    text::LineHeight::Absolute(text::LineHeight::default().to_absolute(ty::BODY.into()))
}

/// The search field used on Home and on list pages: a magnifier inside, `size::FIELD_H` high.
/// A search field's hint in a field this wide: just "Search" where the whole hint would be cut beside the magnifier and
/// the clear button.
pub fn search_hint(hint: &str, width: f32) -> &str {
    let room = width - 2.0 * space::XS - icon_size::S - size::FIELD_H;
    if drawn_width(hint, ty::BODY, body_font()) <= room { hint } else { crate::i18n::tr("Search") }
}

pub fn search_field<'a, M: Clone + 'a>(placeholder: &str, value: &str, accent: Color, on_input: impl Fn(String) -> M + 'a) -> text_input::TextInput<'a, M> {
    text_input(placeholder, value)
        .on_input(on_input)
        .size(ty::BODY)
        .line_height(text::LineHeight::Absolute((size::FIELD_H - 2.0 * space::XS).into()))
        // Room on the right for the clear icon that sits inside the field.
        .padding(Padding { top: space::XS, bottom: space::XS, left: space::XS, right: size::FIELD_H })
        .icon(text_input::Icon {
            font: PHOSPHOR,
            code_point: ph::MAGNIFYING_GLASS,
            size: Some(icon_size::S.into()),
            spacing: space::XS,
            side: text_input::Side::Left,
        })
        .style(search_style(accent))
}

pub fn tip<'a, M: 'a>(content: impl Into<Element<'a, M>>, label: &str) -> Element<'a, M> {
    tip_at(content, label, tooltip::Position::Top)
}

pub fn cut_tip<'a, M: 'a>(full: &str, shown: &str, body: impl Into<Element<'a, M>>) -> Element<'a, M> {
    if shown == full {
        body.into()
    } else {
        tip(body, full)
    }
}

/// While a small notice sits on the thing that was clicked (`pin_notice`), tooltips stay away: the two would be drawn over each other.
static TIPS_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_tips_off(off: bool) {
    TIPS_OFF.store(off, std::sync::atomic::Ordering::Relaxed);
}

/// Tooltip on a chosen side.
pub fn tip_at<'a, M: 'a>(content: impl Into<Element<'a, M>>, label: &str, position: tooltip::Position) -> Element<'a, M> {
    if TIPS_OFF.load(std::sync::atomic::Ordering::Relaxed) {
        return content.into();
    }
    // No colour of their own: the words take the bubble's, which fades in with it.
    let words = container(text(label.to_owned()).size(ty::CAPTION)).padding([space::XXS, space::XS]);
    let look = container::Style {
        text_color: Some(pal().text_primary),
        background: Some(Background::Color(pal().bg_overlay)),
        border: Border { radius: pal().soft.into(), ..outline(pal().border_strong, stroke::HAIRLINE) },
        ..Default::default()
    };
    crate::motion::tooltip::tooltip(content, words, position, look).gap(space::XXS).delay(motion::TOOLTIP_DELAY).into()
}

/// What a glass panel looks like `at` this share of its height: for something that has to fade into it.
pub fn glass_colour(accent: Color, at: f32) -> Color {
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let (top, mid, none) = (alpha(accent, tint::GLASS_TOP), alpha(Color::WHITE, tint::GLASS_MID), alpha(Color::WHITE, 0.0));
    let (a, b, t) = if at < tint::GLASS_MID_AT { (top, mid, at / tint::GLASS_MID_AT) } else { (mid, none, (at - tint::GLASS_MID_AT) / (1.0 - tint::GLASS_MID_AT)) };
    let t = t.clamp(0.0, 1.0);
    let (r, g, bl, over) = (mix(a.r, b.r, t), mix(a.g, b.g, t), mix(a.b, b.b, t), mix(a.a, b.a, t));
    let base = pal().bg_base;
    Color::from_rgb(mix(base.r, r, over), mix(base.g, g, over), mix(base.b, bl, over))
}

/// "Glass": a faint accent-tinted sheen fading down, with a thin light border.
pub fn glass(accent: Color) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(
            iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)) // top to bottom
                .add_stop(0.0, alpha(accent, tint::GLASS_TOP))
                .add_stop(tint::GLASS_MID_AT, alpha(Color::WHITE, tint::GLASS_MID))
                .add_stop(1.0, alpha(Color::WHITE, 0.0))
                .into(),
        )),
        border: outline(pal().border_glass, stroke::HAIRLINE),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::ph;
    use super::{scrim_pixels, size, space, tile_scrim_at, tint};
    use crate::ui::palette::{contrast, of, Own, Style, ICON_ON_FILL};
    use iced::Color;

    #[test]
    fn the_fade_under_a_tiles_buttons_is_strongest_at_the_covers_foot() {
        let (wide, rows, pixels) = scrim_pixels(Color::BLACK, true, 220.0, 8.0, 1.0);
        assert_eq!((wide, rows), (220, size::TILE_SCRIM_H as u32));
        assert_eq!(pixels.len(), (wide * rows * 4) as usize);
        let at = |row: u32| pixels[((row * wide + wide / 2) * 4 + 3) as usize];
        assert!(at(0) < 4, "nothing at its top: {}", at(0));
        assert!((1..rows).all(|r| at(r) >= at(r - 1)), "only stronger towards the foot");
        assert!(at(rows - 1) >= (tint::TILE_SCRIM * 255.0) as u8 - 3, "{}", at(rows - 1));
        // Without gradients it is one flat band.
        let (wide, rows, flat) = scrim_pixels(Color::BLACK, false, 220.0, 0.0, 2.0);
        assert_eq!((wide, rows), (440, size::TILE_BAND_H as u32 * 2));
        assert!(flat.chunks(4).all(|p| p[3] == flat[3]));
    }

    /// The cover smooths its rounded corner over part of a pixel, and the fade lies on it: no pixel there may show the cover
    /// through, wherever in a pixel the cover starts (the toolkit's curve then sits up to half a pixel further out).
    #[test]
    fn the_fade_leaves_no_pixel_of_the_cover_showing_at_its_corners() {
        for scale in [1.0, 1.1, 1.25, 2.0] {
            let (wide, rows, pixels) = scrim_pixels(Color::BLACK, true, 221.3, 8.0, scale);
            let r = 8.0 * scale;
            let (bright, ground) = (1.0_f32, 0.12_f32);
            for y in rows - r.ceil() as u32..rows {
                // What the fade is on this row, away from the corners.
                let strength = pixels[((y * wide + wide / 2) * 4 + 3) as usize] as f32 / 255.0;
                for x in 0..r.ceil() as u32 {
                    for column in [x, wide - 1 - x] {
                        let shade = pixels[((y * wide + column) * 4 + 3) as usize] as f32 / 255.0;
                        let (dx, dy) = (r - (x as f32 + 0.5), r - ((rows - 1 - y) as f32 + 0.5));
                        let past = if dx > 0.0 && dy > 0.0 { dx.hypot(dy) - r } else { -0.5 };
                        // A picture is smoothed up to a pixel past its curve, a box the toolkit draws half of one.
                        for (end, moved) in [(1.0_f32, -0.5_f32), (1.0, 0.0), (1.0, 0.25), (1.0, 0.5), (0.5, 0.0), (0.5, 0.5)] {
                            let covered = (end - (past - moved)).clamp(0.0, 1.0);
                            let seen = (1.0 - shade) * (covered * bright + (1.0 - covered) * ground);
                            let ideal = covered * bright * (1.0 - strength) + (1.0 - covered) * ground;
                            assert!(seen - ideal < 0.03, "scale {scale} moved {moved} at {column},{y}: {seen} for {ideal}");
                        }
                        // And the fade does not spread past the corner by more than the pixel it takes to do so.
                        assert!(past < 1.5 || shade == 0.0, "spills at {column},{y}: {past} past, {shade}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_four_buttons_fit_on_the_narrowest_cover() {
        let (buttons, gaps) = (4.0 * size::TARGET, 3.0 * space::XS);
        assert!(buttons + gaps + 2.0 * space::XXS <= size::TILE_MIN);
    }

    #[test]
    fn a_tile_buttons_glyph_reads_over_any_cover() {
        // The glyphs' upper end is where the fade is weakest behind them.
        let top = space::XS + (size::TARGET + crate::ui::theme::icon_size::S) / 2.0;
        for style in Style::BUILT_IN {
            for light in [false, true] {
                let p = of(style, light, &Own::default());
                // The worst cover for a glyph is one as light (or as dark) as the glyph itself.
                let cover = if p.light { Color::BLACK } else { Color::WHITE };
                let a = tile_scrim_at(top);
                let mix = |b: f32, c: f32| c + (b - c) * a;
                let fill = Color::from_rgb(mix(p.bg_base.r, cover.r), mix(p.bg_base.g, cover.g), mix(p.bg_base.b, cover.b));
                let c = contrast(p.text_primary, fill);
                assert!(c >= ICON_ON_FILL, "{style:?} light={light}: {c}");
            }
        }
    }

    #[test]
    fn an_arrow_points_the_way_the_language_is_read() {
        assert_eq!((ph::caret(true, false), ph::caret(false, false)), (ph::CARET_RIGHT, ph::CARET_LEFT));
        assert_eq!((ph::caret(true, true), ph::caret(false, true)), (ph::CARET_LEFT, ph::CARET_RIGHT));
    }
}
