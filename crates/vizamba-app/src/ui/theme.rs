use std::time::Duration;

use iced::{Color, Font};

/// Base unit in logical pixels. Every spacing, margin, padding and size is a multiple of it.
pub const UNIT: f32 = 4.0;

pub mod space {
    use super::UNIT;

    /// Icon to its badge, tight internal offsets.
    pub const XXS: f32 = UNIT;
    /// Between items in one group; the minimum gap between any two icons or controls.
    pub const XS: f32 = 2.0 * UNIT;
    /// Padding inside small components (rows, buttons).
    pub const S: f32 = 3.0 * UNIT;
    /// Default component padding, gap between related groups.
    pub const M: f32 = 4.0 * UNIT;
    /// Panel padding, gap between sections.
    pub const L: f32 = 6.0 * UNIT;
    pub const XL: f32 = 8.0 * UNIT;
    /// Hero areas, large cover-art surroundings.
    pub const XXL: f32 = 12.0 * UNIT;
}

pub mod type_size {
    /// Metadata, timestamps, counts.
    pub const CAPTION: f32 = 11.0;
    /// Default text, list rows.
    pub const BODY: f32 = 14.0;
    /// Artist/album lines under titles, panel headers.
    pub const SUBTITLE: f32 = 18.0;
    /// Screen and section titles.
    pub const TITLE: f32 = 22.0;
    /// Primary title on detail screens (album, artist).
    pub const DISPLAY: f32 = 28.0;
    pub const HERO: f32 = 35.0;
}

pub mod lyrics {
    use super::{space, type_size as ty};

    /// A lyrics search result starts this long before the matching line.
    pub const LEAD_MS: i64 = 3_000;
    pub const SIZES: [(f32, f32); 3] = [(ty::BODY, ty::TITLE), (ty::SUBTITLE, ty::DISPLAY), (ty::TITLE, ty::HERO)];
    pub const GAPS: [(f32, f32); 3] = [(space::XS, space::M), (space::M, space::L), (space::L, space::XL)];
    pub const LINE_HEIGHTS: [f32; 3] = [1.2, 1.3, 1.5];
    pub const SIZE_NAMES: [&str; 3] = ["Small", "Normal", "Large"];
    pub const STEP_NAMES: [&str; 3] = ["Tight", "Normal", "Loose"];
    pub const LAST_LINE_MS: i64 = 4000;
    pub const FEATHER_CHARS: f32 = 4.0;
    pub const SWEEP_MS_PER_CHAR_MAX: i64 = 250;
    pub const LAST_WORD_MS: i64 = 2000;
    pub const SYLLABLE_MS: i64 = 220;
    pub const CLOSE_LINE_MS: i64 = 8000;
    pub const CLOSE_LINE_SHARE: i64 = 70;
    pub const DEBUG_STRIP_MS: i64 = 60_000;
    pub const WIDE_CHAR_MS: i64 = 200;
    pub const MIN_VOCAL_MS: i64 = 400;
    pub const MIN_VOCAL_MS_PER_CHAR: i64 = 40;
}

pub mod icon_size {
    use super::UNIT;

    /// Inline with caption text, inside small buttons.
    pub const XS: f32 = 3.0 * UNIT;
    pub const S: f32 = 4.0 * UNIT;
    /// Sidebar and volume icons.
    pub const M: f32 = 5.0 * UNIT;
    pub const L: f32 = 6.0 * UNIT;
}

pub mod color {
    use iced::Color;

    /// The close button of the title bar while the pointer is on it (the one colour outside the
    /// accent: it is the system's own signal for "this closes the window").
    pub const CLOSE_HOVER: Color = Color::from_rgb(0.91, 0.07, 0.14);
}

pub const RADIUS: f32 = 0.0;

pub const RADIUS_SOFT: f32 = 4.0;
/// A picture at least this wide is rounded `RADIUS_COVER_MORE` further than the theme's controls, so that it shows.
pub const COVER_LARGE_FROM: f32 = 64.0;
pub const RADIUS_COVER_MORE: f32 = 4.0;
/// The rounder corner of the themes that pick Round.
pub const RADIUS_ROUND: f32 = 8.0;

/// Border and line widths (not spacing, so not on the 4 px grid).
pub mod stroke {
    /// Hairlines and glass borders.
    pub const HAIRLINE: f32 = 1.0;
    /// Slider rails, progress bars, scrollbar thumbs.
    pub const RAIL: f32 = 2.0;
    /// A slider rail while the pointer is over it.
    pub const RAIL_HOVER: f32 = 4.0;
    /// Scrollbar width.
    pub const SCROLLBAR: f32 = 3.0;
    /// Resting height of the seek bar and of the lyrics-bar waveform bars.
    pub const SEEK_BAR: f32 = 3.0;
    /// Outline of a selected section or the drop indicator.
    pub const SELECTED: f32 = 2.0;
    pub const TAB: f32 = 3.0;
}

pub mod seek_wave {
    /// How much of the line it takes.
    pub const W: f32 = 32.0;
    /// How far it rises over the line and dips under it.
    pub const SWING: f32 = 3.0;
    /// The least height of a line that carries the wave: the tall bar's, not the small lyrics window's.
    pub const ROOM: f32 = 20.0;
    /// The part of the pointer's hover in which it lies flat, before the line parts into bars.
    pub const FLATTEN: f32 = 0.25;
    /// How many ripples lie along it.
    pub const CYCLES: f32 = 1.0;
}

pub mod second {
    /// How far it is turned from the first.
    pub const TURN: f32 = 40.0;
    /// The oranges, from red-orange to amber, are turned the other way, towards red: forwards they go olive green.
    pub const ORANGE_FROM: f32 = 14.0;
    pub const ORANGE_TO: f32 = 40.0;
    /// On this many degrees either side the turn goes over from one way to the other, so a crossfade never jumps.
    pub const EDGE: f32 = 4.0;
}

pub mod flowfield {
    use std::time::Duration;

    /// The colours it runs through.
    pub const STOPS: usize = 5;
    /// How much of the brightness the colour has in the first step off the ground and in the last one.
    pub const LOW: f32 = 0.2;
    pub const TAIL: f32 = 0.12;
    /// How much of the brightness limit the colours use, so the shading has room to show.
    pub const HEADROOM: f32 = 0.9;
    /// How strong the speckle is.
    pub const GRAIN: f32 = 0.08;
    /// How fast it drifts, the moment it shows when it holds still, and how often it is drawn while it moves.
    pub const SPEED: f32 = 0.25;
    pub const STILL: f32 = 3.0;
    /// How far the clock goes before it runs back (about a quarter of an hour of drifting).
    pub const TURN: f32 = 600.0;
    pub const FRAME: Duration = Duration::from_millis(33);
    /// What sets one gradient's drift apart from the next one's, for each step of its number.
    pub const SEED: (f32, f32) = (3.17, 1.91);
    /// What the words over the gradient on Home must reach against its brightest part.
    pub const WORDS: f32 = 4.5;
    /// Home's: how much of its height stays whole before it thins out to nothing.
    pub const HOME_FADE_FROM: f32 = 0.55;
}

pub mod nameplate {
    use std::time::Duration;
    /// The dots stand in a checker of cells this big.
    pub const CELL: f32 = super::space::XXS;
    pub const DOT: f32 = super::stroke::RAIL;
    /// How much of the cover's colour the fill has at its left and at its right (less where words would not be read).
    pub const DIM: f32 = 0.75;
    pub const BRIGHT: f32 = 1.0;
    /// How far a dot goes towards white at its brightest, how fast the wave travels (radians a second), how far (radians)
    /// a dot can be off it, and how often it is drawn while it moves.
    pub const DOT_LIFT: f32 = 0.35;
    pub const TWINKLE: f32 = 0.9;
    pub const SCATTER: f32 = 2.0;
    pub const FRAME: Duration = Duration::from_millis(100);
}

pub mod namebox {
    /// The dimmed box of the place that is open: how much of the accent lies over the ground, from its start to its end.
    pub const PLACE_FROM: f32 = 0.17;
    pub const PLACE_TO: f32 = 0.35;
    /// The small tile under an icon of a box that is on, and its hairline, in the box's own ink; and an icon that cannot be
    /// used now.
    pub const ICON_WASH: f32 = 0.14;
    pub const ICON_EDGE: f32 = 0.45;
    pub const ICON_OFF: f32 = 0.40;
    /// Heights: hanging from a cover, across a page, and the strip that stays while the page scrolls.
    pub const HANG_H: f32 = 72.0;
    pub const WIDE_H: f32 = 88.0;
    pub const STRIP_H: f32 = 72.0;
}

pub mod dots {
    /// From one dot to the next, and the side of a dot.
    pub const PITCH: f32 = super::space::XXS;
    pub const SIDE: f32 = super::stroke::RAIL;
    /// A tile this wide and high or larger gets the dots; a smaller one (a line of text) keeps the plain band.
    pub const MIN_TILE: f32 = super::size::TARGET;
    /// The wave, in tile widths: how far outside the tile it starts and ends, how wide it is, how far it bends and how
    /// often along the diagonal.
    pub const RUN_IN: f32 = 0.45;
    pub const WIDTH: f32 = 0.17;
    pub const BEND: f32 = 0.07;
    pub const BEND_TURNS: f32 = 3.2;
}

