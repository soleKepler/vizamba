use std::sync::RwLock;

use iced::Color;
use serde::{Deserialize, Serialize};

/// What a theme decides: colours, corners, borders, its title and body fonts, and whether it glows. Spacing and shadows are
/// not part of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    /// The font of titles (page names, headers) and of everything else.
    pub title: Face,
    pub body: Face,
    /// Page glows and the coloured player bar (off: flat surfaces).
    pub gradients: bool,
    pub bg_base: Color,
    pub bg_overlay: Color,
    pub bg_raised: Color,
    pub bg_lifted: Color,
    pub bg_hover: Color,
    pub bg_field: Color,
    pub bg_field_hover: Color,
    pub border_glass: Color,
    pub border_line: Color,
    pub border_strong: Color,
    pub border_hover: Color,
    pub placeholder: Color,
    pub track: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_disabled: Color,
    /// The accent while it does not follow a cover.
    pub accent: Color,
    /// The corner radius of controls and floating boxes.
    pub soft: f32,
    /// The width of the borders around controls and boxes.
    pub frame: f32,
    /// A light theme: a bright background and dark words.
    pub light: bool,
}

/// How rounded controls are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Corners {
    Sharp,
    #[default]
    Soft,
    Round,
}

impl Corners {
    pub const ALL: [Corners; 3] = [Corners::Sharp, Corners::Soft, Corners::Round];

    pub fn radius(self) -> f32 {
        match self {
            Corners::Sharp => 0.0,
            Corners::Soft => super::theme::RADIUS_SOFT,
            Corners::Round => super::theme::RADIUS_ROUND,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Corners::Sharp => "Sharp",
            Corners::Soft => "Soft",
            Corners::Round => "Round",
        }
    }
}

/// The themes to choose from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Style {
    #[default]
    #[serde(alias = "SoundEra")]
    Vizamba,
    Elegant,
    Playful,
    Minimalist,
    Brutalist,
    Ocean,
    Forest,
    Sunset,
    Neon,
    /// The user's own.
    Mine,
}

impl Style {
    pub const ALL: [Style; 10] = [
        Style::Vizamba,
        Style::Elegant,
        Style::Playful,
        Style::Minimalist,
        Style::Brutalist,
        Style::Ocean,
        Style::Forest,
        Style::Sunset,
        Style::Neon,
        Style::Mine,
    ];
    pub const BUILT_IN: [Style; 9] = [
        Style::Vizamba,
        Style::Elegant,
        Style::Playful,
        Style::Minimalist,
        Style::Brutalist,
        Style::Ocean,
        Style::Forest,
        Style::Sunset,
        Style::Neon,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Style::Vizamba => "Vizamba",
            Style::Elegant => "Elegant",
            Style::Playful => "Playful",
            Style::Minimalist => "Minimalist",
            Style::Brutalist => "Brutalist",
            Style::Ocean => "Ocean",
            Style::Forest => "Forest",
            Style::Sunset => "Sunset",
            Style::Neon => "Neon",
            Style::Mine => "My theme",
        }
    }
}

/// A theme of the user's own: what they pick; the rest is worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    pub bg: [u8; 3],
    pub text: [u8; 3],
    pub accent: [u8; 3],
    pub corners: Corners,
    /// Thick borders (a copy of Brutalist keeps them).
    #[serde(default)]
    pub heavy: bool,
    /// The fonts of titles and of the rest.
    #[serde(default)]
    pub title: Face,
    #[serde(default)]
    pub body: Face,
    /// Page glows and the coloured player bar.
    #[serde(default = "yes")]
    pub gradients: bool,
}

fn yes() -> bool {
    true
}

/// A font a theme may use: Inter (the program's own) and four free (OFL) ones bundled with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Face {
    #[default]
    Inter,
    /// A soft serif with character (Elegant's titles).
    Fraunces,
    /// Round and bubbly (Playful).
    Baloo,
    /// A sharp, geometric grotesque (Brutalist).
    Grotesk,
    /// A calm, technical sans (Minimalist).
    Plex,
}

impl Face {
    pub const ALL: [Face; 5] = [Face::Inter, Face::Fraunces, Face::Baloo, Face::Grotesk, Face::Plex];

    /// Its own name (never translated).
    pub fn name(self) -> &'static str {
        match self {
            Face::Inter => "Inter",
            Face::Fraunces => "Fraunces",
            Face::Baloo => "Baloo 2",
            Face::Grotesk => "Space Grotesk",
            Face::Plex => "IBM Plex Sans",
        }
    }

    /// Fraunces comes in its semibold only (it is for titles): it is used for both.
    pub fn font(self, bold: bool) -> iced::Font {
        let weight = match (self, bold) {
            (Face::Fraunces, _) => iced::font::Weight::Semibold,
            (_, true) => iced::font::Weight::Bold,
            (_, false) => iced::font::Weight::Normal,
        };
        iced::Font { weight, ..iced::Font::with_name(self.name()) }
    }

    pub fn medium(self) -> iced::Font {
        match self {
            Face::Inter => iced::Font { weight: iced::font::Weight::Medium, ..self.font(false) },
            _ => self.font(true),
        }
    }

    /// Fraunces is for titles only.
    pub fn for_body(self) -> bool {
        self != Face::Fraunces
    }
}

impl Style {
    /// A built-in theme's fonts: titles, the rest.
    pub fn faces(self) -> (Face, Face) {
        match self {
            Style::Elegant => (Face::Fraunces, Face::Inter),
            Style::Playful => (Face::Baloo, Face::Baloo),
            Style::Minimalist => (Face::Plex, Face::Plex),
            Style::Brutalist => (Face::Grotesk, Face::Grotesk),
            Style::Ocean => (Face::Plex, Face::Inter),
            Style::Forest => (Face::Fraunces, Face::Plex),
            Style::Sunset => (Face::Baloo, Face::Inter),
            Style::Neon => (Face::Grotesk, Face::Inter),
            Style::Vizamba | Style::Mine => (Face::Inter, Face::Inter),
        }
    }
}

impl Default for Own {
    fn default() -> Self {
        Own::from_built_in(Style::Vizamba, false)
    }
}

const fn rgb(v: u32) -> [u8; 3] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

impl Own {
    /// The picks a built-in theme is made of: where My theme starts from.
    pub fn from_built_in(style: Style, light: bool) -> Own {
        let (bg, text, accent, corners) = match (style, light) {
            (Style::Vizamba | Style::Mine, false) => (0x000000, 0xF2F2F2, 0xFF7A1A, Corners::Soft),
            (Style::Vizamba | Style::Mine, true) => (0xFFFFFF, 0x141414, 0xB84A00, Corners::Soft),
            (Style::Elegant, false) => (0x0F0D0B, 0xEDE6DA, 0xC9A45C, Corners::Soft),
            (Style::Elegant, true) => (0xFAF7F0, 0x2A241C, 0x82621F, Corners::Soft),
            (Style::Playful, false) => (0x14102A, 0xF4F0FF, 0xFF6BAA, Corners::Round),
            (Style::Playful, true) => (0xFFF7FB, 0x2B1B45, 0xC21B69, Corners::Round),
            (Style::Minimalist, false) => (0x111111, 0xD6D6D6, 0xFFFFFF, Corners::Soft),
            (Style::Minimalist, true) => (0xFCFCFC, 0x2E2E2E, 0x000000, Corners::Soft),
            (Style::Brutalist, false) => (0x000000, 0xFFFFFF, 0xFFE100, Corners::Sharp),
            (Style::Brutalist, true) => (0xF2EFE6, 0x000000, 0xB82000, Corners::Sharp),
            (Style::Ocean, false) => (0x0A1620, 0xE3F1F7, 0x3FC1D9, Corners::Soft),
            (Style::Ocean, true) => (0xF3F9FB, 0x10303D, 0x0B7A93, Corners::Soft),
            (Style::Forest, false) => (0x0E140F, 0xE4EDE2, 0x7FC47A, Corners::Soft),
            (Style::Forest, true) => (0xF5F7F0, 0x1E2A1D, 0x3D7A36, Corners::Soft),
            (Style::Sunset, false) => (0x1A0F14, 0xFBEDE6, 0xFF8A4C, Corners::Round),
            (Style::Sunset, true) => (0xFFF6EF, 0x3A1E17, 0xC2410C, Corners::Round),
            (Style::Neon, false) => (0x05060A, 0xEAF6FF, 0x00E5FF, Corners::Sharp),
            (Style::Neon, true) => (0xF4F6FA, 0x0A0D14, 0xD6006F, Corners::Sharp),
        };
        let (title, body) = style.faces();
        Own { bg: rgb(bg), text: rgb(text), accent: rgb(accent), corners, heavy: style == Style::Brutalist, title, body, gradients: true }
    }
}