pub mod tint {
    /// The ground of a small tag on a cover or beside a name (the lyric card's match count, LOCAL).
    pub const TAG: f32 = 0.80;
    /// How much an artist's picture may be enlarged to fill the page, how much one too small for that may be past fitting,
    /// and how much of each of its sides fades into the colour carried on beside it.
    pub const BACKDROP_MOST: f32 = 2.0;
    pub const BACKDROP_ZOOM: f32 = 1.25;
    pub const BACKDROP_SIDE_FADE: f32 = 0.30;
    /// The band over something still loading: how light it is, and how wide beside what it crosses.
    pub const SHIMMER: f32 = 0.07;
    pub const SHIMMER_BAND: f32 = 0.6;
    /// The dots of a cover still loading: how light one is at rest, and at the middle of the wave (`dots`).
    pub const DOT_REST: f32 = 0.04;
    pub const DOT_LIT: f32 = 0.32;
    /// A row that is the current page or item, at rest.
    pub const CURRENT: f32 = 0.08;
    /// Hover and press.
    pub const HOVER: f32 = 0.12;
    /// The logo while the pointer is on it (it links to Home).
    pub const LOGO_HOVER: f32 = 0.7;
    pub const SCROLL_REST: f32 = 0.4;
    /// The full-screen queue's caret at rest.
    pub const CARET_REST: f32 = 0.4;
    /// Share of the window icon's canvas that the tile fills.
    pub const WINDOW_ICON_FILL: f32 = 0.75;
    /// A toggled-on control.
    pub const ON: f32 = 0.16;
    /// The tile under the player bar's favourite star while it is on (over the theme's ground), and its edge.
    pub const MARK: f32 = 0.3;
    pub const MARK_EDGE: f32 = 0.7;
    /// A player bar button while it is being pressed.
    pub const SOFT_PRESSED: f32 = 0.40;
    pub const SURFACE: f32 = 0.05;
    /// A button's hairline: the words' colour at rest, tightened under the pointer, and faint while disabled.
    pub const EDGE: f32 = 0.12;
    pub const EDGE_HOVER: f32 = 0.22;
    pub const EDGE_OFF: f32 = 0.07;
    /// The accent hairline of a toggle that is on.
    pub const EDGE_ON: f32 = 0.5;
    pub const SHEEN_LINE: f32 = 0.12;
    pub const SHEEN_TOP: f32 = 0.04;
    pub const SHEEN_SHADE: f32 = 0.10;
    pub const SHEEN_LINE_LIGHT: f32 = 0.70;
    pub const SHEEN_TOP_LIGHT: f32 = 0.30;
    pub const SHEEN_SHADE_LIGHT: f32 = 0.04;
    pub const SHEEN_PALE: f32 = 0.5;
    /// Text-selection highlight in inputs.
    pub const SELECTION: f32 = 0.35;
    /// How much of the accent fills an Edit Mode control that is switched on (and hovered).
    pub const EDIT_ON: f32 = 0.6;
    pub const EDIT_ON_HOVER: f32 = 0.8;
    /// Black laid over the panels that are not part of the focus mode (they fade back).
    pub const FOCUS_FADE: f32 = 0.7;
    /// A hovered lyric line moves this far from its resting colour to the primary text colour.
    pub const LYRIC_HOVER: f32 = 0.5;
    /// A lifted item's outline fades to this.
    pub const LIFTED: f32 = 0.4;
    /// The ground under something lifted off its list.
    pub const LIFTED_FILL: f32 = 0.6;
    /// Top of the glass sheen (accent) and its white band below.
    pub const GLASS_TOP: f32 = 0.11;
    pub const GLASS_MID: f32 = 0.025;
    pub const GLASS_MID_AT: f32 = 0.35;
    /// Fill of the box showing where a dragged section will land.
    pub const DROP_ZONE: f32 = 0.18;
    /// The grab strip between sections while it is hovered or dragged.
    pub const HANDLE: f32 = 0.7;
    /// Faint accent wash inside an accent-outlined notice box.
    pub const TOOLBAR: f32 = 0.06;
    /// The dimmed backdrop behind a dialog.
    pub const SCRIM: f32 = 0.65;
    /// Text of the queue row being dragged.
    pub const LIFTED_TEXT: f32 = 0.55;
    pub const PLAYED: f32 = 0.4;
    /// The albums beside the front one in Home's classic row: a little faded.
    pub const ASIDE: f32 = 0.8;
    /// The pointer light, both in the theme's text colour: a button's edge where the pointer is closest to it, and the
    /// soft round under the pointer inside the button it is on.
    pub const LIGHT_EDGE: f32 = 0.5;
    pub const LIGHT_FILL: f32 = 0.07;
    /// How much of its cover's colour washes the foot of a card on Home (and while pressed), and how far the card's
    /// second line moves towards the primary text colour to stay readable on it.
    pub const CARD: f32 = 0.4;
    pub const CARD_PRESSED: f32 = 0.55;
    /// How much of a picture card's height the step from its picture part to its foot takes.
    pub const CARD_STEP: f32 = 0.002;
    pub const ON_WASH: f32 = 0.5;
    /// The fade behind a tile's buttons, in the theme's background: at the cover's foot, and where the buttons' glyphs
    /// end. Over any cover the glyphs keep 3 : 1 there.
    pub const TILE_SCRIM: f32 = 0.85;
    pub const TILE_SCRIM_MID: f32 = 0.6;
    pub const PICTURE_WORDS: f32 = 0.68;
    pub const PICTURE_FOOT: f32 = 0.8;
    /// How many times brighter than its ground a cover is taken to be, where the fade cuts the cover's corner pixels.
    pub const COVER_OVER_GROUND: f32 = 12.0;
    /// How many pixels past its corner's curve a cover may still be painted: one that the toolkit smooths over, and half
    /// of one more where the cover does not start on a whole pixel.
    pub const COVER_REACH: f32 = 1.5;
}

pub mod bp {
    /// Below this a page is compact.
    pub const COMPACT_W: f32 = 440.0;
    /// From this a page has two columns where it can use them.
    pub const COLUMNS_W: f32 = 640.0;
    /// From this a page is wide.
    pub const WIDE_W: f32 = 720.0;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub enum Width {
        Compact,
        Regular,
        Wide,
    }

    /// Which layout a component with `width` to draw in uses.
    pub fn of(width: f32) -> Width {
        if width < COMPACT_W {
            Width::Compact
        } else if width < WIDE_W {
            Width::Regular
        } else {
            Width::Wide
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_breakpoints_split_widths_in_three() {
            assert_eq!(of(0.0), Width::Compact);
            assert_eq!(of(COMPACT_W - 0.5), Width::Compact);
            assert_eq!(of(COMPACT_W), Width::Regular);
            assert_eq!(of(WIDE_W - 0.5), Width::Regular);
            assert_eq!(of(WIDE_W), Width::Wide);
            assert_eq!(of(f32::MAX), Width::Wide);
        }
    }
}

pub mod size {
    pub const MIN_WINDOW_W: f32 = 900.0;
    pub const MIN_WINDOW_H: f32 = 560.0;
    pub const PAGE_MIN_W: f32 = 360.0;
    /// The room around a tooltip's bubble when it is placed (iced's own, so tooltips stand where they did).
    pub const TIP_ROOM: f32 = 5.0;
    /// Dragging within this many pixels of a list's edge scrolls it.
    pub const QUEUE_EDGE: f32 = 48.0;
    /// ... and this far beyond the edge, outside the list: further away it does not scroll.
    pub const QUEUE_EDGE_OUT: f32 = 24.0;
    /// The navigation's list and the settings' categories fade out over this height at their foot, and end with this much room.
    pub const NAV_FADE_H: f32 = 48.0;
    /// How many pinned things the navigation shows before its caret opens the rest.
    pub const PINS_SHOWN: usize = 5;
    /// Margin around and between sections in Edit Mode (none: the widgets keep their real size).
    pub const EDIT_GAP: f32 = 0.0;
    /// A widget's own header (Queue, Lyrics, Visualizer, Equalizer, Activity, Chat, full-screen queue).
    pub const WIDGET_HEADER_H: f32 = 64.0;
    /// About how wide the FOLLOWING words button is (the activity header reserves it).
    pub const FOLLOW_BTN_W: f32 = 108.0;
    /// Upper-case tracked labels are about this much wider than the plain text `fit` measures.
    pub const LABEL_TRACKING: f32 = 1.4;
    /// The cover of an album, artist or playlist page on a compact page (above the title).
    pub const PAGE_COVER_COMPACT: f32 = 128.0;
    pub const PROFILE_FACE_COMPACT: f32 = 80.0;
    pub const PROFILE_FACE: f32 = 128.0;
    pub const PROFILE_BOX_H: f32 = 168.0;
    pub const PROFILE_BOX_COMPACT_H: f32 = 112.0;
    /// The smallest height a stacked half may have for the widgets that need more than `STACK_MIN_H`.
    pub const WIDGET_MIN_H_QUEUE: f32 = 224.0;
    pub const WIDGET_MIN_H_EQ: f32 = 272.0;
    /// Room kept under the last item of every scroll area.
    pub const SCROLL_END_PAD: f32 = 32.0;
    /// What a page keeps free under its end while the floating APPLY and DISCARD show: their card (a button and its
    /// padding) and its distance from the edge.
    pub const APPLY_FLOAT_ROOM: f32 = BUTTON_H + 2.0 * super::space::S + super::space::L;
    pub const DESC_LINES_ROW: usize = 2;
    pub const DESC_LINES_CARD: usize = 3;
    /// Cover thumbnails: in lists, in the queue, and on the placeholder album tiles.
    pub const ROW_COVER: f32 = 36.0;
    pub const SONG_COVER: f32 = 56.0;
    pub const SONG_CARD_H: f32 = 72.0;
    /// A card without a cover (an album's own page).
    pub const SONG_CARD_SLIM_H: f32 = 56.0;
    pub const SONG_TEXT_W: f32 = 200.0;
    /// The names' share of what they and the album have together.
    pub const SONG_TEXT_SHARE: f32 = 0.6;
    /// A list of songs in a column of a page: from the first its cards are whole, from the second they keep the number, the
    /// names, one button and the length; narrower, the names and the button.
    pub const SONG_FULL_W: f32 = 560.0;
    pub const SONG_SHORT_W: f32 = 320.0;
    /// The veil at the foot of a picture with words on it, and how far up it the words reach.
    pub const PICTURE_VEIL_H: f32 = 88.0;
    pub const PICTURE_WORDS_H: f32 = 56.0;
    /// An artist's wide picture in Home's row.
    pub const ARTIST_WIDE_W: f32 = 240.0;
    pub const ARTIST_WIDE_H: f32 = 140.0;
    /// The same where a card is narrower than `GRID_MIN_W`.
    pub const ARTIST_SMALL_H: f32 = 104.0;
    /// The narrowest card of a grid of wide pictures or picture cards.
    pub const GRID_MIN_W: f32 = 208.0;
    pub const EMPTY_MARK: f32 = 64.0;
    pub const EMPTY_MARK_S: f32 = 40.0;
    /// The bell's list with nothing in it: room for a compact empty state.
    pub const NOTES_EMPTY_H: f32 = 160.0;
    /// A cover in a shuffle card's fan is sized from the card (`fan::COVER_OF_HEIGHT`), within these.
    pub const FAN_COVER_MIN: f32 = 48.0;
    pub const FAN_COVER_MAX: f32 = 288.0;
    pub const QUEUE_COVER: f32 = 40.0;
    pub const ALBUM_COVER: f32 = 148.0;
    /// Album grid tiles (the grid grows them between the minimum and the maximum).
    pub const TILE_FLOOR: f32 = 96.0;
    pub const TILE_MIN: f32 = 160.0; // room for four 32 px actions with three gaps of `space.xs`
    pub const TILE_MAX: f32 = 248.0; // two columns or more always fill the page (`tile_layout`)
    /// How far up a cover the fade behind its buttons reaches, and the flat band that stands for it without gradients
    /// (the buttons and `space.xs` above and below them).
    pub const TILE_SCRIM_H: f32 = 64.0;
    pub const TILE_BAND_H: f32 = 48.0;
    /// How many pictures of that fade are kept (one per cover size and kind).
    pub const SCRIMS_KEPT: usize = 8;
    /// Playlist picker list.
    pub const PICKER_MAX_H: f32 = 260.0;
    /// The New widget grid: a card per widget, its example picture, and how many cards in a row.
    pub const WIDGET_TILE_W: f32 = 160.0;
    pub const WIDGET_PREVIEW_H: f32 = 112.0;
    pub const WIDGET_COLS: usize = 3;
    /// Seek bar height when it shows the level bars on hover.
    pub const SEEK_BARS_H: f32 = 28.0;
    /// How far one notch of the wheel scrolls a page: the toolkit's own step, for the parts outside the scroll.
    pub const WHEEL_LINE: f32 = 60.0;
    /// How much of the window's height Page Up and Page Down move the page.
    pub const PAGE_KEY_STEP: f32 = 0.8;
    pub const TARGET: f32 = 32.0;
    /// Header row of a panel section (the lyrics section in the queue panel).
    pub const SECTION_HEADER_H: f32 = 48.0;
    /// The full-screen queue's caret: how far from it the pointer counts as near.
    pub const FQ_CARET_NEAR: f32 = 64.0;
    /// The cover in full screen: alone, beside the queue, and the least it may be; the window under which it stays away, how much
    /// of the room beside the queue it may take, and the room the song's name keeps beside its buttons.
    pub const FULL_COVER_MAX: f32 = 512.0;
    pub const FULL_COVER_BESIDE: f32 = 400.0;
    pub const FULL_COVER_MIN: f32 = 240.0;
    pub const FULL_COVER_MIN_W: f32 = 1100.0;
    pub const FULL_COVER_SHARE: f32 = 0.4;
    pub const FULL_NAME_MIN_W: f32 = 120.0;
    /// Header of the full-screen view: its buttons only (the name box or the player bar names the song).
    pub const FULLSCREEN_HEADER_H: f32 = 64.0;
    pub const SIDEBAR_W: f32 = 208.0;
    pub const QUEUE_W: f32 = 328.0;
    /// Rows in lists and the queue.
    pub const QUEUE_ROW_H: f32 = 56.0;
    pub const DOCK_BTN: f32 = 40.0;
    pub const DOCK_SIZES: [(f32, f32); 3] = [(328.0, 400.0), (400.0, 520.0), (480.0, 640.0)];
    /// As wide as the lyrics options: the longest names of its two lists keep room for their words in every language.
    pub const DOCK_OPTIONS_W: f32 = 352.0;
    /// The furthest the shortcut slides sideways, and then up or down, to get off something clickable (a search field and a button
    /// side by side in a page header are crossed; it never leaves the page).
    pub const DOCK_AVOID_MAX: f32 = 400.0;
    pub const DOCK_AVOID_MAX_Y: f32 = 160.0;
    pub const DOCK_OPTIONS_H: f32 = 508.0;
    /// The Party widget gives its room to the chat: under `PARTY_COMPACT_H` its party is one row of small squares, under `PARTY_HIDE_H` only invitations show.
    pub const PARTY_COMPACT_H: f32 = 480.0;
    pub const PARTY_HIDE_H: f32 = 320.0;
    /// Queue header (cover and info).
    pub const QUEUE_HEADER_H: f32 = WIDGET_HEADER_H;
    /// Default and minimum height of the now-playing bar.
    pub const BAR_DEFAULT: f32 = 96.0;
    pub const BAR_MIN: f32 = 52.0;
    /// The bar only holds controls now, so it never needs to grow beyond this.
    pub const BAR_MAX: f32 = 144.0;
    /// The star and add-to-playlist buttons under the song name need a bar at least this tall.
    pub const BAR_ACTIONS_MIN_H: f32 = 92.0;
    /// What the player bar shows at which size: below this height it is "compact" (one line,
    /// no cover, the seek bar along its bottom edge); and the widths that bring in the cover, the
    /// volume, the song info, and that squeeze the buttons together.
    pub const BAR_COMPACT_H: f32 = 84.0;
    pub const BAR_COVER_MIN_W: f32 = 720.0;
    pub const BAR_TIGHT_W: f32 = 480.0;
    /// Below this width, or a height below `BAR_COMPACT_H`, the bar is compact: the song, the buttons and
    /// the combined time on one row, the progress line along the bottom edge.
    pub const BAR_ROOMY_MIN_W: f32 = 640.0;
    /// The narrowest the player bar may be: below it the five transport buttons would no longer fit.
    pub const BAR_MIN_W: f32 = 448.0;
    /// The least width at which a compact bar holds the song's three buttons (star, add to playlist, suggest); narrower, the
    /// suggest button is not offered (the song's menu still has it).
    pub const BAR_SUGGEST_MIN_W: f32 = 544.0;
    /// Widths of the song info block in the player bar (normal, wide, extra when compact), the
    /// block with a cover, the room its text needs next to the cover, and the volume block.
    pub const BAR_INFO_W: f32 = 152.0;
    pub const BAR_INFO_W_WIDE: f32 = 228.0;
    pub const BAR_INFO_COMPACT_EXTRA: f32 = 60.0;
    pub const BAR_COVER_INFO_W: f32 = 300.0;
    pub const BAR_COVER_TEXT_MIN_W: f32 = 172.0;
    /// The least the progress line (its two times and a short line) needs in the bar.
    pub const BAR_SEEK_MIN_W: f32 = 172.0;
    /// The time and the length beside the buttons of a short bar.
    pub const BAR_TIME_W: f32 = 88.0;
    /// Edit-mode toolbar.
    pub const EDIT_BAR_H: f32 = 44.0;
    /// Column of a duration, and of a track number, in song lists.
    pub const TIME_W: f32 = 64.0;
    pub const INDEX_W: f32 = 32.0;
    /// Width of the time labels beside the seek bar.
    pub const SEEK_TIME_W: f32 = 40.0;
    /// Width of the volume slider.
    pub const VOLUME_W: f32 = 108.0;
    /// Height of the band at the bottom of each panel in Edit Mode that holds its controls
    /// (delete, EAT, name chip), so they never sit on top of the panel's own content.
    pub const EDIT_CONTROLS_H: f32 = 0.0;
    /// Height of the band at the top of each panel in Edit Mode that holds its name tag.
    pub const EDIT_TAG_H: f32 = 0.0;
    /// The search field shrinks down to this when the page gets narrow, before anything else squeezes.
    pub const SEARCH_MIN_W: f32 = 120.0;
    /// What the rest of the page header needs (title, Edit Mode button, clear button, gaps).
    pub const HEADER_RESERVED_W: f32 = 400.0;
    /// Below this much room a song list leaves out its number, album and time column.
    pub const SONG_LIST_NARROW_W: f32 = 440.0;
    /// Dialogs and their scrolling lists.
    pub const DIALOG_W: f32 = 480.0;
    pub const DIALOG_WIDE_W: f32 = 600.0;
    /// Room for the title of a dialog: its width less the side padding and the close button.
    pub const DIALOG_TITLE_W: f32 = DIALOG_W - 2.0 * super::space::L - TARGET - super::space::XS;
    pub const DIALOG_LIST_H: f32 = 320.0;
    pub const DIALOG_FORM_W: f32 = 720.0;
    /// Its field and operator drop-downs, the form's height before it scrolls, and what the sentence under it is wide.
    pub const SMART_FIELD_W: f32 = 168.0;
    pub const SMART_OP_W: f32 = 176.0;
    pub const SMART_BODY_H: f32 = 288.0;
    pub const SMART_SENTENCE_W: f32 = DIALOG_FORM_W - 2.0 * super::space::L;
    /// Height of a text field, and the square button beside it.
    pub const FIELD_H: f32 = 36.0;
    /// The search field on a playlist page, once opened, and the back button.
    pub const SEARCH_COMPACT_W: f32 = 200.0;
    /// The library search in Home's header is the long one.
    pub const SEARCH_HOME_W: f32 = 280.0;
    pub const BACK_BTN: f32 = 40.0;
    /// What the page is laid out for at the very least, so that no width worked out from it goes below zero.
    pub const PAGE_FLOOR_W: f32 = 120.0;
    /// Width of the volume percentage that appears on hover.
    pub const VOLUME_PCT_W: f32 = 40.0;
    /// The pause between songs in Settings: its slider and the field for the seconds.
    pub const GAP_SLIDER_W: f32 = 160.0;
    /// A number field of the settings, with room for its unit inside it.
    pub const NUMBER_FIELD_W: f32 = 112.0;
    /// The example on the Size page.
    pub const LOOK_EXAMPLE_H: f32 = 128.0;
    /// One square of a theme's three colours, in the list of themes and beside a colour of My theme.
    pub const SWATCH: f32 = 20.0;
    /// The field of a colour code.
    pub const HEX_FIELD_W: f32 = 112.0;
    /// The name of a slider of My theme (Hue, Saturation, Lightness).
    pub const SLIDER_NAME_W: f32 = 112.0;
    /// The two bars of a row that is still loading (title, line under it), in shares of the page; rows take turns.
    pub const LOADING_BARS: [(f32, f32); 2] = [(0.4, 0.15), (0.3, 0.2)];
    /// How far a touchpad scrolls for one step of a number field.
    pub const NUMBER_WHEEL_STEP: f32 = 40.0;
    /// The line height of the volume percentage while it is a field: with `space.xs` above and below it is `TARGET` high.
    pub const VOLUME_FIELD_LINE: f32 = 16.0;
    /// Home carousels: the selected item and the others, and the room under a cover for its text.
    pub const CAROUSEL_SMALL: f32 = 140.0;
    pub const CAROUSEL_LARGE: f32 = 220.0;
    pub const CAROUSEL_TEXT_H: f32 = 52.0;
    /// The cards of the Lyrics section of the search: their width (about four in a row), the room under the
    /// cover for the title, the artist and the snippet, (room for the song, the artist and the lines of the snippet).
    pub const LYRIC_CARD_W: f32 = 156.0;
    pub const LYRIC_CARD_TEXT_H: f32 = 164.0;
    /// A section card in the Home focus mode, and the right-click menu.
    pub const HOME_CARD_H: f32 = 64.0;
    /// Height of the page header row (its padding and the 40 px title area) and of the focus
    /// mode hint above the cards: together they say where the cards are on screen.
    pub const PAGE_HEADER_H: f32 = 88.0;
    pub const FOCUS_HINT_H: f32 = 32.0;
    pub const MENU_W: f32 = 304.0;
    /// One row of a right-click menu (a body-size line with `space.s` above and below).
    pub const MENU_ROW_H: f32 = 40.0;
    /// The gap between two groups of a menu: a hairline centred in it.
    pub const MENU_DIVIDER_H: f32 = 12.0;
    /// Room kept in a menu row for words around a name ("Remove from “…”"), on top of the icon.
    pub const MENU_LABEL_RESERVE: f32 = 96.0;
    /// Cover on the album page.
    pub const ALBUM_PAGE_COVER: f32 = 200.0;
    /// The cover in the left column of an album or playlist page, and what stands under its box: the buttons and the facts.
    pub const COLLECTION_COVER_MIN: f32 = 240.0;
    pub const COLLECTION_COVER_MAX: f32 = 320.0;
    /// A tile's icon, as a share of the tile's shorter side.
    pub const TILE_GLYPH: f32 = 0.4;
    pub const COLLECTION_ACTIONS_H: f32 = super::space::S + TARGET + super::space::XS + CAPTION_LINE_H;
    /// The same head as a card above the songs: its height, and how wide the cover is in it.
    pub const COLLECTION_CARD_H: f32 = 148.0;
    pub const COLLECTION_CARD_COVER: f32 = 112.0;
    /// The card about an album's artist: its picture, the widest card that has one (a wider one would blow it up), and the
    /// lines of the biography.
    pub const ABOUT_PICTURE_H: f32 = 112.0;
    pub const ABOUT_WIDE_MAX: f32 = 400.0;
    pub const ABOUT_LINES: usize = 4;
    /// What is lost at the ends of lines where words break, as a share of their room.
    pub const WORD_BREAK_LOSS: f32 = 1.15;
    /// Label column of the song info dialog.
    pub const INFO_LABEL_W: f32 = 120.0;
    /// The settings page: the list of categories, and the widest its content grows.
    pub const SETTINGS_NAV_W: f32 = 176.0;
    pub const DEBUG_STRIP_H: f32 = 32.0;
    pub const SETTINGS_NAV_ICON_W: f32 = 48.0;
    pub const SETTINGS_COMPACT_PAGE_W: f32 = 720.0;
    pub const SETUP_W: f32 = 400.0;
    /// The connect screen: its coloured half's share of the window, and the least the half with the login keeps.
    pub const SETUP_COLOUR_SHARE: f32 = 0.42;
    pub const SETUP_HALF_MIN_W: f32 = 596.0;
    /// The login's box: a field, and Connect along its foot.
    pub const LOGIN_FIELD_H: f32 = 48.0;
    pub const LOGIN_FOOT_H: f32 = 56.0;
    /// The shortcut list in Settings: a row, a group's heading, the part above the list, and the
    /// action's name column.
    /// About how high a shortcut's row is (its name, and its keys under it): only to bring a lit-up row into view.
    pub const SHORTCUT_ROW_H: f32 = 84.0;
    pub const SHORTCUT_GROUP_H: f32 = 56.0;
    pub const SHORTCUT_TOP_H: f32 = 96.0;
    /// One key chip's width: the same in every row, so the chips stand in columns. Its remove button follows it.
    pub const SHORTCUT_CHIP_W: f32 = 120.0;
    /// A shortcut's name wraps to two lines (`ty::BODY` lines), then "…".
    pub const SHORTCUT_NAME_MAX_H: f32 = 40.0;
    /// The three actions at the end of a song row (favourite, keep offline, add to playlist) and the gap before them.
    /// The column of a song row's actions, with the gap before it (four 32 px slots, four 8 px gaps).
    pub const ROW_ACTIONS_W: f32 = 160.0;
    pub const SCROLL_HIT: f32 = 12.0;
    pub const LOGO_SETUP_H: f32 = 40.0;
    pub const LOGO_BAR_H: f32 = 20.0;
    pub const LOGO_SYMBOL_H: f32 = 24.0;
    pub const QUEUE_SOURCE_H: f32 = 40.0;
    /// Room the words before the name take in that row ("Playing the playlist").
    pub const QUEUE_SOURCE_WORDS_W: f32 = 120.0;
    /// How far the pointer moves with the button down before a song starts to be dragged (to a playlist).
    pub const SONG_DRAG_MIN: f32 = 8.0;
    /// The empty space under the pinned part while a song is dragged: it takes the drop too.
    pub const PIN_DROP_H: f32 = 96.0;
    pub const DRAG_GESTURE_MIN: f32 = 48.0;
    pub const LYRICS_W: f32 = 328.0;
    pub const VISUALIZER_W: f32 = 328.0;
    pub const EQUALIZER_W: f32 = 328.0;
    /// A person's picture in a small row (a party member's menu, a suggestion, a notification).
    pub const AVATAR_CHAT: f32 = 32.0;
    /// The notification dot on the title bar's bell.
    pub const DOT: f32 = 8.0;
    /// The emoji picker: columns, rows shown before it scrolls, and room kept for the scroll bar.
    pub const EMOJI_COLS: usize = 8;
    pub const EMOJI_ROWS_SHOWN: usize = 6;
    pub const SCROLL_GUTTER: f32 = 4.0;
    /// A notification of the bell, and how many show before the list scrolls.
    pub const NOTE_ROW_H: f32 = 80.0;
    pub const NOTES_ROWS_SHOWN: usize = 4;
    pub const PARTY_SLOT: f32 = 48.0;
    /// The theme studio: its preview window (its sidebar, its player bar), a theme card's colour band, the colour picker's
    /// shade square and hue strip, and a corner tile.
    pub const STUDIO_PREVIEW_H: f32 = 296.0;
    pub const STUDIO_SIDEBAR_W: f32 = 112.0;
    pub const STUDIO_BAR_H: f32 = 48.0;
    pub const THEME_CARD_BAND_H: f32 = 64.0;
    /// A theme's card: its band, its name and its line, with their gaps.
    pub const THEME_CARD_H: f32 = THEME_CARD_BAND_H + 2.0 * super::space::S + super::space::L + CAPTION_LINE_H + 2.0 * super::space::XS;
    pub const THEME_CARD_MIN_W: f32 = 148.0;
    pub const PICKER_SV_H: f32 = 160.0;
    pub const PICKER_HUE_H: f32 = 16.0;
    pub const CORNER_TILE: f32 = 88.0;
    /// In a corner tile: the box that holds the shape, and the shape drawn with that corner.
    pub const CORNER_SHAPE_BOX: f32 = 56.0;
    pub const CORNER_SHAPE_W: f32 = 44.0;
    pub const CORNER_SHAPE_H: f32 = 28.0;
    /// A theme card's colour dots, and the ring that marks where the picker stands.
    pub const THEME_DOT: f32 = 8.0;
    pub const PICKER_MARK: f32 = 8.0;
    /// The party strip along the top edge of the player bar.
    pub const PARTY_STRIP_H: f32 = 24.0;
    /// The DJ's "Who may add" popover, and its drop-down boxes.
    pub const PERMS_W: f32 = 320.0;
    pub const PERMS_PICK_W: f32 = 148.0;
    /// One line of `type.caption` text (for working out how tall wrapped captions are).
    pub const CAPTION_LINE_H: f32 = 16.0;
    /// The lines of a name on a name box, and of the text under it and in the card about an artist.
    pub const BOX_NAME_LINE: f32 = 20.0;
    /// The same on a box as wide as the page.
    pub const BOX_TITLE_LINE: f32 = 28.0;
    pub const BOX_LINE_H: f32 = 20.0;
    /// Open suggestions shown in the queue before SHOW ALL.
    pub const PARTY_SUGGEST_SHOWN: usize = 4;
    /// Suggestions sent to you that the Party widget lists (one in a short widget).
    pub const SUGGESTED_SHOWN: usize = 3;
    /// The crown badge on the DJ's square.
    pub const PARTY_BADGE: f32 = 16.0;
    /// The party's invitation popup and card.
    pub const PARTY_CARD_W: f32 = 296.0;
    /// The list of the user's devices: its width, one device (name over its two buttons), how many before it scrolls, and
    /// the field a device is named in.
    pub const DEVICES_W: f32 = 352.0;
    pub const DEVICE_ROW_H: f32 = 96.0;
    pub const DEVICE_ROWS_SHOWN: usize = 4;
    pub const DEVICE_NAME_W: f32 = 200.0;
    /// The share of a width a tracked upper-case label is cut to, because tracking makes it wider than its letters.
    pub const LABEL_ROOM: f32 = 0.75;
    /// The name in a page header: its line, and how many one-line widths two word-broken lines surely hold.
    pub const HERO_LINE: f32 = 36.0;
    pub const TWO_LINES: f32 = 1.75;
    /// A carousel tile's names start to show once this share of the tile is inside the row, and are whole once all is.
    pub const CAROUSEL_WORDS_FROM: f32 = 0.9;
    /// Most people the invitation list shows before it scrolls.
    pub const PARTY_PICK_ROWS: usize = 6;
    /// The narrowest a row of tiles that runs to the widget's edge is worked out for.
    pub const CAROUSEL_MIN_W: f32 = 120.0;
    /// How far one notch of the wheel moves the lyrics.
    pub const WHEEL_STEP: f32 = super::space::XXL;
    /// The Party widget's default width.
    pub const CHAT_W: f32 = 328.0;
    /// The bar that shows how far a download is (Settings > Updates, the update box).
    pub const DOWNLOAD_BAR_H: f32 = 8.0;
    /// An artist page's picture on a wide, a middling and a narrow page, the column its About has beside the songs, and how far
    /// down the shade behind the page's header reaches.
    pub const ARTIST_PICTURE_H: f32 = 336.0;
    pub const ARTIST_PICTURE_MID_H: f32 = 240.0;
    pub const ARTIST_PICTURE_LOW_H: f32 = 176.0;
    pub const ARTIST_ABOUT_W: f32 = 280.0;
    pub const HEADER_SHADE_H: f32 = PAGE_HEADER_H + super::space::L;
    /// The narrowest picture shown across an artist page.
    pub const BACKDROP_MIN_PX: u32 = 600;
    /// The drop-down of Ask / Always / Never.
    pub const FILL_PICK_W: f32 = 120.0;
    pub const RANK_W: f32 = 16.0;
    pub const PROFILE_COL_MIN_W: f32 = 284.0;
    /// The artists' part of the width when they stand beside the genres.
    pub const PROFILE_ARTISTS_SHARE: f32 = 0.6;
    pub const PROFILE_TAB_H: f32 = 64.0;
    pub const EQ_SLIDER_W: f32 = 16.0;
    /// The radius of the equalizer sliders' round knob (the phone's `Se.Size.EqualizerKnob`).
    pub const SLIDER_KNOB: f32 = 6.0;
    pub const EQ_VALUE_H: f32 = 16.0;
    pub const LYRICS_HEADER_H: f32 = WIDGET_HEADER_H;
    /// The narrowest a Shuffle card on Home may be before the three stack: its icon and its fan of covers side by side.
    pub const SHUFFLE_CARD_MIN_W: f32 = 200.0;
    /// A picture card's height: its covers, and its foot with the name and the count.
    pub const SHUFFLE_CARD_H: f32 = 128.0;
    pub const KIND_FOOT_H: f32 = 56.0;
    /// The two lines under a tile of a grid, with the room around them.
    pub const TILE_WORDS_H: f32 = 2.0 * super::space::XS + super::space::L + CAPTION_LINE_H - super::space::XXS;
    /// A genre's card (`SHUFFLE_CARD_H` where it is narrower than `GRID_MIN_W`).
    pub const KIND_CARD_H: f32 = 152.0;
    /// The leading shuffle card (All songs): its share of the row on a wide page (the two others take the rest), and its
    /// height on a regular page, where it spans the page.
    pub const SHUFFLE_LEAD_SHARE: f32 = 0.6;
    pub const SHUFFLE_LEAD_H: f32 = 168.0;
    /// An example card in Settings > Shuffle cards.
    pub const SHUFFLE_PREVIEW_W: f32 = 208.0;
    pub const SHUFFLE_PREVIEW_H: f32 = 128.0;
    /// How many covers a Home cover card is dealt (as many as fit are shown).
    pub const SHUFFLE_COVERS: usize = 3;
    /// Covers dealt to a card of the mosaic look.
    pub const SHUFFLE_COVERS_MOSAIC: usize = 14;
    pub const ALBUM_CARD_W: f32 = 192.0;
    pub const ALBUM_CARD_TEXT_H: f32 = 52.0;
    /// The short notice shown above the bottom edge of the page.
    pub const NOTICE_W: f32 = 360.0;
    /// The yes/no switch on the settings page.
    pub const SWITCH: f32 = 16.0;
    pub const NOTICE_H: f32 = 48.0;
    pub const UPDATE_BOX_W: f32 = 520.0;
    pub const SETTINGS_CONTENT_W: f32 = 640.0;
    /// Below this much room beside the category list, a setting with a wide control puts it under its words.
    pub const SETTING_STACK_W: f32 = 440.0;
    pub const LYRICS_FADE_LINES: f32 = 1.0;
    pub const LYRICS_FADE_LINES_FULL: f32 = 3.0;
    /// Widest line of lyrics in the full-screen view.
    pub const LYRICS_FULL_W: f32 = 800.0;
    pub const LYRICS_OPTIONS_W: f32 = 352.0;
    pub const SIDEBAR_MIN_W: f32 = 160.0;
    /// In Edit Mode a widget narrower than this shows only its EAT button (name tag and delete are
    /// left out: they would not fit beside it; Delete stays in the right-click menu).
    pub const EDIT_CONTROLS_MIN_W: f32 = 240.0;
    pub const SIDEBAR_ICON_W: f32 = 64.0;
    pub const SIDEBAR_COVER: f32 = 40.0;
    pub const LYRICS_OPTIONS_H: f32 = 516.0;
    pub const OPTIONS_NOTE_H: f32 = 2.0 * CAPTION_LINE_H;
    pub const LYRICS_SAMPLE_H: f32 = 116.0;
    pub const SETTING_ROW_H: f32 = 36.0;
    pub const OPTIONS_HEADER_H: f32 = 32.0;
    pub const NOTICE_MAX_W: f32 = 560.0;
    pub const SEEK_MAX_W: f32 = 720.0;
    /// The window's own title bar (when it replaces the system one), and the invisible strips at
    /// the window's edges and corners that resize it.
    pub const TITLE_BAR_H: f32 = 40.0;
    /// The most room the library sync's count has in the title bar, beside the logo (it is shortened with "…" to it).
    pub const SYNC_WORDS_MAX_W: f32 = 320.0;
    /// Every words button (CONNECT, SYNC LIBRARY, CLEAR CACHE, the cycling choices...): the same
    /// height as an icon button, so a row of mixed buttons lines up.
    pub const BUTTON_H: f32 = 32.0;
    pub const RESIZE_EDGE: f32 = 4.0;
    pub const RESIZE_CORNER: f32 = 12.0;
    pub const STACK_SPLIT_MIN: f32 = 0.2;
    pub const STACK_SPLIT_MAX: f32 = 0.8;
    pub const STACK_DROP_EDGE: f32 = 0.3;
    pub const STACK_MIN_H: f32 = 160.0;
    pub const STACK_PORTIONS: f32 = 1000.0;
    pub const GUIDE_LABEL_MIN_H: f32 = 64.0;
    pub const GUIDE_LABEL_MIN_W: f32 = 120.0;
    pub const MINI_LYRICS_W: f32 = 380.0;
    pub const MINI_LYRICS_H: f32 = 260.0;
    pub const MINI_LYRICS_MIN_W: f32 = 260.0;
    /// Smallest the small lyrics window gets: its content (without the title bar).
    pub const MINI_LYRICS_MIN_H: f32 = 72.0;
    /// Below this content height the small lyrics window closes the lyrics and the progress line
    /// and shows only the song, the artist and the three transport buttons.
    pub const MINI_COMPACT_H: f32 = 168.0;
    /// The content height the small lyrics window opens with when the lyrics are closed.
    pub const MINI_SHORT_H: f32 = 96.0;
    pub const LYRICS_QUEUE_W: f32 = 360.0;
    /// The drop-down list of how often the library syncs.
    pub const SYNC_PICK_W: f32 = 192.0;
    /// The side of the QR code that signs a phone in (the dialog shows it square, ink on `TEXT_PRIMARY` paper).
    pub const QR_SIDE: f32 = 256.0;
    /// The language list: the language's name, how much of it is translated and whether it is checked.
    pub const LANGUAGE_PICK_W: f32 = 320.0;
    pub const ZOOM_PICK_W: f32 = 96.0;
}

pub mod fan {
    use super::space;
    /// An outer cover's tilt away from the middle, in degrees: at rest, and with the covers spread (the pointer is on the card).
    pub const TILT: f32 = 8.0;
    pub const TILT_SPREAD: f32 = 3.0;
    /// A cover's side is the height of the card's picture part times this: with `HIDDEN` of the middle cover under the line,
    /// the fan fills most of that part.
    pub const COVER_OF_HEIGHT: f32 = 1.15;
    /// How far an outer cover's middle is from the middle one, as a share of a cover's side: at rest, and when spread.
    pub const REST_SHARE: f32 = 0.17;
    pub const SPREAD_SHARE: f32 = 0.33;
    /// How much lower an outer cover sits, as a share of the side.
    pub const DROP_SHARE: f32 = 0.06;
    /// The room the tilt of the outer covers needs at the fan's two sides, together, as a share of the side.
    pub const TILT_ROOM_SHARE: f32 = 0.08;
    pub const HIDDEN: f32 = 0.3;
    /// Pixels of a cover's bitmap to a logical one, and its clear margin in those pixels.
    pub const SHARP: f32 = 2.0;
    pub const BLEED: u32 = 2;
    /// The mosaic look: a cover's side as a share of the picture part's, the room between covers, the tilt of the grid in
    /// degrees, how much of a cover shows over the raised fill, and how much of the card's colour lies on it while pressed.
    pub const MOSAIC_TILE: f32 = 0.4;
    /// A cover is never smaller than this, so a low card shows a few covers one can tell apart, not many tiny ones.
    pub const MOSAIC_TILE_MIN: f32 = 96.0;
    pub const MOSAIC_GAP: f32 = space::XS;
    pub const MOSAIC_ANGLE: f32 = -14.0;
    pub const MOSAIC_DIM: f32 = 0.9;
    pub const MOSAIC_PRESSED: f32 = 0.15;
    /// The most bitmap pixels one mosaic card is made of: a big card is made at fewer pixels to a logical one.
    pub const MOSAIC_MAX_PX: f32 = 360_000.0;
    /// Two shuffle cards' colours closer than this in hue look alike; the second takes another cover's colour, or its own is
    /// turned this far. Colours less saturated than `GREY` count as grey; a turned grey gets `TURNED_SATURATION`.
    pub const HUE_NEAR: f32 = 35.0;
    pub const HUE_TURN: f32 = 70.0;
    pub const GREY: f32 = 0.15;
    pub const TURNED_SATURATION: f32 = 0.5;
}

pub mod zoom {
    pub const MIN: f32 = 0.6;
    pub const MAX: f32 = 2.0;
    pub const STEP: f32 = 0.1;
    pub const DEFAULT: f32 = 1.0;
    pub const REF_W: f32 = 1920.0;
    pub const REF_H: f32 = 1080.0;
    pub const AUTO_MAX: f32 = 2.0;
    pub const AUTO_STEP: f32 = 0.05;
}

pub mod glow {
    /// The player bar's fill: the least and the most of it anywhere (nowhere is left black), and how much of that it keeps
    /// where lyrics lie on it (full screen, the small window).
    pub const FILL_FLOOR: f32 = 0.14;
    pub const FILL_PEAK: f32 = 0.32;
    pub const FILL_BEHIND_WORDS: f32 = 0.55;
    /// A colour brighter than this (its lightness, 0 to 1) is laid on thinner, down to this share of its strength, so the
    /// bar's words stay readable over a yellow or white cover.
    pub const FILL_LIGHT: f32 = 0.5;
    pub const FILL_LEAST: f32 = 0.55;
    /// Where the colours stand with motion off (radians).
    pub const STILL: f32 = 0.6;
    /// Orbit: the flat circle the two rounds travel and how far each reaches, in shares of the bar.
    pub const ORBIT_X: f32 = 0.34;
    pub const ORBIT_Y: f32 = 0.55;
    pub const ORBIT_REACH_X: f32 = 0.28;
    pub const ORBIT_REACH_Y: f32 = 1.4;
    /// The user's strength for the player bar's colour, in percent of the above.
    pub const STRENGTH_LEAST: u32 = 25;
    pub const STRENGTH_MOST: u32 = 150;
    pub const STRENGTH_STEP: u32 = 5;
    pub const STRENGTH_DEFAULT: u32 = 100;
    /// How finely the fill is drawn.
    pub const FILL_COLS: usize = 96;
    pub const FILL_ROWS: usize = 8;
    /// How finely the pointer's round of light is drawn.
    pub const RINGS: usize = 16;
    pub const SEGMENTS: usize = 72;
}

pub mod light {
    pub const REACH: f32 = 64.0;
    pub const SPOT: f32 = 64.0;
}


pub mod avatar {
    /// The preview's side, in which the circle takes all but `space.m` all round.
    pub const PREVIEW: f32 = 288.0;
    pub const ZOOM_MIN: f32 = 1.0;
    pub const ZOOM_MAX: f32 = 4.0;
    pub const ZOOM_STEP: f32 = 0.01;
    /// One step of the wheel.
    pub const ZOOM_WHEEL: f32 = 0.1;
    /// Pixels of a touchpad's scroll that make one step of the wheel.
    pub const WHEEL_PIXELS: f32 = 40.0;
    /// The fine turn, either way, and its step (degrees).
    pub const FINE_MAX: f32 = 45.0;
    pub const FINE_STEP: f32 = 0.5;
    /// The saved square's side, the longest side of the working copy, and what a decode may take (bytes).
    pub const OUT: u32 = 512;
    pub const WORK: u32 = 1024;
    pub const DECODE_ALLOC: u64 = 384 * 1024 * 1024;
    /// Its file in the program's folder.
    pub const FILE: &str = "profile-picture.png";
}

pub mod viz {
    /// Analysis steps a second (the picture is not redrawn faster than the window's frames, but nothing is worked out faster).
    pub const FPS: f32 = 40.0;
    /// BARS: the room one bar takes (the bar and its gap, `space.xs`), and the fewest and most bars. Narrow means fewer.
    pub const BAR_SLOT: f32 = 24.0;
    pub const BARS_MIN: usize = 6;
    pub const BARS_MAX: usize = 40;
    /// Below this room (width, height) every way shows the simplified state: one level line.
    pub const SIMPLE_W: f32 = 96.0;
    pub const SIMPLE_H: f32 = 64.0;
    /// How many of the lowest bands are the bass.
    pub const BASS_BANDS: usize = 6;
    /// A beat: the bass is this many times its running average, and at least `BEAT_FLOOR` loud. The average follows at
    /// `BASS_AVG_RATE` a step; a pulse falls by `PULSE_FALL` a second.
    pub const BEAT_RISE: f32 = 1.35;
    pub const BEAT_FLOOR: f32 = 0.25;
    pub const BASS_AVG_RATE: f32 = 0.08;
    pub const PULSE_FALL: f32 = 3.0;
    /// CIRCLE: the spokes (an even number: the bands are mirrored) and how much of the radius the hole in the middle takes.
    pub const SPOKES: usize = 48;
    pub const HOLE: f32 = 0.35;
    /// RIPPLES: how many rings at most, how long one lives (seconds), and the rest of the dot in the middle.
    pub const RINGS: usize = 4;
    pub const RING_SECS: f32 = 1.6;
    /// SPECTROGRAM: columns, rows, and how many columns a second go by.
    pub const COLS: usize = 32;
    pub const ROWS: usize = 16;
    pub const COLS_PER_SEC: f32 = 16.0;
    /// BARS: the gradient up each bar (as the old Gradient way had it): the alpha at the foot and at the tip, how fast the
    /// colour drifts between the accent and the accent turned (radians a second), and how far apart neighbours are in it.
    pub const BAR_FOOT_ALPHA: f32 = 0.9;
    pub const BAR_TIP_ALPHA: f32 = 0.45;
    pub const FLOW: f32 = 0.6;
    pub const FLOW_STEP: f32 = 0.35;
    /// A peak cap: how much towards the primary text colour the accent is turned.
    pub const CAP_MIX: f32 = 0.55;
    /// CIRCLE: how fast the ring turns by itself (radians a second; only with Animations on).
    pub const SPIN: f32 = 0.12;
    /// DOTS: the room one dot takes (a step of the spacing scale), the most columns, and the fewest and most rows.
    pub const DOT_SLOT: f32 = 12.0;
    pub const DOTS_MAX: usize = 64;
    pub const DOT_ROWS_MIN: usize = 4;
    pub const DOT_ROWS_MAX: usize = 40;
    /// AURORA: how tall the second layer is next to the first, how far it drifts sideways (bands) and how fast (radians a
    /// second), the share of the first's alpha the second has, and the most points a curve is drawn through.
    pub const AURORA_SECOND: f32 = 0.7;
    pub const AURORA_DRIFT: f32 = 2.0;
    pub const AURORA_SPEED: f32 = 0.4;
    pub const AURORA_ALPHA: f32 = 0.55;
    pub const AURORA_POINTS_MAX: usize = 32;
    /// WAVE: the alpha of the filled ribbon and of its mirrored echo.
    pub const WAVE_FILL: f32 = 0.22;
    pub const WAVE_ECHO: f32 = 0.35;
    /// The ways in space (Terrain, Particles, Horizon, Pool, Layers, Vortex): the room one point takes, and the fewest and
    /// most points across and rows deep.
    pub const MESH_SLOT: f32 = 16.0;
    pub const MESH_ACROSS: (usize, usize) = (20, 56);
    pub const MESH_DEEP: (usize, usize) = (10, 28);
    /// The ground: how near and far it reaches, half its width, how high the loudest hill stands, how high the eye is (and
    /// in Horizon), where it looks (of the height) and how strong the lens.
    pub const Z_NEAR: f32 = 1.0;
    pub const Z_FAR: f32 = 5.0;
    pub const GROUND_HALF: f32 = 3.0;
    pub const HILL: f32 = 0.9;
    pub const EYE: f32 = 1.4;
    pub const EYE_LOW: f32 = 1.05;
    pub const HORIZON: f32 = 0.22;
    /// Where Horizon's ground and sky meet.
    pub const HORIZON_MID: f32 = 0.5;
    pub const FOCAL: f32 = 0.7;
    /// The round ones: the fewest and most rings, the points round each, how much bigger the near side looks, how flat the
    /// disc lies, how high a loud ring stands, and Vortex's winding, turning (radians a second) and depth.
    pub const RING_COUNT: (usize, usize) = (8, 24);
    pub const ROUND: usize = 72;
    pub const PERSPECTIVE: f32 = 0.25;
    pub const POOL_TILT: f32 = 0.55;
    /// The disc's radius: of the width, and at most of the height.
    pub const DISC_W: f32 = 0.46;
    pub const DISC_H: f32 = 0.85;
    pub const VORTEX_TILT: f32 = 0.5;
    pub const WAVE_LIFT: f32 = 0.22;
    pub const TWIST: f32 = 2.6;
    pub const VORTEX_SPIN: f32 = 0.25;
    pub const FUNNEL: f32 = 0.45;
    /// LAYERS: lines in each disc, half its width, how thick, how far a loud point stands out, how far apart the discs are
    /// (all of the picture's size), and how strongly the two behind show.
    pub const LAYER_LINES: usize = 7;
    pub const LAYER_HALF: f32 = 0.42;
    pub const LAYER_THICK: f32 = 0.05;
    pub const LAYER_LIFT: f32 = 0.16;
    pub const LAYER_APART: f32 = 0.3;
    pub const LAYER_BEHIND: f32 = 0.35;
    /// How far a disc's lines shorten towards its edges; its jags: the least a point stands, and how they step along and across.
    pub const LAYER_ROUND: f32 = 0.96;
    pub const JAG_FLOOR: f32 = 0.6;
    pub const JAG_STEPS: (f32, f32) = (2.4, 1.7);
    /// Lines and points in space: the alpha of the farthest and the nearest row, how much thicker the near lines are, the
    /// radius of the smallest and biggest point, from which radius a point is drawn round, and every how many points a
    /// line winds outwards in Vortex.
    pub const MESH_FAR: f32 = 0.18;
    pub const MESH_NEAR: f32 = 0.9;
    pub const MESH_THICKEN: f32 = 0.6;
    pub const SPECK: (f32, f32) = (0.8, 3.0);
    pub const SPECK_ROUND: f32 = 1.6;
    pub const ARM_EVERY: usize = 6;
    pub const ARM_ALPHA: f32 = 0.6;
    /// How far apart in the drifting colour the stops of a gradient across the whole picture are.
    pub const TONE_STEP: usize = 4;
    /// The mode drop-down in the widget's header.
    pub const PICK_W: f32 = 152.0;
    /// Time starts again here (radians; a whole number of turns).
    pub const WRAP: f32 = 100.0 * std::f32::consts::TAU;
}

pub mod pet {
    use std::time::Duration;