pub fn colour(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2])
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: 1.0 }
}

/// Relative luminance (WCAG).
pub fn luminance(c: Color) -> f32 {
    let part = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
}

/// The contrast ratio of two colours, 1 (the same) to 21 (black on white).
pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
    a.max(b) / a.min(b)
}

/// What words and what icons or large text must reach against the fill under them (WCAG).
pub const WORDS_ON_FILL: f32 = 4.5;
pub const ICON_ON_FILL: f32 = 3.0;

pub fn readable_on(want: Color, fill: Color, least: f32) -> Color {
    if contrast(want, fill) >= least {
        return want;
    }
    // The way `want` already leans (light words go lighter, dark words darker), unless that end cannot reach `least`.
    let (lighter, darker) = (Color::WHITE, Color::BLACK);
    let (first, second) = if luminance(want) >= luminance(fill) { (lighter, darker) } else { (darker, lighter) };
    let end = if contrast(first, fill) >= least || contrast(first, fill) >= contrast(second, fill) { first } else { second };
    let mut out = want;
    for _ in 0..20 {
        out = mix(out, end, 0.1);
        if contrast(out, fill) >= least {
            return out;
        }
    }
    end
}

/// The least contrast of a theme's words, of the dimmer words worked out from them, and of its accent, against its
/// background.
pub const TEXT_CONTRAST: f32 = 4.5;
pub const SECONDARY_CONTRAST: f32 = 3.0;
pub const ACCENT_CONTRAST: f32 = 2.5;

/// Why My theme cannot be used as it is picked, in English (for `tr`).
pub fn unreadable(own: &Own) -> Option<&'static str> {
    let bg = colour(own.bg);
    // The supporting words are dimmer than the text that is picked, so they have to hold up as well.
    if contrast(colour(own.text), bg) < TEXT_CONTRAST || contrast(derive(own).text_secondary, bg) < SECONDARY_CONTRAST {
        Some("The text would be too hard to read on this background.")
    } else if contrast(colour(own.accent), bg) < ACCENT_CONTRAST {
        Some("The accent would hardly show on this background.")
    } else {
        None
    }
}

/// `accent` moved towards white (on a dark background) or black (on a light one) until it shows against `bg`.
pub fn shown_on(accent: Color, bg: Color) -> Color {
    // The contrast a cover's accent is held to, a little over the least a theme may have.
    const HELD: f32 = 3.0;
    let end = if luminance(bg) > 0.4 { Color::BLACK } else { Color::WHITE };
    let mut out = accent;
    for _ in 0..16 {
        if contrast(out, bg) >= HELD {
            break;
        }
        out = mix(out, end, 0.1);
    }
    out
}

/// The words on a fill of `accent` laid over the background at `share` (a primary button): the theme's text or its
/// background, whichever reads better. Vizamba keeps its own light words.
pub fn ink(theme: &Palette, accent: Color, share: f32) -> Color {
    let fill = mix(theme.bg_base, accent, share);
    if *theme == VIZAMBA {
        return readable_on(theme.text_primary, fill, WORDS_ON_FILL);
    }
    let better = if contrast(theme.text_primary, fill) >= contrast(theme.bg_base, fill) { theme.text_primary } else { theme.bg_base };
    readable_on(better, fill, WORDS_ON_FILL)
}

/// How far from the background towards the words a field lies, and the furthest the supporting words go.
const FIELD_STEP: f32 = 0.11;
const SUPPORTING_MOST: f32 = 0.9;

/// The supporting grey: `share` of the way to the words, and further where it would not read in a field (the lightest
/// surface words rest on). It stays short of the words' own colour. A text too weak for its own grey is left as it is, for
/// `unreadable` to refuse: a lift would hide that.
fn supporting(bg: Color, text: Color, share: f32) -> Color {
    let field = mix(bg, text, FIELD_STEP);
    let mut t = share;
    while contrast(mix(bg, text, share), bg) >= SECONDARY_CONTRAST && contrast(mix(bg, text, t), field) < WORDS_ON_FILL && t < SUPPORTING_MOST {
        t += 0.01;
    }
    mix(bg, text, t)
}

/// A whole palette from the few colours that are picked.
pub fn derive(own: &Own) -> Palette {
    let (bg, text) = (colour(own.bg), colour(own.text));
    let light = luminance(bg) > luminance(text);
    let step = |t: f32| mix(bg, text, t);
    // Dim words need a little more of the text colour on a bright background to stay legible.
    let (secondary, muted, disabled) = if light { (0.68, 0.50, 0.34) } else { (0.58, 0.40, 0.28) };
    let (line, strong, hover) = if own.heavy { (0.36, 0.72, 0.90) } else { (0.14, 0.29, 0.42) };
    Palette {
        bg_base: bg,
        bg_overlay: bg,
        bg_raised: step(0.04),
        bg_lifted: step(0.02),
        bg_hover: step(0.085),
        bg_field: step(FIELD_STEP),
        bg_field_hover: step(0.14),
        border_glass: Color { a: 0.13, ..text },
        border_line: step(line),
        border_strong: step(strong),
        border_hover: step(hover),
        placeholder: step(0.16),
        track: step(0.31),
        text_primary: text,
        text_secondary: supporting(bg, text, secondary),
        text_muted: step(muted),
        text_disabled: step(disabled),
        accent: colour(own.accent),
        soft: own.corners.radius(),
        frame: if own.heavy { 2.0 } else { 1.0 },
        light,
        title: own.title,
        body: own.body,
        gradients: own.gradients,
    }
}

const fn grey(v: f32) -> Color {
    Color::from_rgb(v, v, v)
}

pub const VIZAMBA: Palette = Palette {
    bg_base: grey(0.0),
    bg_overlay: grey(0.0),
    bg_raised: grey(0.04),
    bg_lifted: grey(0.02),
    bg_hover: grey(0.08),
    bg_field: grey(0.11),
    bg_field_hover: grey(0.14),
    border_glass: Color { r: 1.0, g: 1.0, b: 1.0, a: 0.13 },
    border_line: grey(0.13),
    border_strong: grey(0.28),
    border_hover: grey(0.40),
    placeholder: grey(0.16),
    track: grey(0.30),
    text_primary: grey(0.95),
    text_secondary: grey(0.55),
    text_muted: grey(0.35),
    text_disabled: grey(0.25),
    accent: Color::from_rgb8(0xFF, 0x7A, 0x1A),
    soft: super::theme::RADIUS_SOFT,
    frame: 1.0,
    light: false,
    title: Face::Inter,
    body: Face::Inter,
    gradients: true,
};

/// The palette of a choice: `light` for the built-ins, `own` for My theme.
pub fn of(style: Style, light: bool, own: &Own) -> Palette {
    match (style, light) {
        (Style::Mine, _) => derive(own),
        (Style::Vizamba, false) => VIZAMBA,
        _ => derive(&Own::from_built_in(style, light)),
    }
}