    /// The side of one art pixel at Small, Medium and Large, before it is rounded to the screen's own pixels.
    pub const PIXEL: [f32; 3] = [2.0, 3.0, 4.0];
    /// Slow, Normal and Fast.
    pub const SPEEDS: [f32; 3] = [0.6, 1.0, 1.6];
    /// The room between it and the pointer's side: Near, Normal and Far.
    pub const GAPS: [f32; 3] = [16.0, 40.0, 80.0];
    /// How far below the pointer's tip its ground is.
    pub const BELOW: f32 = 16.0;
    /// While its spot is nearer than this it stays sitting; a pointer nearer than `CLEAR` to it makes it move aside.
    pub const NEAR: f32 = 48.0;
    pub const CLEAR: f32 = 8.0;
    /// The room kept from the window's edges.
    pub const MARGIN: f32 = 8.0;
    /// Pixels a second walking and running, at Normal speed.
    pub const WALK: f32 = 80.0;
    pub const RUN: f32 = 240.0;
    /// Further than this from its spot it breaks into a run; nearer than `WALK_WITHIN` it slows to a walk again.
    pub const RUN_FROM: f32 = 200.0;
    pub const WALK_WITHIN: f32 = 80.0;
    /// The most time one frame counts for, so a gap never makes it leap.
    pub const MAX_STEP: Duration = Duration::from_millis(50);
    /// How long the pointer rests, with nothing playing, before it lies down.
    pub const REST: Duration = Duration::from_secs(20);
    /// How often it meows or barks while music plays, and how many times over.
    pub const CALL_EVERY: Duration = Duration::from_secs(12);
    pub const CALL_ROUNDS: usize = 2;
    /// How many times it goes through its idle strip on arriving, before it sits.
    pub const IDLE_ROUNDS: usize = 2;
    /// How long a frame of each strip stays (walking and running: at Normal speed).
    pub const IDLE_FRAME: Duration = Duration::from_millis(120);
    pub const WALK_FRAME: Duration = Duration::from_millis(110);
    pub const RUN_FRAME: Duration = Duration::from_millis(80);
    pub const CALL_FRAME: Duration = Duration::from_millis(160);
    pub const LIE_FRAME: Duration = Duration::from_millis(160);
    pub const STRETCH_FRAME: Duration = Duration::from_millis(100);
    /// Widgets that begin past this share of the window's width have corners it may sit on; a corner is this far in from
    /// the widget's side, and it walks onto it to within `PERCH_EXACT`.
    pub const PERCH_FROM: f32 = 0.7;
    pub const PERCH_INSET: f32 = 12.0;
    pub const PERCH_EXACT: f32 = 2.0;
    /// Seconds (shortest, longest) it keeps by the pointer, and sits on a perch, before it feels differently. Going on
    /// from a perch, it walks along to another corner this often instead of going back to the pointer.
    pub const FOLLOW_FOR: (f32, f32) = (25.0, 60.0);
    pub const PERCH_STAY: (f32, f32) = (20.0, 45.0);
    pub const PERCH_CHANCE: f32 = 0.4;
    pub const ALONG_CHANCE: f32 = 0.3;
    /// A tile of the pet chooser, the art pixel in it, and how much of a picture is left while the pet is off.
    pub const TILE: f32 = 88.0;
    pub const TILE_PIXEL: f32 = 2.0;
    pub const TILE_FADED: f32 = 0.35;
    pub const OWN_MAX_FRAMES: usize = 24;
    pub const OWN_MAX_SIDE: u32 = 128;
    pub const OWN_MIN_SIDE: u32 = 8;
    pub const OWN_FRAME: Duration = Duration::from_millis(110);
    pub const TILE_COLUMNS: usize = 3;
}

pub mod motion {
    /// How soon the next press of the Play/Pause key must follow to count with the one before.
    pub const PRESS_GAP: std::time::Duration = std::time::Duration::from_millis(400);
    use std::time::Duration;
    /// One roll of the wave on the progress line, and how long it takes to start and to settle.
    pub const SEEK_ROLL: Duration = Duration::from_millis(2400);
    pub const SEEK_SETTLE: Duration = Duration::from_millis(400);
    /// The progress line between readings of the song's place: how gently it leans towards each, how far past a still one
    /// it may go, and how far off it must be to jump.
    pub const SEEK_CATCH: Duration = Duration::from_millis(2000);
    pub const SEEK_LEAD: Duration = Duration::from_millis(1200);
    pub const SEEK_SNAP: Duration = Duration::from_millis(1500);

    /// Emphasis changes (rest to active and back): short, smooth.
    pub const STATE: Duration = Duration::from_millis(220);
    /// Where a fade starts (and where one on its way out ends): part-way, so there is never a flash.
    pub const POPUP_FROM: f32 = 0.2;
    /// Hover and press washes, colours, icon swaps, the switch knob.
    pub const HOVER: Duration = Duration::from_millis(160);
    /// A button's surface, edge and words changing with the pointer, and a pressed button coming back (`Curve::Standard`).
    pub const BUTTON: Duration = Duration::from_millis(150);
    pub const PRESS_SCALE: f32 = 0.97;
    /// Something appearing: menu, popover, dialog, notice, tooltip.
    pub const ENTER: Duration = Duration::from_millis(220);
    /// The same leaving.
    pub const LEAVE: Duration = Duration::from_millis(140);
    /// A page, tab, settings page or full-screen view; something moving from one place to another.
    pub const PAGE: Duration = Duration::from_millis(240);
    /// How far what appears rises into place, and what leaves sinks.
    pub const RISE: f32 = super::space::XS;
    /// Accent colour crossfade between songs.
    pub const ACCENT: Duration = Duration::from_millis(800);
    /// One turn of the player bar's slow drift.
    pub const DRIFT: Duration = Duration::from_secs(40);
    /// One sweep of the band over something that is still loading.
    pub const SHIMMER: Duration = Duration::from_millis(1_400);
    /// One pass of the wave across the dots of a cover still loading.
    pub const DOT_WAVE: Duration = Duration::from_millis(2_400);
    pub const COVER_FRAME: Duration = Duration::from_millis(40);
    /// Shared drag-and-drop motion for every draggable list.
    pub const DRAG: Duration = Duration::from_millis(450);
    /// The same motion when one slide follows another.
    pub const DRAG_CHAINED: Duration = Duration::from_millis(250);
    /// How fast a drop box glides to its place (per second, the rate of an exponential ease).
    pub const GLIDE_RATE: f32 = 14.0;
    /// Auto-scroll: pixels per second for every pixel the pointer is beyond the dead zone.
    pub const AUTOSCROLL_GAIN: f32 = 8.0;
    /// The page title moving over when the back arrow comes in (or goes out again).
    pub const TITLE: Duration = Duration::from_millis(250);
    /// How long a short notice stays on screen.
    pub const NOTICE: Duration = Duration::from_millis(3_600);
    /// How long a party invitation stays in the notice: it has to be read and decided on (it stays in the Party widget
    /// until it runs out after two minutes).
    pub const INVITE_NOTICE: Duration = Duration::from_millis(20_000);
    /// How long the volume icon must be held for the boost.
    pub const HOLD: Duration = Duration::from_millis(500);
    /// A carousel sliding to the next item (the time constant of its ease).
    pub const CAROUSEL: Duration = Duration::from_millis(350);
    pub const FOLLOW: Duration = Duration::from_millis(450);
    pub const WHEEL: Duration = Duration::from_millis(180);
    pub const HOLD_TARGET: Duration = Duration::from_millis(100);
    pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
    pub const SAMPLE: Duration = Duration::from_millis(3_200);
}

pub const INTER: Font = Font::with_name("Inter");

/// The body font of the theme the program started with: it is iced's default font, which is set once at the start, so a
/// theme's body font takes over when Vizamba starts again. Bold words follow it, so they never mix with another font.
static BODY: std::sync::OnceLock<super::palette::Face> = std::sync::OnceLock::new();

pub fn set_body(face: super::palette::Face) {
    let _ = BODY.set(face);
}

pub fn started_body() -> super::palette::Face {
    BODY.get().copied().unwrap_or_default()
}

pub fn body_font() -> Font {
    started_body().font(false)
}

pub fn body_bold() -> Font {
    started_body().font(true)
}

pub fn body_medium() -> Font {
    started_body().medium()
}

/// The theme's title font (page names and headers): it changes with the theme at once.
pub fn title_font() -> Font {
    super::palette::pal().title.font(true)
}
pub const PHOSPHOR: Font = Font::with_name("Phosphor");

pub fn accent_at(accent: Color, emphasis: f32) -> Color {
    Color { a: accent.a * emphasis.clamp(0.0, 1.0), ..accent }
}

/// Seconds as a float, for animation maths.
pub fn secs(d: Duration) -> f32 {
    d.as_secs_f32()
}

#[cfg(test)]
mod tests {
    use crate::ui::palette::pal;
    use super::*;