static CURRENT: RwLock<Palette> = RwLock::new(VIZAMBA);

/// The theme in use.
pub fn pal() -> Palette {
    *CURRENT.read().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Switch the theme. (Never from a test: tests run side by side and read Vizamba's.)
pub fn put_in_use(palette: Palette) {
    *CURRENT.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = palette;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_moved_until_they_read_on_the_fill() {
        let bright = Color::from_rgb(0.95, 0.85, 0.2);
        let dim = Color::from_rgb(0.95, 0.95, 0.95);
        // White words on a bright yellow do not read; they are stepped to a colour that does.
        assert!(contrast(dim, bright) < WORDS_ON_FILL);
        let fixed = readable_on(dim, bright, WORDS_ON_FILL);
        assert!(contrast(fixed, bright) >= WORDS_ON_FILL, "{fixed:?}");
        // Words that already read stay exactly as they are; an icon needs less than words.
        let dark = Color::from_rgb(0.1, 0.1, 0.15);
        assert_eq!(readable_on(dim, dark, WORDS_ON_FILL), dim);
        let mid = Color::from_rgb(0.55, 0.55, 0.55);
        let icon = readable_on(Color::from_rgb(0.7, 0.7, 0.7), mid, ICON_ON_FILL);
        assert!(contrast(icon, mid) >= ICON_ON_FILL);
        // Mid grey is the worst fill: even the best of white and black may fall short, and then the best of them is given.
        let worst = readable_on(Color::from_rgb(0.5, 0.5, 0.5), Color::from_rgb(0.46, 0.46, 0.46), 8.0);
        assert!(worst == Color::WHITE || worst == Color::BLACK);
    }

    #[test]
    fn the_words_on_a_primary_button_always_read() {
        for hue in 0..24 {
            let accent = crate::theme::hsl(hue as f32 * 15.0, 0.9, 0.7);
            for theme in [&VIZAMBA, &of(Style::Elegant, true, &Own::default())] {
                let fill = mix(theme.bg_base, accent, 0.6);
                assert!(contrast(ink(theme, accent, 0.6), fill) >= WORDS_ON_FILL, "hue {hue}");
            }
        }
    }

    #[test]
    fn vizamba_looks_as_it_always_has() {
        assert_eq!(of(Style::Vizamba, false, &Own::default()), VIZAMBA);
        assert_eq!(pal(), VIZAMBA);
        assert!((VIZAMBA.bg_raised.r - 0.04).abs() < 1e-6 && (VIZAMBA.text_secondary.r - 0.55).abs() < 1e-6 && VIZAMBA.soft == 4.0);
    }

    /// Before the first cover, and wherever none is followed, Vizamba is orange (the phone's test names the same two).
    #[test]
    fn vizambas_own_colour_is_orange() {
        assert_eq!(VIZAMBA.accent, Color::from_rgb8(0xFF, 0x7A, 0x1A));
        assert_eq!(Own::from_built_in(Style::Vizamba, false).accent, [0xFF, 0x7A, 0x1A]);
        assert_eq!(Own::from_built_in(Style::Vizamba, true).accent, [0xB8, 0x4A, 0x00]);
    }

    /// Menus, popovers, dialogs, sheets and notices are the page's own colour, told apart by their border.
    #[test]
    fn floating_surfaces_are_the_backgrounds_colour_in_every_theme() {
        for style in Style::BUILT_IN {
            for light in [false, true] {
                let p = of(style, light, &Own::default());
                assert_eq!(p.bg_overlay, p.bg_base, "{style:?} light={light}");
            }
        }
    }

    #[test]
    fn every_built_in_theme_reads_on_all_its_surfaces() {
        for style in Style::BUILT_IN {
            for light in [false, true] {
                let p = of(style, light, &Own::default());
                assert_eq!(p.light, light, "{style:?}");
                assert_eq!(unreadable(&Own::from_built_in(style, light)), None, "{style:?} light={light}");
                for surface in [p.bg_base, p.bg_raised, p.bg_overlay, p.bg_hover] {
                    let ranks = [p.text_primary, p.text_secondary, p.text_muted, p.text_disabled].map(|c| contrast(c, surface));
                    assert!(ranks[0] >= TEXT_CONTRAST && ranks[1] >= WORDS_ON_FILL && ranks[2] >= 2.0, "{style:?} light={light}: {ranks:?}");
                    assert!(ranks.windows(2).all(|w| w[0] > w[1]), "{style:?} light={light}: {ranks:?}");
                    assert!(contrast(p.accent, surface) >= ACCENT_CONTRAST, "{style:?} light={light}: accent");
                }
                // Supporting words are words: they read in a field too (a placeholder, a unit).
                let c = contrast(p.text_secondary, p.bg_field);
                assert!(c >= WORDS_ON_FILL && c < contrast(p.text_primary, p.bg_field), "{style:?} light={light}: supporting words in a field {c}");
            }
        }
    }

    #[test]
    fn the_editors_mark_for_the_supporting_grey_says_what_apply_does() {
        for v in 0..=255 {
            let own = Own { bg: [0, 0, 0], text: [v, v, v], accent: [230, 160, 255], ..Own::default() };
            if contrast(colour(own.text), colour(own.bg)) >= TEXT_CONTRAST {
                assert_eq!(unreadable(&own).is_none(), contrast(derive(&own).text_secondary, colour(own.bg)) >= SECONDARY_CONTRAST, "text {v}");
            }
        }
    }

    #[test]
    fn whatever_text_is_let_through_leaves_the_dimmer_words_readable() {
        for bg in [[0, 0, 0], [255, 255, 255], [40, 20, 60], [250, 240, 220]] {
            let mut passed = 0;
            for v in 0..=255 {
                let own = Own { bg, text: [v, v, v], accent: if luminance(colour(bg)) > 0.4 { [90, 0, 120] } else { [230, 160, 255] }, ..Own::default() };
                if unreadable(&own).is_none() {
                    let p = derive(&own);
                    passed += 1;
                    assert!(contrast(p.text_secondary, p.bg_base) >= SECONDARY_CONTRAST && contrast(p.text_muted, p.bg_base) >= 1.7, "{bg:?} text {v}");
                }
            }
            assert!(passed > 20, "{bg:?} lets some text through");
        }
    }

    #[test]
    fn words_on_an_accent_fill_read_in_every_theme() {
        for style in Style::BUILT_IN {
            for light in [false, true] {
                let p = of(style, light, &Own::default());
                for share in [0.6, 0.8, 1.0] {
                    let (words, fill) = (ink(&p, p.accent, share), mix(p.bg_base, p.accent, share));
                    assert!(p == VIZAMBA || contrast(words, fill) >= 3.0, "{style:?} light={light} share={share}: {}", contrast(words, fill));
                }
            }
        }
    }

    #[test]
    fn a_theme_of_ones_own_is_held_back_only_while_it_cannot_be_read() {
        let mut own = Own::default();
        assert_eq!(unreadable(&own), None);
        own.text = [20, 20, 20];
        assert!(unreadable(&own).is_some_and(|why| why.contains("text")));
        own = Own { accent: [10, 10, 10], ..Own::default() };
        assert!(unreadable(&own).is_some_and(|why| why.contains("accent")));
        // A bright background with dark words is a light theme, and a cover's accent is darkened to show on it.
        let paper = derive(&Own { bg: [255, 255, 255], text: [0, 0, 0], ..Own::default() });
        assert!(paper.light);
        assert!(contrast(shown_on(Color::from_rgb(1.0, 0.9, 0.4), paper.bg_base), paper.bg_base) >= ACCENT_CONTRAST);
    }
}