    fn on_grid(v: f32) -> bool {
        (v / UNIT).fract() == 0.0
    }

    #[test]
    fn spacing_and_icons_sit_on_the_base_unit() {
        for v in [space::XXS, space::XS, space::S, space::M, space::L, space::XL, space::XXL] {
            assert!(on_grid(v), "{v} is off the 4 px grid");
        }
        for v in [icon_size::XS, icon_size::S, icon_size::M, icon_size::L] {
            assert!(on_grid(v), "{v} is off the 4 px grid");
        }
    }

    #[test]
    fn spacing_only_grows() {
        let s = [space::XXS, space::XS, space::S, space::M, space::L, space::XL, space::XXL];
        assert!(s.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn type_scale_follows_the_major_third_from_the_body_size() {
        for (size, steps) in [
            (type_size::CAPTION, -1),
            (type_size::BODY, 0),
            (type_size::SUBTITLE, 1),
            (type_size::TITLE, 2),
            (type_size::DISPLAY, 3),
        ] {
            let ideal = type_size::BODY * 1.25_f32.powi(steps);
            assert!((size - ideal).abs() <= 2.0, "{size} is far from {ideal}");
        }
    }

    #[test]
    fn text_gets_dimmer_from_primary_to_disabled() {
        let l = |c: Color| c.r;
        assert!(l(pal().text_primary) > l(pal().text_secondary));
        assert!(l(pal().text_secondary) > l(pal().text_muted));
        assert!(l(pal().text_muted) > l(pal().text_disabled));
    }
}
