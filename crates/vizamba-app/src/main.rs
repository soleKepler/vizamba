//! Vizamba desktop app (M2: themed shell with placeholder library data).
//!
//! Usage: vizamba-app [file...]   (files are played through the real engine)

// No console window behind the program on Windows (in a release build).
#![allow(clippy::cloned_ref_to_slice_refs)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod artist_store;
mod update_state;
use update_state::UpdateState;
mod artists;
mod avoid;
mod brand;
mod emoji;
mod viz;
mod avatar_edit;
mod veil;
mod changelog;
mod clip;
mod crashlog;
mod glow;
mod flowfield;
mod cards_view;
mod artist_view;
mod collection_view;
mod namebox;
mod nameplate;
mod cast_view;
mod devices_view;
mod discover_view;
mod radio_view;
mod animcover_view;
mod reach_view;
mod smart_view;
mod probe;
mod home;
mod i18n;
mod karaoke;
mod online;
mod online_cache;
#[cfg(test)]
mod a11y;
mod keymap;
mod autosync;
mod barplan;
mod keep_above;
mod layout;
mod menu;
mod mirror;
// The timing core; its widgets come in one by one.
#[allow(dead_code)]
mod motion;
mod legacy;
mod moved;
mod clickprobe;
mod dock;
// KDE's search: built everywhere, used on Linux only.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod krunner;
mod media;
#[cfg_attr(not(windows), allow(dead_code))]
mod thumb_icons;
#[cfg_attr(not(windows), allow(dead_code))]
mod thumbbar;
mod mosaic;
mod playlist;
mod presses;
mod accent;
mod credentials;
mod phoneqr;
mod settings_search;
mod look_view;
mod seekwave;
mod shimmer;
mod fill_view;
mod mixes_view;
mod home_view;
mod pets_view;
mod party_engine;
mod prefs_view;
mod themes_view;
mod upkeep_view;
mod desktop;
mod equalizer;
mod queue;
mod settings;
mod support;
mod tray;
use vizamba_audio::visualizer;
use vizamba_audio::smart;
mod theme;
#[allow(dead_code)]
mod ui;
mod boot;
mod library_state;
mod notices;
mod play_actions;
mod activity_steps;
mod library_sync;
mod session;
mod output_devices;
mod song_extras;
mod caching;
mod playback;
mod events;
mod search_pages;
mod settings_pages;
mod page_history;
mod home_pages;
mod drop_targets;
mod menu_views;
mod library_pages;
mod queue_dock;
mod panel_layout;
mod window_view;
mod profile_pages;
use profile_pages::ProfileTab;
mod widget_views;
use widget_views::{card_face, card_index, song_length, SongCard};
use settings_pages::{box_cell, with_note, BOX_ROW};
use cards_view::{boxed_group, grid_columns, ListRoom, SongForm, SmallCard, WidePicture};
mod name_links;
mod edit_mode_view;
mod sidebar_view;
mod dialogs;
mod full_cover;
mod lyrics_pages;
mod party_views;
mod player_bar;
mod social_views;
mod msg_timers;
mod msg_player;
mod msg_library;
mod msg_pages;
mod msg_playlists;
mod msg_window;
mod msg_settings;
mod msg_lyrics;
mod msg_social;
mod msg_edit;
mod msg_input;

use ui::theme::bp;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use iced::widget::{pin, container, mouse_area, responsive, row, scrollable, slider, stack, Space};
use mirror::{text, text_input};
use iced::{mouse, Rectangle, Alignment, Background, Color, Element, Length, Padding, Point, Size, Subscription, Task, Theme};

use vizamba_core::lyricsmarks;
use vizamba_core::{download, update};
use vizamba_storage::model as sm;
use vizamba_storage::Storage;
use vizamba_storage::model::{PlaylistContents, SearchResult};
use vizamba_storage::LibrarySnapshot;
use vizamba_storage::LocalFile;
use vizamba_core::subsonic::{Album, AlbumDetail, AlbumListKind, AlbumPage, ArtistRef, Client, Feature, Lyrics, Playlist, ServerKind, Song};
use vizamba_audio::{CrossfadeMode, Event, Player, ReplayGainMode};

use keymap::{Action, Binding, Keymap, Mods, GROUPS};
use layout::{BarPos, Dir, Item, Layout};
use queue::{Meta, Queue, Repeat};
use vizamba_core::scrobble::{self, Action as Scrobble, Scrobbler};

use theme::*;
use crate::motion::{button, toggler};

const SIDEBAR_W: f32 = size::SIDEBAR_W;
const QUEUE_W: f32 = size::QUEUE_W;
/// The number the gradient behind an album or playlist page keeps on the graphics card (Home's is 0, its cards 1 to 4).
const COLLECTION_WASH: u32 = 16;
/// The drift of the gradient behind a profile's head.
const PROFILE_WASH: u32 = 17;
/// The connect screen's.
const SETUP_WASH: u32 = 18;
/// Margin around and between sections in edit mode.
const EDIT_GAP: f32 = size::EDIT_GAP;
/// Padding between an Edit Mode frame and its section.
/// The page is never squeezed below this, and the window never gets smaller than `MIN_WINDOW`.
const PAGE_MIN_W: f32 = size::PAGE_MIN_W;
/// Height of the edit bar shown at the top in Edit Mode.
const EDIT_BAR_H: f32 = size::EDIT_BAR_H;
/// The id the Favourites page uses where a playlist page has a playlist's id.
const FAVOURITES_ID: &str = "__favourites";
/// How much one notch of the wheel changes the volume.
const VOLUME_WHEEL_STEP: f32 = 0.05;
/// Pixels of a smooth-scrolling wheel that count as one notch.
const VOLUME_WHEEL_PIXELS: f32 = 20.0;
/// How much louder the volume boost is (about +3.5 dB).
const BOOST_FACTOR: f32 = 1.5;
/// How long Space must be held before it turns into 2x fast-forward.
const HOLD_AFTER: Duration = Duration::from_millis(250);
/// Seconds jumped by the rewind / forward keys, and volume change per key press.
const SEEK_STEP: f64 = 5.0;
/// Loudness ReplayGain levels tracks to. ReplayGain's own reference is -18 LUFS, which
/// makes modern masters far too quiet; -14 LUFS is the usual streaming level. The difference
/// is added to every gain (tags and measurements alike).
/// The accent when a cover has no colour (or the cover colour is switched off): the theme's own.
fn default_accent() -> Color {
    pal().accent
}

/// A cover's accent, made to show on the theme's background (Vizamba's own is what covers are read for).
fn on_theme(accent: Color) -> Color {
    let theme = pal();
    if theme == ui::palette::VIZAMBA {
        accent
    } else {
        ui::palette::shown_on(accent, theme.bg_base)
    }
}

/// The toolkit's theme for ours: it colours the words and boxes that name no colour of their own.
fn toolkit_theme(theme: ui::palette::Palette) -> Theme {
    if theme == ui::palette::VIZAMBA {
        return Theme::Dark;
    }
    Theme::custom(
        "Vizamba".to_string(),
        iced::theme::Palette { background: theme.bg_base, text: theme.text_primary, primary: theme.accent, success: theme.accent, warning: theme.accent, danger: ui::theme::color::CLOSE_HOVER },
    )
}

const REPLAYGAIN_TARGET_LUFS: f32 = -14.0;
/// Gain (dB) for a track until its loudness is known (not tagged, not measured yet). Most
/// modern masters need about this much, so there is little to correct when the measurement lands.
const REPLAYGAIN_UNKNOWN_DB: f32 = -5.0;

/// ReplayGain modes the queue's button cycles through (the first is the default).
const REPLAYGAIN_MODES: [ReplayGainMode; 3] = [ReplayGainMode::Track, ReplayGainMode::Album, ReplayGainMode::Off];

/// Transitions the queue's button cycles through: (kind, seconds). Zero seconds = off, plain gapless.
/// The longest pause between songs (5 minutes), the slider's own range in seconds, and how long a typed number may be.
const GAP_MAX_MS: u32 = 300_000;
const GAP_SLIDER_SECS: f32 = 30.0;
/// One step of the pause between songs: the slider's, the arrows' and the wheel's.
const GAP_STEP_MS: u32 = 500;
const GAP_TYPED_MAX: usize = 6;
/// The volume percentage as a field: its id and the most that can be typed ("100%").
const VOLUME_FIELD: &str = "volume-percent";
const VOLUME_TYPED_MAX: usize = 4;

/// The seconds typed for the pause ("2.5" or "2,5"), as milliseconds; None while it is not a number.
fn parse_gap_unclamped(typed: &str) -> Option<f64> {
    typed.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).map(|v| (v * 1000.0).round())
}

fn parse_gap(typed: &str) -> Option<u32> {
    parse_gap_unclamped(typed).map(|ms| ms.min(GAP_MAX_MS as f64) as u32)
}

/// The pause as its field shows it: "0", "2.5", "300".
fn gap_words(ms: u32) -> String {
    let s = format!("{:.3}", ms as f64 / 1000.0);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A typed volume: digits, perhaps followed by "%"; more than 100 is 100.
fn parse_percent(typed: &str) -> Option<u32> {
    let digits = typed.trim().trim_end_matches('%').trim();
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse::<u32>().unwrap_or(100).min(100))
}

const CROSSFADE_OPTIONS: [(CrossfadeMode, u32); 5] = [
    (CrossfadeMode::Overlap, 0),
    (CrossfadeMode::FadeOutIn, 3),
    (CrossfadeMode::FadeOutIn, 6),
    (CrossfadeMode::Overlap, 4),
    (CrossfadeMode::Overlap, 8),
];
const VOLUME_STEP: f32 = 0.05;
/// Queue list geometry: rows have a fixed height so positions can be computed exactly,
/// which the drag, the auto-scroll and the slide animation all rely on.
const QUEUE_ROW_H: f32 = size::QUEUE_ROW_H;
const QUEUE_HEADER_H: f32 = size::QUEUE_HEADER_H;
/// Dragging within this many pixels of the list's top/bottom edge scrolls it.
const QUEUE_SCROLL_SPEED: f32 = 900.0;

/// How fast a dragged row scrolls its list (-1.5 up to 1.5, 0 for none): only while the pointer is in the zone at the list's top
/// or bottom edge (`size::QUEUE_EDGE` inside, `size::QUEUE_EDGE_OUT` beyond it, sideways too), so a song held far away leaves
/// the list where it is. The nearer the edge, the faster.
fn edge_scroll_speed(pointer: Point, list: Rectangle) -> f32 {
    let (inside, out) = (size::QUEUE_EDGE, size::QUEUE_EDGE_OUT);
    if pointer.x < list.x - out || pointer.x > list.x + list.width + out {
        return 0.0;
    }
    let (top, bottom) = (list.y, list.y + list.height);
    if pointer.y >= top - out && pointer.y < top + inside {
        -((top + inside - pointer.y) / inside).min(1.5)
    } else if pointer.y <= bottom + out && pointer.y > bottom - inside {
        ((pointer.y - (bottom - inside)) / inside).min(1.5)
    } else {
        0.0
    }
}
#[cfg(debug_assertions)]
const DEBUG_SIZES: [(&str, f32, f32); 7] = [
    ("minimum", size::MIN_WINDOW_W, size::MIN_WINDOW_H),
    ("narrow", 1000.0, 600.0),
    ("medium", 1280.0, 720.0),
    ("wide", 1920.0, 1080.0),
    ("ultra-wide", 2560.0, 1080.0),
    ("very tall", size::MIN_WINDOW_W, 1400.0),
    ("very short", 1600.0, size::MIN_WINDOW_H),
];

const MIN_WINDOW: (f32, f32) = (size::MIN_WINDOW_W, size::MIN_WINDOW_H);

/// Small windows over the page for playlist work.
#[derive(Debug, Clone)]
enum Dialog {
    /// Choose a playlist for this song (id, title).
    AddToPlaylist(String, String),
    /// Name a new playlist; the song (if any) goes into it.
    NewPlaylist(Option<String>),
    /// Really delete this playlist (id, name)?
    ConfirmDelete(String, String),
    /// Really disconnect from the server? It says what goes and offers to keep the songs kept offline.
    ConfirmDisconnect,
    /// Choose a picture for this playlist (id, name).
    PlaylistImage(String, String),
    /// Details about a song: its title and the (label, value) rows.
    SongInfo(String, Vec<(String, String)>),
    SaveEq,
    /// The biography of one artist (id, what was there): SAVE writes to that artist, whatever page is shown by then.
    EditArtistInfo(String, Box<artist_store::Info>),
    PhoneQr,
    PhoneLogin,
    /// Which Activity service that sign-in goes through, asked first when none is set (and again to change it).
    PhoneService,
    PictureEditor,
    ExternalLink(String),
    SmartRules,
    /// The first close to the tray: where Vizamba goes, and how to quit instead.
    TrayHint,
}

/// A dialog or a right-click menu as it was last drawn: enough to draw it once more while it fades out.
#[derive(Clone)]
enum Ghost {
    Menu { at: Point, items: Vec<menu::Item<Message>> },
    Dialog(Dialog),
}

/// What is open of the two kinds that fade out when they close: one number for the dialog, one for the menu.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shown {
    dialog: Option<u64>,
    menu: Option<u64>,
}

/// An artist's backdrop as decoded: its pixels, width, height and the mean colours of its left and right edges.
type BackdropPixels = (Vec<u8>, u32, u32, Option<([u8; 3], [u8; 3])>);

/// What a notice looked like, so it keeps its shape as it goes: its icon, what was left of its cooldown, whether its
/// words took the box's whole width, and whether there were buttons beside them (their height is kept).
#[derive(Clone, Copy)]
struct NoticeLook {
    glyph: char,
    left: f32,
    wide: bool,
    buttons: bool,
}

/// How a sign-in from the phone is going.
#[derive(Debug, Clone)]
enum PairState {
    /// The code is shown and the computer asks the service every two seconds.
    Waiting,
    /// The phone sent a login; the user decides.
    Arrived(vizamba_core::pairing::Login),
    /// The service is too old to carry it, or it did not work (the words).
    Failed(String),
}

/// Why the wait for the phone ended without a login.
#[derive(Debug, Clone)]
enum PairWait {
    TooOld,
    TimedOut,
    Failed(String),
}

/// What the dialog of a sign-in from the phone holds: the pairing, its code, and the wait (which stops when this is dropped).
struct PhoneLogin {
    pairing: vizamba_core::pairing::Pairing,
    service: String,
    image: Option<iced::widget::image::Handle>,
    state: PairState,
    _wait: iced::task::Handle,
}

/// What the phone sign-in dialog holds while it is open.
struct PhoneQr {
    password: credentials::Secret,
    with_activity: bool,
    image: Option<iced::widget::image::Handle>,
}

/// What is typed into the server form on the Settings page.
#[derive(Debug, Clone, Default)]
struct ServerForm {
    url: String,
    user: String,
    pass: String,
    kind: KindChoice,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum KindChoice {
    #[default]
    Auto,
    Subsonic,
    Jellyfin,
}

impl KindChoice {
    const ALL: [KindChoice; 3] = [KindChoice::Auto, KindChoice::Subsonic, KindChoice::Jellyfin];

    fn of(kind: ServerKind) -> Self {
        match kind {
            ServerKind::Subsonic => KindChoice::Subsonic,
            ServerKind::Jellyfin => KindChoice::Jellyfin,
        }
    }

    fn chosen(self) -> Option<ServerKind> {
        match self {
            KindChoice::Auto => None,
            KindChoice::Subsonic => Some(ServerKind::Subsonic),
            KindChoice::Jellyfin => Some(ServerKind::Jellyfin),
        }
    }
}

impl std::fmt::Display for KindChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            KindChoice::Auto => i18n::tr("Find out when connecting"),
            KindChoice::Subsonic => i18n::tr("Navidrome or another Subsonic server"),
            KindChoice::Jellyfin => i18n::tr("Jellyfin"),
        })
    }
}

const PAGE_SONGS: usize = 300;
const PAGE_ALBUMS: usize = 120;
const PAGE_ARTISTS: usize = 600;
/// How many matches of each kind the search page asks for; its SHOW ALL pages ask for all of them.
const SEARCH_FIRST: usize = 40;
/// How many of a kept album's songs are in the cache: (ready, total).
fn album_progress(album: &sm::OfflineAlbum, ready: &HashSet<String>) -> (usize, usize) {
    (album.songs.iter().filter(|(id, _)| ready.contains(id)).count(), album.songs.len())
}

fn is_pinned(pins: &[sm::Pin], kind: sm::PinKind, id: &str) -> bool {
    pins.iter().any(|p| p.kind == kind && p.id == id)
}

/// What COPY ERROR LOG puts on the clipboard: the version, the system, the time, what the user saw and the
/// technical detail, with anything secret (a web address's query, which holds the login token, and any
/// `user:password@`) taken out.
fn error_log(words: &str, detail: &str) -> String {
    format!("Vizamba {APP_VERSION}\n{} {}\n{}\n\n{}\n\n{}\n", std::env::consts::OS, std::env::consts::ARCH, now_ms(), redact_secrets(words), redact_secrets(detail))
}

fn redact_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        let end = tail.find(|c: char| c.is_whitespace() || matches!(c, ')' | '"' | '\'' | '>' | ']')).unwrap_or(tail.len());
        let (url, after) = tail.split_at(end);
        // The login (`user:password@`) is before the first `/`; a password may hold `?` or `#`, so it goes first.
        let authority_end = url.find('/').unwrap_or(url.len());
        let url = match url[..authority_end].rfind('@') {
            Some(i) => &url[i + 1..],
            None => url,
        };
        let url = url.split(['?', '#']).next().unwrap_or("");
        out.push_str(url);
        rest = after;
    }
    out.push_str(rest);
    out
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

struct VocalStrip {
    spans: Vec<(u32, u32)>,
    lines: Vec<i64>,
    now_ms: i64,
    colour: Color,
    score: Vec<f32>,
    score_from_ms: f32,
    score_step_ms: f32,
    chosen: Vec<(f32, f32)>,
    syllables: Vec<f32>,
}

impl<Message> iced::widget::canvas::Program<Message> for VocalStrip {
    type State = ();

    fn draw(&self, _state: &Self::State, renderer: &iced::Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
        use iced::widget::canvas::Frame;
        let mut frame = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let span_ms = ui::theme::lyrics::DEBUG_STRIP_MS as f32;
        let from = self.now_ms as f32 - span_ms / 2.0;
        let x = |ms: f32| ((ms - from) / span_ms * w).clamp(0.0, w);
        let top = h * 0.6;
        frame.fill_rectangle(Point::new(0.0, 0.0), Size::new(w, h), alpha(pal().track, 0.4));
        for &(a, b) in &self.spans {
            let (x0, x1) = (x(a as f32), x(b as f32));
            if x1 > x0 {
                frame.fill_rectangle(Point::new(x0, top), Size::new(x1 - x0, h - top), alpha(self.colour, 0.35));
            }
        }
        for (i, p) in self.score.iter().enumerate() {
            let t = self.score_from_ms + i as f32 * self.score_step_ms;
            let (x0, x1) = (x(t), x(t + self.score_step_ms));
            if x1 > x0 {
                let bar = (p * top).max(stroke::HAIRLINE);
                frame.fill_rectangle(Point::new(x0, top - bar), Size::new((x1 - x0).max(stroke::HAIRLINE), bar), alpha(self.colour, 0.6));
            }
        }
        for &(a, b) in &self.chosen {
            let (x0, x1) = (x(a), x(b));
            if x1 > x0 {
                frame.fill_rectangle(Point::new(x0, top), Size::new(x1 - x0, h - top), self.colour);
            }
        }
        for &t in &self.lines {
            let tx = x(t as f32);
            if tx > 0.0 && tx < w {
                frame.fill_rectangle(Point::new(tx, 0.0), Size::new(stroke::HAIRLINE, h), pal().text_secondary);
            }
        }
        for &t in &self.syllables {
            let tx = x(t);
            if tx > 0.0 && tx < w {
                frame.fill_rectangle(Point::new(tx, top), Size::new(stroke::HAIRLINE, h - top), pal().bg_base);
            }
        }
        frame.fill_rectangle(Point::new(w / 2.0, 0.0), Size::new(stroke::RAIL, h), pal().text_primary);
        vec![frame.into_geometry()]
    }
}

/// One cover in a Home carousel.
/// The part of a song's lyrics around a match, and where in it the match is (character ranges).
#[derive(Debug, Clone, PartialEq)]
struct LyricSnippet {
    /// The line before the match and the one after (each shown on one line), and the matching line.
    before: String,
    after: String,
    line: String,
    /// The match in `line` (character ranges).
    ranges: Vec<std::ops::Range<usize>>,
    /// How many times the search is in the song's lyrics (a tag shows when it is more than once).
    matches: usize,
}

/// A song whose lyrics match the search, as a card of the Lyrics section.
#[derive(Debug, Clone)]
struct LyricCard {
    song: Song,
    snippet: LyricSnippet,
    /// Where the matching line starts, when the lyrics have times.
    start_ms: Option<i64>,
}

struct CarouselItem {
    /// Lyrics cards also show a snippet with the match highlighted.
    snippet: Option<LyricSnippet>,
    title: String,
    subtitle: String,
    cover: Option<String>,
    /// Shown on a grey tile when the item has no picture (an artist, say).
    fallback: Option<char>,
    /// A playlist: its own picture, or the cover made from its songs.
    playlist: Option<String>,
    /// What a click on the selected item does.
    open: Message,
}

/// A list that has its own page ("show all"): the whole of a search result list, or all of an artist's albums or songs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum AllKind {
    SearchArtists,
    SearchAlbums,
    SearchSongs,
    SearchLyrics,
    RecentAlbums,
    ArtistAlbums,
    ArtistSongs,
}

impl AllKind {
    /// The SHOW ALL pages of a search that hold rows or tiles of the library.
    fn is_found(self) -> bool {
        matches!(self, AllKind::SearchArtists | AllKind::SearchAlbums | AllKind::SearchSongs)
    }

    /// How many of its results such a page shows at first, and how many SHOW MORE adds.
    fn found_page(self) -> usize {
        match self {
            AllKind::SearchArtists => PAGE_ARTISTS,
            AllKind::SearchAlbums => PAGE_ALBUMS,
            _ => PAGE_SONGS,
        }
    }
}

/// Something that opens on top of a page.
#[derive(Debug, Clone, PartialEq)]
enum Overlay {
    Album(String),
    Playlist(String),
    All(AllKind),
}

/// An open artist page: the artist, their albums (newest first) and their songs in album order.
struct ArtistPage {
    id: String,
    name: String,
    cover_art: Option<String>,
    albums: Vec<Album>,
    songs: Vec<Song>,
    /// How many of the songs are listed.
    shown: usize,
    /// The albums as a grid of all of them, not the carousel.
    /// The server has no such artist: the page only says so.
    missing: bool,
}

/// An open playlist page: the playlist and its songs in order.
struct PlaylistPage {
    playlist: Playlist,
    songs: Vec<Song>,
}

/// The search boxes of the app. There is one search component; this says which one it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchBox {
    /// The whole library (the page header).
    Library,
    /// The songs of the open playlist.
    Playlist,
    /// The albums list.
    Albums,
    /// The songs of the open album.
    AlbumPage,
    Avoided,
}

impl SearchBox {
    fn index(self) -> usize {
        self as usize
    }

    fn id(self) -> &'static str {
        match self {
            SearchBox::Library => "search-library",
            SearchBox::Playlist => "search-playlist",
            SearchBox::Albums => "search-albums",
            SearchBox::AlbumPage => "search-album-page",
            SearchBox::Avoided => "search-avoided",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ZoomChoice(u32);

impl ZoomChoice {
    fn all() -> Vec<ZoomChoice> {
        let (lo, hi, step) = ((ui::theme::zoom::MIN * 100.0).round() as u32, (ui::theme::zoom::MAX * 100.0).round() as u32, (ui::theme::zoom::STEP * 100.0).round() as u32);
        (lo..=hi).step_by(step as usize).map(ZoomChoice).collect()
    }

    fn of(zoom: f32) -> ZoomChoice {
        let step = (ui::theme::zoom::STEP * 100.0).round() as u32;
        ZoomChoice((((zoom * 100.0).round() as u32 + step / 2) / step * step).clamp((ui::theme::zoom::MIN * 100.0).round() as u32, (ui::theme::zoom::MAX * 100.0).round() as u32))
    }

    fn factor(self) -> f32 {
        self.0 as f32 / 100.0
    }
}

impl std::fmt::Display for ZoomChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}%", self.0)
    }
}

type LyricSet = (usize, usize, usize, bool, bool, bool, bool, bool, bool);

struct Aligned {
    hash: u64,
    lines: Vec<vizamba_audio::align::LineOut>,
    p: Vec<f32>,
    fps: f32,
}

fn lyrics_hash(l: &vizamba_core::subsonic::Lyrics) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for line in &l.lines {
        for b in line.text.bytes().chain(line.start_ms.unwrap_or(-1).to_le_bytes()) {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    h
}

async fn analyse_in_background(path: std::path::PathBuf, track: bool) -> Result<vizamba_audio::Analysis, String> {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    std::thread::Builder::new()
        .name("analysis".into())
        .spawn(move || {
            vizamba_audio::lower_priority();
            let params = vizamba_audio::track::TrackParams { enabled: track, ..Default::default() };
            let _ = tx.send(vizamba_audio::analyze_with(&path, params).map_err(|e| e.to_string()));
        })
        .map_err(|e| e.to_string())?;
    rx.await.map_err(|e| e.to_string())?
}

#[derive(Debug, Clone)]
enum UndoAction {
    Avoid(avoid::Item),
    Pin(sm::PinKind, String, String),
    Favourite(String),
    Rating(String, u8),
    /// A share link that was just made: UNDO takes it back from the server.
    Share(String),
    Zoom(f32),
    LyricOptions(LyricSet),
    EqProfile(equalizer::Profile),
    /// The sliders, the profile's name and the switch as they were before another profile was chosen.
    EqSliders(Box<([f32; vizamba_audio::eq::BANDS], Option<String>, bool)>),
    Offline(String, String),
    PlaylistSong(String, String, String),
    Playlist(String, Vec<String>),
    /// A playlist of this device that was deleted, as it was.
    LocalPlaylist(Box<PlaylistContents>),
    OfflineSong(Box<Song>),
    /// The queue as it was before songs were taken out: the snapshot, whether the playing song was one of them, and whether it was playing.
    Queue(Box<(vizamba_storage::model::QueueSnapshot, bool, bool)>),
    /// The party suggestions the DJ cleared.
    PartySuggestions(Vec<vizamba_core::partysync::Suggestion>),
    /// An output that was forgotten.
    Output(String, Box<settings::Output>),
    /// A deleted own theme, and where it was in the list.
    OwnTheme(usize, Box<settings::NamedOwn>),
    Layout(Box<Layout>),
    /// Home's sections as they were before one was deleted or all were reset.
    Home(Box<home::HomeLayout>),
    /// The queue (and whether it played) that another device's music replaced.
    Handover(Box<(vizamba_storage::model::QueueSnapshot, bool)>),
    /// The settings that "Restore defaults" replaced.
    Defaults(prefs_view::Group, Box<settings::Settings>),
    /// Every setting as it was before "Reset all settings".
    AllSettings(Box<settings::Settings>),
    /// The shortcuts as they were before RESET ALL.
    Keymap(Box<keymap::Keymap>),
    /// One removed shortcut key: whose it was and which in its row. Only it comes back.
    ShortcutRemoved(keymap::Action, usize, keymap::Binding),
    /// The bell's notifications that were cleared.
    ClearedNotes(Vec<NoteKind>),
    /// Someone who was just blocked, and whether they were followed: blocking ends that too.
    Block(String, bool),
}

#[derive(Debug, Clone, PartialEq)]
struct PlaySource {
    kind: sm::PinKind,
    id: String,
    name: String,
}

/// A notice about a suggested song that is not in the library copy: SYNC LIBRARY, then how far it is, then what came of it.
#[derive(Debug, Clone)]
struct SyncAsk {
    song_id: String,
    title: String,
    running: bool,
    done: bool,
}

#[derive(Debug, Clone)]
enum Choice {
    /// Join another party: the one you are in has others in it, so it is left first.
    SwitchParty { id: u64, from: String },
    /// The DJ leaves a party that has others in it; `next` takes over.
    LeaveAsDj { next: String },
    PlayAvoided { songs: Vec<Song>, start: usize, avoided: usize, source: Option<PlaySource> },
    RemoveAvoided { name: String, ids: Vec<u64> },
    MoveCache(std::path::PathBuf),
    RemoveAllOffline(u64),
    ResetAll,
    /// A server and a music folder, and it was never said whether the folder's songs belong to the library.
    IncludeLocal,
    /// A service that can make mixes, and it was never said whether this user shares their listening for them.
    Mixes,
    /// Sharing for mixes is being switched off, which deletes them.
    StopMixes,
}

/// Which song a right-click menu is about.
#[derive(Debug, Clone)]
enum SongRef {
    Queue(usize),
    /// The song at this position of the open playlist.
    Playlist(usize),
    /// The song at this position of the open album.
    Album(usize),
    /// Any other song (library lists, search, Home).
    Plain(Box<Song>),
    /// The song that is playing (the player bar's menu).
    Current,
    /// The song at this position of the Local music folder.
    Local(usize),
}

/// A small tag on a cover or beside a name: the lyric card's "2 matches", and LOCAL.
fn word_tag<'a>(words: String, pad_y: f32) -> iced::widget::Container<'a, Message> {
    container(text(words).size(ty::CAPTION).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::None))
        .padding([pad_y, space::XS])
        .style(|_| container::Style { background: Some(Background::Color(alpha(pal().bg_base, tint::TAG))), border: iced::Border { radius: pal().soft.into(), ..Default::default() }, ..Default::default() })
}

/// A cover of `side` with `mark` in its top right corner.
fn cornered<'a>(picture: Element<'a, Message>, mark: Element<'a, Message>, side: f32) -> Element<'a, Message> {
    stack![picture, container(mark).width(Length::Fixed(side)).height(Length::Fixed(side)).align_x(Alignment::End).align_y(iced::alignment::Vertical::Top).padding(space::XS)].into()
}

type MenuItem = menu::Item<Message>;
use menu::Group;

type ArtistMaps = (usize, HashMap<String, String>, HashMap<String, String>);

/// Where the user was: enough to come back to it with the Back button or the mouse's back button.
#[derive(Debug, Clone)]
struct PageState {
    nav: Nav,
    artist: Option<(String, String)>,
    genre: Option<String>,
    overlay: Option<Overlay>,
    search: String,
    scroll: f32,
    albums_shown: usize,
    artists_shown: usize,
    /// Which settings page is shown, while the page is Settings.
    settings: Option<SettingsPlace>,
    /// Whose profile is open (none: your own), and which of its lists of people.
    person: Option<String>,
    people: Option<People>,
}

/// A list of people that has a page of its own, reached from a profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum People {
    Followers,
    Following,
}

/// A page of Settings: the category, the page inside it and, on an output's page, which output.
#[derive(Debug, Clone, PartialEq, Hash)]
struct SettingsPlace {
    category: SettingsCategory,
    sub: Option<prefs_view::Sub>,
    output: Option<String>,
}

impl PartialEq for PageState {
    fn eq(&self, other: &Self) -> bool {
        self.nav == other.nav && self.artist == other.artist && self.genre == other.genre && self.overlay == other.overlay && self.search == other.search && self.settings == other.settings && self.person == other.person && self.people == other.people
    }
}

/// What of a page is kept for the next start (not the search, nor how far it was scrolled).
fn last_page_of(page: &PageState) -> settings::LastPage {
    settings::LastPage {
        page: format!("{:?}", page.nav),
        category: page.settings.as_ref().map(|p| format!("{:?}", p.category)).unwrap_or_default(),
        artist: page.artist.clone(),
        genre: page.genre.clone(),
        album: match &page.overlay {
            Some(Overlay::Album(id)) => Some(id.clone()),
            _ => None,
        },
        playlist: match &page.overlay {
            Some(Overlay::Playlist(id)) => Some(id.clone()),
            _ => None,
        },
    }
}

/// The page to open on from what was kept.
fn page_from(last: &settings::LastPage) -> PageState {
    let nav = Nav::ALL.into_iter().find(|n| format!("{n:?}") == last.page).unwrap_or(Nav::Home);
    let category = SettingsCategory::ALL.into_iter().filter(|c| c.shown()).find(|c| format!("{c:?}") == last.category).unwrap_or(SettingsCategory::Playback);
    PageState {
        nav,
        artist: last.artist.clone(),
        genre: last.genre.clone(),
        overlay: last.album.clone().map(Overlay::Album).or_else(|| last.playlist.clone().map(Overlay::Playlist)),
        search: String::new(),
        scroll: 0.0,
        albums_shown: 0,
        artists_shown: 0,
        settings: (nav == Nav::Settings).then_some(SettingsPlace { category, sub: None, output: None }),
        person: None,
        people: None,
    }
}

fn page_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("page-scroll")
}

fn full_queue_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("full-queue-scroll")
}

/// A press on a carousel item, followed until the button is released.
struct CarouselPress {
    which: home::Carousel,
    start_x: f32,
    start_pos: f32,
    moved: bool,
    /// What a click (a release without moving) does.
    open: Message,
}

/// "12.3 MB" for a number of bytes.
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let (mut v, mut u) = (bytes as f64, 0);
    while v >= 1024.0 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 { format!("{bytes} B") } else { format!("{v:.1} {}", UNITS[u]) }
}

/// The facts for the song info dialog (reads the file's header and the play counts: run it off the UI thread).
fn song_facts(
    path: Option<std::path::PathBuf>,
    song_id: Option<String>,
    suffix: Option<String>,
    playlists: Vec<String>,
    storage: Option<Storage>,
    lib: Option<Arc<LibrarySnapshot>>,
) -> Vec<(String, String)> {
    let mut rows: Vec<(String, String)> = Vec::new();
    let on_disk = path.as_ref().filter(|p| p.exists());
    rows.push((
        i18n::tr("Source").into(),
        match (song_id.as_deref().filter(|id| !vizamba_storage::is_local(id)), on_disk) {
            (None, _) => i18n::tr("Local file").into(),
            (Some(_), Some(_)) => i18n::tr("Server, saved on this computer").into(),
            (Some(_), None) => i18n::tr("Server, streamed").into(),
        },
    ));
    if let Some(s) = &suffix {
        rows.push((i18n::tr("Format").into(), s.to_uppercase()));
    }
    if let Some(p) = on_disk {
        if let Ok(info) = vizamba_audio::probe(p) {
            if let Some(c) = info.codec {
                rows.push((i18n::tr("Codec").into(), c));
            }
            if let Some(r) = info.sample_rate {
                rows.push((i18n::tr("Sample rate").into(), format!("{:.1} kHz", r as f64 / 1000.0)));
            }
            if let Some(b) = info.bits_per_sample {
                rows.push((i18n::tr("Bit depth").into(), format!("{b} bit")));
            }
            if let Some(c) = info.channels {
                rows.push((i18n::tr("Channels").into(), match c { 1 => i18n::tr("Mono").into(), 2 => i18n::tr("Stereo").into(), n => format!("{n}") }));
            }
        }
        if let Ok(m) = std::fs::metadata(p) {
            rows.push((i18n::tr("File size").into(), human_size(m.len())));
        }
    }
    if let (Some(id), Some(lib)) = (&song_id, &lib) {
        if let Some(song) = lib.song(id) {
            if let Some(kbps) = song.bit_rate {
                rows.push((i18n::tr("Bit rate").into(), format!("{kbps} kbps")));
            }
            if let Some(secs) = song.duration {
                rows.push((i18n::tr("Length").into(), mmss(secs)));
            }
            if on_disk.is_none() {
                if let Some(size) = song.size {
                    rows.push((i18n::tr("Size on the server").into(), human_size(size)));
                }
            }
        }
    }
    if let (Some(id), Some(st)) = (&song_id, &storage) {
        let plays = st.state().play_stats().ok().and_then(|all| all.into_iter().find(|p| &p.song_id == id)).map_or(0, |p| p.count);
        rows.push((i18n::tr("Played here").into(), if plays == 1 { i18n::tr("1 time").into() } else { i18n::trf("{} times", &[plays.to_string()]) }));
    }
    if song_id.is_some() {
        rows.push((i18n::tr("In playlists").into(), if playlists.is_empty() { i18n::tr("None").into() } else { playlists.join(", ") }));
    }
    rows
}

/// What stands for a list that another computer keeps, while it cannot be called empty yet: that it is being asked
/// for, or that it cannot be reached (it is asked again by itself). `None` once it has answered, so an empty list is
/// truly empty.
fn waiting_words(heard: bool, failed: bool) -> Option<String> {
    (!heard).then(|| i18n::tr(if failed { "The activity service cannot be reached." } else { "Looking…" }).to_string())
}

/// The head of a side widget (queue, lyrics, visualizer, equalizer, party): its words and buttons in a row one button high,
/// so every widget's name stands on the same line, with a button beside it or without. (`App::widget_header` adds the
/// shortcut's shrink button to it.)
fn widget_head<'a>(row: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(container(row).height(Length::Fixed(size::TARGET)).align_y(Alignment::Center))
        .height(Length::Fixed(size::WIDGET_HEADER_H))
        .padding(Padding { top: space::L, left: space::L, right: space::M, ..Padding::ZERO })
        .into()
}

fn queue_row_padding() -> Padding {
    Padding { left: space::L, right: space::M, ..Padding::ZERO }
}

/// The page's left margin only: a row that runs to the widget's right edge (a carousel's cards are cut by the edge, not by a margin).
fn left_margin(e: Element<'_, Message>) -> Element<'_, Message> {
    container(e).padding(Padding { left: space::XL, ..Padding::ZERO }).into()
}

/// The page's side margins around one element.
fn side_margins(e: Element<'_, Message>) -> Element<'_, Message> {
    container(e).padding([0.0, space::XL]).into()
}

/// The picture cropped to a square around its centre and saved as PNG (nothing if it cannot be
/// read as a picture of a sane size, so a file that is not a picture is never sent anywhere).
async fn square_png(bytes: Vec<u8>) -> Option<Vec<u8>> {
    tokio::task::spawn_blocking(move || {
        let img = accent::decode_limited(&bytes)?;
        let side = img.width().min(img.height());
        let cropped = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
        let mut out = std::io::Cursor::new(Vec::new());
        cropped.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(out.into_inner())
    })
    .await
    .ok()
    .flatten()
}

fn mix_colour(a: Color, b: Color, t: f32) -> Color {
    Color { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t, a: a.a + (b.a - a.a) * t }
}

/// Where the developer of LRCLIB (the lyrics service) takes support, as given on LRCLIB's own project page.
const LRCLIB_SUPPORT_URL: &str = "https://www.buymeacoffee.com/thangtran";
/// The page of the person who drew the pets.
const PET_ART_URL: &str = "https://luizmelo.itch.io/";

fn count(n: usize, noun: &str) -> String {
    let (one, many) = match noun {
        "song" => ("1 song", "{} songs"),
        "station" => ("1 station", "{} stations"),
        "album" => ("1 album", "{} albums"),
        "artist" => ("1 artist", "{} artists"),
        "result" => ("1 result", "{} results"),
        "playlist" => ("1 playlist", "{} playlists"),
        "genre" => ("1 genre", "{} genres"),
        "liked song" => ("1 liked song", "{} liked songs"),
        "duplicate song" => ("1 duplicate song", "{} duplicate songs"),
        _ => return if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") },
    };
    if n == 1 { i18n::tr(one).to_string() } else { i18n::trf(many, &[i18n::number(n as u64)]) }
}

fn themed_scroll<'a>(content: impl Into<Element<'a, Message>>, accent: Color) -> scrollable::Scrollable<'a, Message> {
    scrollable(content).style(scroll_style(accent)).direction(thin_scrollbar())
}

/// A list of places (the navigation's pages, the settings' categories) that scrolls without a bar: it fades into the
/// background at its foot, and its rows slide under that. The list ends with `size::NAV_FADE_H` of room, so its last row
/// comes out from under the fade.
fn fading_scroll<'a>(list: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let scroll = scrollable(list).direction(hidden_scrollbar()).width(Length::Fill).height(Length::Fill);
    let fade = container(Space::new()).width(Length::Fill).height(Length::Fixed(size::NAV_FADE_H)).style(|_| container::Style {
        background: Some(Background::Gradient(
            iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)) // top to bottom
                .add_stop(0.0, alpha(pal().bg_base, 0.0))
                .add_stop(1.0, pal().bg_base)
                .into(),
        )),
        ..Default::default()
    });
    stack![scroll, container(fade).width(Length::Fill).height(Length::Fill).align_y(iced::alignment::Vertical::Bottom)].width(Length::Fill).height(Length::Fill).into()
}

/// `base` with `accent` laid over it at `amount` (0 to 1).
fn alpha_over(base: Color, accent: Color, amount: f32) -> Color {
    Color { r: base.r + (accent.r - base.r) * amount, g: base.g + (accent.g - base.g) * amount, b: base.b + (accent.b - base.b) * amount, a: 1.0 }
}

fn tile_layout(avail: f32) -> (usize, f32, f32) {
    let (gap, min_tile, max_tile) = (space::M, size::TILE_MIN, size::TILE_MAX);
    let avail = avail.max(0.0);
    let least = if avail >= 2.0 * size::TILE_FLOOR + gap { 2 } else { 1 };
    let cols = (((avail + gap) / (min_tile + gap)).floor() as usize).max(least);
    let tile = ((avail - gap * (cols - 1) as f32) / cols as f32).clamp(size::TILE_FLOOR, max_tile);
    (cols, tile, gap)
}

/// How many buttons fit side by side on a cover `side` wide (`with_cover_actions`); the last ones leave first.
fn cover_actions_that_fit(side: f32) -> usize {
    ((side - 2.0 * space::XXS + space::XS) / (size::TARGET + space::XS)).max(0.0) as usize
}

/// The room for a grid tile's words: they stand `space.xs` in from the tile's sides, as in Home's rows, so the wash
/// under the pointer never runs against a letter.
fn tile_words_room(tile: f32) -> f32 {
    tile - 2.0 * space::XS
}

/// The two lines under a grid tile's cover: its name, cut with "…", and `detail`.
fn tile_words<'a>(name: &str, tile: f32, detail: Element<'a, Message>) -> Element<'a, Message> {
    let shown = fit(name, tile_words_room(tile), ty::BODY);
    container(iced::widget::column![cut_tip(name, &shown, text(shown.clone()).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None)), detail]).padding(space::XS).into()
}

/// A list that scrolls (wheel, touch, keys) with no bar drawn.
fn hidden_scrollbar() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(0.0).scroller_width(0.0).margin(0.0))
}

fn thin_scrollbar() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(stroke::SCROLLBAR).scroller_width(stroke::SCROLLBAR).margin(stroke::RAIL))
}

fn mmss(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// `text` whole when it is drawn within `room` (`wide` says how wide it is drawn), else its longest start and "…".
fn fit_measured(text: &str, room: f32, wide: impl Fn(&str) -> f32) -> String {
    // A cut keeps two letters at least, as `fit` does.
    let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).skip(2).collect();
    if ends.is_empty() || wide(text) <= room {
        return text.to_string();
    }
    let cut = |end: usize| format!("{}…", text[..end].trim_end());
    let fitting = ends.partition_point(|&end| wide(&cut(end)) <= room);
    cut(ends[fitting.saturating_sub(1)])
}

/// A person's picture and the colour picked from it, if it has one worth using.
#[derive(Debug, Clone)]
struct Face {
    picture: iced::widget::image::Handle,
    colour: Option<Color>,
}

impl Face {
    /// None when the bytes are no picture (some servers answer with an error as text).
    fn read(bytes: Vec<u8>) -> Option<Self> {
        let colour = accent::from_image(&accent::decode_limited(&bytes)?);
        Some(Face { picture: iced::widget::image::Handle::from_bytes(bytes), colour })
    }
}

/// A name in a row, cut with "…" to what `room` leaves beside what follows it (`taken`: the LOCAL tag).
fn name_words(name: &str, room: f32, taken: f32, wide: impl Fn(&str) -> f32) -> String {
    let room = (room - taken).max(space::XXL);
    // The estimate errs wide for names: only one it calls too long is measured.
    if fit(name, room, ty::BODY) == name { name.to_string() } else { fit_measured(name, room, wide) }
}

/// A dialog title that holds a name: the name gives way and the words around it stay, so the title is one line.
/// `wide` says how wide a title is drawn: tracked capitals are too uneven to estimate.
fn named_title(template: &str, name: &str, wide: impl Fn(&str) -> f32) -> String {
    let titled = |name: &str| i18n::fill(template, &[name.to_string()]);
    titled(&fit_measured(name, size::DIALOG_TITLE_W, |name| wide(&titled(name))))
}

/// How wide a name in a row is drawn.
fn name_width(name: &str) -> f32 {
    drawn_width(name, ty::BODY, body_font())
}

/// How wide a dialog's title is drawn, as `label` writes it.
fn title_width(title: &str) -> f32 {
    drawn_width(&spaced_caps(title), ty::CAPTION, body_bold())
}

/// Does a scan of the music folder say what it found? Always when it was asked for; the one at the start only when
/// the number of songs changed.
fn scan_says(asked: bool, before: usize, found: usize) -> bool {
    asked || before != found
}

/// "I'll add a server later" starts on Local music only while there is nothing to show elsewhere: no folder yet.
fn opens_on_local(setup_later: bool, server: bool, folder: bool) -> bool {
    setup_later && !server && !folder
}

/// The length in a narrow row's second line: a separator only when the artist or the LOCAL tag stands before it.
fn row_length(after_words: bool, secs: u32) -> String {
    if after_words { format!("  ·  {}", mmss(secs)) } else { mmss(secs) }
}

fn fit(text: &str, width: f32, size: f32) -> String {
    if text.is_empty() {
        return String::new();
    }
    let room = (width / size).max(0.0);
    if text.chars().map(em_of).sum::<f32>() <= room {
        return text.to_string();
    }
    let mut used = em_of('…');
    let mut s = String::new();
    let mut cut = false;
    for c in text.chars() {
        used += em_of(c);
        if used > room && s.chars().count() >= 2 {
            cut = true;
            break;
        }
        s.push(c);
    }
    if !cut {
        return text.to_string();
    }
    let mut s = s.trim_end().to_string();
    s.push('…');
    s
}

fn em_of(c: char) -> f32 {
    if App::char_em(c) >= 1.0 {
        // Wide characters (CJK, kana, emoji) take about twice the room of Latin ones.
        return 1.0;
    }
    let base = match c {
        ' ' | 'i' | 'j' | 'l' | 't' | 'f' | 'I' | 'İ' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | '(' | ')' => 0.32,
        'm' | 'w' => 0.88,
        'M' | 'W' => 0.95,
        '\u{64B}'..='\u{65F}' | '\u{670}' => 0.0, // Arabic vowel marks take no room of their own
        '\u{600}'..='\u{6FF}' => 0.5, // joined Arabic letters are narrow
        c if c.is_uppercase() => 0.72,
        c if c.is_ascii_digit() => 0.6,
        _ => 0.58,
    };
    base * 1.04
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Read the whole library from the database into memory (off the UI thread): the server's, with this device's own
/// songs in its lists (`include_local`) or findable by id only.
fn load_snapshot(storage: &Storage, include_local: bool) -> std::result::Result<Arc<LibrarySnapshot>, String> {
    storage.library().snapshot_with(include_local).map(Arc::new).map_err(|e| e.to_string())
}

/// The server's answer to "what are the favourites" replaces its own ones; this device's stay.
fn merged_favourites(server: HashSet<String>, current: &HashSet<String>) -> HashSet<String> {
    let mut all = server;
    all.extend(current.iter().filter(|id| vizamba_storage::is_local(id)).cloned());
    all
}

/// Why an album cannot be opened when this device does not have it and no server can be asked.
fn album_gone(id: &str) -> &'static str {
    if vizamba_storage::is_local(id) {
        i18n::tr("Its files are no longer in your music folder.")
    } else {
        i18n::tr("That album is not in the local library and there is no server.")
    }
}

/// The server's favourites with this device's after them. A server that cannot be asked leaves this device's.
fn with_server_favourites(answer: std::result::Result<Vec<Song>, String>, here: Vec<Song>) -> std::result::Result<Vec<Song>, String> {
    match answer {
        Ok(mut songs) => {
            songs.extend(here);
            Ok(songs)
        }
        Err(_) if !here.is_empty() => Ok(here),
        Err(e) => Err(e),
    }
}

/// Can this song's star be pressed? A local song's favourite is kept here; a server song's needs the server.
fn can_star(song: &str, server: bool) -> bool {
    server || vizamba_storage::is_local(song)
}

/// How many favourites there are to speak of: the star of a local song whose file left is kept, but not counted.
fn liked_count(favourites: &HashSet<String>, lib: Option<&LibrarySnapshot>) -> usize {
    favourites.iter().filter(|id| !vizamba_storage::is_local(id) || lib.is_some_and(|l| l.song(id).is_some())).count()
}

/// How many of the library's songs are the server's.
fn server_songs(lib: &LibrarySnapshot) -> u32 {
    lib.songs.iter().filter(|s| !vizamba_storage::is_local(&s.id)).count() as u32
}

/// The file a library song plays from: a local song is its own file, a server's song lives in the cache. A local song
/// the library no longer has gets no file (and above all none in the cache).
fn song_path(lib: Option<&LibrarySnapshot>, song: &Song, cache_dir: &std::path::Path) -> std::path::PathBuf {
    if vizamba_storage::is_local(&song.id) {
        return lib.and_then(|l| l.local_key(&song.id)).map(local_path).unwrap_or_default();
    }
    download::cache_path(cache_dir, &song.id, song.suffix.as_deref())
}

/// Trim one kind of cache file to `limit` bytes, leaving `keep`; gives the bytes freed. It removes only files the
/// cache's index names, and local music is never in it.
fn evict_files(storage: &Storage, kind: sm::CacheKind, limit: u64, keep: &HashSet<String>) -> u64 {
    let mut freed = 0;
    match storage.cache().evict(kind, limit, keep) {
        Ok(removed) => {
            for e in removed {
                freed += e.size;
                let _ = std::fs::remove_file(&e.path);
            }
        }
        Err(e) => eprintln!("could not trim the cache: {e}"),
    }
    freed
}

/// A music folder may hold the download cache: those files are the server's songs, not the user's music.
fn leave_out_cache(files: &mut Vec<LocalFile>, cache_dir: &std::path::Path) {
    files.retain(|f| !local_path(&f.key).starts_with(cache_dir));
}

/// What others are told about a queue entry that plays: nothing about a song that is only on this device.
fn presence_of(meta: &Meta, position_s: f64, duration_s: f64, playing: bool, device_id: String) -> Option<vizamba_core::activity::Presence> {
    Some(vizamba_core::activity::Presence {
        song_id: meta.server_id()?.to_string(),
        title: meta.title.clone(),
        artist: meta.artist.clone().unwrap_or_default(),
        album: meta.album.clone().unwrap_or_default(),
        position_ms: (position_s.max(0.0) * 1000.0) as u64,
        duration_ms: (duration_s.max(0.0) * 1000.0) as u64,
        state: if playing { vizamba_core::activity::State::Playing } else { vizamba_core::activity::State::Paused },
        device: "Vizamba".to_string(),
        device_id,
    })
}

/// What this person's profile tells: numbers and the top five artists and genres of their server music.
fn profile_summary(shared: &home::Shared, favourites: &HashSet<String>, playlists: &[Playlist]) -> vizamba_core::activity::ProfileSummary {
    let ranked = |rows: &[(String, u32)]| rows.iter().take(5).map(|(name, plays)| vizamba_core::activity::Ranked { name: name.chars().take(120).collect(), plays: *plays }).collect();
    vizamba_core::activity::ProfileSummary {
        plays: shared.plays,
        liked: favourites.iter().filter(|id| !vizamba_storage::is_local(id)).count() as u32,
        playlists: playlists.iter().filter(|p| !vizamba_storage::is_local(&p.id) && !vizamba_core::mixes::is_mix(p)).count() as u32,
        top_artists: ranked(&shared.artists),
        top_genres: ranked(&shared.genres),
    }
}

/// What the queue knows about a local song.
fn local_meta(f: &LocalFile) -> Meta {
    Meta {
        title: f.title.clone(),
        artist: f.artist.clone(),
        album: f.album.clone(),
        id: Some(vizamba_storage::local_song_id(&f.key)),
        suffix: local_suffix(&f.key),
        cover_art: f.cover.clone(),
    }
}

fn local_suffix(key: &str) -> Option<String> {
    std::path::Path::new(key).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase)
}

/// The process's one database (opened in `main`, before any window exists).
static STORAGE: OnceLock<Storage> = OnceLock::new();

/// One of the program's environment variables (`VIZAMBA_URL`, …), by its present name or an earlier one.
fn env_named(name: &str) -> std::result::Result<String, std::env::VarError> {
    ["VIZAMBA", "SOUNDERA", "SOUNDGAZE"].iter().find_map(|prefix| std::env::var(format!("{prefix}_{name}")).ok()).ok_or(std::env::VarError::NotPresent)
}

/// Where Vizamba keeps its data (`~/.local/share/vizamba` on Linux).
fn window_handle(id: iced::window::Id) -> Task<Message> {
    #[cfg(windows)]
    {
        iced::window::run(id, |window| {
            use iced::window::raw_window_handle::RawWindowHandle;
            match window.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
                _ => 0,
            }
        })
        .map(Message::WindowHandle)
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        Task::none()
    }
}

fn data_dir() -> std::path::PathBuf {
    dirs::data_dir().unwrap_or_else(std::env::temp_dir).join("vizamba")
}

/// Is this a Wayland session (where a program cannot place its own window above the others)?
fn on_wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var("WINIT_UNIX_BACKEND").map_or(true, |b| b != "x11")
}

/// Can the program keep its window above the others? X11 and Windows allow it; Wayland leaves it
/// to the compositor, and only KDE can be asked (`keep_above`).
fn can_stay_on_top() -> bool {
    !on_wayland() || keep_above::available()
}

/// How often the settings are gathered to see whether something is to be saved.
const SETTINGS_LOOK: Duration = Duration::from_millis(500);
/// How long after a write of the settings that did not work it is tried again.
const SAVE_AGAIN: Duration = Duration::from_secs(15);
/// The last write of the settings did not work.
static SAVE_FAILED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One background thread that does the database writes the UI asks for, one after another and in the order
/// they were asked for (so a later write never lands before an earlier one), so the UI never waits on the
/// database while a sync holds it.
type DbJob = Box<dyn FnOnce() + Send>;

fn db_writer() -> &'static std::sync::Mutex<std::sync::mpsc::Sender<DbJob>> {
    static TX: OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<DbJob>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<DbJob>();
        let _ = std::thread::Builder::new().name("vizamba-db".into()).spawn(move || {
            while let Ok(job) = rx.recv() {
                job();
            }
        });
        std::sync::Mutex::new(tx)
    })
}

/// Do a database write on the writer thread.
fn db_write(job: impl FnOnce() + Send + 'static) {
    let tx = db_writer().lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Err(std::sync::mpsc::SendError(job)) = tx.send(Box::new(job)) {
        job(); // the thread is gone: do it here
    }
}

/// Wait (a little while at most) until every write asked for so far is done: before quitting.
fn db_flush() {
    let (done, wait) = std::sync::mpsc::channel::<()>();
    db_write(move || {
        let _ = done.send(());
    });
    let _ = wait.recv_timeout(Duration::from_secs(5));
}

/// Write a file through a temporary file beside it, so a crash mid-write never leaves a cut-off file that
/// would be taken for a whole one.
fn write_whole(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    vizamba_core::safefile::write_whole(path, bytes, false)
}

/// Background runtime for network work (the UI thread never waits on the network).
fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("runtime"))
}

/// Settings of the main window (also used to open it again from the tray).
fn window_settings(size: Size, custom_title: bool) -> iced::window::Settings {
    let bar = if custom_title { size::TITLE_BAR_H + stroke::HAIRLINE } else { 0.0 };
    // Debug builds: VIZAMBA_DEBUG_WINDOW=1280x720 opens the window at that drawn size (for the layout checks).
    #[cfg(debug_assertions)]
    let size = std::env::var("VIZAMBA_DEBUG_WINDOW")
        .ok()
        .and_then(|v| v.split_once('x').and_then(|(w, h)| Some(Size::new(w.trim().parse().ok()?, h.trim().parse().ok()?))))
        .unwrap_or(size);
    iced::window::Settings {
        size: Size::new(size.width, size.height + bar),
        min_size: Some(Size::new(MIN_WINDOW.0, MIN_WINDOW.1 + bar)),
        decorations: !custom_title,
        icon: brand::window_icon(),
        exit_on_close_request: false, // `Message::CloseRequested` decides: quit or go to the tray
        #[cfg(target_os = "linux")]
        platform_specific: iced::window::settings::PlatformSpecific { application_id: "vizamba".to_string(), ..Default::default() },
        ..Default::default()
    }
}

fn main() -> iced::Result {
    // First: nothing may make a folder or file under the new name before the old ones have moved there.
    moved::at_start();
    crashlog::install(upkeep_view::log_path(), APP_VERSION);
    // What Vizamba keeps (settings, listening history, cached music) is for the user alone.
    make_private(&data_dir());
    make_private(&dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("vizamba"));
    make_private(&moved::cache_root());
    // The messages below come before the program's settings are taken up: they speak the saved language all the same.
    let saved = settings::peek(&settings::default_path()).language;
    i18n::set(saved.as_deref().and_then(i18n::Language::from_code).unwrap_or_else(i18n::Language::from_system));
    // One Vizamba per database: a second one says so and leaves, instead of failing oddly.
    match Storage::open(&data_dir().join("vizamba.redb")) {
        Ok(s) => {
            let _ = STORAGE.set(s);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(data_dir().join("vizamba.redb"), std::fs::Permissions::from_mode(0o600));
            }
        }
        Err(vizamba_storage::Error::AlreadyOpen) => {
            eprintln!("Vizamba is already running. Use the window or tray icon of the running one.");
            // Someone who double-clicked the launcher sees nothing otherwise (it may be in the tray).
            let _ = rfd::MessageDialog::new()
                .set_title(i18n::tr("Vizamba"))
                .set_description(i18n::tr("Vizamba is already running. Use its window, or its icon in the system tray."))
                .set_level(rfd::MessageLevel::Info)
                .show();
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("Vizamba cannot open its database: {e}");
            crashlog::record(&upkeep_view::log_path(), APP_VERSION, &format!("cannot open its database: {e}"));
            // Started from a launcher there is no terminal: without this the program would just not appear.
            let _ = rfd::MessageDialog::new()
                .set_title(i18n::tr("Vizamba"))
                .set_description(i18n::trf("Vizamba cannot open its database, so it cannot start. Details are in the log file: {}", &[upkeep_view::log_path().display().to_string()]))
                .set_level(rfd::MessageLevel::Error)
                .show();
            std::process::exit(1);
        }
    }
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("debug,wgpu_hal=error,wgpu_core=error,naga=error,iced_wgpu=error,zbus=warn,cosmic_text=warn,iced_winit=warn"))
        // Also into the log file, which the user can save and share (Advanced > Diagnostics).
        .target(env_logger::Target::Pipe(Box::new(upkeep_view::LogTee::open())))
        .init();
    upkeep_view::set_log_level(false);
    // The body font is the chosen theme's (set once: iced's default font cannot change while the program runs).
    {
        let s = settings::peek(&settings::default_path());
        set_body(ui::palette::of(s.theme, s.theme_light, &s.own_theme).body);
    }
    // A daemon keeps running when its window is closed: that is what lets the app live
    // in the tray (the window is destroyed and re-created; Wayland cannot merely hide it).
    iced::daemon(App::boot, App::update, App::view_window)
        // iced's smoothing of drawn shapes (on unless switched off) leaves earlier ones on screen: a page's glow stayed
        // behind the next page as a hard-edged patch. Text, boxes and rounded corners are smoothed anyway.
        .antialiasing(false)
        .title(|app: &App, window| {
            if Some(window) == app.mini_window {
                i18n::tr("Vizamba lyrics").to_string()
            } else if cfg!(windows) {
                // The taskbar's window preview is headed by the window's title, and nothing else there names the song.
                app.window_title()
            } else {
                i18n::tr("Vizamba").to_string()
            }
        })
        .scale_factor(App::scale_for)
        .subscription(App::subscription)
        .theme(|app: &App, _| app.toolkit_theme.clone())
        .font(include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Inter-Bold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Inter-Medium.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Phosphor.ttf").as_slice())
        // The free fonts the themes may use (OFL; their licences are beside them).
        .font(include_bytes!("../assets/fonts/Fraunces-SemiBold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Baloo2-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/Baloo2-Bold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/SpaceGrotesk-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/SpaceGrotesk-Bold.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf").as_slice())
        .font(include_bytes!("../assets/fonts/IBMPlexSans-Bold.ttf").as_slice())
        .default_font(body_font())
        .run()
        // The window or the graphics could not start (or gave up).
        .inspect_err(|e| crashlog::record(&upkeep_view::log_path(), APP_VERSION, &format!("stopped with an error: {e}")))
}

const APP_VERSION: &str = match option_env!("VIZAMBA_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// The public repository that holds only the published program files (see `vizamba_core::update`).
const UPDATE_REPO: &str = "soleKepler/vizamba";
/// The page of earlier versions (the changelog's "Previous versions").
const RELEASES_PAGE: &str = "https://github.com/soleKepler/vizamba/releases";
const COVER_SIZE: u32 = 300;
/// The size asked for with "Full-size covers".
const COVER_SIZE_FULL: u32 = 1200;
/// How often the open program looks whether a library sync is due, and how long it waits after a try.
const SYNC_CHECK_MS: u64 = 30_000;
const SYNC_RETRY_SECS: i64 = 300;
/// How much disk the covers may use (the least recently shown go first); the songs' room is a setting.
const COVER_CACHE_LIMIT: u64 = 200 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum SettingsCategory {
    Playback,
    Server,
    MusicSources,
    Offline,
    Library,
    Avoided,
    Appearance,
    Pets,
    Window,
    Shortcuts,
    Online,
    Updates,
    Advanced,
    Changelog,
    Support,
    About,
}

/// What a category is about: the headings of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsGroup {
    Music,
    Look,
    App,
}

impl SettingsGroup {
    fn name(self) -> &'static str {
        match self {
            SettingsGroup::Music => i18n::tr("Music"),
            SettingsGroup::Look => i18n::tr("Look"),
            SettingsGroup::App => i18n::tr("App"),
        }
    }
}

impl SettingsCategory {
    const ALL: [SettingsCategory; 16] = [
        SettingsCategory::Playback,
        SettingsCategory::Server,
        SettingsCategory::MusicSources,
        SettingsCategory::Offline,
        SettingsCategory::Library,
        SettingsCategory::Avoided,
        SettingsCategory::Appearance,
        SettingsCategory::Pets,
        SettingsCategory::Window,
        SettingsCategory::Shortcuts,
        SettingsCategory::Online,
        SettingsCategory::Updates,
        SettingsCategory::Advanced,
        SettingsCategory::Changelog,
        SettingsCategory::Support,
        SettingsCategory::About,
    ];

    fn group(self) -> SettingsGroup {
        match self {
            SettingsCategory::Playback | SettingsCategory::Server | SettingsCategory::MusicSources | SettingsCategory::Offline | SettingsCategory::Library | SettingsCategory::Avoided => SettingsGroup::Music,
            SettingsCategory::Appearance | SettingsCategory::Pets | SettingsCategory::Window => SettingsGroup::Look,
            _ => SettingsGroup::App,
        }
    }

    /// Whether this computer's list has it: Window needs a system that has those, Support a live Sponsors page.
    fn shown(self) -> bool {
        match self {
            SettingsCategory::Window => cfg!(any(target_os = "linux", windows)),
            SettingsCategory::Support => support::LIVE,
            _ => true,
        }
    }

    fn icon(self) -> char {
        match self {
            SettingsCategory::Server => ph::PLUGS_CONNECTED,
            SettingsCategory::Playback => ph::SLIDERS_HORIZONTAL,
            SettingsCategory::Appearance => ph::PALETTE,
            SettingsCategory::Pets => ph::PAW_PRINT,
            SettingsCategory::Library => ph::BOOKS,
            SettingsCategory::Online => ph::GLOBE,
            SettingsCategory::Offline => ph::DOWNLOAD_SIMPLE,
            SettingsCategory::Avoided => ph::PROHIBIT,
            SettingsCategory::Window => ph::DESKTOP,
            SettingsCategory::Shortcuts => ph::KEYBOARD,
            SettingsCategory::Updates => ph::ARROWS_CLOCKWISE,
            SettingsCategory::About => ph::INFO,
            SettingsCategory::Support => ph::HEART,
            SettingsCategory::MusicSources => ph::DATABASE,
            SettingsCategory::Changelog => ph::NEWSPAPER,
            SettingsCategory::Advanced => ph::WRENCH,
        }
    }

    fn name(self) -> &'static str {
        match self {
            SettingsCategory::Server => i18n::tr("Server"),
            SettingsCategory::Playback => i18n::tr("Playback"),
            SettingsCategory::Appearance => i18n::tr("Appearance"),
            SettingsCategory::Pets => i18n::tr("Pets"),
            SettingsCategory::Library => i18n::tr("Library"),
            SettingsCategory::Online => i18n::tr("Online"),
            SettingsCategory::Offline => i18n::tr("Kept offline"),
            SettingsCategory::MusicSources => i18n::tr("Music sources"),
            SettingsCategory::Changelog => i18n::tr("Changelog"),
            SettingsCategory::Advanced => i18n::tr("Advanced"),
            SettingsCategory::Avoided => i18n::tr("Avoided"),
            SettingsCategory::Window => i18n::tr("Window"),
            SettingsCategory::Shortcuts => i18n::tr("Shortcuts"),
            SettingsCategory::Updates => i18n::tr("Updates"),
            SettingsCategory::About => i18n::tr("About"),
            SettingsCategory::Support => i18n::tr("Support Vizamba"),
        }
    }
}

/// The file types the player reads.
/// How often the lyrics index asks the server for one more song's lyrics, how long a song without lyrics
/// is left alone, and how many cards a lyrics search shows.
const LYRICS_INDEX_STEP_MS: u64 = 500;
const LYRICS_SCAN_PER_TICK: usize = 2_000;
/// Where a dragged song goes when it is dropped.
#[derive(Debug, Clone, PartialEq)]
enum SongTarget {
    Playlist(String, String),
    Pins,
    NewPlaylist,
}

/// How many of the newest albums the Recently added SHOW ALL page asks for.
const RECENT_ALL_MAX: u32 = 200;
/// How often a new sound device is looked for after the one in use went away.
const DEVICE_RETRY_MS: u64 = 2_000;
/// How often the system is asked where the sound goes.
const OUTPUT_ASK_MS: u64 = 3_000;
/// How often the server is asked what the others play while something shows it.
const ACTIVITY_POLL_MS: u64 = 15_000;
/// The least time between two things sent to the activity service.
const ACTIVITY_MIN_GAP_MS: u64 = 2_000;
/// The text fields that have a right-click menu (Cut, Copy, Paste, Select all).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    ServerUrl,
    ServerUser,
    ServerPass,
    Activity,
    Dialog,
    Search,
    Pause,
    Volume,
    DeviceName,
}

impl Field {
    fn id(self) -> &'static str {
        match self {
            Field::ServerUrl => "field-server-url",
            Field::ServerUser => "field-server-user",
            Field::ServerPass => "field-server-pass",
            Field::Activity => "field-activity",
            Field::Dialog => "field-dialog",
            Field::Search => "search-library",
            Field::Pause => "field-pause",
            Field::Volume => VOLUME_FIELD,
            Field::DeviceName => "field-device-name",
        }
    }
}

/// Is any text field focused? (Asked when Tab is pressed, so Tab only moves between fields while typing in one.)
struct AnyFocused(bool);

impl iced::advanced::widget::Operation<bool> for AnyFocused {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<bool>)) {
        operate(self);
    }

    fn focusable(&mut self, _id: Option<&iced::advanced::widget::Id>, _bounds: Rectangle, state: &mut dyn iced::advanced::widget::operation::Focusable) {
        if state.is_focused() {
            self.0 = true;
        }
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<bool> {
        iced::advanced::widget::operation::Outcome::Some(self.0)
    }
}

/// Which text field has the keyboard, when one does (asked when an arrow key is pressed over the settings).
struct FocusedField(Option<iced::widget::Id>);

impl iced::advanced::widget::Operation<Option<iced::widget::Id>> for FocusedField {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<Option<iced::widget::Id>>)) {
        operate(self);
    }

    fn focusable(&mut self, id: Option<&iced::advanced::widget::Id>, _bounds: Rectangle, state: &mut dyn iced::advanced::widget::operation::Focusable) {
        if state.is_focused() {
            self.0 = id.cloned();
        }
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<Option<iced::widget::Id>> {
        iced::advanced::widget::operation::Outcome::Some(self.0.clone())
    }
}

/// A date like `2026-11-24` from a count of days since 1970-01-01 (UTC; Howard Hinnant's civil-from-days).
fn civil_date(days: u64) -> String {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

/// How long before a person's picture is asked for again.
const AVATAR_RETRY_MS: u64 = 10 * 60_000;
/// How soon a picture is asked for again when the service could not be asked.
const AVATAR_SOON_MS: u64 = 30_000;
/// How often the own profile summary is sent to the activity service.
const PROFILE_SEND_MS: u64 = 5 * 60_000;

/// Where someone's song was when their presence last arrived, so the progress can keep moving between updates.
#[derive(Clone, Copy)]
struct ActivityProgress {
    /// Their position at `at_ms`, in milliseconds (already moved on by how old the update was).
    position_ms: u64,
    at_ms: u64,
    duration_ms: u64,
    playing: bool,
}

impl ActivityProgress {
    /// How far into the song they are now, 0 to 1 (`None` when the length is not known).
    fn fraction(&self, now: u64) -> Option<f32> {
        if self.duration_ms == 0 {
            return None;
        }
        let moved = if self.playing { now.saturating_sub(self.at_ms) } else { 0 };
        Some(((self.position_ms + moved) as f32 / self.duration_ms as f32).clamp(0.0, 1.0))
    }

    fn position_ms(&self, now: u64) -> u64 {
        let moved = if self.playing { now.saturating_sub(self.at_ms) } else { 0 };
        (self.position_ms + moved).min(self.duration_ms.max(self.position_ms))
    }
}

/// The address of the activity service as typed: https unless it is on the own network, no trailing slash.
/// The second value says that `http://` was changed to `https://`.
fn normalize_service_address(typed: &str) -> Option<(String, bool)> {
    let t = typed.trim();
    let mut address = if t.contains("://") { t.to_string() } else { format!("https://{t}") };
    let mut upgraded = false;
    if address.to_ascii_lowercase().starts_with("http://") && vizamba_core::net::is_exposed_plain_http(&address) {
        address = format!("https://{}", &address[7..]);
        upgraded = true;
    }
    vizamba_core::activity::ActivityClient::new(&address).ok()?;
    Some((address.trim_end_matches('/').to_string(), upgraded))
}

/// The system's colour emoji font (the bundled Inter has no emoji, and the automatic fallback picks flat glyphs for some).
fn emoji_font() -> iced::Font {
    #[cfg(windows)]
    {
        iced::Font::with_name("Segoe UI Emoji")
    }
    #[cfg(target_os = "macos")]
    {
        iced::Font::with_name("Apple Color Emoji")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        iced::Font::with_name("Noto Color Emoji")
    }
}

/// The emoji of a reaction that arrived: a named kind, or `emoji:<the emoji>`.
fn received_emoji(kind: &str) -> String {
    match kind {
        "like" => reaction_emoji(vizamba_core::activity::Reaction::Like).to_string(),
        "fire" => reaction_emoji(vizamba_core::activity::Reaction::Fire).to_string(),
        "sad" => reaction_emoji(vizamba_core::activity::Reaction::Sad).to_string(),
        "laugh" => reaction_emoji(vizamba_core::activity::Reaction::Laugh).to_string(),
        other => other.strip_prefix("emoji:").unwrap_or("🙂").to_string(),
    }
}

/// The emoji of a reaction.
fn reaction_emoji(kind: vizamba_core::activity::Reaction) -> &'static str {
    match kind {
        vizamba_core::activity::Reaction::Like => "😊",
        vizamba_core::activity::Reaction::Fire => "🔥",
        vizamba_core::activity::Reaction::Sad => "😢",
        vizamba_core::activity::Reaction::Laugh => "😂",
    }
}

/// A press on the shortcut's button: where it started, where in the button, and whether it has become a drag.
#[derive(Debug, Clone, Copy)]
struct DockPress {
    start: Point,
    grab: iced::Vector,
    dragging: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum NoteKind {
    /// A newer version of Vizamba (its number).
    Update(String),
    /// An invitation to a party (its id).
    Invite(u64),
}

/// The most notifications the bell keeps; the oldest go first.
const NOTES_MAX: usize = 7;

/// What a suggestion that is not a song is: an album, a playlist or an artist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupKind {
    Album,
    Playlist,
    Artist,
}

/// Which group a suggestion's id names, and its own id: `album:a1` is the album `a1`. A song's id has no prefix.
fn suggestion_group(id: &str) -> Option<(GroupKind, &str)> {
    [("album:", GroupKind::Album), ("playlist:", GroupKind::Playlist), ("artist:", GroupKind::Artist)]
        .into_iter()
        .find_map(|(prefix, kind)| id.strip_prefix(prefix).map(|rest| (kind, rest)))
}

impl GroupKind {
    /// Whether the card offers to put it in the queue (an artist has no list of its own to add).
    fn can_queue(self) -> bool {
        self != GroupKind::Artist
    }
}

/// Something that can be suggested to another person.
#[derive(Debug, Clone, PartialEq)]
enum SuggestItem {
    Song(Box<Song>),
    Album(String, String),
    Playlist(String, String),
    Artist(String, String),
}

impl SuggestItem {
    /// The id the service carries (a song's own id, or `kind:id`) and the words of the message.
    fn wire(&self) -> (String, String) {
        match self {
            SuggestItem::Song(s) => (s.id.clone(), format!("🎵 {} · {}", s.title, s.artist.clone().unwrap_or_default())),
            SuggestItem::Album(id, name) => (format!("album:{id}"), format!("💿 {name}")),
            SuggestItem::Playlist(id, name) => (format!("playlist:{id}"), format!("📃 {name}")),
            SuggestItem::Artist(id, name) => (format!("artist:{id}"), format!("🎤 {name}")),
        }
    }

    fn name(&self) -> &str {
        match self {
            SuggestItem::Song(s) => &s.title,
            SuggestItem::Album(_, n) | SuggestItem::Playlist(_, n) | SuggestItem::Artist(_, n) => n,
        }
    }
}

/// What the emoji picker is choosing an emoji for.
#[derive(Debug, Clone, PartialEq)]
enum EmojiTarget {
    /// A reaction to what this person (second: the song) plays now.
    Song(String, String),
}


/// How often the suggestions sent to you (and, for a DJ, the party's) are asked for while the Party widget is on screen.
const CHAT_POLL_MS: u64 = 4_000;
/// How often the party is asked about while in one, and while not (to see an invitation).
const PARTY_POLL_MS: u64 = 3_000;
const PARTY_IDLE_POLL_MS: u64 = 10_000;
/// How far from the DJ's position a member may drift before being put back in step.
const PARTY_DRIFT_MS: i64 = 3_000;
/// Following the DJ's presence: a member not on the DJ's song tries again after this long.
const PARTY_RETRY_MS: u64 = 10_000;
/// How long a party may go unconfirmed by the service before a member gets their player back.
const PARTY_STALE_MS: u64 = 30_000;
/// The same while the widget is closed.
const CHAT_CLOSED_POLL_MS: u64 = 10_000;

type SessionAuth = vizamba_core::subsonic::ServiceAuth;

/// The picture behind an artist page.
struct Backdrop {
    artist: String,
    handle: iced::widget::image::Handle,
    width: u32,
    height: u32,
    /// The colours of its left and right edges, carried on beside it.
    sides: (Color, Color),
}

/// Edit Mode's quick tip, which Info keeps.
const TIP_MOVE: &str = "Drag a widget to move it, drag an edge to resize it. Esc or Enter when you are done.";
const TIP_STACK: &str = "Drop a side widget on the top or bottom of another to stack them. Drag the line between them to resize.";

/// Whether a message would change what plays, or where in it: what only the DJ of a party may do.
fn takes_the_player(msg: &Message) -> bool {
    matches!(
        msg,
        Message::GroupPlay(..) | Message::GroupQueue(..) | Message::QueueSongs(..) |
        Message::TogglePause | Message::Next | Message::Previous | Message::ScrubPress | Message::LyricSeek(..) | Message::PlayLyricHit(..)
            | Message::ToggleShuffle | Message::CycleRepeat | Message::ToggleStopAfter
            | Message::PlaySong(..) | Message::PlaySongs(..) | Message::PlayAlbumFrom(..) | Message::PlayArtistFrom(..) | Message::PlayPlaylistFrom(..)
            | Message::PlayFavourites | Message::OpenPlaylist(..) | Message::OpenAlbum(..) | Message::PlayShuffled(..) | Message::ShuffleAlbum(..)
            | Message::ShuffleArtist | Message::ShufflePlaylist(..) | Message::ShuffleFavourites | Message::ShuffleLibrary | Message::SurpriseAlbum
            | Message::PlayTopSongs | Message::ShuffleTopSongs | Message::PlayLocal(..) | Message::ShuffleLocal
            | Message::PlayQueueAt(..) | Message::QueuePress | Message::FullQueuePress(..) | Message::RetryEntry(..) | Message::RemoveFromQueue(..) | Message::ClearQueue
            | Message::AddToQueue(..) | Message::PlayNext(..) | Message::Discover(discover_view::Msg::Radio(..))
    )
}

/// Whether the user (or a party's DJ) asks for other songs to take the queue's place. Not the answers to such a request.
fn asks_for_a_new_queue(msg: &Message) -> bool {
    matches!(
        msg,
        Message::GroupPlay(..) | Message::PlaySong(..) | Message::PlayAlbumFrom(..) | Message::PlayArtistFrom(..) | Message::PlayPlaylistFrom(..)
            | Message::PlayFavourites | Message::OpenPlaylist(..) | Message::OpenAlbum(..) | Message::ShuffleAlbum(..)
            | Message::ShuffleArtist | Message::ShufflePlaylist(..) | Message::ShuffleFavourites | Message::ShuffleLibrary | Message::SurpriseAlbum
            | Message::PlayTopSongs | Message::ShuffleTopSongs | Message::PlayLocal(..) | Message::ShuffleLocal
            | Message::Radio(radio_view::Msg::Play(..)) | Message::Discover(discover_view::Msg::Radio(..))
    )
}

/// Whether a message can take a row from a list or add one. Not the ones that arrive many times a second or in bursts:
/// taking the lists down for each would cost all the time. `Tick` is one of those, but the background results it hands
/// on are each asked about.
fn may_change_a_list(msg: &Message) -> bool {
    !matches!(
        msg,
        Message::Tick | Message::Frame(_) | Message::Noop
            // The pointer.
            | Message::CursorMoved(_) | Message::HoverSong(_) | Message::HoverSongOff(_) | Message::HoverPlaylist(_) | Message::HoverPins(_)
            | Message::LyricHover(..) | Message::ScrubHover(_) | Message::LogoHover(_) | Message::VolumeHover(_) | Message::VolumeIconHover(_)
            | Message::NoticeHover(_) | Message::HomeOver(_)
            // Scrolling and dragging a slider.
            | Message::PageScrolled(_) | Message::PageWheel(_) | Message::FullQueueScrolled(_) | Message::QueueWheel(_) | Message::LyricsWheel(_) | Message::VolumeWheel(_)
            | Message::ScrubMove(_) | Message::Volume(_) | Message::VolumeDrag(_) | Message::EqBand(..) | Message::GapSlider(_)
            // The window.
            | Message::TitleMove | Message::Resized(_) | Message::MiniResized(_) | Message::SizeAt(..) | Message::ScreenScale(_)
            // Pictures and progress, which come in bursts.
            | Message::CoverLoaded(..) | Message::NoArtistPicture(_) | Message::BackdropLoaded(..) | Message::FullCover(..) | Message::AvatarLoaded(..)
            | Message::UserAvatarLoaded(..) | Message::SyncProgress(_) | Message::AnimCover(animcover_view::Msg::Frame)
    )
}

/// A song's lyrics as Song info shows them: the name they are kept under, the kind there is to take away and whether some were.
#[derive(Debug, Clone)]
struct SongLyrics {
    key: String,
    there: Option<lyricsmarks::Kind>,
    removed: bool,
}

/// The name a song's lyrics are kept under: its id on the server, else (a local file) its artist, title and album.
fn lyrics_key(song_id: Option<&str>, artist: Option<&str>, title: &str, album: Option<&str>) -> Option<String> {
    if let Some(id) = song_id.filter(|id| !vizamba_storage::is_local(id)) {
        return Some(id.to_string());
    }
    let artist = artist.filter(|a| !a.trim().is_empty())?;
    let mut h: u64 = 0xcbf29ce484222325;
    for b in format!("{artist}\u{1}{title}\u{1}{}", album.unwrap_or_default()).bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    Some(format!("local-{h:x}"))
}

/// Sign in to the activity service when there is no session yet.
async fn service_sign_in(c: &mut vizamba_core::activity::ActivityClient, auth: &SessionAuth) -> Result<(), String> {
    c.login(auth).await.map_err(|e| e.to_string())
}

type ServiceFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = vizamba_core::activity::Result<T>> + Send + 'a>>;

/// Run one call on the activity service, signing in first when needed and once more when the session ended.
async fn service_call<T: Send + 'static>(
    service: Arc<tokio::sync::Mutex<vizamba_core::activity::ActivityClient>>,
    auth: SessionAuth,
    op: impl for<'a> Fn(&'a vizamba_core::activity::ActivityClient) -> ServiceFuture<'a, T>,
) -> Result<T, String> {
    let mut c = service.lock().await;
    if !c.has_session() {
        service_sign_in(&mut c, &auth).await?;
    }
    match op(&c).await {
        Err(vizamba_core::activity::Error::SessionExpired) => {
            service_sign_in(&mut c, &auth).await?;
            op(&c).await.map_err(|e| e.to_string())
        }
        other => other.map_err(|e| e.to_string()),
    }
}

/// Everyone else's presence from the activity service (signing in first, and once more if the session ended).
async fn service_presence(service: Arc<tokio::sync::Mutex<vizamba_core::activity::ActivityClient>>, auth: SessionAuth) -> Result<Vec<vizamba_core::activity::Entry>, String> {
    let mut c = service.lock().await;
    if !c.has_session() {
        service_sign_in(&mut c, &auth).await?;
    }
    match c.presence().await {
        Err(vizamba_core::activity::Error::SessionExpired) => {
            service_sign_in(&mut c, &auth).await?;
            c.presence().await.map_err(|e| e.to_string())
        }
        other => other.map_err(|e| e.to_string()),
    }
}

/// Send what plays now (or clear it when nothing plays) to the activity service.
async fn service_push(service: Arc<tokio::sync::Mutex<vizamba_core::activity::ActivityClient>>, auth: SessionAuth, presence: Option<vizamba_core::activity::Presence>, device: String) -> Result<(), String> {
    let mut c = service.lock().await;
    if !c.has_session() {
        service_sign_in(&mut c, &auth).await?;
    }
    for attempt in 0..2 {
        let r = match &presence {
            Some(p) => c.put_presence(p).await,
            None => c.clear_presence(&device).await,
        };
        match r {
            Err(vizamba_core::activity::Error::SessionExpired) if attempt == 0 => service_sign_in(&mut c, &auth).await?,
            other => return other.map_err(|e| e.to_string()),
        }
    }
    Ok(())
}
/// How many users the Profile page remembers having seen listening.
const SEEN_USERS_MAX: usize = 50;
/// How many liked songs the Profile shows before SHOW ALL.
const PROFILE_LIKED_SHOWN: usize = 50;
/// How many kept items, and playlists to keep, the Offline files page lists before SHOW ALL.
const KEPT_SHOWN: usize = 5;
/// How many placeholder rows stand where a whole page is loading.
const LOADING_ROWS: usize = 8;

/// A user seen listening on the server, with the last song and when it started.
#[derive(Debug, Clone)]
struct SeenUser {
    name: String,
    song: Song,
    seen_ms: u64,
}

/// How long ago something happened, in words.
fn ago_words(minutes: u32) -> String {
    match minutes {
        0 => i18n::tr("now").to_string(),
        m if m < 60 => i18n::trf("{} min ago", &[m.to_string()]),
        m if m < 24 * 60 => i18n::trf("{} h ago", &[(m / 60).to_string()]),
        m => i18n::trf("{} d ago", &[(m / (24 * 60)).to_string()]),
    }
}

/// After this many failed asks a song's lyrics are not asked for again until the program restarts.
const LYRICS_FAILS_MAX: u8 = 3;
const LYRICS_BACKOFF_MS: u64 = 30_000;
const LYRICS_RECHECK_MS: u64 = 7 * 24 * 3600 * 1000;
const LYRIC_CARDS_MAX: usize = 40;
/// The most characters of lyrics a card shows (a long line is cut around the match).
const LYRIC_SNIPPET_CHARS: usize = 72;

const AUDIO_EXTENSIONS: [&str; 15] = ["flac", "mp3", "mp2", "ogg", "oga", "opus", "m4a", "m4b", "aac", "wav", "mka", "webm", "aif", "aiff", "caf"];

/// The names a folder's own cover picture usually has.
const SIDECAR_COVERS: [&str; 6] = ["cover", "folder", "front", "album", "albumart", "artwork"];

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h = (h ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    h
}

/// The picture file in `dir` (cover.jpg, folder.png...), if there is one.
fn sidecar_cover(dir: &std::path::Path) -> Option<Vec<u8>> {
    let read = std::fs::read_dir(dir).ok()?;
    for entry in read.flatten() {
        let path = entry.path();
        let stem = path.file_stem()?.to_string_lossy().to_lowercase();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if SIDECAR_COVERS.contains(&stem.as_str()) && matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif") {
            // Only a real picture inside this folder: a link out of it, or a program with a picture's name, is passed over.
            if let Ok(bytes) = vizamba_core::safefile::read_image_in(dir, &path) {
                return Some(bytes);
            }
        }
    }
    None
}

/// Keep a cover picture in the cover folder (once for each different picture, made no bigger than
/// the covers from a server) and give back its id.
/// Empty a folder of the cache (its files only).
fn clear_folder(dir: &std::path::Path) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(f.path());
    }
}

fn keep_local_anim(found: &(std::path::PathBuf, Vec<u8>), id: &str, cover_dir: &std::path::Path, done: &mut HashSet<String>) {
    if !done.insert(format!("anim:{id}")) {
        return;
    }
    let file = cover_dir.join(format!("{id}.anim"));
    if !file.exists() && std::fs::create_dir_all(cover_dir).is_ok() {
        let _ = write_whole(&file, &found.1);
    }
}

fn keep_local_cover(bytes: &[u8], cover_dir: &std::path::Path, done: &mut HashSet<String>) -> Option<String> {
    let id = format!("local-{:x}", fnv(bytes));
    if done.contains(&id) {
        return Some(id);
    }
    let file = cover_dir.join(format!("{id}.img"));
    if !file.exists() {
        // Limited like covers from a server: a picture that claims a huge size is never decoded.
        let small = match accent::decode_limited(bytes).ok_or(()) {
            Ok(img) => {
                let img = if img.width().max(img.height()) > COVER_SIZE { img.thumbnail(COVER_SIZE, COVER_SIZE) } else { img };
                let mut png = std::io::Cursor::new(Vec::new());
                img.write_to(&mut png, image::ImageFormat::Png).ok()?;
                png.into_inner()
            }
            Err(_) => return None, // a kind of picture the program cannot show
        };
        std::fs::create_dir_all(cover_dir).ok()?;
        write_whole(&file, &small).ok()?;
    }
    done.insert(id.clone());
    Some(id)
}

/// Why a scan gave no list: the chosen folder could not be listed, which says nothing about
/// what is in it (an unplugged drive, a permission taken back).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScanError {
    Unreadable,
}

/// Marks the key of a file whose name is not text: its bytes follow in hex.
#[cfg(unix)]
const RAW_KEY: &str = "bytes:";

/// The key a local file is kept under, which is its path.
fn path_key(path: &std::path::Path) -> Option<String> {
    if let Some(p) = path.to_str() {
        return Some(p.to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let hex: String = path.as_os_str().as_bytes().iter().map(|b| format!("{b:02x}")).collect();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
        Some(format!("{RAW_KEY}{hex}.{ext}"))
    }
    #[cfg(not(unix))]
    None
}

/// A path as the string that is kept (the saved queue, the music folder): a name that is not text is written as its bytes.
fn kept_path(path: &std::path::Path) -> String {
    path_key(path).unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// What closing the window does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CloseStep {
    Quit,
    Hide,
    /// The first time: say where Vizamba goes before it goes.
    Explain,
}

/// A dialog that is already open (something may be typed in it) is not replaced by the hint.
fn close_step(to_tray: bool, hint_seen: bool, dialog_open: bool) -> CloseStep {
    match (to_tray, hint_seen || dialog_open) {
        (false, _) => CloseStep::Quit,
        (true, false) => CloseStep::Explain,
        (true, true) => CloseStep::Hide,
    }
}

/// Where the file kept under `key` is.
fn local_path(key: &str) -> std::path::PathBuf {
    #[cfg(unix)]
    if let Some(raw) = key.strip_prefix(RAW_KEY) {
        use std::os::unix::ffi::OsStringExt;
        let hex = raw.split('.').next().unwrap_or_default();
        let bytes: Option<Vec<u8>> = (0..hex.len()).step_by(2).map(|i| hex.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok())).collect();
        if let Some(bytes) = bytes {
            return std::ffi::OsString::from_vec(bytes).into();
        }
    }
    key.into()
}

/// Local files in the order a person would list them: artist, album, disc and track number, title.
fn sort_local(files: &mut [LocalFile]) {
    let text = |t: &Option<String>| t.as_deref().unwrap_or("").to_lowercase();
    files.sort_by_cached_key(|f| (text(&f.artist), text(&f.album), f.disc.unwrap_or(0), f.track.unwrap_or(0), f.title.to_lowercase()));
}

/// Every music file under `root` with its tags and cover, in the order of `sort_local`.
/// Runs on a worker thread: it reads headers only.
fn scan_local_folder(root: &std::path::Path, cover_dir: &std::path::Path) -> Result<Vec<LocalFile>, ScanError> {
    std::fs::read_dir(root).map_err(|_| ScanError::Unreadable)?;
    let mut out = Vec::new();
    let mut done: HashSet<String> = HashSet::new();
    let mut sidecars: HashMap<std::path::PathBuf, Option<String>> = HashMap::new();
    let mut moving: HashMap<std::path::PathBuf, Option<(std::path::PathBuf, Vec<u8>)>> = HashMap::new();
    let mut dirs = vec![(root.to_path_buf(), 0usize)];
    let mut refused = 0usize;
    while let Some((dir, depth)) = dirs.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        for entry in read.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if depth < 32 && !entry.file_name().to_string_lossy().starts_with('.') {
                    dirs.push((path, depth + 1));
                }
            } else if kind.is_file() && path.extension().and_then(|e| e.to_str()).is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())) {
                // A name is not enough: what is inside has to be music (a program called song.mp3 is passed over and counted).
                if !vizamba_core::safefile::looks_like_music(&path) {
                    refused += 1;
                    continue;
                }
                let tags = vizamba_audio::read_tags(&path).unwrap_or_default();
                // The picture inside the file first, else the folder's own cover picture.
                let cover = match tags.cover.as_deref().and_then(|b| keep_local_cover(b, cover_dir, &mut done)) {
                    Some(id) => Some(id),
                    None => sidecars
                        .entry(dir.clone())
                        .or_insert_with(|| sidecar_cover(&dir).and_then(|b| keep_local_cover(&b, cover_dir, &mut done)))
                        .clone(),
                };
                if let Some(id) = &cover {
                    if let Some(found) = moving.entry(dir.clone()).or_insert_with(|| vizamba_core::animcover::find_local(&dir)) {
                        keep_local_anim(found, id, cover_dir, &mut done);
                    }
                }
                let title = tags.title.unwrap_or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
                let Some(key) = path_key(&path) else { continue };
                let modified = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
                out.push(LocalFile {
                    key,
                    title,
                    artist: tags.artist,
                    album: tags.album,
                    album_artist: tags.album_artist,
                    genre: tags.genre,
                    cover,
                    track: tags.track,
                    disc: tags.disc,
                    year: tags.year,
                    secs: tags.duration_secs.unwrap_or(0.0).round() as u32,
                    modified,
                });
            }
        }
    }
    LOCAL_REFUSED.store(refused, std::sync::atomic::Ordering::Relaxed);
    sort_local(&mut out);
    Ok(out)
}

/// How many files with a music name were passed over in the last scan because they are not music inside.
static LOCAL_REFUSED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Nav {
    Home,
    Artists,
    Albums,
    Songs,
    Playlists,
    Genres,
    Radio,
    Local,
    Profile,
    Settings,
}

impl Nav {
    const ALL: [Nav; 10] = [Nav::Home, Nav::Artists, Nav::Albums, Nav::Songs, Nav::Playlists, Nav::Genres, Nav::Radio, Nav::Local, Nav::Profile, Nav::Settings];
    fn icon(self) -> char {
        match self {
            Nav::Home => ph::HOUSE,
            Nav::Artists => ph::MICROPHONE_STAGE,
            Nav::Albums => ph::VINYL_RECORD,
            Nav::Songs => ph::MUSIC_NOTES,
            Nav::Playlists => ph::PLAYLIST,
            Nav::Genres => ph::TAG,
            Nav::Radio => ph::BROADCAST,
            Nav::Local => ph::FOLDER_OPEN,
            Nav::Profile => ph::USER,
            Nav::Settings => ph::GEAR,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Nav::Home => i18n::tr("Home"),
            Nav::Artists => i18n::tr("Artists"),
            Nav::Albums => i18n::tr("Albums"),
            Nav::Songs => i18n::tr("Songs"),
            Nav::Playlists => i18n::tr("Playlists"),
            Nav::Genres => i18n::tr("Genres"),
            Nav::Radio => i18n::tr("Radio"),
            Nav::Local => i18n::tr("Local music"),
            Nav::Profile => i18n::tr("Profile"),
            Nav::Settings => i18n::tr("Settings"),
        }
    }
}

struct App {
    player: Option<Player>,
    /// The database (`None` only if it failed to open, which `main` does not allow).
    storage: Option<Storage>,
    /// What the saved queue looked like when last written, and a change waiting to be written.
    queue_saved: u64,
    queue_pending: Option<(u64, Instant)>,
    /// When the playback position was last saved, and what it was.
    position_saved: (Instant, u64),
    // ---- server ----
    /// Set when `VIZAMBA_URL`, `VIZAMBA_USER` and `VIZAMBA_PASS` are given.
    server: Option<Arc<Client>>,
    /// One line about the connection, shown on the page.
    server_status: String,
    /// A CONNECT is waiting for the server: its button says so and does not start a second one.
    connecting: bool,
    connect_failed: bool,
    albums: Vec<Album>,
    /// The newest albums for the SHOW ALL page of Recently added (more than the carousel holds).
    recent_all: Vec<Album>,
    /// When the server added the albums of those two lists, by id.
    newest_added: HashMap<String, i64>,
    /// The local copy of the library (empty until loaded / synced).
    library: Option<Arc<LibrarySnapshot>>,
    /// How many songs the Songs page shows so far.
    songs_shown: usize,
    /// How many results a search's SHOW ALL page shows ("SHOW MORE" raises it).
    found_shown: usize,
    library_status: String,
    syncing: bool,
    sync_progress: Option<vizamba_core::sync::Progress>,
    /// How many artists and albums the pages show so far ("SHOW MORE" raises them).
    artists_shown: usize,
    albums_shown: usize,
    /// Genres page: the chosen genre and its albums.
    genre_filter: Option<String>,
    genre_albums: Vec<Album>,
    /// Albums page filter: (artist id, artist name).
    artist_filter: Option<(String, String)>,
    artist_page: Option<ArtistPage>,
    cache_dir: std::path::PathBuf,
    cover_dir: std::path::PathBuf,
    /// Songs being downloaded right now (by server id).
    /// Songs being downloaded right now: server id and the file they are going to.
    downloading: HashMap<String, std::path::PathBuf>,
    /// Queue entries whose analysis (waveform, loudness) has started.
    analysing: HashSet<u64>,
    /// Album covers by cover art id (loaded pictures), and the ids already asked for.
    covers: HashMap<String, iced::widget::image::Handle>,
    cover_requested: HashSet<String>,
    /// Covers that were asked for and could not be had: they stay grey tiles instead of loading for ever.
    cover_failed: HashSet<String>,
    artist_no_picture: HashSet<String>,
    /// The cover asked for at the size full screen shows it, and its picture once it is there.
    full_cover: Option<(String, Option<iced::widget::image::Handle>)>,
    /// The picture behind the open artist page.
    backdrop: Option<Backdrop>,
    /// Artists known to have no picture wide enough for that: their pages keep the square one.
    backdrop_none: std::collections::HashSet<String>,
    scrobbler: Scrobbler,
    /// What the last report to the server did (shown on the page).
    scrobble_note: String,
    /// Plays that could not be reported (offline): song id and start time. Retried every minute.
    scrobble_retry: Vec<(String, i64)>,
    last_tick: Instant,
    last_retry: Instant,
    /// Things pinned to the sidebar.
    pinned: Vec<sm::Pin>,
    /// The server login form on the Settings page.
    form: ServerForm,
    /// Ids of the favourite (starred) songs, and the server's playlists.
    favourites: HashSet<String>,
    /// Lyrics of queue entries (`None` = the server has none), and which were asked for.
    lyrics: HashMap<u64, Option<Lyrics>>,
    lyrics_requested: HashSet<u64>,
    /// What the last favourite change did on the server (shown on the Home page).
    playlists: Vec<Playlist>,
    /// Albums kept for offline listening, and the song ids known to be fully cached.
    offline: Vec<sm::OfflineAlbum>,
    offline_ready: HashSet<String>,
    offline_wanted: std::collections::VecDeque<(String, Option<String>)>,
    dialog: Option<Dialog>,
    /// The phone sign-in code while its dialog is open: the login (password from the keyring) and the picture; gone when it closes.
    phone_qr: Option<PhoneQr>,
    /// A sign-in from the phone in progress (its dialog is open) and the Activity service address to switch on once the login it brought has connected.
    phone_login: Option<PhoneLogin>,
    pending_activity: Option<String>,
    dialog_input: String,
    /// What the last playlist change did (shown on the Playlists page).
    playlist_note: String,
    /// The search box, and the newest answer to it.
    search: String,
    search_results: Option<SearchResult>,
    /// Which search boxes are open (all but Home's are a magnifier that opens a field on a click).
    search_open: [bool; 5],
    /// The page that shows a whole list (see `AllKind`), on top of the search or the artist page.
    all_page: Option<AllKind>,
    /// The lyrics index (see `vizamba_storage::LyricsIndex`): loaded at start, filled from the server in the background.
    lyrics_index: vizamba_storage::LyricsIndex,
    lyrics_known: HashMap<String, (u64, bool)>,
    lyrics_asked: HashSet<String>,
    /// How often asking for a song's lyrics failed; after `LYRICS_FAILS_MAX` it is left alone, so one broken song cannot hold up the rest.
    lyrics_fails: HashMap<String, u8>,
    lyrics_loaded: bool,
    lyrics_fetching: bool,
    lyrics_last_ms: u64,
    lyrics_cursor: usize,
    /// The songs whose lyrics match the search, best first.
    lyric_cards: Vec<LyricCard>,
    lyric_query: String,
    /// Gather the lyrics of the library from the server for the lyrics search.
    lyrics_index_on: bool,
    share_activity: bool,
    /// What the Activity service is still to be told about that switch (off wins).
    share_telling: vizamba_core::activity::ShareTelling,
    devices: devices_view::Devices,
    cast: cast_view::Cast,
    cast_scan: bool,
    /// This install's id and name on that list, and whether it is on it.
    device_id: String,
    device_name: String,
    show_devices: bool,
    /// A hand-over from another device: where in the next started song it begins, and whether it plays.
    start_at: Option<(u64, bool)>,
    /// The entry the program opened on and could not load (its file was not there), and where it was.
    unstarted: Option<(u64, u64)>,
    /// The music was moved to another device: a party's DJ is not followed again until it is played here.
    handed_over: bool,
    /// The optional activity service (live presence beside the server): its address as saved and as typed,
    /// the client (rebuilt on every connect), what it last said and what was last sent to it.
    activity_service: String,
    activity_input: String,
    activity_client: Option<Arc<tokio::sync::Mutex<vizamba_core::activity::ActivityClient>>>,
    /// Set by that client while the service has sharing switched off though this computer did not switch it off.
    unshared: vizamba_core::activity::Unshared,
    activity_note: String,
    activity_pushed: Option<(String, vizamba_core::activity::State)>,
    activity_push_ms: u64,
    activity_push_busy: bool,
    /// Social features of the activity service: who you follow, who you blocked, suggestions, reactions.
    activity_following: HashSet<String>,
    activity_blocked: Vec<String>,
    activity_only_following: bool,
    profile_tab: ProfileTab,
    activity_social_ms: u64,
    activity_social_busy: bool,
    /// Whether followers and following have been heard yet, and why the last asking failed.
    social_heard: bool,
    social_failed: bool,
    /// Whether the list of who is listening has been heard yet.
    activity_heard: bool,
    /// Newest reaction already shown as a notice (`None` until the first answer, so old ones do not flood).
    reactions_seen_ms: Option<u64>,
    /// The reaction popover: who it is for and the song they play, and where each row's button was drawn.
    react_menu: Option<(String, String)>,
    react_anchors: std::cell::RefCell<HashMap<String, Rectangle>>,
    /// The person whose row opened the open song menu (so it can offer Block).
    menu_user: Option<String>,
    chat: Vec<vizamba_core::activity::ChatMessage>,
    suggest_pick: Option<SuggestItem>,
    suggest_at: Point,
    emoji_pick: Option<EmojiTarget>,
    notes: Vec<NoteKind>,
    /// Notifications the user cleared: they stay out of the list while what they are about stays the same.
    notes_cleared: Vec<NoteKind>,
    notes_unread: bool,
    notes_open: bool,
    emoji_search: String,
    emoji_group: usize,
    emoji_at: Point,
    chat_ms: u64,
    chat_busy: bool,
    /// What the line under the activity service row says is good (accent) or not.
    activity_note_ok: bool,
    /// For which address and login the activity client was last made (it is made again when either changes, also when
    /// the saved settings arrive after the connection).
    activity_built_for: Option<String>,
    /// Where each listener's song is, for the progress lines.
    activity_progress: HashMap<String, ActivityProgress>,
    /// The other person whose profile page is open (the Profile page shows theirs instead of yours), what the service
    /// said about them, and their picture.
    viewed_user: Option<String>,
    people_page: Option<People>,
    /// Who follows you, as the activity service tells.
    activity_followers: Vec<String>,
    viewed_profile: Option<(String, Result<vizamba_core::activity::Profile, String>)>,
    /// People's pictures (from the activity service, else the server) and when each was last asked for.
    user_avatars: HashMap<String, Face>,
    avatars_asked: HashMap<String, u64>,
    /// Does the activity service hold a picture the user chose for themselves?
    own_avatar_custom: bool,
    /// The picture editor, while its dialog is open.
    pic_edit: Option<avatar_edit::Editor>,
    viewed_ms: u64,
    /// When the own profile summary was last sent.
    profile_sent_ms: u64,
    chat_notified_id: i64,
    chat_loaded_once: bool,
    party: Option<vizamba_core::activity::Party>,
    party_invites: Vec<vizamba_core::activity::PartyInvite>,
    party_ms: u64,
    party_busy: bool,
    party_seen: bool,
    party_pick: bool,
    /// Who was invited and when: they leave the list of people to invite while the invitation can still be answered.
    party_invited: HashMap<String, u64>,
    /// Set while the DJ's playback is being applied here: the one thing that may move a member's player.
    party_driving: bool,
    /// When the DJ's song was last started here (following by presence).
    party_tried_ms: u64,
    party_engine: party_engine::PartyEngine,
    party_heard_ms: u64,
    repeat_before_party: Option<Repeat>,
    /// (DJ, song, playing): what the member last followed, so only a change of the DJ's is acted on.
    party_key: Option<(String, String, bool)>,
    /// The DJ's own entry from the service, with when it was read (paused ones are not in the activity list).
    party_leader_entry: Option<(vizamba_core::activity::Entry, u64)>,
    /// What the other users on the server play now (this user left out), and when it was asked.
    activity: Vec<vizamba_core::subsonic::NowPlaying>,
    activity_ms: u64,
    activity_busy: bool,
    activity_error: Option<String>,
    /// Users seen listening since the program started, with their last song.
    seen_users: Vec<SeenUser>,
    avatar: Option<Face>,
    avatar_asked: bool,
    /// A seek to ask for when the song that was just started is really playing (entry id, milliseconds).
    pending_seek: Option<(u64, i64, u64)>,
    /// The server in use (address and user), for the keyring and the library.
    server_url: String,
    server_user: String,
    /// The kind of server in use (saved beside the address).
    server_kind: ServerKind,
    /// The address the library database belongs to (a different server starts a fresh library).
    /// Window commands queued by `update_inner` (hide, show, quit), returned by `update`.
    tasks: Vec<Task<Message>>,
    tray: Option<tray::Tray>,
    /// What the tray was last told: playing, song title.
    tray_sent: (bool, String),
    /// The open window, `None` while the app lives in the tray without one.
    window_id: Option<iced::window::Id>,
    /// The login came from the `VIZAMBA_*` environment variables.
    env_login_active: bool,
    ignore_env_login: bool,
    /// Closing the window hides it to the tray instead of quitting (needs a tray).
    close_to_tray: bool,
    /// The window's own title bar replaces the system one.
    custom_title: bool,
    maximized: bool,
    title_pressed: bool,
    /// The window stays above the others (the title bar's pin; not kept between runs).
    on_top: bool,
    desktop_entry: bool,
    /// Updates: look when the program starts, what is known now, and whether the first look is done.
    auto_update: bool,
    update_hidden: Option<String>,
    update_file: Option<(update::Release, std::path::PathBuf)>,
    /// The download of an update that is running, so it can be stopped.
    update_abort: Option<tokio::task::AbortHandle>,
    cache_limit_mb: u32,
    cache_used: Option<u64>,
    song_info_gen: u64,
    /// The lyrics of the song in Song info, which can be taken off it.
    song_info_lyrics: Option<SongLyrics>,
    update: UpdateState,
    update_looked: bool,
    /// The desktop's media controls (media keys, MPRIS), if available.
    media: Option<media::Media>,
    media_status: String,
    /// KDE's KRunner: the runner while it is on the bus, what it shares, and how it is doing.
    krunner: Option<krunner::Runner>,
    krunner_shared: Arc<std::sync::Mutex<krunner::Shared>>,
    krunner_library: usize,
    krunner_status: String,
    split_drag: Option<Item>,
    logos: std::cell::RefCell<brand::Cache>,
    /// The theme in use, as chosen, and the toolkit's version of it.
    theme: ui::palette::Style,
    theme_light: bool,
    own_theme: ui::palette::Own,
    /// The user's own themes (named), and the one being used or edited.
    own_themes: Vec<settings::NamedOwn>,
    own_index: usize,
    /// The own theme in use (`own_index` may be another one while it is tried).
    own_applied: usize,
    /// The theme studio: its editor tab, the colour whose picker is open, and where each picker stands (hue, saturation,
    /// value: kept apart from the colour so a grey does not lose its hue).
    theme_tab: themes_view::Tab,
    /// Which theme cards the gallery shows (not kept between runs).
    theme_filter: themes_view::Filter,
    picker_open: Option<usize>,
    picker_hsv: [(f32, f32, f32); 3],
    toolkit_theme: Theme,
    /// A colour code being typed in the theme studio (which colour, the words).
    hex_typed: Option<(usize, String)>,
    play_source: Option<PlaySource>,
    next_source: Option<PlaySource>,
    /// The newest request to play, and to open an album or playlist page: an answer to an older one is dropped.
    play_request: u64,
    page_request: u64,
    viz_kind: viz::Kind,
    eq_on: bool,
    eq_gains: [f32; vizamba_audio::eq::BANDS],
    eq_profiles: Vec<equalizer::Profile>,
    eq_chosen: Option<String>,
    /// What the visualizer draws from, the one analysis behind it, and the time since its last step.
    viz: viz::VizData,
    viz_analyzer: visualizer::Analyzer,
    viz_acc: f32,
    /// Settings > Pets: whether one is shown, which, and its size, speed and distance from the pointer.
    pet: bool,
    pet_kind: motion::pet::Kind,
    pet_size: usize,
    pet_speed: usize,
    pet_distance: usize,
    /// The user's own pet (Settings > Pets): what it is made of, and the picture it was cut from (for another frame count).
    pet_own: Option<motion::pet_custom::Info>,
    pet_own_bytes: Option<Vec<u8>>,
    /// The screen's own scale, apart from the program's zoom: the pet's art pixels are whole screen pixels.
    screen_scale: f32,
    lyrics_stack: Option<Option<(Item, bool, f32)>>,
    changelog_open: bool,
    changelog_versions: HashSet<usize>,
    /// The disclosure that was closed last (the whole changelog, or one version) and when: its words stay while it closes.
    changelog_shut: Option<(Option<usize>, Instant)>,
    /// When the pinned list was closed, while its extra pins slide away.
    pins_shut: Option<Instant>,
    /// What was last told to the desktop: playing entry, whether it plays, its length.
    media_sent: (Option<u64>, bool, f64),
    /// Set after a seek so the desktop learns the new position.
    media_dirty: u8,
    /// The open run of Play/Pause presses (`presses`).
    presses: presses::Counter,
    thumb_sent: thumbbar::State,
    /// Where settings are kept, what was last written, and a change waiting to be written
    /// (saved once it has stayed the same for a moment, so a drag is not written 60 times).
    settings_path: std::path::PathBuf,
    saved: settings::Settings,
    pending_save: Option<(settings::Settings, Instant)>,
    /// When the settings were last gathered to see whether they changed (gathering copies them all).
    save_looked: Option<Instant>,
    /// Network jobs send their results here; `Tick` hands them to `update`.
    inbox: Receiver<Message>,
    jobs: Sender<Message>,
    queue: Queue,
    error: Option<String>,
    nav: Nav,
    accent: Color,
    /// Where the accent is heading (the playing cover's colour); it glides there.
    accent_target: Color,
    cover_accents: HashMap<String, Color>,
    /// Settings: take the accent from the cover; slowly move the background gradient.
    accent_from_cover: bool,
    motion: bool,
    /// The Animations switch; written only through `set_animations`.
    animations: bool,
    /// The Pointer light switch; written only through `set_pointer_light`.
    pointer_light: bool,
    /// Pointer light in the accent; written only through `set_pointer_accent`.
    pointer_accent: bool,
    /// How the player bar's colour moves (while `motion` is on).
    bar_motion: glow::BarMotion,
    /// How Home's most played albums look; applied at once, not part of the Colour page's draft.
    home_albums: home::HomeAlbums,
    home_cards: home::HomeCards,
    /// Phase (radians) of the drifting gradient.
    /// Downloads in the background are held (Offline files > PAUSE ALL), those that failed, and what the files take.
    downloads_paused: bool,
    failed_downloads: Vec<(String, Option<String>)>,
    file_sizes: Option<upkeep_view::Sizes>,
    /// "Custom" is chosen for the quality of saved files.
    kept_custom: bool,
    /// The output in use (the system's name for it) and when it was last asked for.
    output_id: Option<String>,
    output_asked_ms: u64,
    /// The output the system plays to (its default), as the last look found it.
    output_system: Option<String>,
    output_pick: Option<String>,
    /// What to say once the player is on the output just chosen.
    output_notice: Option<String>,
    /// How many looks in a row did not find the chosen output.
    pick_missed: u8,
    /// What the Colour and Size pages have chosen and not yet applied.
    look_draft: look_view::Draft,
    /// The way out the notice is holding, while choices wait for APPLY.
    notice_leave: Option<look_view::Leaving>,
    /// The search over the settings: what is typed, whether its field is open on a narrow page, and what it found.
    settings_search: String,
    settings_search_open: bool,
    settings_found: Vec<settings_search::Hit>,
    /// While the search is being worked out, the names of the settings the pages draw (see `note_setting`).
    settings_noted: std::cell::RefCell<Option<Vec<(String, String)>>>,
    /// An arrow key has been checked against the number fields and goes its usual way now.
    arrow_checked: bool,
    /// What a touchpad has scrolled over a number field and not yet used for a step.
    wheel_rest: f32,
    /// The outputs the system had at the last look.
    outputs_here: Vec<String>,
    /// The output whose page is open in Settings.
    settings_output: Option<String>,
    /// Smart fade's measures of queue entries.
    edges: HashMap<u64, smart::Edges>,
    /// The playing song is the last one for now ("Stop after this song").
    stop_after: bool,
    volume: f32,
    // Cached from the player on every tick.
    position: f64,
    duration: f64,
    paused: bool,
    finished: bool,
    /// Slider value while the user is dragging (not yet applied as a seek).
    dragging: Option<f64>,
    // ---- layout editing ----
    layout: Layout,
    parked: Option<(Layout, Layout, Vec<Item>)>,
    edit: bool,
    /// The panel with the accent outline.
    selected: Option<Item>,
    /// Panel under the mouse button, with where it was pressed.
    press: Option<(Item, Point)>,
    /// Panel being dragged (set once the mouse has moved a few pixels).
    drag: Option<Item>,
    cursor: Point,
    window: Size,
    /// Set while the bar's inner edge is being dragged: the height to restore on Esc.
    resizing: Option<(Item, f32)>,
    /// Set while an end of the bar is dragged sideways (it eats or gives back columns).
    bar_span: Option<Dir>,
    /// Loudness levels per track id (filled in by background analysis).
    levels: HashMap<u64, Vec<f32>>,
    vocals: HashMap<u64, Vec<(u32, u32)>>,
    vocals_from: HashMap<u64, i64>,
    debug_vocals: bool,
    scrub_hover: bool,
    logo_hover: bool,
    logo_t: f32,
    /// How far the full-screen queue's side tab has slid out (0 = only its edge shows, 1 = all of it).
    fq_tab_t: f32,
    dock_item: Item,
    dock_size: usize,
    dock_visible: bool,
    dock_bg: usize,
    dock_auto_hide: bool,
    dock_close_outside: bool,
    /// Where the shortcut is between the page's corners (0 to 1 from the right and the bottom), where it is gliding to, and a press on it that may become a drag.
    dock_fx: f32,
    dock_fy: f32,
    dock_goal: Option<(f32, f32)>,
    dock_press: Option<DockPress>,
    /// What the wrapper around the page found under the shortcut, and how far left the shortcut has slid to avoid it.
    dock_avoid: std::rc::Rc<clickprobe::Probe>,
    dock_shift: iced::Vector,
    dock_hide_t: f32,
    /// 1 while the shortcut is on screen, fading to 0 when it goes away (hidden, or a page without it).
    dock_fade: f32,
    dock_open: bool,
    dock_options: bool,
    dock_t: f32,
    dock_open_ms: u64,
    /// 0..1, eased toward 1 while the scrubber is hovered (drives the bars animation).
    hover_t: f32,
    /// 0 while a song follows, 1 once none does: the Next button has faded and Shuffle has slid into its place.
    /// Lyric line shown at the centre, as a fractional index that glides between lines.
    lyric_p: f32,
    last_frame: Option<Instant>,
    /// Slide animation after a drop, and the gliding drop indicator while dragging.
    keymap: Keymap,
    /// Settings > Shortcuts: the shortcut being set (action, which of its combinations or none for
    /// a new one), a refused combination (action, combination, the action that has it), and the
    /// action that row is lit up for.
    key_capture: Option<(Action, Option<usize>)>,
    key_conflict: Option<(Action, Binding, Action)>,
    key_focus: Option<Action>,
    popup: Option<Popup>,
    // ---- dragging queue entries ----
    /// Row pressed and where (a click if the mouse is released without moving).
    qpress: Option<(usize, Point)>,
    qthumb: Option<f32>,
    qwheel_slide: Option<(f32, f32, f32)>,
    qwheel_acc: f32,
    qwheel_last: Option<(Instant, i32, u32)>,
    /// Row being dragged.
    qdrag: Option<usize>,
    /// Queue entries that could not be opened: passed over by playback until they are played by hand.
    failed_entries: HashSet<u64>,
    /// The skip notice on screen (when it was shown, how many songs it is about), so a run of skips is one notice.
    skip_notice: Option<(u64, usize)>,
    /// A notice that came by itself while one with Undo was up: shown when that one is gone.
    deferred_notice: Option<(String, Option<String>)>,
    /// Why the songs of the skip notice on screen could not be played (for its COPY ERROR LOG).
    skip_reasons: Vec<String>,
    /// The output device went away: what was playing (entry, where, paused), to resume on the next device,
    /// and when that was last tried.
    device_resume: Option<(Option<u64>, Duration, bool)>,
    device_retry_ms: u64,
    /// A player being opened off the window's thread for a lost device: the output asked for, and its answer.
    player_opening: Option<(Option<String>, std::sync::mpsc::Receiver<output_devices::Opened>)>,
    /// The output was lost and the system's fresh answer (gone, or the sound only moved) has been weighed: a new player may be made.
    device_judged: bool,
    /// Whether music was playing when the output was lost.
    device_was_playing: bool,
    /// What happens when the sound device goes away: pause (the default) or keep playing on the next one.
    keep_playing_on_device_loss: bool,
    hover_song: Option<String>,
    #[cfg(debug_assertions)]
    debug_size: usize,
    hover_playlist: Option<(String, String)>,
    song_press: Option<(String, Point)>,
    song_drag: Option<String>,
    song_drag_end_ms: u64,
    /// Pinned rows of the sidebar: the one the pointer is on, the one pressed (and where), the one being dragged, when a drag ended, and whether all show.
    hover_pin: Option<usize>,
    pin_press: Option<(usize, Point)>,
    pin_drag: Option<usize>,
    pin_drag_end_ms: u64,
    pins_open: bool,
    /// Where the drop places (playlists, the pinned part) were drawn last, and whether the pointer is on the pinned part.
    target_rects: std::rc::Rc<std::cell::RefCell<HashMap<String, Rectangle>>>,
    hover_pins: bool,
    /// The pointer where the window was drawn (not mirrored, below nothing removed): lets a place noted inside a scrolling area be put right.
    window_cursor: std::rc::Rc<std::cell::Cell<Point>>,
    /// Row under the mouse.
    /// Scroll offset of the queue list in pixels (the list is drawn by hand, see `queue`).
    qscroll: f32,
    qanim: Option<QAnim>,
    /// A row that has just left a list, or just come to it: the list, its place, whether it came, and since when.
    row_gap: Option<(ListId, usize, bool, Instant)>,
    /// How far the queue's list jumped to still fit when the row went: that eases with the gap.
    row_gap_jump: f32,
    qzone: Option<Rectangle>,
    /// Index into `CROSSFADE_OPTIONS`. Off by default.
    crossfade: usize,
    /// Index into `REPLAYGAIN_MODES`. Track gain by default.
    replay_gain: usize,
    /// Added to every tagged ReplayGain value, in dB.
    preamp_db: f32,
    /// When Space went down (tap = play/pause, hold = 2x while held).
    hold_started: Option<Instant>,
    fast: bool,
    /// The album page that is open on top of the current page, if any.
    album_page: Option<AlbumDetail>,
    /// The artist the album page tells about.
    album_artist: Option<collection_view::AlbumArtist>,
    /// Edit Mode history: the layouts before each change, the ones taken back, and the layout
    /// the last change started from.
    layout_undo: Vec<Layout>,
    layout_redo: Vec<Layout>,
    layout_checkpoint: Layout,
    /// The right-click menu of a panel in Edit Mode, and where it opened.
    panel_menu: Option<(Item, Point)>,
    /// The right-click menu of a song on the playlist page (its position there) and where it opened.
    song_menu: Option<(SongRef, Point)>,
    link_menu: Option<(Vec<menu::Item<Message>>, Point)>,
    /// Songs being added to playlists right now (playlist id, song id).
    adding: HashSet<(String, String)>,
    /// The songs (ids) each playlist holds, as far as known: the library copy, kept up to date.
    playlist_songs: HashMap<String, HashSet<String>>,
    /// The playlist page that is open on top of the current page, and what its search box holds.
    playlist_page: Option<PlaylistPage>,
    playlist_filter: String,
    /// Which search boxes are open (see `SearchBox`).
    /// What the albums filter holds, and the open album's song filter.
    albums_filter: String,
    album_filter: String,
    /// Pictures the user chose for playlists (by playlist id), and where they are kept.
    playlist_images: HashMap<String, iced::widget::image::Handle>,
    playlist_dir: std::path::PathBuf,
    artist_dir: std::path::PathBuf,
    artist_info: Option<(String, artist_store::Info)>,
    artist_image: Option<(String, iced::widget::image::Handle)>,
    artist_fetching: Option<String>,
    artist_auto_tried: HashSet<String>,
    artist_maps: std::cell::RefCell<Option<ArtistMaps>>,
    /// Ratings given in this session (0 = taken away), ahead of what the library snapshot says.
    ratings: HashMap<String, u8>,
    online_server_bio: bool,
    online_wikipedia: bool,
    online_audiodb: bool,
    online_lrclib: bool,
    lyrics_online: HashSet<u64>,
    lyrics_online_failed: HashSet<u64>,
    lyrics_source: HashMap<u64, &'static str>,
    online_lyrics_dir: std::path::PathBuf,
    /// Whole lyrics as the server gave them, saved ahead.
    server_lyrics_dir: std::path::PathBuf,
    filling: fill_view::Filling,
    mixes: mixes_view::Mixes,
    discover: discover_view::Discover,
    radio: radio_view::Radio,
    anim_cover: animcover_view::AnimCover,
    animated_covers: bool,
    reach: reach_view::Reach,
    smart: smart_view::Smart,
    /// What the user chose for filling: after a sync from the server, then from the internet (0 ask, 1 always, 2 never).
    fill_server: u8,
    fill_web: u8,
    lyrics_ahead: bool,
    /// The step that was running (0 none, 1 server, 2 internet), so it goes on after a restart.
    fill_running: u8,
    /// What the running step is about (1 artists, 2 songs).
    fill_parts: u8,
    /// The biography question of a first connect is still owed (kept), and the connect was made in this run, so it waits.
    fill_later: bool,
    fill_held: bool,
    /// Songs without timed lyrics when the internet was last offered: more of them ask again.
    fill_quiet_songs: usize,
    artist_edit: iced::widget::text_editor::Content,
    /// The different album covers of each playlist, for the covers made from them.
    playlist_mosaics: HashMap<String, Vec<String>>,
    /// In the picture dialog: the file chosen and whether it is also sent to the server.
    image_choice: Option<std::path::PathBuf>,
    image_to_server: bool,
    /// Pages visited (for the mouse back and forward buttons).
    history_back: Vec<PageState>,
    /// The page of last time, until the library is there to open it.
    return_to: Option<settings::LastPage>,
    history_forward: Vec<PageState>,
    history_restoring: bool,
    page_scroll: f32,
    pending_scroll: Option<f32>,
    /// The back arrow coming in beside the page title: 0 = not there, 1 = in place.
    back_t: f32,
    /// Middle-click auto-scroll: where the pointer was when it started.
    autoscroll: Option<Point>,
    /// Home: which sections show and in what order; what they show; the server's most played albums.
    home_layout: home::HomeLayout,
    home_data: home::HomeData,
    /// Number of the latest Home refresh.
    home_generation: u64,
    frequent: Vec<Album>,
    /// Per carousel (albums, playlists, artists): the selected item, the animated position
    /// that slides toward it, and the wheel movement collected so far.
    carousel_sel: [usize; home::CAROUSELS],
    carousel_pos: [f32; home::CAROUSELS],
    /// Where the slide started, and how far along it is (1 = arrived).
    carousel_from: [f32; home::CAROUSELS],
    carousel_t: [f32; home::CAROUSELS],
    home_view: home_view::HomeView,
    /// A press on a carousel item: a click if it ends without moving, a drag otherwise.
    carousel_press: Option<CarouselPress>,
    /// The category open on the settings page.
    settings_cat: SettingsCategory,
    /// The page inside the category that is open (none: the category itself).
    settings_sub: Option<prefs_view::Sub>,
    /// Settings that came with the sub-pages (kept together in the settings file).
    prefs: settings::Prefs,
    /// What is being typed into a settings number's field.
    prefs_typed: Option<(prefs_view::Num, String)>,
    /// A short message shown above the page's bottom edge, and when it was shown.
    notice: Option<(String, u64)>,
    /// The volume icon: muted, boosted (about +3.5 dB), and the press in progress
    /// (when it began, and whether the hold already turned the boost on or off).
    muted: bool,
    boost: bool,
    vol_press: Option<(u64, bool)>,
    /// Lyrics requests that failed: when to try again, and how many tries there were.
    lyrics_tries: HashMap<u64, (u64, u32)>,
    volume_icon_hover: bool,
    /// Home is in focus mode (sections can be arranged).
    home_focus: bool,
    /// The right-click menu of a Home section, and where it opened.
    home_menu: Option<home::HomeSection>,
    home_menu_at: Point,
    /// After a drop in focus mode the cards slide to their new places: where each came from
    /// (as a position in the list) and how far along it is. And the gliding drop box.
    home_anim: Option<(Vec<(home::HomeSection, f32)>, f32)>,
    home_zone: Option<Rectangle>,
    /// A section being dragged in focus mode, and the place it is over.
    home_drag: Option<home::HomeSection>,
    home_over: Option<usize>,
    /// The pointer is over the volume slider (its percentage is shown).
    volume_hover: bool,
    /// What is typed in the volume percentage while it is a field.
    volume_edit: Option<String>,
    /// The pause between songs (milliseconds, 0 = off), what its field in Settings shows, and how many seconds of a running
    /// pause are left.
    gap_ms: u32,
    gap_text: String,
    waiting: Option<u32>,
    /// The volume slider is being dragged.
    volume_dragging: bool,
    /// The lyrics section in the bottom half of the queue panel is open.
    /// The height the user chose for the lyrics section, and whether it is being dragged.
    /// Lyrics fill the whole window.
    lyrics_full: bool,
    lyric_size: usize,
    lyric_gap: usize,
    lyric_line_height: usize,
    lyric_bold: bool,
    lyric_jump_plays: bool,
    lyric_karaoke: bool,
    karaoke_dsp: bool,
    tracks: HashMap<u64, Arc<vizamba_audio::track::VocalTrack>>,
    track_pending: HashSet<u64>,
    track_failed: HashSet<u64>,
    aligned: HashMap<u64, Aligned>,
    aligned_from: HashMap<u64, i64>,
    aligning: HashSet<u64>,
    lyric_full_queue: bool,
    lyric_queue_left: bool,
    full_viz: bool,
    avoided: avoid::Avoided,
    avoid_play: usize,
    avoid_remove: usize,
    avoid_search: bool,
    avoid_search_note: bool,
    avoided_filter: String,
    notice_hover: bool,
    /// A small notice on the thing that was clicked ("you are already on this page"): its words, where the pointer was, and when it showed.
    pin_notice: Option<(String, Point, u64)>,
    notice_undo: Option<UndoAction>,
    /// For an error notice: the technical detail (without secrets) that COPY ERROR LOG puts on the clipboard.
    notice_log: Option<String>,
    /// The log was copied (the button says so until the notice goes).
    notice_copied: bool,
    /// A song a notice offers to play or queue (a suggestion that came in).
    notice_song: Option<Song>,
    /// What a notice's OPEN button opens (an album, playlist or artist that was suggested).
    notice_open: Option<Message>,
    /// The question before disconnecting: keep the songs kept offline (on at first).
    disconnect_keep: bool,
    /// The party invitation (its id) a notice offers to JOIN or DISMISS; it stays longer than other notices.
    notice_invite: Option<u64>,
    /// A suggested song that is not in this computer's copy of the library: the notice offers SYNC LIBRARY and follows it.
    notice_sync: Option<SyncAsk>,
    /// Songs suggested to you that are not in the library copy, asked of the server by their id (`None`: not on it).
    suggested_songs: HashMap<String, Option<Song>>,
    /// Suggested songs already asked of the server (also those whose answer was an error), so the next poll does not ask again.
    suggested_asked: HashSet<String>,
    undoing: bool,
    choice: Option<Choice>,
    zoom: f32,
    auto_scale: bool,
    logo_accent: bool,
    /// The right-hand time of the progress line counts down (remaining) instead of showing the length.
    show_remaining: bool,
    library_sync: usize,
    language: i18n::Language,
    welcomed: bool,
    /// The first-start setup while it is on screen, and whether it still waits to be finished.
    /// Edit Mode's quick tip has had its one time.
    edit_tip_seen: bool,
    tray_hint_seen: bool,
    support: support::Support,
    /// The user chose to add a server later: the setup screen gives way to the program.
    setup_later: bool,
    /// The folder with the user's own music files, what was found in it, and how many rows show.
    local_folder: Option<std::path::PathBuf>,
    /// "Include local music in your library", and "Show the Local label" (`settings::include_local`).
    local_included: Option<bool>,
    /// The first folder was just chosen without a server: Home opens once it has been read.
    home_after_scan: bool,
    local_label: bool,
    local_songs: Vec<LocalFile>,
    local_scanning: bool,
    /// The last look could not list the folder: the list shown is the one from before.
    local_unreadable: bool,
    local_shown: usize,
    downloaded_shown: usize,
    /// Tell the user when a sync finishes (they asked for it; the automatic ones are quiet).
    sync_notify: bool,
    /// Which sync is the current one: a sync that was started for a server left since is ignored.
    sync_gen: u64,
    /// The library's own words for the sync that just failed (see `Message::SyncDetail`).
    sync_detail: Option<String>,
    /// A failed sync has been told about; the next one is told again only after a success.
    sync_fail_told: bool,
    sync_checked_ms: u64,
    sync_tried_s: i64,
    phys: Size,
    scale_read: std::cell::Cell<f32>,
    queue_follow: bool,
    queue_history: bool,
    mini_window: Option<iced::window::Id>,
    mini_size: Size,
    /// The small window's remembered sizes (width, content height) with and without lyrics.
    mini_full: Option<(f32, f32)>,
    mini_compact: Option<(f32, f32)>,
    fq_scroll: f32,
    fq_press: Option<(usize, Point)>,
    fq_drag: Option<usize>,
    fq_zone: Option<Rectangle>,
    fq_follow: Option<bool>,
    fq_anim: Option<(f32, f32, f32)>,
    /// How far the full-screen queue's change of side has come (0 to 1), while it slides.
    fq_swap: Option<f32>,
    /// How far the queue beside the full-screen lyrics is open: 0 closed, 1 open (it slides in and out with `motion.drag`).
    fq_open_t: f32,
    fq_cmd: f32,
    fq_detached: bool,
    qslide: Option<(f32, f32, f32)>,
    lyric_blend: f32,
    sample_t: f32,
    lyric_menu: Option<bool>,
    /// The player bar's overflow menu is open (at this place), and which controls are in it.
    bar_more: Option<Point>,
    bar_hidden: std::cell::Cell<u16>,
    /// Where the overflow button was last drawn (the menu opens right under it).
    bar_dots: std::cell::Cell<Rectangle>,
    popup_t: f32,
    /// The dialog or menu drawn last (the view writes it) and what was open then; after a message has closed it, it is
    /// `leaving` for `motion::LEAVE`, under a new dialog when one took its place.
    last_overlay: std::cell::RefCell<Option<Ghost>>,
    last_overlay_shown: std::cell::Cell<Shown>,
    leaving: Option<(Ghost, Instant)>,
    leaving_under: bool,
    /// The notice and the update box on their way out.
    leaving_notice: Option<(String, Instant)>,
    leaving_notice_look: NoticeLook,
    leaving_update: Option<Instant>,
    /// The lyric line under the pointer.
    lyric_hover: Option<usize>,
    /// The line last clicked: among lines that start in the same moment, it is the active one.
    lyric_picked: Option<usize>,
    /// The lyrics follow the song (otherwise the reader has scrolled them away).
    lyric_follow: bool,
    /// Top of the lyrics view, in pixels, while they are not following.
    lyric_scroll: f32,
    /// Where the last drawn lyrics view was: (top, furthest it can scroll). Written by `view`.
    lyric_seen: std::cell::Cell<(f32, f32)>,
    /// Which shortcut groups are expanded in the shortcuts popup.
    open_groups: Vec<usize>,
    anim: Option<Anim>,
    zone: Option<Rectangle>,
    zone_goal: Option<Rectangle>,
    drop_shown: Option<layout::Drop>,
    drop_cand: Option<(Option<layout::Drop>, Instant)>,
    /// Last pointer position over the scrubber, 0..1.
    scrub_x: f32,
}

/// Popups opened from the edit bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Popup {
    Info,
    Shortcuts,
    Widgets,
}

/// Sections sliding from where they were to where the drop put them.
struct Anim {
    from: Vec<(Item, Rectangle)>,
    /// The panel the user dropped; it wobbles the most.
    lead: Item,
    gone: Vec<(Item, Rectangle, Rectangle)>,
    t: f32,
    /// Seconds; shorter when a move interrupts another one.
    dur: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ListId {
    Queue,
    Playlist,
    Favourites,
}

/// What those lists hold, to see what a message took from one or added to it.
struct Listed {
    queue: Vec<u64>,
    scroll: f32,
    page: Option<(ListId, u64, Vec<u64>)>,
}

/// Queue rows sliding to their new places after a drop.
struct QAnim {
    /// Where each entry was, as a (fractional) row index.
    from: Vec<(u64, f32)>,
    t: f32,
    dur: f32,
}

fn lerp_rect(a: Rectangle, b: Rectangle, k: f32) -> Rectangle {
    let l = |x: f32, y: f32| x + (y - x) * k;
    Rectangle { x: l(a.x, b.x), y: l(a.y, b.y), width: l(a.width, b.width), height: l(a.height, b.height) }
}

/// `t` moved `step` towards `goal` and stopped there: it never moves away from a goal it has reached. (A move written as "up if
/// the goal is above, else down" turns round at the goal and swings between the goal and one step short of it, every frame,
/// for as long as it is asked for: the cause of the full-screen queue stuttering while it was open.)
fn toward(t: f32, goal: f32, step: f32) -> f32 {
    if goal > t {
        (t + step).min(goal)
    } else if goal < t {
        (t - step).max(goal)
    } else {
        t
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct FqPlan {
    cover: Option<(f32, f32)>,
    lyrics_x: f32,
    lyrics_w: f32,
    queue_x: f32,
    hair_x: f32,
}

/// `open_t` is how far the queue has slid in (0 closed, 1 open), `swap` how far it has got moving to the other side, and
/// `left` the side it is on (the side it is going to, while it moves). Every state is the same three boxes in other places,
/// so what is drawn is always continuous with what was drawn a frame ago.
fn fq_plan(w: f32, open_w: f32, hair: f32, open_t: f32, swap: Option<f32>, left: bool) -> FqPlan {
    let lyrics_w_open = (w - open_w - hair).max(0.0);
    if let Some(t) = swap {
        // The queue slides out of its side and in from the other, while the lyrics go across.
        let left_end = !left;
        let (left_now, away) = if t < 0.5 { (left_end, motion::ease(motion::Curve::In, t * 2.0)) } else { (left, 1.0 - motion::ease(motion::Curve::Out, (t - 0.5) * 2.0)) };
        let lyrics_at = |side: bool| if side { open_w + hair } else { 0.0 };
        let lyrics_x = lyrics_at(left_end) + (lyrics_at(left) - lyrics_at(left_end)) * ease_in_out(t);
        let gone = away * (open_w + hair);
        let (queue_x, hair_x) = if left_now { (-gone, open_w - gone) } else { (w - open_w + gone, w - open_w - hair + gone) };
        return FqPlan { cover: None, lyrics_x, lyrics_w: lyrics_w_open, queue_x, hair_x };
    }
    // The queue slides in from its side (or out through it) while the lyrics glide to their new width.
    let taken = ease_in_out(open_t) * (open_w + hair);
    let lyrics_w = (w - taken).max(0.0);
    if left {
        FqPlan { cover: None, lyrics_x: taken, lyrics_w, queue_x: taken - open_w - hair, hair_x: taken - hair }
    } else {
        FqPlan { cover: None, lyrics_x: 0.0, lyrics_w, queue_x: lyrics_w + hair, hair_x: lyrics_w }
    }
}

/// How large the cover may be in a body `area` high, or None where there is no room for it. The queue never takes it away.
fn full_cover_most(body: Size) -> Option<f32> {
    let high = body.height - ui::theme::namebox::WIDE_H - 2.0 * space::L;
    (body.width >= size::FULL_COVER_MIN_W && high >= size::FULL_COVER_MIN).then_some(high)
}

/// The cover and the lyrics in the room `w` wide from `x`: together they stand in its middle, the cover at the left or (`end`)
/// at the right. The lyrics' box has `space::XXL` of its own at both sides of the words.
fn full_pair(x: f32, w: f32, side: f32, end: bool) -> ((f32, f32), (f32, f32)) {
    let around = 3.0 * space::XXL;
    let words = (w - side - around).clamp(0.0, size::LYRICS_FULL_W);
    let spare = (w - side - around - words).max(0.0);
    let between = (spare / 3.0).min(space::XXL);
    let margin = (spare - between) / 2.0;
    let lyrics_w = words + 2.0 * space::XXL;
    if end {
        ((x + margin + lyrics_w + between, side), (x + margin, lyrics_w))
    } else {
        ((x + margin + space::XXL, side), (x + margin + space::XXL + side + between, lyrics_w))
    }
}

/// `fq_plan` with the cover beside the lyrics, on the side away from the queue. It steps down as the queue slides in, and when
/// the queue changes sides the cover leaves through its own side and comes in at the other, as the queue does.
fn full_plan(body: Size, open_w: f32, open_t: f32, swap: Option<f32>, left: bool) -> FqPlan {
    let (w, hair) = (body.width, stroke::HAIRLINE);
    let plan = fq_plan(w, open_w, hair, open_t, swap, left);
    let Some(most) = full_cover_most(body) else { return plan };
    let beside = w - open_w - hair;
    let side_in = |room: f32, limit: f32| (room * size::FULL_COVER_SHARE).min(limit).min(most).floor();
    let (alone, stepped) = (side_in(w, size::FULL_COVER_MAX), side_in(beside, size::FULL_COVER_BESIDE));
    let Some(t) = swap else {
        let side = alone + (stepped - alone) * ease_in_out(open_t);
        let (cover, (lyrics_x, lyrics_w)) = full_pair(plan.lyrics_x, plan.lyrics_w, side, left);
        return FqPlan { cover: Some(cover), lyrics_x, lyrics_w, ..plan };
    };
    let rest = |left: bool| full_pair(if left { open_w + hair } else { 0.0 }, beside, stepped, left);
    let ((from, to), side) = ((rest(!left), rest(left)), stepped);
    let (at_end, at, away) = if t < 0.5 { (!left, from.0 .0, motion::ease(motion::Curve::In, t * 2.0)) } else { (left, to.0 .0, 1.0 - motion::ease(motion::Curve::Out, (t - 0.5) * 2.0)) };
    let x = if at_end { at + (w - at) * away } else { at - (at + side) * away };
    let lyrics_x = from.1 .0 + (to.1 .0 - from.1 .0) * ease_in_out(t);
    FqPlan { cover: Some((x, side)), lyrics_x, lyrics_w: to.1 .1, ..plan }
}

fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// A CONNECT the server did not take: the address that was tried, and what was found.
type Refused = (String, vizamba_core::reach::Finding);

#[derive(Debug, Clone)]
enum Message {
    Tick,
    TogglePause,
    Next,
    Previous,
    SeekRelease,
    ScrubHover(bool),
    LogoHover(bool),
    Frame(Instant),
    ScrubMove(f32),
    ScrubPress,
    /// Result of analysing a file: waveform levels, loudness (LUFS) and peak.
    Analysed(u64, Vec<f32>, Option<f32>, f32, Option<(Vec<(u32, u32)>, bool)>, Option<Box<vizamba_audio::track::VocalTrack>>, bool, Option<smart::Edges>),
    TrackReady(u64, Option<Box<vizamba_audio::track::VocalTrack>>),
    Aligned(u64, Vec<vizamba_audio::align::LineOut>, Vec<f32>, f32, u64),
    ToggleVizambaKaraoke,
    Volume(f32),
    Navigate(Nav),
    Noop,
    Devices(devices_view::Msg),
    Cast(cast_view::Msg),
    ToggleLyrics,
    ToggleLyricsFull,
    /// The wheel over the lyrics (pixels; positive is up).
    LyricsWheel(f32),
    /// Follow the song again.
    LyricsSync,
    /// The pointer entered (true) or left (false) a lyric line.
    LyricHover(usize, bool),
    LyricsOptions(bool),
    CloseLyricsOptions,
    SetLyricSize(usize),
    SetLyricGap(usize),
    SetLyricLineHeight(usize),
    ToggleLyricBold,
    ToggleLyricJumpPlays,
    ToggleLyricKaraoke,
    ResetLyricOptions,
    SetAvoidPlay(usize),
    ToggleChangelog,
    SearchToggle(SearchBox),
    OpenAll(AllKind),
    DismissNotice,
    /// Sync the library for the suggested song the notice is about, and follow it in the notice.
    SyncForSuggestion,
    /// The server's answer about a suggested song that is not in the library copy (`Ok(None)`: it is not on the server).
    SuggestedSong(String, Result<Option<Song>, String>),
    HoverSong(Option<String>),
    HoverSongOff(String),
    HoverPlaylist(Option<(String, String)>),
    /// The pointer is on pinned row `i` of the sidebar (or left it): where a dragged pin would land.
    HoverPin(Option<usize>),
    /// Show all pinned things, or the first few.
    TogglePins,
    HoverPins(bool),
    PinAlbumOf(String),
    GlobalPress,
    CopyErrorLog,
    ToggleLyricsIndex,
    FocusSearch,
    LyricsIndexLoaded(vizamba_storage::LyricsIndex, Vec<(String, u64, bool)>),
    LyricsFetched(String, Option<vizamba_storage::IndexedLyrics>),
    PlayLyricHit(Box<Song>, Option<i64>),
    ToggleBarMore,
    CloseBarMore,
    ToggleRemaining,
    ChooseLocalFolder,
    LocalFolderPicked(Option<std::path::PathBuf>),
    LocalScanned(std::path::PathBuf, bool, Result<Vec<LocalFile>, ScanError>),
    PlayLocal(usize),
    ShuffleLocal,
    RescanLocal,
    MoreLocal,
    MoreDownloaded,
    SetupLater,
    ToggleIncludeLocal,
    ToggleLocalLabel,
    ToggleDesktopEntry,
    DesktopSynced(bool, Result<bool, String>),
    GenerateArtistInfo,
    ArtistInfoFetched(String, String, Result<online::Fetched, String>, bool),
    ToggleOnline(online::Source),
    OnlineLyrics(u64, String, Result<Option<vizamba_core::subsonic::Lyrics>, String>),
    ClearOnlineLyrics,
    Fill(fill_view::Msg),
    Support(support::Msg),
    Mixes(mixes_view::Msg),
    Discover(discover_view::Msg),
    Radio(radio_view::Msg),
    AnimCover(animcover_view::Msg),
    Reach(reach_view::Msg),
    Smart(smart_view::Msg),
    PartySync(party_engine::Msg),
    RemoveSongLyrics,
    BringBackSongLyrics,
    LeaveLook(bool),
    OpenOnlineSettings,
    EditArtistInfo,
    ArtistEditAction(iced::widget::text_editor::Action),
    SaveArtistInfo,
    /// A link was pressed: the warning asks first (`Dialog::ExternalLink`).
    OpenUrl(String),
    /// OPEN on the warning: the browser gets the address.
    OpenUrlNow(String),
    EqToggle,
    EqBand(usize, f32),
    EqProfile(equalizer::ProfileName),
    OpenSaveEq,
    SaveEq,
    DeleteEqProfile,
    SetVisualizer(viz::Kind),
    StartSplit(Item),
    SwapStack(Item),
    Unstack(Item),
    ToggleChangelogVersion(usize),
    SetAvoidRemove(usize),
    ToggleAvoidSearch,
    ToggleAvoidSearchNote,
    OpenAvoidedSettings,
    OpenServerSettings,
    OpenActivitySettings,
    AvoidedFilter(String),
    NoticeHover(bool),
    UndoNotice,
    QueueThumbPress,
    AddToQueue(Box<Song>),
    /// Put a song right after the one that plays.
    PlayNext(Box<Song>),
    /// Give a song 1 to 5 stars (0 takes the rating away).
    SetRating(String, u8),
    /// The server's answer to a rating: the song, the rating that was sent, and the one to go back to if it refused.
    RatingSaved(String, u8, u8, Result<(), String>),
    ChoiceFirst,
    ChoiceSecond,
    ToggleFullQueue,
    /// Full screen: the visualizer in place of the lyrics, or the lyrics again.
    ToggleFullViz,
    MoveFullQueue,
    PlayQueueAt(usize),
    MiniResized(Size),
    FullQueueScrolled(f32),
    FullQueueSync,
    FullQueuePress(usize),
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleAutoScale,
    ToggleAvoid(avoid::Item),
    QueueSync,
    QueueHistory(bool),
    ToggleMiniLyrics,
    MiniClosed,
    MiniDrag,
    MiniMinimize,
    MiniEdge(iced::window::Direction),
    /// Click on a lyric line: go to its time.
    LyricSeek(usize),
    ToggleEdit,
    Grab(Item),
    CursorMoved(Point),
    Released,
    #[allow(dead_code)] // only the fact of a resize counts; the size is asked again (see `SizeAt`)
    Resized(Size),
    Escape,
    StartResize(Item),
    StartBarSpan(Dir),
    BarEat(Dir),
    BarShrink(Dir),
    ApplyEdit,
    OpenPopup(Popup),
    ClosePopup,
    QueuePress,
    QueueWheel(f32),
    ToggleShuffle,
    CycleRepeat,
    ToggleKeepPlayingOnDeviceLoss,
    SettingsCategory(SettingsCategory),
    Prefs(prefs_view::Msg),
    Theme(themes_view::Msg),
    Upkeep(upkeep_view::Msg),
    /// The pointer went down on the volume icon: a click mutes, a hold boosts.
    VolumeIconDown,
    KeyringSaved(std::result::Result<(), String>),
    CacheSize(u64),
    /// A sync the settings asked for (quiet), against the button's (it says when it is done).
    SyncLibraryAuto,
    SetLibrarySync(usize),
    SetLanguage(i18n::Language),
    ClearCache,
    CacheCleared(u64),
    /// Look for a newer version (true: the user asked, so say what was found).
    CheckUpdate(bool),
    /// (asked by hand, the answer, and whether the error is only GitHub's limit on checks)
    UpdateChecked(bool, std::result::Result<Option<update::Release>, String>, bool),
    DownloadUpdate,
    /// Stop the download of an update that is running.
    CancelUpdate,
    UpdateDownloaded(update::Release, bool, std::result::Result<std::path::PathBuf, String>),
    RestartToUpdate,
    HideUpdateBox,
    UpdateInstalled(std::result::Result<(), String>),
    ToggleAutoUpdate,
    OpenSongInfoFor(Box<Song>),
    OpenQueueSongInfo(usize),
    StartKeyCapture(Action, Option<usize>),
    CancelKeyCapture,
    RemoveKey(Action, usize),
    ResetKeys,
    ShowKeyConflict(Action),
    DismissKeyConflict,
    OpenShortcutSettings,
    /// Keep a single song offline, or let it go.
    ToggleOfflineSong(Box<Song>),
    PlayArtistFrom(usize),
    ShuffleArtist,
    /// The wheel over the volume control: the change to make (positive is up).
    VolumeWheel(f32),
    /// Star or unstar a song of any list (the song menus).
    ToggleFavouriteOf(String),
    VolumeIconHover(bool),
    OpenFavouritesPage,
    /// First answer from the server: a status line and the newest albums.
    ServerReady(std::result::Result<(String, AlbumPage), String>),
    /// Play an album from its first song.
    OpenAlbum(String),
    /// Open the album page.
    OpenAlbumPage(String),
    AlbumPageLoaded(u64, std::result::Result<AlbumDetail, String>),
    /// Play the open album from this song.
    PlayAlbumFrom(usize),
    /// Open the playlist page.
    OpenPlaylistPage(String),
    PlaylistPageLoaded(u64, std::result::Result<(Playlist, Vec<Song>), String>),
    PlaylistFilter(String),
    /// A playlist changed on the server: its new contents.
    PlaylistRefreshed(Playlist, Vec<Song>),
    /// Open or close the playlist search field.
    /// Open or close a search box (closing empties it).
    /// The icon inside a search box: empties it, or closes it when it is already empty.
    SearchClear(SearchBox),
    AlbumsFilter(String),
    AlbumFilter(String),
    /// Play the open playlist from this song (an index into all its songs).
    PlayPlaylistFrom(usize),
    OpenPlaylistImage(String, String),
    PickImage,
    ImagePicked(Option<std::path::PathBuf>),
    UploadToggle(bool),
    ApplyImage,
    /// A picture was saved (and maybe sent): its bytes, and how the upload went.
    PlaylistImageApplied(String, std::result::Result<Vec<u8>, String>, Option<std::result::Result<(), String>>),
    RemoveImage(String),
    PlaylistImageRemoved(String, std::result::Result<(), String>),
    /// The mouse's back and forward buttons.
    GoBack,
    GoForward,
    /// The middle button went down: start or stop auto-scroll.
    MiddlePress,
    /// A click (outside everything) while auto-scrolling: it only stops the scrolling.
    StopAutoscroll,
    VolumeHover(bool),
    VolumeEdit,
    VolumeEditInput(String),
    VolumeEditDone,
    VolumeEditCancel,
    GapSlider(f32),
    GapInput(String),
    GapSubmit,
    SetFade(usize),
    SetOverlap(usize),
    /// The slider is being dragged (its level stays shown wherever the pointer is) / was let go.
    VolumeDrag(f32),
    VolumeDone,
    /// The refresh with this number finished.
    HomeLoaded(u64, home::HomeData),
    /// The newest albums of the server at this address.
    NewestLoaded(String, Result<AlbumPage, String>),
    RecentAllLoaded(String, Result<AlbumPage, String>),
    FrequentLoaded(String, std::result::Result<Vec<Album>, String>),
    PlayCounted,
    CarouselStep(home::Carousel, i32),
    HomeView(home_view::Msg),
    /// The pointer went down on a carousel item (what a click would do is carried along).
    CarouselPress(home::Carousel, Box<Message>),
    /// Right click on a Home section.
    HomeMenu(home::HomeSection),
    CloseHomeMenu,
    HomeFocus,
    HomeFocusDone,
    HomeDelete(home::HomeSection),
    /// Put the Home sections back as they were at the start.
    HomeReset,
    HomeRestore(home::HomeSection),
    HomePin(home::HomeSection),
    HomeGrab(home::HomeSection),
    HomeOver(usize),
    LibraryLoaded(std::result::Result<Arc<LibrarySnapshot>, String>),
    /// The saved library, read for the server at this address (an answer for a server left meanwhile is dropped).
    /// The library read again from this computer (`load_library`), for the server address it was read under.
    LibraryReread(String, std::result::Result<Arc<LibrarySnapshot>, String>),
    LibraryLoadedFor(String, std::result::Result<Arc<LibrarySnapshot>, String>),
    /// How far the library sync is (its words and the title bar's line follow it).
    /// The error of a sync that failed, as the library gave it: for the details of its notice.
    SyncDetail(u64, String),
    SyncProgress(vizamba_core::sync::Progress),
    /// A sync is done: the number it was started with, and what it made.
    SyncFinished(u64, Result<std::sync::Arc<LibrarySnapshot>, String>),
    /// A cover picture arrived (or could not be had).
    CoverLoaded(String, Option<Vec<u8>>),
    /// An artist has neither a real picture on the server nor a fetched one.
    NoArtistPicture(String),
    BackdropLoaded(String, Option<BackdropPixels>),
    /// A cover at the size full screen shows it.
    FullCover(String, iced::widget::image::Handle),
    SyncLibrary,
    ShowArtist(String, String),
    ShowGenre(Option<String>),
    MoreArtists,
    MoreAlbums,
    MoreSongs,
    MoreFound,
    PlaySong(Box<Song>),
    AlbumLoaded(u64, std::result::Result<AlbumDetail, String>),
    /// A song finished downloading (or failed).
    Downloaded(String, std::result::Result<(), String>),
    /// Reporting a finished play failed (no network?): try again later.
    ScrobbleFailed(Arc<Client>, String, i64, String),
    /// A play reached the server (also takes it off the saved list).
    ScrobbleSent(Arc<Client>, String, i64),
    /// What happened to the last report to the server, shown on the page.
    ScrobbleInfo(Option<String>),
    ToggleShareActivity,
    ActivityLoaded(String, Result<Vec<vizamba_core::subsonic::NowPlaying>, String>),
    ActivityServiceLoaded(String, Result<Vec<vizamba_core::activity::Entry>, String>),
    ActivityPushed(Result<(), String>),
    ActivityServiceInput(String),
    ToggleOnlyFollowing,
    ActivityServiceTested(Result<usize, String>),
    ShowUser(String),
    UserProfileLoaded(String, Result<vizamba_core::activity::Profile, String>),
    UserAvatarLoaded(String, Option<Vec<u8>>, bool),
    OpenPeople(People),
    ProfileTab(ProfileTab),
    /// The server's picture, fetched while the activity service could not be asked.
    AvatarStandIn(String, Option<Vec<u8>>),
    FieldMenu(Field),
    FieldCopy(Field),
    FieldCut(Field),
    FieldPaste(Field),
    FieldPasted(Field, Option<String>),
    FieldSelectAll(Field),
    TabChecked(bool, bool),
    SettingsSearch(String),
    SettingsSearchOpen,
    SettingsSearchClear,
    /// A result of the settings search, by its place in the list.
    SettingsFound(usize),
    /// An arrow key over the settings, with the field that had the keyboard.
    ArrowChecked(String, bool, Option<iced::widget::Id>),
    ChooseProfilePicture,
    PictureEdit(avatar_edit::Msg),
    ProfilePicturePicked(Option<std::path::PathBuf>),
    RemoveProfilePicture,
    ToggleChat,
    /// The floating widget shortcut: open or shrink its popup, its options, choose its widget or popup size, hide it or show it again.
    DockToggle,
    DockPress,
    DockOptions,
    DockPick(Item),
    DockSize(usize),
    DockBg(usize),
    DockAutoHide,
    DockCloseOnClick,
    DockHide,
    /// The wrapper around the page found a new place for the shortcut to slide to (nothing to do: it wakes the animation).
    DockProbed,
    ToggleDock,
    /// Something typed in KRunner and chosen there.
    KRunner(krunner::Command),
    PartyLoaded(std::result::Result<vizamba_core::activity::PartyState, String>),
    PartyInviteUser(String),
    PartyAccept(u64),
    /// Leave without asking (after the question, or when disconnecting).
    PartyLeaveNow,
    PartyDecline(u64),
    PartyLeave,
    PartyMakeDj(String),
    PartyRemove(String),
    PartyMemberMenu(String),
    PartyDone(std::result::Result<(), String>),
    TogglePartyPick,
    ClosePartyPick,
    /// A short sound for something a background task finished.
    FollowUser(String, bool),
    BlockUser(String, bool),
    SocialLoaded(Result<(vizamba_core::activity::Follows, Vec<String>, Vec<vizamba_core::activity::ReactionReceived>), String>),
    SocialDone(Result<(), String>),
    /// The service's answer to the "Online activity" switch.
    SharingTold(vizamba_core::activity::ShareTicket, Result<(), String>),
    OpenReact(String, String),
    CloseReact,
    React(vizamba_core::activity::Reaction),
    ActivityRowMenu(String, Box<Song>),
    OpenSuggest(SuggestItem),
    SuggestTo(String),
    CloseSuggest,
    ChatSent(std::result::Result<(), String>, Option<String>),
    OpenEmojiPick(EmojiTarget, Point),
    CloseEmojiPick,
    ToggleNotes,
    CloseNotes,
    ClearNotes,
    EmojiSearch(String),
    EmojiGroup(usize),
    EmojiPicked(String),
    ChatLoaded(Result<Vec<vizamba_core::activity::ChatMessage>, String>),
    ApplyActivityService,
    AvatarLoaded(String, Option<Vec<u8>>),
    /// The desktop asked for something (media key, MPRIS client).
    Media(souvlaki::MediaControlEvent),
    Tray(tray::TrayEvent),
    /// The favourites and playlists the server has.
    Collections(std::result::Result<(Vec<Song>, Vec<Playlist>), String>),
    /// Keep an album offline, or let it go (album id, name).
    ToggleOffline(String, String),
    TogglePin(sm::PinKind, String, String),
    OpenPin(sm::Pin),
    OfflineAlbumLoaded(std::result::Result<AlbumDetail, String>),
    ToggleFavourite,
    PageScrolled(f32),
    /// The wheel was turned over a part of the page outside its scroll: move the page this far down.
    PageWheel(f32),
    ThumbButton(thumbbar::Button),
    #[cfg_attr(not(windows), allow(dead_code))]
    WindowHandle(isize),
    OpenAddToPlaylist(String, String),
    /// An add (playlist id, song id) has been answered by the server.
    AddFinished(String, String),
    /// Undo or redo the last layout change (Edit Mode).
    Undo,
    Redo,
    /// A choice in a right-click menu: the menu closes, then this happens.
    MenuChoose(Box<Message>),
    /// The window's own title bar: drag, minimize, maximize, edge resize, the setting.
    TitleDrag,
    TitleMinimize,
    ToggleOnTop,
    /// KDE's answer to a keep-above request: the state asked for, and whether it was done.
    KeepAboveDone(bool, bool),
    TitlePress,
    TitleMove,
    TitleRelease,
    TitleMaximize,
    Maximized(bool),
    /// The window's size and the scale it was measured at.
    SizeAt(Size, f32),
    ResizeEdge(iced::window::Direction),
    ToggleCustomTitle,
    /// Right click on a panel in Edit Mode.
    PanelMenu(Item),
    ClosePanelMenu,
    PanelPin(Item),
    /// Open the details of the song that is playing; the audio facts arrive once read.
    OpenSongInfo,
    SongInfoLoaded(u64, Vec<(String, String)>),
    /// Right click on a song of the open playlist (its position in the playlist).
    SongMenu(SongRef),
    CloseSongMenu,
    LinkMenu(Vec<menu::Item<Message>>),
    CloseLinkMenu,
    QueueRightPress,
    /// Try a queue entry that could not be played again (and play it).
    RetryEntry(u64),
    RemoveFromQueue(u64),
    /// Take every song out of the queue (with Undo).
    ClearQueue,
    /// Take the song at this position out of the open playlist.
    RemoveFromPlaylist(usize),
    /// Take out every repeat of a song in the open playlist.
    RemoveDuplicates,
    /// Add the song to the playlist: (playlist id, song id, playlist name).
    AddToPlaylist(String, String, String),
    OpenNewPlaylist(Option<String>),
    DialogInput(String),
    CreatePlaylist,
    AskDeletePlaylist(String, String),
    ConfirmDeletePlaylist(String),
    CloseDialog,
    OpenPhoneQr,
    OpenPhoneLogin,
    AskPhoneService,
    PhoneServiceEntered,
    PhoneLoginArrived(std::result::Result<Vec<u8>, PairWait>),
    UsePhoneLogin,
    TogglePhoneQrActivity,
    /// The playlists after a change: the new list (or the error) and a note about it.
    PlaylistsChanged(std::result::Result<Vec<Playlist>, String>, String),
    PlaylistsChangedUndo(Vec<Playlist>, String, Box<UndoAction>),
    /// The server deleted this playlist: only now its page closes and its pin goes.
    PlaylistDeleted(String, Vec<Playlist>, Box<UndoAction>),
    LyricsLoaded(u64, std::result::Result<Option<Lyrics>, String>),
    /// After changing a favourite the server was asked what it now has: (song, wanted, answer).
    FavouriteChecked(String, bool, std::result::Result<bool, String>),
    PlayFavourites,
    OpenPlaylist(String),
    /// Songs to play in order (a playlist or the favourites).
    PlaySongs(u64, std::result::Result<Vec<Song>, String>),
    /// Songs to play in a random order (capped, so a huge library does not fill the queue).
    PlayShuffled(u64, std::result::Result<Vec<Song>, String>),
    ShuffleAlbum(String),
    ShufflePlaylist(String),
    /// What a suggested album, playlist or artist card offers: play or shuffle it (id, name, shuffled).
    GroupPlay(GroupKind, String, String, bool),
    /// Put a suggested album or playlist at the end of the queue.
    GroupQueue(GroupKind, String),
    /// The songs of a group on their way to the end of the queue.
    QueueSongs(std::result::Result<Vec<Song>, String>),
    ShuffleFavourites,
    ShuffleLibrary,
    /// Surprise me: one random album of the library, in its order.
    SurpriseAlbum,
    /// The Home "most played songs" actions.
    PlayTopSongs,
    ShuffleTopSongs,
    DownloadTopSongs,
    SearchInput(String),
    /// The answer to a search (with the text it was for: late answers to old text are dropped).
    /// The words searched for, whether every match was asked for (SHOW ALL), and what was found.
    SearchResults(String, bool, std::result::Result<SearchResult, String>),
    FormUrl(String),
    FormKind(KindChoice),
    FormUser(String),
    FormPass(String),
    /// Connect with what is in the form.
    Connect,
    /// The server answered the test: the client, address, user and password to remember.
    Connected(std::result::Result<(String, Arc<Client>, String, String, credentials::Secret), Refused>),
    Disconnect,
    /// Open the question before disconnecting.
    AskDisconnect,
    ToggleDisconnectKeep,
    ToggleCloseToTray,
    TogglePet,
    Pet(pets_view::PetChoice),
    PetOwnPicked(Option<std::path::PathBuf>),
    PetOwnRead(Result<Vec<u8>, vizamba_core::safefile::Refused>),
    ScreenScale(f32),
    ToggleStopAfter,
    ChooseCacheDir,
    CacheDirPicked(Option<std::path::PathBuf>),
    CacheMoved(std::path::PathBuf, Result<(), String>),
    OutputsSeen(vizamba_audio::Seen),
    /// Send Vizamba's sound to this output (the output button and Settings > Playback > Outputs).
    PickOutput(String),
    /// The system's outputs, looked at right after the one in use was lost.
    LostOutputSeen(vizamba_audio::Seen),
    /// Move the background gradient a little.
    /// The window's close button was pressed.
    CloseRequested,
    /// The tray hint was read: go to the tray.
    TrayHintClose,
    ToggleGroup(usize),
    Delete(Item),
    AddWidget(Item),
    ResetLayout,
    /// A key press nobody else handled: normalised key name and held modifiers.
    Key(String, Mods, bool),
    KeyUp(String),
    FocusLost,
    ToggleEat(Item),
}

impl App {
    fn update_inner(&mut self, msg: Message) {
        // A newer wish to play something outdates a song list still on its way from the server.
        if asks_for_a_new_queue(&msg) {
            self.play_request += 1;
        }
        let page = self.page_state();
        self.route(msg);
        if self.page_state() != page {
            self.left_page();
        }
    }

    fn route(&mut self, msg: Message) {
        if self.follows_dj() && !self.party_driving && takes_the_player(&msg) {
            // With the shared state, Play and Pause are the listener's own: pause here, or rejoin where the DJ is.
            if matches!(msg, Message::TogglePause) && self.party_pause_here() {
                return;
            }
            // A song for the queue goes to the DJ, as far as the DJ allows (added, or suggested).
            if let (Message::AddToQueue(song) | Message::PlayNext(song), Some(_)) = (&msg, self.party_level()) {
                let song = song.clone();
                return self.update_inner(Message::PartySync(party_engine::Msg::AddToDj(song)));
            }
            // Play, when this player was stopped from outside (headphones pulled out), joins the DJ again.
            if matches!(msg, Message::TogglePause) && self.can_rejoin() {
                self.party_key = None;
                self.party_sync();
            } else {
                self.tell_dj_drives();
            }
            return;
        }
        // These change the layout under the overflow menu (what is hidden may change): it closes first.
        if matches!(msg, Message::ToggleLyrics | Message::ToggleMiniLyrics | Message::ToggleLyricsFull) {
            self.bar_more = None;
        }
        if matches!(
            msg,
            Message::ShowArtist(..)
                | Message::ShowGenre(..)
                | Message::OpenAlbumPage(..)
                | Message::OpenPlaylistPage(..)
                | Message::OpenFavouritesPage
                | Message::OpenPin(..)
                | Message::OpenShortcutSettings
                | Message::Navigate(..)
        ) {
            self.reveal_main();
        }
        match msg {
            m @ (Message::Tick | Message::Frame(..)) => self.on_clock(m),
            m @ (Message::TogglePause | Message::Next | Message::Previous | Message::QueueThumbPress
                | Message::AddToQueue(..) | Message::PlayNext(..) | Message::SetRating(..) | Message::RatingSaved(..)
                | Message::QueuePress | Message::QueueWheel(..) | Message::QueueSync | Message::QueueHistory(..)
                | Message::ToggleShuffle | Message::AlbumLoaded(..) | Message::PlaySongs(..) | Message::PlayShuffled(..)
                | Message::GroupPlay(..) | Message::GroupQueue(..) | Message::QueueSongs(..) | Message::ShuffleAlbum(..)
                | Message::ShufflePlaylist(..) | Message::ShuffleFavourites | Message::ShuffleLibrary
                | Message::SurpriseAlbum | Message::PlayTopSongs | Message::ShuffleTopSongs | Message::DownloadTopSongs
                | Message::RemoveFromQueue(..) | Message::ClearQueue | Message::RetryEntry(..) | Message::QueueRightPress
                | Message::ToggleStopAfter | Message::ToggleRemaining | Message::ThumbButton(..) | Message::Media(..)
                | Message::CycleRepeat) => self.on_player(m),
            m @ (Message::VolumeHover(..) | Message::VolumeDrag(..) | Message::VolumeDone | Message::ScrubHover(..)
                | Message::LogoHover(..) | Message::ScrubMove(..) | Message::ScrubPress | Message::SeekRelease
                | Message::Volume(..) | Message::VolumeWheel(..) | Message::VolumeIconHover(..)
                | Message::VolumeIconDown) => self.on_sliders(m),
            m @ (Message::ServerReady(..) | Message::LibraryLoadedFor(..) | Message::LibraryReread(..)
                | Message::LibraryLoaded(..) | Message::SyncForSuggestion | Message::SuggestedSong(..)
                | Message::SyncProgress(..) | Message::SyncDetail(..) | Message::SyncFinished(..) | Message::CoverLoaded(..)
                | Message::NoArtistPicture(..) | Message::BackdropLoaded(..) | Message::FullCover(..) | Message::SyncLibrary
                | Message::SyncLibraryAuto | Message::SetLanguage(..) | Message::SetLibrarySync(..)
                | Message::MoreArtists | Message::MoreAlbums | Message::MoreSongs | Message::MoreFound | Message::Collections(..)
                | Message::Downloaded(..) | Message::ScrobbleFailed(..) | Message::ScrobbleSent(..)
                | Message::ScrobbleInfo(..) | Message::ToggleLyricsIndex | Message::FocusSearch | Message::OpenAll(..)
                | Message::ToggleChangelog | Message::LyricsIndexLoaded(..) | Message::LyricsFetched(..)
                | Message::PlayLyricHit(..) | Message::ChooseLocalFolder | Message::LocalFolderPicked(..)
                | Message::RescanLocal | Message::LocalScanned(..) | Message::MoreLocal | Message::MoreDownloaded
                | Message::PlayLocal(..) | Message::ShuffleLocal | Message::SetupLater
                | Message::ToggleChangelogVersion(..)) => self.on_library(m),
            m @ (Message::SearchInput(..) | Message::SearchResults(..) | Message::FormUrl(..) | Message::FormKind(..)
                | Message::FormUser(..) | Message::FormPass(..) | Message::Connect | Message::Connected(..)
                | Message::KeyringSaved(..) | Message::AskDisconnect | Message::ToggleDisconnectKeep
                | Message::Disconnect) => self.on_connect(m),
            m @ (Message::ShowGenre(..) | Message::ShowArtist(..) | Message::PlayArtistFrom(..) | Message::ShuffleArtist
                | Message::PlaySong(..) | Message::OpenAlbum(..) | Message::OpenAlbumPage(..)
                | Message::AlbumPageLoaded(..) | Message::OpenFavouritesPage | Message::OpenPlaylistPage(..)
                | Message::PlaylistPageLoaded(..) | Message::PlaylistFilter(..) | Message::PlaylistRefreshed(..)
                | Message::SearchToggle(..) | Message::SearchClear(..) | Message::OpenSongInfo
                | Message::OpenQueueSongInfo(..) | Message::OpenSongInfoFor(..) | Message::SongInfoLoaded(..)
                | Message::AlbumFilter(..) | Message::AlbumsFilter(..) | Message::PageScrolled(..) | Message::PageWheel(..) | Message::GoBack
                | Message::GoForward | Message::StopAutoscroll | Message::MiddlePress | Message::PlayAlbumFrom(..)
                | Message::Navigate(..)) => self.on_pages(m),
            m @ (Message::OpenPin(..) | Message::HomeLoaded(..) | Message::NewestLoaded(..)
                | Message::RecentAllLoaded(..) | Message::FrequentLoaded(..) | Message::PlayCounted
                | Message::HomeView(..) | Message::CarouselStep(..) | Message::CarouselPress(..) | Message::HomeMenu(..)
                | Message::CloseHomeMenu | Message::HomeFocus | Message::HomeFocusDone | Message::HomeReset
                | Message::HomeDelete(..) | Message::HomeRestore(..) | Message::HomePin(..) | Message::HomeGrab(..)
                | Message::HomeOver(..) | Message::TogglePin(..) | Message::ToggleOffline(..)
                | Message::ToggleOfflineSong(..) | Message::OfflineAlbumLoaded(..)) => self.on_home(m),
            m @ (Message::PlayPlaylistFrom(..) | Message::OpenPlaylistImage(..) | Message::PickImage
                | Message::ImagePicked(..) | Message::UploadToggle(..) | Message::ApplyImage
                | Message::PlaylistImageApplied(..) | Message::RemoveImage(..) | Message::PlaylistImageRemoved(..)
                | Message::OpenAddToPlaylist(..) | Message::SongMenu(..) | Message::CloseSongMenu
                | Message::LinkMenu(..) | Message::CloseLinkMenu | Message::RemoveFromPlaylist(..)
                | Message::RemoveDuplicates | Message::OpenNewPlaylist(..) | Message::DialogInput(..)
                | Message::CloseDialog | Message::OpenPhoneQr | Message::AskPhoneService | Message::PhoneServiceEntered
                | Message::OpenPhoneLogin | Message::PhoneLoginArrived(..) | Message::UsePhoneLogin
                | Message::TogglePhoneQrActivity | Message::AddFinished(..) | Message::AskDeletePlaylist(..)
                | Message::AddToPlaylist(..) | Message::CreatePlaylist | Message::ConfirmDeletePlaylist(..)
                | Message::PlaylistDeleted(..) | Message::PlaylistsChangedUndo(..) | Message::PlaylistsChanged(..)
                | Message::ToggleFavourite | Message::ToggleFavouriteOf(..) | Message::FavouriteChecked(..)
                | Message::PlayFavourites | Message::OpenPlaylist(..)) => self.on_playlists(m),
            m @ (Message::ToggleCloseToTray | Message::TitleDrag | Message::ToggleOnTop | Message::KeepAboveDone(..)
                | Message::TitlePress | Message::TitleRelease | Message::TitleMove | Message::TitleMinimize
                | Message::TitleMaximize | Message::Maximized(..) | Message::ResizeEdge(..) | Message::ToggleCustomTitle
                | Message::DesktopSynced(..) | Message::ToggleDesktopEntry
                | Message::TogglePet | Message::Pet(..) | Message::PetOwnPicked(..) | Message::PetOwnRead(..)
                | Message::ScreenScale(..) | Message::Tray(..) | Message::CloseRequested | Message::TrayHintClose | Message::WindowHandle(..)) => self.on_window(m),
            m @ (Message::ToggleFullViz | Message::ToggleFullQueue | Message::MoveFullQueue | Message::PlayQueueAt(..)
                | Message::MiniResized(..) | Message::FullQueueScrolled(..) | Message::FullQueuePress(..)
                | Message::FullQueueSync | Message::ToggleMiniLyrics | Message::MiniDrag | Message::MiniMinimize
                | Message::MiniEdge(..) | Message::MiniClosed | Message::ZoomIn | Message::ZoomOut | Message::ZoomReset
                | Message::ToggleIncludeLocal | Message::ToggleLocalLabel
                | Message::ToggleAutoScale) => self.on_full_screen(m),
            m @ (Message::LostOutputSeen(..) | Message::OutputsSeen(..) | Message::PickOutput(..)
                | Message::ChooseCacheDir | Message::CacheDirPicked(..) | Message::CacheMoved(..)
                | Message::SettingsCategory(..) | Message::Prefs(..) | Message::Theme(..) | Message::Upkeep(..)
                | Message::ToggleKeepPlayingOnDeviceLoss | Message::SetFade(..) | Message::SetOverlap(..)
                | Message::GapSlider(..) | Message::GapInput(..) | Message::GapSubmit | Message::VolumeEdit
                | Message::VolumeEditInput(..) | Message::VolumeEditDone | Message::VolumeEditCancel) => self.on_settings(m),
            m @ (Message::EqToggle | Message::EqBand(..) | Message::EqProfile(..) | Message::OpenSaveEq
                | Message::SaveEq | Message::DeleteEqProfile | Message::OpenUrl(..) | Message::OpenUrlNow(..)
                | Message::GenerateArtistInfo | Message::ArtistInfoFetched(..) | Message::ToggleOnline(..)
                | Message::OpenOnlineSettings | Message::LeaveLook(..) | Message::RemoveSongLyrics
                | Message::BringBackSongLyrics | Message::Fill(..) | Message::Mixes(..) | Message::Discover(..)
                | Message::Radio(..) | Message::AnimCover(..) | Message::Reach(..) | Message::Smart(..)
                | Message::PartySync(..)) => self.on_online(m),
            Message::Support(m) => self.support_update(m),
            m @ (Message::CacheSize(..) | Message::ClearCache | Message::CacheCleared(..) | Message::ToggleAutoUpdate
                | Message::CheckUpdate(..) | Message::UpdateChecked(..) | Message::DownloadUpdate | Message::CancelUpdate
                | Message::UpdateDownloaded(..) | Message::RestartToUpdate | Message::HideUpdateBox
                | Message::UpdateInstalled(..)) => self.on_upkeep(m),
            m @ (Message::LyricsLoaded(..) | Message::Aligned(..) | Message::ToggleVizambaKaraoke
                | Message::TrackReady(..) | Message::Analysed(..) | Message::ToggleLyrics | Message::ToggleLyricsFull
                | Message::LyricsWheel(..) | Message::LyricsSync | Message::LyricHover(..) | Message::LyricsOptions(..)
                | Message::CloseLyricsOptions | Message::ToggleBarMore | Message::CloseBarMore | Message::SetLyricSize(..)
                | Message::SetLyricGap(..) | Message::SetLyricLineHeight(..) | Message::ToggleLyricBold
                | Message::ToggleLyricJumpPlays | Message::ToggleLyricKaraoke | Message::ClearOnlineLyrics
                | Message::OnlineLyrics(..) | Message::LyricSeek(..)) => self.on_lyrics(m),
            m @ (Message::DismissNotice | Message::ToggleShareActivity | Message::ActivityLoaded(..)
                | Message::ActivityServiceLoaded(..) | Message::ActivityPushed(..) | Message::ActivityServiceInput(..)
                | Message::ToggleOnlyFollowing | Message::FollowUser(..) | Message::BlockUser(..)
                | Message::SocialDone(..) | Message::SharingTold(..) | Message::SocialLoaded(..) | Message::OpenReact(..) | Message::CloseReact
                | Message::React(..) | Message::ActivityRowMenu(..)
                | Message::OpenSuggest(..) | Message::CloseSuggest | Message::SuggestTo(..) | Message::ChatSent(..)
               
                | Message::OpenEmojiPick(..) | Message::CloseEmojiPick | Message::ToggleNotes
                | Message::CloseNotes | Message::ClearNotes | Message::EmojiSearch(..) | Message::EmojiGroup(..)
                | Message::EmojiPicked(..) | Message::ChatLoaded(..) | Message::PartyLoaded(..)
                | Message::PartyDone(..) | Message::TogglePartyPick | Message::ClosePartyPick
                | Message::PartyInviteUser(..) | Message::PartyAccept(..) | Message::PartyDecline(..)
                | Message::PartyLeave | Message::PartyLeaveNow | Message::PartyMakeDj(..) | Message::PartyRemove(..)
                | Message::PartyMemberMenu(..)) => self.on_social(m),
            m @ (Message::ApplyActivityService | Message::ActivityServiceTested(..) | Message::ShowUser(..)
                | Message::OpenPeople(..) | Message::ProfileTab(..) | Message::UserProfileLoaded(..) | Message::AvatarStandIn(..)
                | Message::UserAvatarLoaded(..) | Message::ChooseProfilePicture | Message::ProfilePicturePicked(..)
                | Message::PictureEdit(..) | Message::RemoveProfilePicture
                | Message::ToggleChat) => self.on_people(m),
            m @ (Message::DockToggle | Message::DockPress | Message::DockOptions | Message::DockPick(..)
                | Message::DockSize(..) | Message::DockBg(..) | Message::DockAutoHide | Message::DockCloseOnClick
                | Message::DockProbed | Message::DockHide | Message::ToggleDock | Message::KRunner(..)
               
                | Message::AvatarLoaded(..)) => self.on_dock(m),
            m @ (Message::Noop | Message::Devices(..) | Message::Cast(..) | Message::StartSplit(..)
                | Message::SwapStack(..) | Message::Unstack(..) | Message::SetVisualizer(..) | Message::ToggleEdit
                | Message::Grab(..) | Message::PanelMenu(..) | Message::ClosePanelMenu | Message::Undo | Message::Redo
                | Message::MenuChoose(..) | Message::PanelPin(..) | Message::ToggleEat(..) | Message::StartBarSpan(..)
                | Message::OpenPopup(..) | Message::ClosePopup | Message::ToggleGroup(..) | Message::Delete(..)
                | Message::AddWidget(..) | Message::ResetLayout | Message::BarShrink(..) | Message::ApplyEdit
                | Message::BarEat(..) | Message::StartResize(..)) => self.on_edit(m),
            m @ (Message::EditArtistInfo | Message::ArtistEditAction(..) | Message::SaveArtistInfo
                | Message::CopyErrorLog | Message::HoverSong(..) | Message::HoverSongOff(..)
                | Message::HoverPlaylist(..) | Message::HoverPins(..) | Message::HoverPin(..) | Message::TogglePins
                | Message::PinAlbumOf(..) | Message::GlobalPress) => self.on_hover(m),
            m @ (Message::SetAvoidPlay(..) | Message::SetAvoidRemove(..) | Message::ToggleAvoidSearch
                | Message::ToggleAvoidSearchNote | Message::OpenAvoidedSettings | Message::OpenServerSettings
                | Message::OpenActivitySettings | Message::AvoidedFilter(..) | Message::UndoNotice
                | Message::NoticeHover(..) | Message::ChoiceFirst | Message::ChoiceSecond | Message::ToggleAvoid(..)
                | Message::ResetLyricOptions) => self.on_notices(m),
            m @ (Message::StartKeyCapture(..) | Message::CancelKeyCapture | Message::RemoveKey(..) | Message::ResetKeys
                | Message::ShowKeyConflict(..) | Message::DismissKeyConflict | Message::OpenShortcutSettings
                | Message::Key(..) | Message::ArrowChecked(..) | Message::SettingsSearch(..)
                | Message::SettingsSearchOpen | Message::SettingsSearchClear | Message::SettingsFound(..)
                | Message::TabChecked(..) | Message::FieldMenu(..) | Message::FieldCopy(..) | Message::FieldCut(..)
                | Message::FieldPaste(..) | Message::FieldPasted(..) | Message::FieldSelectAll(..) | Message::KeyUp(..)
                | Message::FocusLost) => self.on_keys(m),
            m @ (Message::CursorMoved(..) | Message::Released | Message::Resized(..) | Message::SizeAt(..)) => self.on_pointer(m),
            m @ Message::Escape => self.on_escape(m),
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        let hover_goal = if self.scrub_hover { 1.0 } else { 0.0 };
        let lyrics_shown = self.lyrics_open() || (self.lyrics_full && !self.full_viz) || self.mini_window.is_some();
        let singing = lyrics_shown && self.lyric_karaoke && !(self.paused || self.finished) && self.lyric_target() >= 0.0;
        let lyrics_moving = singing || (lyrics_shown && (self.lyric_p - self.lyric_target()).abs() > 0.002);
        // Frame-rate updates only while something is actually animating.
        let accent_moving = (self.accent.r - self.accent_target.r).abs() + (self.accent.g - self.accent_target.g).abs() + (self.accent.b - self.accent_target.b).abs() > 0.004;
        let carousels_moving = self.carousel_t.iter().any(|t| *t < 1.0) || self.autoscroll.is_some() || self.back_t != self.sub_page_open() as u8 as f32;
        let queue_gliding = self.qwheel_slide.is_some() || self.visualizer_running() || self.fq_drag.is_some() || self.qslide.is_some() || (self.queue_following() && (self.queue_follow_target() - self.qscroll).abs() > 0.5) || self.fq_anim.is_some() || self.fq_swap.is_some() || self.fq_open_t != self.fq_open_goal() || (self.lyric_blend < 1.0 && lyrics_shown);
        let animating = queue_gliding || (self.lyric_menu.is_some() && self.lyric_karaoke) || matches!(self.update, UpdateState::Downloading(..)) || self.popup_t < 1.0 || accent_moving || carousels_moving || self.home_drag.is_some() || self.home_anim.is_some() || self.hover_t != hover_goal || self.logo_t != self.logo_hover as u8 as f32 || self.fq_tab_t != self.fq_tab_goal() || self.dock_goal.is_some() || self.dock_fade != if self.dock_on_page() { 1.0 } else { 0.0 } || (!(self.dock_open && self.dock_available()) && ((self.dock_shift.x - self.dock_avoid.shift.get().x).abs() > 0.3 || (self.dock_shift.y - self.dock_avoid.shift.get().y).abs() > 0.3)) || self.dock_t != self.dock_hover_goal() || self.dock_hide_t != self.dock_hide_goal() || (self.animations && self.dock_open && now_ms().saturating_sub(self.dock_open_ms) < motion::ENTER.as_millis() as u64 + 50) || (self.animations && self.pin_notice.as_ref().is_some_and(|(_, _, at)| now_ms().saturating_sub(*at) < motion::ENTER.as_millis() as u64 + 50)) || lyrics_moving || self.drag.is_some() || self.anim.is_some() || self.qdrag.is_some() || self.qanim.is_some() || self.leaving.is_some() || self.leaving_notice.is_some() || self.leaving_update.is_some() || self.row_gap.is_some();
        Subscription::batch([
            iced::time::every(Duration::from_millis(100)).map(|_| Message::Tick),
            iced::event::listen_with(on_event),
            if animating { iced::window::frames().map(Message::Frame) } else { Subscription::none() },
            // A moving album cover asks for a frame twenty-five times a second, and only while it is on the open page.
            if self.anim_cover_running() { iced::time::every(ui::theme::motion::COVER_FRAME).map(|_| Message::AnimCover(animcover_view::Msg::Frame)) } else { Subscription::none() },
        ])
    }

    // ---- what the bar and queue show ----

    /// How many results a section of the search shows before SHOW ALL.
    const SEARCH_SECTION_ROWS: usize = 8;

    // ---- views ----

    // ---- the queue list ----


}

/// Whether `text` holds what was typed in a page's filter (`folded` by `textmatch::fold`): as the search matches, so
/// accents and the Turkish i do not hide anything.
fn holds(text: &str, folded: &str) -> bool {
    vizamba_storage::textmatch::fold(text).contains(folded)
}

/// An element that takes all the pointer input inside its bounds: nothing behind it reacts.
/// The lines around a match (the one before, the matching one, the one after; an empty line stands in at
/// the ends of the song, so the match is always the middle one), the match marked on the original text
/// and cut around it when too long.
fn build_snippet(lines: &[(i64, String)], line: usize, query: &vizamba_storage::textmatch::Query, max: usize, matches: usize) -> LyricSnippet {
    let text_of = |i: Option<usize>| i.and_then(|i| lines.get(i)).map_or("", |(_, t)| t.trim()).to_string();
    let (before, current, after) = (text_of(line.checked_sub(1)), text_of(Some(line)), text_of(Some(line + 1)));
    let folded = vizamba_storage::textmatch::fold_mapped(&current);
    let mut ranges = folded.find_all(&query.phrase);
    if ranges.is_empty() {
        for w in &query.words {
            ranges.extend(folded.find_all(w));
        }
    }
    ranges.sort_by_key(|r| r.start);
    // The matching line is cut around the match when it is too long, so the match is always in what shows.
    let (current, ranges) = clamp_snippet(current, ranges, max);
    LyricSnippet { before, after, line: current, ranges, matches }
}

/// Cut a snippet that is too long to the part around the first match, with an ellipsis at each cut
/// end, so the match is always in what the card shows. Ranges are character positions.
fn clamp_snippet(text: String, ranges: Vec<std::ops::Range<usize>>, max: usize) -> (String, Vec<std::ops::Range<usize>>) {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return (text, ranges);
    }
    let first = ranges.first().map_or(0, |r| r.start);
    let start = first.saturating_sub(max / 2).min(chars.len() - max);
    let end = start + max;
    let lead = if start > 0 { "… " } else { "" };
    let tail = if end < chars.len() { " …" } else { "" };
    let shifted = ranges
        .into_iter()
        .filter(|r| r.end > start && r.start < end)
        .map(|r| {
            let (a, b) = (r.start.max(start) - start, r.end.min(end) - start);
            (a + lead.chars().count())..(b + lead.chars().count())
        })
        .collect();
    (format!("{lead}{}{tail}", chars[start..end].iter().collect::<String>()), shifted)
}

/// A smooth ease in and out of 0 to 1.
fn ease3(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `card` under a sheet of `veil`: how a popup comes in. The sheet stays, clear, once it is in, so the card keeps its
/// place in the tree (a field would lose the keyboard, a list its scroll).
fn veiled<'a>(card: Element<'a, Message>, veil: Color, width: Length, height: Length) -> Element<'a, Message> {
    let cover = container(Space::new()).width(width).height(height).style(move |_| container::Style { background: Some(Background::Color(veil)), ..Default::default() });
    stack![card, cover].into()
}

fn pointer_owner<'a>(el: Element<'a, Message>) -> Element<'a, Message> {
    mouse_area(el).on_press(Message::Noop).on_right_press(Message::Noop).on_middle_press(Message::Noop).on_scroll(|_| Message::Noop).interaction(mouse::Interaction::Idle).into()
}

fn sung_progress(line: &vizamba_core::subsonic::LyricLine, next_start: Option<i64>, now_ms: i64, vocals: &[(u32, u32)]) -> Option<f32> {
    use ui::theme::lyrics as ly;
    let start = line.start_ms?;
    let n = line.text.chars().count();
    if n == 0 {
        return None;
    }
    if !line.words.is_empty() {
        let at = |w: &vizamba_core::subsonic::WordTime| w.at_char.min(n);
        let Some(k) = line.words.iter().rposition(|w| w.at_ms <= now_ms) else { return Some(0.0) };
        let word = &line.words[k];
        let from = at(word);
        let upto = line.words.get(k + 1).map_or(n, at).max(from);
        let spoken = line.text.chars().skip(from).take(upto - from).collect::<String>();
        let to = from + spoken.trim_end().chars().count();
        let ends = match line.words.get(k + 1) {
            Some(next) => next.at_ms,
            None => next_start.filter(|e| *e > word.at_ms).map_or(word.at_ms + ly::LAST_WORD_MS, |e| e.min(word.at_ms + ly::LAST_WORD_MS)),
        };
        let through = ((now_ms - word.at_ms) as f32 / (ends - word.at_ms).max(1) as f32).clamp(0.0, 1.0);
        return Some(((from as f32 + (to - from) as f32 * through) / n as f32).clamp(0.0, 1.0));
    }
    let end = karaoke::window_end(start, next_start, &line.text);
    if let Some(p) = karaoke::vocal_progress(start, end, now_ms, &line.text, vocals) {
        return Some(p);
    }
    Some(karaoke::estimated_progress(start, end, now_ms, &line.text))
}

fn sweep_weights(n: usize, progress: f32, feather: f32) -> (usize, Vec<f32>) {
    let head = progress.clamp(0.0, 1.0) * (n as f32 + feather);
    let weight = |i: usize| ((head - i as f32) / feather).clamp(0.0, 1.0);
    let full = (0..n).take_while(|&i| weight(i) >= 1.0).count();
    let blend = (full..n).map(weight).take_while(|w| *w > 0.0).collect();
    (full, blend)
}

/// The lyric line that is current at `now_ms`, if any: before the first timed line there is none.
/// Lines that share a start time cannot be told apart by the clock: the one the user clicked
/// (`picked`) wins, otherwise the first of them. An empty line (a gap between verses) is never
/// the current one: the line before it stays highlighted until the next real line.
fn current_lyric_line(lines: &[vizamba_core::subsonic::LyricLine], now_ms: i64, picked: Option<usize>) -> Option<usize> {
    // A seek can land a hair before the line that was clicked: that line still wins.
    if let Some(p) = picked {
        if let Some(s) = lines.get(p).and_then(|x| x.start_ms) {
            if s > now_ms && s - now_ms < 1500 && !lines[p].text.trim().is_empty() {
                return Some(p);
            }
        }
    }
    let last = lines.iter().rposition(|x| x.start_ms.is_some_and(|s| s <= now_ms))?;
    let same = |i: usize| lines[i].start_ms == lines[last].start_ms;
    let blank = |i: usize| lines[i].text.trim().is_empty();
    // Among lines at the same time, a real line beats an empty one (an empty line is often put
    // right before or after the line it belongs to).
    let mut current = match picked {
        Some(p) if p < lines.len() && same(p) => p,
        _ => (0..lines.len()).filter(|&i| same(i)).find(|&i| !blank(i)).or_else(|| (0..=last).find(|&i| same(i))).unwrap_or(last),
    };
    while lines[current].text.trim().is_empty() {
        if current == 0 {
            return None;
        }
        current -= 1;
    }
    Some(current)
}

/// What a run that was cut off leaves behind: half-downloaded songs (a `.part` file nobody is
/// writing any more makes the song look like it is still arriving, so it never plays), and
/// update files that were downloaded to be installed.
fn clean_leftovers(songs_dir: &std::path::Path, updates: &std::path::Path) {
    if let Ok(entries) = std::fs::read_dir(songs_dir) {
        for e in entries.flatten() {
            if e.path().extension().is_some_and(|x| x == "part" || x == "len") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if let Ok(entries) = std::fs::read_dir(updates) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // (An update's signature, `<file>.minisig`, stays as long as its file.)
            if name == "latest-release.json" {
                continue; // the last answer about the newest release (saves GitHub's limited checks)
            }
            let file_name = name.strip_suffix(".minisig").unwrap_or(&name);
            let wanted = vizamba_core::update::version_in_file_name(file_name).is_some_and(|v| update::is_newer(APP_VERSION, v));
            if !wanted {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Make a folder private to the user (nobody else on the machine can list or open its files).
fn make_private(dir: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Put a downloaded (and already verified) update in place and start it once this program has left.
fn appimage_path() -> Option<std::path::PathBuf> {
    let target = std::path::PathBuf::from(std::env::var_os("APPIMAGE")?);
    let meta = std::fs::symlink_metadata(&target).ok()?;
    let named = target.extension().is_some_and(|e| e == "AppImage");
    let inside = match (std::env::var_os("APPDIR"), std::env::current_exe()) {
        (Some(dir), Ok(exe)) => exe.starts_with(dir),
        _ => false,
    };
    (meta.is_file() && named && inside).then_some(target)
}

fn installed_prefix() -> Option<std::path::PathBuf> {
    if !cfg!(target_os = "linux") || appimage_path().is_some() {
        return None;
    }
    let exe = std::fs::canonicalize(std::env::current_exe().ok()?).ok()?;
    let bin = exe.parent()?;
    let prefix = bin.parent()?;
    let marker = std::fs::read_to_string(prefix.join("share/vizamba/installed")).ok()?;
    let recorded = std::fs::canonicalize(marker.trim()).ok()?;
    let probe = bin.join(format!(".vizamba-write-test-{}", std::process::id()));
    let writable = std::fs::File::create(&probe).is_ok();
    let _ = std::fs::remove_file(&probe);
    (exe.file_name().is_some_and(|n| n == "vizamba") && recorded == prefix && writable).then(|| prefix.to_path_buf())
}

fn can_replace_itself() -> bool {
    cfg!(windows) || (cfg!(target_os = "linux") && (appimage_path().is_some() || installed_prefix().is_some()))
}

#[cfg(target_os = "linux")]
fn apply_installed_update(file: &std::path::Path, prefix: &std::path::Path) -> std::result::Result<(), String> {
    let work = file.with_file_name(format!("unpacked-{}-{}", std::process::id(), now_ms()));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let done = (|| {
        let status = std::process::Command::new("tar").arg("-xzf").arg(file).arg("-C").arg(&work).status().map_err(|e| format!("could not run tar: {e}"))?;
        if !status.success() {
            return Err(i18n::tr("the update could not be unpacked").to_string());
        }
        let folder = std::fs::read_dir(&work)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.join("install.sh").is_file())
            .ok_or_else(|| i18n::tr("the update has no installer in it").to_string())?;
        let status = std::process::Command::new("sh")
            .arg(folder.join("install.sh"))
            .arg("--prefix")
            .arg(prefix)
            .arg("--quiet")
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() { Ok(()) } else { Err(i18n::tr("the installer of the update failed").to_string()) }
    })();
    let _ = std::fs::remove_dir_all(&work);
    done?;
    let _ = std::fs::remove_file(file);
    let target = prefix.join("bin/vizamba");
    let _ = std::process::Command::new("sh")
        .arg("-c")
        .arg("while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec \"$2\"")
        .arg("vizamba-update")
        .arg(std::process::id().to_string())
        .arg(&target)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    Ok(())
}

/// Check the downloaded update once more (its signature, from the files on disk) and only then install it.
fn verified_apply_update(release: &update::Release, file: &std::path::Path) -> std::result::Result<(), String> {
    update::verify_file(release, file, APP_VERSION).map_err(|e| e.to_string())?;
    apply_update(file)?;
    let _ = std::fs::remove_file(update::signature_path(file));
    Ok(())
}

fn apply_update(file: &std::path::Path) -> std::result::Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        if let Some(prefix) = installed_prefix() {
            return apply_installed_update(file, &prefix);
        }
        let Some(target) = appimage_path() else {
            return Err(i18n::tr("this copy was not installed by Vizamba's installer or started from its AppImage, so it cannot replace itself: download the new version").into());
        };
        let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
        let staged = target.with_file_name(format!(".vizamba-update-{}-{}", std::process::id(), now_ms()));
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o755).open(&staged).map_err(|e| e.to_string())?;
        // On the disk before it takes the old program's place: a power cut must not leave a program that does not start.
        let written = out.write_all(&bytes).and_then(|()| out.sync_all());
        drop(out);
        if let Err(e) = written.and_then(|()| std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))).and_then(|()| std::fs::rename(&staged, &target)) {
            let _ = std::fs::remove_file(&staged);
            return Err(e.to_string());
        }
        let _ = std::fs::remove_file(file);
        // The new copy starts when this process is gone (they would fight over the database file).
        // If that helper cannot start, the update is installed all the same: start it by hand.
        let _ = std::process::Command::new("sh")
            .arg("-c")
            .arg("while kill -0 \"$1\" 2>/dev/null; do sleep 0.2; done; exec \"$2\"")
            .arg("vizamba-update")
            .arg(std::process::id().to_string())
            .arg(&target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        Ok(())
    }
    #[cfg(windows)]
    {
        // The installer closes this program, replaces it and starts it again.
        std::process::Command::new(file).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = file;
        Err(i18n::tr("updates are not available on this system").into())
    }
}

/// Global events needed for dragging panels around.
static MINI_WINDOW: std::sync::Mutex<Option<iced::window::Id>> = std::sync::Mutex::new(None);

fn set_mini_window(id: Option<iced::window::Id>) {
    if let Ok(mut slot) = MINI_WINDOW.lock() {
        *slot = id;
    }
}

fn on_event(event: iced::Event, status: iced::event::Status, window: iced::window::Id) -> Option<Message> {
    use iced::keyboard::Event as Key;
    if MINI_WINDOW.lock().is_ok_and(|slot| *slot == Some(window)) {
        return match event {
            iced::Event::Window(iced::window::Event::CloseRequested) => Some(Message::MiniClosed),
            iced::Event::Window(iced::window::Event::Resized(size)) => Some(Message::MiniResized(size)),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => Some(Message::Released),
            _ => None,
        };
    }
    match event {
        iced::Event::Mouse(mouse::Event::CursorMoved { position }) => Some(Message::CursorMoved(position)),
        iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => Some(Message::Released),
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => Some(Message::GlobalPress),
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => Some(Message::GoBack),
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) => Some(Message::GoForward),
        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)) => Some(Message::MiddlePress),
        iced::Event::Window(iced::window::Event::Resized(size)) => Some(Message::Resized(size)),
        iced::Event::Window(iced::window::Event::Rescaled(scale)) => Some(Message::ScreenScale(scale)),
        iced::Event::Window(iced::window::Event::Unfocused) => Some(Message::FocusLost),
        iced::Event::Window(iced::window::Event::CloseRequested) => Some(Message::CloseRequested),
        // A text field keeps Escape for itself: the volume percentage still has to hear it.
        iced::Event::Keyboard(Key::KeyPressed { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), .. }) if status == iced::event::Status::Captured => Some(Message::VolumeEditCancel),
        // Shortcuts: only keys that no widget (a future text box, say) has used.
        iced::Event::Keyboard(Key::KeyPressed { key, modifiers, repeat, .. }) if status == iced::event::Status::Ignored => {
            let mods = Mods { ctrl: modifiers.control(), shift: modifiers.shift(), alt: modifiers.alt() };
            Some(Message::Key(key_name(&key)?, mods, repeat))
        }
        iced::Event::Keyboard(Key::KeyReleased { key, .. }) => Some(Message::KeyUp(key_name(&key)?)),
        _ => None,
    }
}

fn fmt(secs: f64) -> String {
    mmss(secs as u32)
}

/// Key as the keymap writes it: "w", "arrowup", "space", ...
fn key_name(key: &iced::keyboard::Key) -> Option<String> {
    use iced::keyboard::Key as K;
    match key {
        K::Named(n) => Some(format!("{n:?}").to_lowercase()),
        K::Character(c) => Some(c.to_lowercase()),
        K::Unidentified => None,
    }
}

/// "Song – Artist" for the loaded song, the program's name when there is none.
fn preview_title(song: Option<(&str, Option<&str>)>) -> String {
    match song {
        Some((title, Some(artist))) if !artist.trim().is_empty() => format!("{title} – {artist}"),
        Some((title, _)) => title.to_string(),
        None => i18n::tr("Vizamba").to_string(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_list_from_elsewhere_is_not_called_empty_before_it_has_answered() {
        use super::waiting_words;
        assert_eq!(waiting_words(false, false).as_deref(), Some("Looking…"));
        // Plain words, never the error as it came back.
        assert_eq!(waiting_words(false, true).as_deref(), Some("The activity service cannot be reached."));
        // Once it has answered it speaks for itself, also when a later asking failed.
        assert_eq!(waiting_words(true, false), None);
        assert_eq!(waiting_words(true, true), None);
    }

    #[test]
    fn a_movement_stops_at_its_goal_and_never_turns_round_there() {
        // The full-screen queue stuttered because a move written "up if the goal is above, else down" swung between the goal
        // and one step short of it on every frame once it had arrived.
        for goal in [0.0_f32, 1.0, 0.5] {
            for start in [0.0_f32, 0.3, 1.0] {
                let mut t = start;
                let mut arrived = None;
                for frame in 0..200 {
                    let next = toward(t, goal, 0.0137);
                    // Never further from the goal than before, and no overshoot.
                    assert!((next - goal).abs() <= (t - goal).abs(), "{start} -> {goal} at {frame}");
                    if t == goal {
                        assert_eq!(next, goal, "it left the goal {goal} again at frame {frame}");
                        arrived.get_or_insert(frame);
                    }
                    t = next;
                }
                assert!(arrived.is_some(), "{start} never reached {goal}");
            }
        }
        // A big step lands on the goal, not past it.
        assert_eq!(toward(0.9, 1.0, 5.0), 1.0);
        assert_eq!(toward(0.1, 0.0, 5.0), 0.0);
    }

    #[test]
    fn the_full_screen_queue_plan_is_continuous_and_tiles_the_body() {
        let (w, open_w, hair) = (1200.0, 360.0, stroke::HAIRLINE);
        for left in [false, true] {
            // At rest the three boxes tile the body, the queue on its side.
            let rest = fq_plan(w, open_w, hair, 1.0, None, left);
            assert_eq!(rest.lyrics_w, w - open_w - hair);
            if left {
                assert_eq!((rest.queue_x, rest.hair_x, rest.lyrics_x), (0.0, open_w, open_w + hair));
            } else {
                assert_eq!((rest.lyrics_x, rest.hair_x, rest.queue_x), (0.0, rest.lyrics_w, rest.lyrics_w + hair));
            }
            // Closed: the lyrics take everything and the queue is out of the body.
            let shut = fq_plan(w, open_w, hair, 0.0, None, left);
            assert_eq!((shut.lyrics_x, shut.lyrics_w), (0.0, w));
            assert!(shut.queue_x + open_w <= 0.0 + 0.001 || shut.queue_x >= w - 0.001, "{shut:?}");
            // Sliding: one frame never moves any part by more than a few pixels more than the next (no jumps), and the lyrics
            // and queue never overlap.
            let mut last = shut;
            for i in 1..=60 {
                let p = fq_plan(w, open_w, hair, i as f32 / 60.0, None, left);
                for (a, b) in [(p.lyrics_x, last.lyrics_x), (p.queue_x, last.queue_x), (p.hair_x, last.hair_x), (p.lyrics_w, last.lyrics_w)] {
                    assert!((a - b).abs() < open_w / 12.0, "a jump at {i}: {a} after {b}");
                }
                if left {
                    assert!(p.queue_x + open_w <= p.hair_x + 0.01 && p.hair_x + hair <= p.lyrics_x + 0.01, "{p:?}");
                } else {
                    assert!(p.lyrics_x + p.lyrics_w <= p.hair_x + 0.01 && p.hair_x + hair <= p.queue_x + 0.01, "{p:?}");
                }
                last = p;
            }
            assert_eq!(last, rest);
            // Moving to the other side starts where the queue rested on its first side and ends where it rests on the second.
            let (start, end) = (fq_plan(w, open_w, hair, 1.0, Some(0.0), left), fq_plan(w, open_w, hair, 1.0, Some(1.0), left));
            let (was, now) = (fq_plan(w, open_w, hair, 1.0, None, !left), fq_plan(w, open_w, hair, 1.0, None, left));
            for (a, b) in [(start.lyrics_x, was.lyrics_x), (start.queue_x, was.queue_x), (start.hair_x, was.hair_x), (end.lyrics_x, now.lyrics_x), (end.queue_x, now.queue_x), (end.hair_x, now.hair_x)] {
                assert!((a - b).abs() < 0.01, "{start:?} {end:?} {was:?} {now:?}");
            }
            let mut last = start;
            for i in 1..=60 {
                let p = fq_plan(w, open_w, hair, 1.0, Some(i as f32 / 60.0), left);
                assert!((p.lyrics_x - last.lyrics_x).abs() < open_w / 6.0, "the lyrics jump at {i}");
                // The queue crosses from one side to the other only when it has gone out of the body (what is seen of it moves smoothly).
                let seen = |x: f32| x + open_w > 0.5 && x < w - 0.5;
                if seen(p.queue_x) && seen(last.queue_x) {
                    assert!((p.queue_x - last.queue_x).abs() < open_w / 4.0, "the queue jumps at {i}: {} after {}", p.queue_x, last.queue_x);
                }
                last = p;
            }
        }
    }

    /// The full-screen body in a window `w` wide, `area` high, with the queue open or not.
    fn full(w: f32, area: f32, open_t: f32, swap: Option<f32>, left: bool) -> FqPlan {
        full_plan(Size::new(w, area), size::LYRICS_QUEUE_W, open_t, swap, left)
    }

    #[test]
    fn the_cover_stands_away_from_the_queue() {
        let right = full(1600.0, 800.0, 1.0, None, false);
        let (x, side) = right.cover.unwrap();
        assert!(x >= space::XXL && x + side <= right.lyrics_x && right.lyrics_x + right.lyrics_w <= right.queue_x, "{right:?}");
        let left = full(1600.0, 800.0, 1.0, None, true);
        let (x, side) = left.cover.unwrap();
        assert!(size::LYRICS_QUEUE_W <= left.lyrics_x && left.lyrics_x + left.lyrics_w <= x && x + side + space::XXL <= 1600.0, "{left:?}");
    }

    #[test]
    fn the_cover_steps_down_and_leaves() {
        let side = |w, area, open_t| full(w, area, open_t, None, false).cover.map(|c| c.1);
        assert_eq!(side(1600.0, 800.0, 0.0), Some(512.0));
        assert_eq!(side(1600.0, 800.0, 1.0), Some(400.0), "beside the queue");
        assert_eq!(side(size::FULL_COVER_MIN_W - 1.0, 800.0, 0.0), None, "today's layout in a narrow window");
        // The queue never takes the cover away: only the window does.
        assert!(side(size::FULL_COVER_MIN_W, 800.0, 0.0).is_some() && side(size::FULL_COVER_MIN_W, 800.0, 1.0).is_some_and(|s| s >= size::FULL_COVER_MIN));
        let under = ui::theme::namebox::WIDE_H + 2.0 * space::L;
        assert_eq!(side(1600.0, under + size::FULL_COVER_MIN, 0.0), Some(size::FULL_COVER_MIN));
        assert_eq!(side(1600.0, under + size::FULL_COVER_MIN - 1.0, 0.0), None, "too low");
        // Without a cover the plan is the lyrics' and the queue's own.
        assert_eq!(full(900.0, 800.0, 1.0, None, false), fq_plan(900.0, size::LYRICS_QUEUE_W, stroke::HAIRLINE, 1.0, None, false));
    }

    #[test]
    fn the_cover_and_the_queue_move_as_one() {
        for w in [1100.0, 1600.0, 2560.0] {
            for left in [false, true] {
                let moves: [Vec<FqPlan>; 2] = [
                    (0..=60).map(|i| full(w, 800.0, i as f32 / 60.0, None, left)).collect(),
                    (0..=60).map(|i| full(w, 800.0, 1.0, Some(i as f32 / 60.0), left)).collect(),
                ];
                // As the queue's: a frame takes at most a quarter of the way out of the window.
                let (x, side) = full(w, 800.0, 1.0, None, false).cover.unwrap();
                let most = (x + side) / 4.0;
                for (kind, frames) in moves.iter().enumerate() {
                    for (a, b) in frames.iter().zip(&frames[1..]) {
                        let ((x, side), (was, _)) = (b.cover.unwrap(), a.cover.unwrap());
                        assert!((b.lyrics_x - a.lyrics_x).abs() < 80.0 && (b.lyrics_w - a.lyrics_w).abs() < 80.0, "the lyrics jump: {a:?} {b:?}");
                        // It changes sides only while it is out of the window.
                        let seen = |x: f32| x + side > 0.5 && x < w - 0.5;
                        assert!(!seen(x) || !seen(was) || (x - was).abs() < most, "the cover jumps ({kind}): {a:?} {b:?}");
                        assert!(x + side <= b.lyrics_x + 0.01 || x >= b.lyrics_x + b.lyrics_w - 0.01, "the cover lies on the lyrics ({kind}): {b:?}");
                    }
                }
                // Changing sides starts and ends where the queue rests.
                let near = |a: FqPlan, b: FqPlan| (a.cover.unwrap().0 - b.cover.unwrap().0).abs() < 0.01 && (a.lyrics_x - b.lyrics_x).abs() < 0.01;
                assert!(near(moves[1][0], full(w, 800.0, 1.0, None, !left)) && near(moves[1][60], full(w, 800.0, 1.0, None, left)));
            }
        }
    }

    /// The first bytes of an MP3 (a tag): enough to be taken for music by what is inside.
    const MP3_STUB: &[u8] = b"ID3\x04\0\0\0\0\0\0";

    #[test]
    fn only_what_can_change_a_list_is_watched() {
        for quiet in [
            Message::Tick,
            Message::Frame(Instant::now()),
            Message::CursorMoved(Point::ORIGIN),
            Message::HoverSongOff(String::new()),
            Message::PageScrolled(0.0),
            Message::PageWheel(0.0),
            Message::ScrubMove(0.0),
            Message::VolumeDrag(0.0),
            Message::CoverLoaded(String::new(), None),
        ] {
            assert!(!may_change_a_list(&quiet));
        }
        // Clearing the queue is the DJ's alone, as removing one song is.
        assert!(super::takes_the_player(&Message::ClearQueue));
        for loud in [Message::ClearQueue, Message::RemoveFromQueue(1), Message::RemoveFromPlaylist(0), Message::Undo, Message::Released, Message::ToggleFavourite] {
            assert!(may_change_a_list(&loud));
        }
    }

    #[test]
    fn the_taskbar_preview_names_the_song_and_who_plays_it() {
        assert_eq!(preview_title(Some(("Attic Rain", Some("Hollow Tides")))), "Attic Rain – Hollow Tides");
        assert_eq!(preview_title(Some(("untitled memo", None))), "untitled memo");
        assert_eq!(preview_title(Some(("Memo", Some("  ")))), "Memo");
        assert_eq!(preview_title(None), "Vizamba");
    }

    #[test]
    fn the_next_start_opens_on_the_page_that_was_left() {
        use super::{last_page_of, page_from, Nav, Overlay, SettingsCategory, SettingsPlace};
        let mut page = page_from(&Default::default());
        assert_eq!(page.nav, Nav::Home);
        page.nav = Nav::Albums;
        page.overlay = Some(Overlay::Album("al-1".into()));
        assert_eq!(page_from(&last_page_of(&page)), page);
        page.overlay = Some(Overlay::Playlist("pl-1".into()));
        page.nav = Nav::Playlists;
        assert_eq!(page_from(&last_page_of(&page)), page);
        page = page_from(&Default::default());
        page.nav = Nav::Artists;
        page.artist = Some(("ar-1".into(), "Someone".into()));
        assert_eq!(page_from(&last_page_of(&page)), page);
        page = page_from(&Default::default());
        page.nav = Nav::Settings;
        page.settings = Some(SettingsPlace { category: SettingsCategory::Online, sub: None, output: None });
        assert_eq!(page_from(&last_page_of(&page)), page);
        // A page of a newer version, or nonsense, opens Home.
        assert_eq!(page_from(&crate::settings::LastPage { page: "Podcasts".into(), ..Default::default() }).nav, Nav::Home);
        // The Radio page is kept like any other.
        page.nav = Nav::Radio;
        assert_eq!(page_from(&last_page_of(&page)).nav, Nav::Radio);
    }

    #[test]
    fn a_typed_volume_is_digits_with_an_optional_percent_sign() {
        assert_eq!(super::parse_percent("37"), Some(37));
        assert_eq!(super::parse_percent("37%"), Some(37));
        assert_eq!(super::parse_percent("250"), Some(100));
        assert_eq!(super::parse_percent("0"), Some(0));
        for bad in ["", "%", "3.5", "abc", "-4", "4%4"] {
            assert_eq!(super::parse_percent(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_typed_pause_takes_decimals_and_stops_at_five_minutes() {
        assert_eq!(super::parse_gap("2.5"), Some(2500));
        assert_eq!(super::parse_gap("2,5"), Some(2500));
        assert_eq!(super::parse_gap("0"), Some(0));
        assert_eq!(super::parse_gap("90"), Some(90_000));
        assert_eq!(super::parse_gap("999"), Some(300_000));
        assert_eq!(super::parse_gap(""), None);
        assert_eq!(super::parse_gap("."), None);
        assert_eq!(super::gap_words(2500), "2.5");
        assert_eq!(super::gap_words(0), "0");
        assert_eq!(super::gap_words(300_000), "300");
    }

    #[test]
    fn long_text_in_every_script_is_cut_cleanly() {
        let long = [
            "A".repeat(300),
            "ปลายทางของถนนสายยาวที่ไม่มีที่สิ้นสุดและเต็มไปด้วยดอกไม้".repeat(4),
            "الطريق الطويل الذي لا نهاية له مليء بالزهور".repeat(5),
            "很长很长的歌曲名称，没有任何空格也没有尽头".repeat(6),
            "e\u{301}".repeat(200),
            "👩\u{200d}👩\u{200d}👧".repeat(50),
        ];
        for text in &long {
            for width in [0.0_f32, 1.0, 24.0, 120.0, 284.0, 900.0] {
                let out = fit(text, width, ty::BODY);
                // Cut at a character boundary (a valid string), with an ellipsis, and shorter than the input.
                assert!(out.chars().count() <= text.chars().count() + 1);
                assert!(out == *text || out.ends_with('…'));
            }
        }
    }

    #[test]
    fn tiles_always_fit_the_page_and_a_lone_tile_is_still_legal() {
        let mut w = size::PAGE_MIN_W - 2.0 * (stroke::HAIRLINE + space::XL); // the narrowest page content
        while w < 4000.0 {
            let (cols, tile, gap) = tile_layout(w);
            assert!(cols >= 1);
            assert!((size::TILE_FLOOR..=size::TILE_MAX).contains(&tile), "{w}: {tile}");
            // The row never needs more than the page offers (a tile at the floor may exceed a tiny width, which the
            // page minimum rules out).
            assert!(cols as f32 * tile + gap * (cols - 1) as f32 <= w + 0.5, "{w}: {cols} x {tile}");
            // Two columns or more end on the page's right edge.
            assert!(cols == 1 || cols as f32 * tile + gap * (cols - 1) as f32 >= w - 0.5, "{w}: {cols} x {tile}");
            w += 7.0;
        }
        assert_eq!(tile_layout(-10.0).0, 1);
        let (cols, tile, _) = tile_layout(size::PAGE_MIN_W - 2.0 * (stroke::HAIRLINE + space::XL));
        assert_eq!((cols, cover_actions_that_fit(tile)), (2, 3));
        assert_eq!(cover_actions_that_fit(size::TILE_MIN), 4);
    }

    #[test]
    fn fit_never_overflows_its_room_and_ends_with_an_ellipsis_when_it_cuts() {
        for (text, width) in [("A very long song title that cannot fit", 120.0), ("WWWWWWWWWWWWWWWW", 90.0), ("长长长长长长长长长长长长", 60.0), ("short", 200.0), ("x", 0.0), ("title", -5.0)] {
            let out = fit(text, width, 14.0);
            let est: f32 = out.chars().map(em_of).sum::<f32>() * 14.0;
            // Whole text, or cut with an ellipsis within the room (at least two characters are always kept).
            assert!(out == text || out.ends_with('…'), "{out}");
            assert!(out == text || est <= width.max(0.0) + 3.0 * 14.0, "{out} is {est} wide for {width}");
        }
        assert_eq!(fit("", 100.0, 14.0), "");
    }

    #[test]
    fn a_suggestion_carries_the_kind_of_what_is_suggested() {
        assert_eq!(suggestion_group("album:a1"), Some((GroupKind::Album, "a1")));
        assert_eq!(suggestion_group("playlist:p9"), Some((GroupKind::Playlist, "p9")));
        assert_eq!(suggestion_group("artist:r1"), Some((GroupKind::Artist, "r1")));
        assert_eq!(suggestion_group("a-song-id"), None);
        assert!(GroupKind::Album.can_queue() && GroupKind::Playlist.can_queue() && !GroupKind::Artist.can_queue());
        // The DJ's lock covers the card's actions.
        assert!(takes_the_player(&Message::GroupPlay(GroupKind::Album, String::new(), String::new(), false)));
        assert!(takes_the_player(&Message::GroupQueue(GroupKind::Playlist, String::new())));
        assert_eq!(SuggestItem::Album("a1".into(), "Made Up".into()).wire(), ("album:a1".to_string(), "💿 Made Up".to_string()));
        assert_eq!(SuggestItem::Artist("r1".into(), "Fictional Band".into()).wire().0, "artist:r1");
        assert_eq!(SuggestItem::Playlist("p1".into(), "Mix".into()).wire().0, "playlist:p1");
    }

    #[test]
    fn the_activity_address_becomes_https_unless_it_is_on_the_own_network() {
        assert_eq!(normalize_service_address("activity.example.com"), Some(("https://activity.example.com".into(), false)));
        assert_eq!(normalize_service_address("  http://activity.example.com/ "), Some(("https://activity.example.com".into(), true)));
        assert_eq!(normalize_service_address("HTTP://activity.example.com"), Some(("https://activity.example.com".into(), true)));
        assert_eq!(normalize_service_address("https://activity.example.com/social/"), Some(("https://activity.example.com/social".into(), false)));
        assert_eq!(normalize_service_address("http://192.168.1.20:4540"), Some(("http://192.168.1.20:4540".into(), false)), "the own network may stay http");
        assert_eq!(normalize_service_address("http://localhost:4540"), Some(("http://localhost:4540".into(), false)));
        for bad in ["", "ftp://x.example.com", "https://user:pw@x.example.com", "https://x.example.com/?t=1"] {
            assert_eq!(normalize_service_address(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_listeners_progress_moves_on_while_they_play_and_stands_still_when_paused() {
        let playing = ActivityProgress { position_ms: 60_000, at_ms: 1_000, duration_ms: 240_000, playing: true };
        assert_eq!(playing.fraction(1_000), Some(0.25));
        assert_eq!(playing.fraction(61_000), Some(0.5));
        assert_eq!(playing.fraction(10_000_000), Some(1.0), "never past the end");
        assert_eq!(playing.position_ms(31_000), 90_000);
        let paused = ActivityProgress { playing: false, ..playing };
        assert_eq!(paused.fraction(61_000), Some(0.25));
        assert_eq!(ActivityProgress { duration_ms: 0, ..playing }.fraction(5), None, "no length, no line");
    }

    #[test]
    fn dates_are_worked_out_from_days() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(19_723), "2024-01-01");
        assert_eq!(civil_date(20_448), "2025-12-26");
        assert_eq!(civil_date(20_513), "2026-03-01");
        assert_eq!(civil_date(11_016), "2000-02-29");
    }

    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_music_folder_whose_name_is_not_text_is_kept() {
        use std::os::unix::ffi::OsStringExt;
        let folder = std::path::PathBuf::from(std::ffi::OsString::from_vec(b"/home/ann/M\xfczik.v2".to_vec()));
        assert_eq!(local_path(&kept_path(&folder)), folder);
        assert_eq!(kept_path(std::path::Path::new("/home/ann/Müzik")), "/home/ann/Müzik", "a name that is text is kept as it is");
    }

    #[test]
    fn the_first_close_to_the_tray_says_where_it_goes() {
        assert_eq!(close_step(false, false, false), CloseStep::Quit);
        assert_eq!(close_step(true, false, false), CloseStep::Explain);
        assert_eq!(close_step(true, true, false), CloseStep::Hide);
        // A dialog with something typed in it is not thrown away for a hint.
        assert_eq!(close_step(true, false, true), CloseStep::Hide);
    }

    #[test]
    fn a_folder_of_the_users_beside_the_songs_is_never_cleaned() {
        // The songs folder can be put anywhere (Settings > Library): next to it may be anything of the user's, also "updates".
        let dir = std::env::temp_dir().join(format!("vizamba-leftovers-{}", std::process::id()));
        let songs = dir.join("vizamba-songs");
        std::fs::create_dir_all(&songs).unwrap();
        std::fs::create_dir_all(dir.join("updates")).unwrap();
        std::fs::write(dir.join("updates/thesis.odt"), b"mine").unwrap();
        std::fs::write(songs.join("a.part"), b"half").unwrap();
        // (The program's own folder for updates is elsewhere, and is cleaned.)
        std::fs::create_dir_all(dir.join("own")).unwrap();
        std::fs::write(dir.join("own/old-file"), b"old").unwrap();
        clean_leftovers(&songs, &dir.join("own"));
        assert!(!dir.join("own/old-file").exists());
        let (mine, half) = (dir.join("updates/thesis.odt").exists(), songs.join("a.part").exists());
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(mine, "a file of the user's was deleted");
        assert!(!half);
    }

    #[test]
    fn a_whole_file_is_written_or_none_at_all() {
        let dir = std::env::temp_dir().join(format!("sg-whole-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("c.img");
        write_whole(&f, b"picture").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"picture");
        assert!(!dir.join("c.img.tmp").exists(), "no temporary file is left behind");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn database_writes_are_done_in_the_order_they_were_asked_for() {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        for i in 0..200 {
            let seen = seen.clone();
            db_write(move || seen.lock().unwrap().push(i));
        }
        db_flush();
        assert_eq!(*seen.lock().unwrap(), (0..200).collect::<Vec<_>>());
    }

    #[test]
    fn an_error_log_has_no_tokens_or_passwords() {
        let log = error_log("Could not open it", "error sending request for url (https://me:pw@music.example.org:4533/rest/ping?u=me&t=abc&s=def&v=1.16) caused by timeout");
        assert!(log.contains("music.example.org:4533/rest/ping"));
        assert!(log.contains("caused by timeout") && log.contains("Vizamba"));
        let odd = error_log("x", "bad url https://u:pa?ss#x@host.example/rest?t=zzz");
        assert!(odd.contains("host.example/rest") && !odd.contains("pa?ss") && !odd.contains("zzz"), "{odd}");
        for secret in ["pw", "abc", "def", "u=me"] {
            assert!(!log.contains(secret), "{secret} leaked: {log}");
        }
    }

    /// A database in a folder of its own, with `file` (written to disk) as the one local song.
    fn with_a_local_song(name: &str) -> (std::path::PathBuf, vizamba_storage::Storage, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("vizamba-{name}-{}", now_ms()));
        std::fs::create_dir_all(dir.join("music")).unwrap();
        let file = dir.join("music/one.flac");
        std::fs::write(&file, b"mine").unwrap();
        let storage = vizamba_storage::Storage::open(&dir.join("db.redb")).unwrap();
        let record = vizamba_storage::LocalFile { key: path_key(&file).unwrap(), title: "One".into(), artist: Some("Me".into()), ..Default::default() };
        storage.library().set_local_files(&[record]).unwrap();
        (dir, storage, file)
    }

    #[test]
    fn a_local_song_plays_from_its_own_file() {
        let (dir, storage, file) = with_a_local_song("own-file");
        let cache = dir.join("songs");
        let id = vizamba_storage::local_song_id(&path_key(&file).unwrap());
        // Listed among the server's songs or kept apart from them: the same file either way.
        for include in [true, false] {
            let lib = storage.library().snapshot_with(include).unwrap();
            let mut song = lib.song(&id).unwrap().clone();
            assert_eq!(super::song_path(Some(&lib), &song, &cache), file);
            song.id = "s1".into();
            assert_eq!(super::song_path(Some(&lib), &song, &cache), vizamba_core::download::cache_path(&cache, "s1", song.suffix.as_deref()));
            // A local song the library no longer has gets no file, and above all not one in the cache.
            song.id = "local:s:gone".into();
            assert_eq!(super::song_path(Some(&lib), &song, &cache), std::path::PathBuf::new());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_cache_job_touches_a_local_file() {
        let (dir, storage, file) = with_a_local_song("no-cache-job");
        std::fs::create_dir_all(dir.join("songs")).unwrap();
        let cached = dir.join("songs/s1.flac");
        std::fs::write(&cached, b"theirs").unwrap();
        let entry = vizamba_storage::model::CacheEntry { key: vizamba_storage::song_key("s1"), path: cached.to_string_lossy().into_owned(), size: 6, last_access_ms: 0, kind: vizamba_storage::model::CacheKind::Song };
        storage.cache().record(&entry).unwrap();
        let song = |id: &str| super::queue::Meta { title: "T".into(), artist: None, album: None, id: Some(id.into()), suffix: None, cover_art: None };
        let mut q = super::queue::Queue::new();
        let mine = q.add_song(file.clone(), song(&vizamba_storage::local_song_id(&path_key(&file).unwrap())));
        q.add_song(cached.clone(), song("s1"));
        // DISCONNECT takes the server's songs out of the queue, and only those.
        for id in q.server_entries() {
            q.remove(id);
        }
        assert_eq!(q.entries().iter().map(|t| t.id).collect::<Vec<_>>(), vec![mine]);
        // Clearing or trimming the cache to nothing with what is left in the queue.
        super::evict_files(&storage, vizamba_storage::model::CacheKind::Song, 0, &q.cache_keys());
        assert!(!cached.exists(), "the cached copy goes");
        assert_eq!(std::fs::read(&file).unwrap(), b"mine");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_local_song_is_named_and_described_as_a_local_file() {
        let _language = crate::i18n::tests::LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set(crate::i18n::Language::English);
        let id = "local:s:0123";
        // Lyrics found for it stay under its names, as before it had an id.
        assert_eq!(super::lyrics_key(Some(id), Some("Me"), "One", None), super::lyrics_key(None, Some("Me"), "One", None));
        assert_eq!(super::lyrics_key(Some("s1"), Some("Me"), "One", None).as_deref(), Some("s1"));
        let rows = super::song_facts(None, Some(id.into()), None, Vec::new(), None, None);
        assert_eq!(rows.first().map(|(_, v)| v.as_str()), Some("Local file"));
    }

    #[test]
    fn a_narrow_rows_length_takes_a_separator_only_after_something() {
        assert_eq!(super::row_length(true, 20), "  ·  0:20");
        assert_eq!(super::row_length(false, 20), "0:20", "a song with no artist and no tag");
    }

    #[test]
    fn a_text_is_cut_by_how_wide_it_is_drawn() {
        let ten = |s: &str| s.chars().count() as f32 * 10.0;
        assert_eq!(super::fit_measured("Marlow & Finch", 140.0, ten), "Marlow & Finch", "what fits is never cut");
        assert_eq!(super::fit_measured("Marlow & Finch", 139.0, ten), "Marlow & Fin…", "the dots take room too");
        assert_eq!(super::fit_measured("Marlow & Finch", 90.0, ten), "Marlow &…", "no space before the dots");
        assert_eq!(super::fit_measured("Marlow", 0.0, ten), "Ma…", "two letters stay");
        assert_eq!(super::fit_measured("Mo", 0.0, ten), "Mo");
    }

    #[test]
    fn a_long_name_in_a_row_stays_on_one_line_and_leaves_the_tag_its_room() {
        let long = "The Lantern Street Chamber Orchestra and Friends";
        // Narrower letters than the estimate supposes, as real ones are.
        let six = |s: &str| s.chars().count() as f32 * 6.0;
        assert_eq!(super::name_words("Marlow & Finch", 300.0, 0.0, six), "Marlow & Finch");
        assert_eq!(super::name_words(long, 300.0, 0.0, six), long, "it fits as drawn, whatever the estimate says");
        let shown = super::name_words(long, 210.0, 0.0, six);
        assert!(shown.ends_with('…') && six(&shown) <= 210.0 && six(&shown) >= 198.0, "{shown}");
        let tagged = super::name_words(long, 210.0, 50.0, six);
        assert!(six(&tagged) <= 160.0, "the tag keeps its room: {tagged}");
    }

    #[test]
    fn a_dialog_title_gives_up_its_name_and_keeps_its_words() {
        let long = "The Long Way Home Through the Lantern Street Allotments";
        let nine = |s: &str| s.chars().count() as f32 * 9.0;
        for template in ["Add “{}” to a playlist", "“{}” çalma listesine ekle", "Añadir «{}» a una lista", "Info: {}"] {
            let title = super::named_title(template, long, nine);
            let (before, after) = template.split_once("{}").unwrap();
            assert!(title.starts_with(before) && title.ends_with(after) && title.contains('…'), "{title}");
            assert!(nine(&title) <= super::size::DIALOG_TITLE_W && nine(&title) > super::size::DIALOG_TITLE_W - 27.0, "{title}");
            assert_eq!(super::named_title(template, "Anchor", nine), template.replace("{}", "Anchor"));
        }
    }

    #[test]
    fn a_scan_at_the_start_speaks_only_when_the_folder_changed() {
        assert!(!super::scan_says(false, 12, 12));
        assert!(!super::scan_says(false, 0, 0));
        assert!(super::scan_says(false, 12, 13));
        assert!(super::scan_says(false, 12, 0));
        assert!(super::scan_says(true, 12, 12), "asked for: what was found is the answer");
    }

    #[test]
    fn a_start_without_a_server_opens_local_music_only_while_no_folder_is_chosen() {
        assert!(super::opens_on_local(true, false, false), "nothing to show elsewhere yet");
        assert!(!super::opens_on_local(true, false, true), "the folder is the library: Home");
        assert!(!super::opens_on_local(false, false, false));
        assert!(!super::opens_on_local(true, true, false), "a server is there");
    }

    fn queued(id: &str) -> super::queue::Meta {
        super::queue::Meta { title: "T".into(), artist: Some("A".into()), album: None, id: Some(id.into()), suffix: None, cover_art: None }
    }

    #[test]
    fn a_local_song_gives_no_presence() {
        let seen = |id: &str| super::presence_of(&queued(id), 3.0, 200.0, true, "dev".into());
        assert_eq!(seen("local:s:x"), None);
        assert_eq!(seen("s1").map(|p| (p.song_id, p.position_ms)), Some(("s1".into(), 3000)));
        // Nor does your other devices' list name it.
        assert!(super::devices_view::now_on(&queued("local:s:x"), true).is_none());
        assert!(super::devices_view::now_on(&queued("s1"), true).is_some_and(|n| n.movable));
    }

    #[test]
    fn the_party_queue_leaves_local_songs_out() {
        assert!(super::party_engine::party_song(&queued("local:s:x"), 0).is_none());
        assert_eq!(super::party_engine::party_song(&queued("s1"), 5).map(|s| (s.id, s.duration_ms)), Some(("s1".into(), 5)));
    }

    #[test]
    fn what_a_profile_tells_leaves_local_music_out() {
        let favourites = ["s1", "local:s:x"].map(String::from).into_iter().collect();
        // A mix Vizamba made is not a playlist of theirs.
        let playlists = ["p1", "local:p:1", "t1"].map(|id| serde_json::from_value(serde_json::json!({"id": id, "name": id, "comment": (id == "t1").then_some("vizamba:mix:today")})).unwrap());
        let shared = super::home::Shared { plays: 4, artists: vec![("A".into(), 4)], genres: Vec::new() };
        let said = super::profile_summary(&shared, &favourites, &playlists);
        assert_eq!((said.plays, said.liked, said.playlists, said.top_artists.len()), (4, 1, 1, 1));
    }

    #[test]
    fn a_scan_does_not_take_the_cache_for_music() {
        let file = |key: &str| vizamba_storage::LocalFile { key: key.into(), title: "T".into(), ..Default::default() };
        let mut found = vec![file("/music/a.flac"), file("/music/vizamba-songs/s1.flac"), file("/music/vizamba-songs-live/b.flac")];
        super::leave_out_cache(&mut found, std::path::Path::new("/music/vizamba-songs"));
        assert_eq!(found.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["/music/a.flac", "/music/vizamba-songs-live/b.flac"]);
    }

    #[test]
    fn the_servers_favourites_do_not_drop_local_ones() {
        let set = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<std::collections::HashSet<String>>();
        let merged = super::merged_favourites(set(&["s2"]), &set(&["s1", "local:s:x"]));
        assert_eq!(merged, set(&["s2", "local:s:x"]), "the server's answer replaces its own favourites, not this device's");
    }

    #[test]
    fn a_local_song_can_be_starred_without_a_server() {
        assert!(super::can_star("local:s:x", false) && super::can_star("s1", true));
        assert!(!super::can_star("s1", false));
    }

    #[test]
    fn a_star_on_a_file_that_left_is_not_counted() {
        let (dir, storage, file) = with_a_local_song("liked-count");
        let id = vizamba_storage::local_song_id(&path_key(&file).unwrap());
        let favourites = [id.as_str(), "local:s:gone", "s9"].map(String::from).into_iter().collect();
        let lib = storage.library().snapshot_with(false).unwrap();
        // The server's own count as they are: it may know songs this copy has not synced yet.
        assert_eq!(super::liked_count(&favourites, Some(&lib)), 2);
        assert_eq!(super::liked_count(&favourites, None), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn local_songs_do_not_count_as_a_fetched_library() {
        let (dir, storage, _) = with_a_local_song("server-count");
        let lib = storage.library().snapshot_with(true).unwrap();
        assert_eq!((lib.counts.songs, super::server_songs(&lib)), (1, 0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_picture_next_to_the_songs_becomes_their_cover_and_is_kept_once() {
        let dir = std::env::temp_dir().join(format!("vizamba-cover-{}", now_ms()));
        std::fs::create_dir_all(dir.join("album")).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(8, 8).write_to(&mut png, image::ImageFormat::Png).unwrap();
        std::fs::write(dir.join("album/Cover.PNG"), png.into_inner()).unwrap();
        std::fs::write(dir.join("album/one.mp3"), MP3_STUB).unwrap();
        std::fs::write(dir.join("album/two.mp3"), MP3_STUB).unwrap();
        let covers = dir.join("covers");
        let found = scan_local_folder(&dir, &covers).unwrap();
        assert_eq!(found.len(), 2);
        let id = found[0].cover.clone().expect("a cover");
        assert_eq!(found[1].cover.as_deref(), Some(id.as_str()));
        assert_eq!(std::fs::read_dir(&covers).unwrap().count(), 1, "one file for both songs");
        assert!(covers.join(format!("{id}.img")).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_lyrics_search_for_kac_finds_the_songs_and_marks_kac_in_the_middle_line() {
        use vizamba_storage::{textmatch::Query, IndexedLyrics, LyricsIndex};
        let songs: [(&str, &[&str]); 3] = [
            ("deneme", &["Son deneme (saat kaç", "saat kaç ki?)", "ne bileyim ben"]),
            ("gayret", &["Simülasyon hayat", "Kaç şansın var? Aldın kavga", "Zehir ve hırs"]),
            ("other", &["Hiçbir şey yok", "sadece sessizlik"]),
        ];
        let mut index = LyricsIndex::default();
        let mut rows = std::collections::HashMap::new();
        for (id, lines) in songs {
            let row = IndexedLyrics { synced: true, lines: lines.iter().enumerate().map(|(i, t)| (i as i64 * 4000, t.to_string())).collect(), fetched_ms: 1 };
            index.add(id, row.lines.iter().map(|(_, t)| t.as_str()));
            rows.insert(id, row);
        }
        for typed in ["kaç", "KAÇ", "kac", "Kaç"] {
            let q = Query::new(typed);
            let hits = index.search(&q, 10);
            let ids: Vec<&str> = hits.iter().map(|h| h.song_id.as_str()).collect();
            assert!(ids.contains(&"deneme") && ids.contains(&"gayret") && !ids.contains(&"other"), "{typed}: {ids:?}");
            for h in &hits {
                let sn = build_snippet(&rows[h.song_id.as_str()].lines, h.line, &q, 120, h.matches);
                let chars: Vec<char> = sn.line.chars().collect();
                let marked: Vec<String> = sn.ranges.iter().map(|r| chars[r.clone()].iter().collect()).collect();
                assert!(!marked.is_empty() && marked.iter().all(|m| m.to_lowercase() == "kaç"), "{typed} {}: {marked:?}", h.song_id);
            }
        }
        // The matching line is the middle of the three, so it is centred; the first line of a song gets an empty line above it.
        let q = Query::new("kaç");
        let sn = build_snippet(&rows["gayret"].lines, 1, &q, 120, 1);
        assert_eq!((sn.before.as_str(), sn.line.as_str(), sn.after.as_str()), ("Simülasyon hayat", "Kaç şansın var? Aldın kavga", "Zehir ve hırs"));
        let first = build_snippet(&rows["deneme"].lines, 0, &q, 120, 2);
        assert!(first.before.is_empty() && first.line == "Son deneme (saat kaç");
    }

    #[test]
    fn a_long_snippet_is_cut_around_the_match_and_keeps_it() {
        let text = format!("{} MATCH {}", "a".repeat(200), "b".repeat(200));
        let at = text.find("MATCH").unwrap();
        let (cut, ranges) = clamp_snippet(text, std::iter::once(at..at + 5).collect(), 60);
        assert!(cut.chars().count() <= 64 && cut.starts_with("… ") && cut.ends_with(" …"));
        let chars: Vec<char> = cut.chars().collect();
        assert_eq!(chars[ranges[0].clone()].iter().collect::<String>(), "MATCH");
        // A short one is left alone.
        assert_eq!(clamp_snippet("short".into(), std::iter::once(0..2).collect(), 60), ("short".to_string(), std::iter::once(0..2).collect()));
    }

    #[test]
    fn the_local_scan_finds_music_files_in_folders_and_names_them_by_their_file_when_they_have_no_tags() {
        let dir = std::env::temp_dir().join(format!("vizamba-local-{}", now_ms()));
        std::fs::create_dir_all(dir.join("sub/deeper")).unwrap();
        std::fs::create_dir_all(dir.join(".hidden")).unwrap();
        for f in ["b song.mp3", "sub/a song.FLAC", "sub/deeper/c.ogg", "notes.txt", "cover.jpg", ".hidden/x.mp3"] {
            std::fs::write(dir.join(f), MP3_STUB).unwrap();
        }
        let found = scan_local_folder(&dir, &dir.join("covers")).unwrap();
        let titles: Vec<&str> = found.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["a song", "b song", "c"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_moving_cover_next_to_local_files_is_kept_beside_its_still_one() {
        use image::{codecs::gif::GifEncoder, Delay, Frame, Rgba, RgbaImage};
        let dir = std::env::temp_dir().join(format!("vizamba-local-anim-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("one.mp3"), MP3_STUB).unwrap();
        let mut gif = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut gif);
            for i in 0..4u8 {
                let frame = Frame::from_parts(RgbaImage::from_pixel(16, 16, Rgba([i * 60, 20, 200, 255])), 0, 0, Delay::from_numer_denom_ms(80, 1));
                encoder.encode_frame(frame).unwrap();
            }
        }
        std::fs::write(dir.join("cover.gif"), &gif).unwrap();
        let covers = dir.join("covers");
        let found = scan_local_folder(&dir, &covers).unwrap();
        // The still cover is the first frame, as for any picture; the moving one is kept beside it.
        let id = found[0].cover.clone().expect("the folder's cover");
        assert!(covers.join(format!("{id}.img")).exists());
        let kept = std::fs::read(covers.join(format!("{id}.anim"))).unwrap();
        assert_eq!(vizamba_core::animcover::decode(&kept).unwrap().frames.len(), 4);
        // A still cover.gif is a cover and nothing more.
        let still = std::env::temp_dir().join(format!("vizamba-local-still-{}", now_ms()));
        std::fs::create_dir_all(&still).unwrap();
        std::fs::write(still.join("one.mp3"), MP3_STUB).unwrap();
        let mut one = Vec::new();
        GifEncoder::new(&mut one).encode_frame(Frame::from_parts(RgbaImage::from_pixel(8, 8, Rgba([9, 9, 9, 255])), 0, 0, Delay::from_numer_denom_ms(80, 1))).unwrap();
        std::fs::write(still.join("cover.gif"), &one).unwrap();
        let found = scan_local_folder(&still, &still.join("covers")).unwrap();
        let id = found[0].cover.clone().expect("a cover");
        assert!(still.join("covers").join(format!("{id}.img")).exists());
        assert!(!still.join("covers").join(format!("{id}.anim")).exists());
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&still).unwrap();
    }

    /// A FLAC file with these tags: its head says three seconds, and one silent frame follows.
    fn tagged_flac(tags: &[&str]) -> Vec<u8> {
        let mut out = b"fLaC".to_vec();
        out.extend([0, 0, 0, 34]);
        out.extend(4096u16.to_be_bytes());
        out.extend(4096u16.to_be_bytes());
        out.extend([0u8; 6]);
        out.extend(((44_100u64 << 44) | (1 << 41) | (15 << 36) | (44_100 * 3)).to_be_bytes());
        out.extend([0u8; 16]);
        let mut comments = Vec::new();
        comments.extend(0u32.to_le_bytes());
        comments.extend((tags.len() as u32).to_le_bytes());
        for t in tags {
            comments.extend((t.len() as u32).to_le_bytes());
            comments.extend(t.as_bytes());
        }
        out.push(0x84);
        out.extend(&(comments.len() as u32).to_be_bytes()[1..]);
        out.extend(comments);
        // 4096 samples at 44.1 kHz, two channels of 16 bits, each a single repeated zero.
        let crc = |bytes: &[u8], poly: u32, width: u32| {
            bytes.iter().fold(0u32, |c, &b| (0..8).fold(c ^ (u32::from(b) << (width - 8)), |c, _| if c & (1 << (width - 1)) != 0 { (c << 1) ^ poly } else { c << 1 } & ((1 << width) - 1)))
        };
        let mut frame = vec![0xFF, 0xF8, 0xC9, 0x18, 0x00];
        frame.push(crc(&frame, 0x07, 8) as u8);
        frame.extend([0u8; 6]);
        frame.extend((crc(&frame, 0x8005, 16) as u16).to_be_bytes());
        out.extend(frame);
        out
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_not_an_empty_one() {
        let dir = std::env::temp_dir().join(format!("vizamba-unread-{}", now_ms()));
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        let covers = dir.join("covers");
        assert_eq!(scan_local_folder(&dir.join("gone"), &covers), Err(ScanError::Unreadable));
        assert_eq!(scan_local_folder(&dir.join("empty"), &covers), Ok(Vec::new()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_scan_reads_genre_and_year() {
        let dir = std::env::temp_dir().join(format!("vizamba-tags-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("x.flac"), tagged_flac(&["TITLE=Harbour", "ALBUMARTIST=Various", "ARTIST=Ayla", "ALBUM=Summer", "GENRE=Dub", "DATE=2019-05-01", "TRACKNUMBER=4", "DISCNUMBER=2"])).unwrap();
        std::fs::write(dir.join("y.flac"), tagged_flac(&["ALBUMARTIST=Deniz"])).unwrap();
        let found = scan_local_folder(&dir, &dir.join("covers")).unwrap();
        let by = |name: &str| found.iter().find(|f| f.key.ends_with(name)).unwrap();
        let x = by("x.flac");
        assert_eq!((x.title.as_str(), x.artist.as_deref(), x.album_artist.as_deref(), x.album.as_deref()), ("Harbour", Some("Ayla"), Some("Various"), Some("Summer")));
        assert_eq!((x.genre.as_deref(), x.year, x.track, x.disc, x.secs), (Some("Dub"), Some(2019), Some(4), Some(2), 3));
        assert!(x.modified > 0);
        assert_eq!(local_path(&x.key), dir.join("x.flac"));
        // With only an album artist, that is also who plays.
        let y = by("y.flac");
        assert_eq!((y.title.as_str(), y.artist.as_deref(), y.album_artist.as_deref()), ("y", Some("Deniz"), Some("Deniz")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_program_called_song_mp3_is_passed_over_and_counted() {
        let dir = std::env::temp_dir().join(format!("vizamba-refused-{}", now_ms()));
        std::fs::create_dir_all(dir.join("album")).unwrap();
        std::fs::write(dir.join("album/real.mp3"), MP3_STUB).unwrap();
        std::fs::write(dir.join("album/virus.mp3"), b"MZ\x90\0\x03\0\0\0").unwrap();
        std::fs::write(dir.join("album/script.flac"), b"#!/bin/sh\nrm -rf ~\n").unwrap();
        std::fs::write(dir.join("album/notes.txt"), b"hello").unwrap();
        // A link to music outside the folder is not followed either.
        #[cfg(unix)]
        {
            let outside = std::env::temp_dir().join(format!("vizamba-outside-{}.mp3", now_ms()));
            std::fs::write(&outside, MP3_STUB).unwrap();
            std::os::unix::fs::symlink(&outside, dir.join("album/link.mp3")).unwrap();
        }
        let found = scan_local_folder(&dir, &dir.join("covers")).unwrap();
        assert_eq!(found.len(), 1, "only the real music file");
        assert!(found[0].key.ends_with("real.mp3"));
        assert_eq!(LOCAL_REFUSED.load(std::sync::atomic::Ordering::Relaxed), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_file_whose_name_is_not_text_is_still_found_where_it_is() {
        use std::os::unix::ffi::OsStrExt;
        let dir = std::env::temp_dir().join(format!("vizamba-bytes-{}", now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let odd = dir.join(std::ffi::OsStr::from_bytes(b"caf\xe9.mp3"));
        std::fs::write(&odd, MP3_STUB).unwrap();
        let found = scan_local_folder(&dir, &dir.join("covers")).unwrap();
        assert_eq!(local_path(&found[0].key), odd);
        assert!(found[0].key.ends_with(".mp3"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lyric_slots_hold_every_wrapped_line_and_never_shrink_below_one() {
        let slot = |line: &str, text_w: f32| App::lyric_slot_h(line, 18.0, text_w, 16.0, 1.3);
        let one_line = 18.0 * 1.3 + 16.0;
        assert_eq!(slot("", 280.0), one_line);
        assert_eq!(slot("short", 280.0), one_line);
        let long = slot(&"word ".repeat(40), 280.0);
        assert!(long >= 4.0 * 18.0 * 1.3 + 16.0, "200 characters in 280 px need several lines, got {long}");
        // A wider view never needs more room.
        assert!(slot(&"word ".repeat(40), 560.0) <= long);
        assert!(App::lyric_slot_h("short", 18.0, 280.0, 16.0, 1.5) > one_line);
    }

    #[test]
    fn a_line_is_sung_word_by_word_when_the_file_says_so_and_swept_when_it_does_not() {
        use vizamba_core::subsonic::{LyricLine, WordTime};
        let close = |a: Option<f32>, b: f32| a.is_some_and(|a| (a - b).abs() < 1e-4);
        let plain = LyricLine { start_ms: Some(1000), text: "hello world".to_string(), words: Vec::new() };
        let est = 3 * ui::theme::lyrics::SYLLABLE_MS;
        assert!(close(sung_progress(&plain, Some(60_000), 500, &[]), 0.0));
        assert!(close(sung_progress(&plain, Some(60_000), 1000 + est / 2, &[]), 0.5));
        assert!(close(sung_progress(&plain, Some(60_000), 9000, &[]), 1.0), "a long gap after a line does not make the sweep crawl");
        assert!(close(sung_progress(&plain, Some(1400), 1200, &[]), 0.5), "never longer than the window");
        assert!(close(sung_progress(&plain, None, 1000, &[]), 0.0));
        let sung = [(1000, 2000), (3000, 4000)];
        assert!(close(sung_progress(&plain, Some(60_000), 1500, &sung), 500.0 / 2000.0));
        assert!(close(sung_progress(&plain, Some(60_000), 4000, &sung), 1.0));
        assert!(close(sung_progress(&plain, Some(60_000), 30_000, &sung), 1.0), "held through the instrumental");
        let words = LyricLine {
            start_ms: Some(1000),
            text: "Hello world".to_string(),
            words: vec![WordTime { at_ms: 1000, at_char: 0 }, WordTime { at_ms: 2000, at_char: 6 }],
        };
        assert!(close(sung_progress(&words, Some(3000), 900, &[]), 0.0));
        assert!(close(sung_progress(&words, Some(3000), 1500, &[]), 2.5 / 11.0), "halfway through Hello, which ends at its last letter");
        assert!(close(sung_progress(&words, Some(3000), 1999, &[]), 4.995 / 11.0));
        assert!(close(sung_progress(&words, Some(3000), 2000, &[]), 6.0 / 11.0), "the next word starts where it is written");
        assert!(close(sung_progress(&words, Some(3000), 2500, &[]), 8.5 / 11.0));
        assert!(close(sung_progress(&words, Some(3000), 9000, &[]), 1.0));
        assert_eq!(sung_progress(&LyricLine::default(), Some(1), 1, &[]), None);
    }

    #[test]
    fn a_remembered_page_is_the_same_page_wherever_it_was_scrolled_but_not_with_another_search() {
        let page = |search: &str, scroll: f32| PageState { nav: Nav::Songs, artist: None, genre: None, overlay: Some(Overlay::Album("al".into())), search: search.into(), scroll, albums_shown: 0, artists_shown: 0, settings: None, person: None, people: None };
        assert_eq!(page("kar", 10.0), page("kar", 900.0));
        assert_ne!(page("kar", 0.0), page("kare", 0.0));
        assert_ne!(page("", 0.0), PageState { overlay: None, ..page("", 0.0) });
        // Two settings pages are two pages, so Back and Forward can walk between them.
        let settings = |sub| PageState { settings: Some(SettingsPlace { category: SettingsCategory::Playback, sub, output: None }), ..page("", 0.0) };
        assert_ne!(settings(None), settings(Some(prefs_view::Sub::Transitions)));
    }

    #[test]
    fn the_sweep_has_a_soft_edge_that_runs_from_nothing_to_everything() {
        assert_eq!(sweep_weights(10, 0.0, 4.0), (0, vec![]));
        assert_eq!(sweep_weights(10, 1.0, 4.0), (10, vec![]));
        let (full, blend) = sweep_weights(10, 0.5, 4.0);
        assert_eq!((full, blend), (4, vec![0.75, 0.5, 0.25]));
        let mut last = 0.0;
        for k in 0..=100 {
            let (full, blend) = sweep_weights(20, k as f32 / 100.0, 4.0);
            let covered = full as f32 + blend.iter().sum::<f32>();
            assert!(covered >= last - 1e-4, "the sweep never goes backwards");
            last = covered;
        }
    }

    #[test]
    fn the_current_lyric_line_skips_gaps_and_waits_for_the_first_line() {
        use vizamba_core::subsonic::LyricLine;
        let l = |ms: i64, t: &str| LyricLine { start_ms: Some(ms), text: t.to_string(), ..Default::default() };
        let lines = vec![l(1000, "one"), l(2000, "two"), l(3000, ""), l(4000, "four"), l(4000, "four b")];
        assert_eq!(current_lyric_line(&lines, 500, None), None, "before the first line");
        assert_eq!(current_lyric_line(&lines, 1500, None), Some(0));
        assert_eq!(current_lyric_line(&lines, 3500, None), Some(1), "a gap keeps the line before it");
        assert_eq!(current_lyric_line(&lines, 4500, None), Some(3), "the first of lines at the same time");
        assert_eq!(current_lyric_line(&lines, 4500, Some(4)), Some(4), "the clicked one of them");
        assert_eq!(current_lyric_line(&lines, 3900, Some(3)), Some(3), "a seek that landed just before the clicked line");
        assert_eq!(current_lyric_line(&[l(0, ""), l(500, "x")], 100, None), None, "only a gap so far");
        // An empty line right before its line, at the same time, must not hold the highlight back.
        let pairs = vec![l(1000, "a"), l(2000, ""), l(2000, "b"), l(3000, "c")];
        assert_eq!(current_lyric_line(&pairs, 2500, None), Some(2));
    }

    #[test]
    fn big_windows_scale_everything_up_in_small_steps_and_never_below_the_design_size() {
        let at = |w: f32, h: f32| App::auto_scale_for(Size::new(w, h));
        assert_eq!(at(1280.0, 800.0), 1.0);
        assert_eq!(at(1920.0, 1080.0), 1.0);
        let ultrawide = at(3440.0, 1440.0);
        assert!(ultrawide > 1.4 && ultrawide < 1.6, "{ultrawide}");
        assert_eq!(at(3840.0, 2160.0), ui::theme::zoom::AUTO_MAX);
        assert_eq!(at(10_000.0, 10_000.0), ui::theme::zoom::AUTO_MAX);
        assert!(at(2560.0, 1440.0) > at(1920.0, 1200.0));
        let steps = (at(3440.0, 1440.0) / ui::theme::zoom::AUTO_STEP).round() * ui::theme::zoom::AUTO_STEP;
        assert!((steps - ultrawide).abs() < 1e-4, "the scale moves in steps of {}", ui::theme::zoom::AUTO_STEP);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_installed_copy_replaces_itself_from_the_tarball() {
        let root = std::env::temp_dir().join(format!("sg-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("prefix/bin")).unwrap();
        std::fs::write(root.join("new-binary"), "#!/bin/sh\nexit 0\n").unwrap();
        // An install made while the program was called SoundEra.
        std::fs::write(root.join("prefix/bin/soundera"), "old").unwrap();
        std::fs::create_dir_all(root.join("prefix/share/soundera")).unwrap();
        std::fs::write(root.join("prefix/share/soundera/installed"), "prefix").unwrap();
        std::fs::create_dir_all(root.join("prefix/share/applications")).unwrap();
        std::fs::write(root.join("prefix/share/applications/soundera.desktop"), "[Desktop Entry]\n").unwrap();
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/linux/build-tarball.sh");
        let built = std::process::Command::new("bash").arg(script).arg("9.9.9").arg(root.join("new-binary")).arg(root.join("dist")).status().unwrap();
        assert!(built.success());
        let tarball = root.join("dist/Vizamba-9.9.9-linux-x86_64.tar.gz");
        apply_installed_update(&tarball, &root.join("prefix")).unwrap();
        assert_eq!(std::fs::read_to_string(root.join("prefix/bin/vizamba")).unwrap(), "#!/bin/sh\nexit 0\n");
        assert!(root.join("prefix/share/vizamba/installed").exists());
        assert!(root.join("prefix/share/applications/vizamba.desktop").exists());
        assert!(!tarball.exists(), "the downloaded file is removed once it is installed");
        assert_eq!(std::fs::read_dir(root.join("dist")).unwrap().count(), 0, "nothing is left unpacked beside it");
        // The old name's files are gone; its path still starts the program, which the old copy does after updating.
        assert!(!root.join("prefix/share/soundera").exists() && !root.join("prefix/share/applications/soundera.desktop").exists());
        assert_eq!(std::fs::read_link(root.join("prefix/bin/soundera")).unwrap(), std::path::Path::new("vizamba"));
        let uninstall = root.join("prefix/share/vizamba/uninstall.sh");
        assert!(std::process::Command::new("sh").arg(uninstall).arg("--prefix").arg(root.join("prefix")).output().unwrap().status.success());
        assert!(std::fs::symlink_metadata(root.join("prefix/bin/soundera")).is_err() && !root.join("prefix/bin/vizamba").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn installing_over_soundera_cleans_up_after_its_data_has_already_moved() {
        // Vizamba was started before it was installed, so SoundEra's install marker went along with its data.
        let root = std::env::temp_dir().join(format!("sg-reinstall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let prefix = root.join("prefix");
        let (apps, icons) = (prefix.join("share/applications"), prefix.join("share/icons/hicolor/256x256/apps"));
        for dir in [prefix.join("bin"), prefix.join("share/vizamba"), apps.clone(), icons.clone()] {
            std::fs::create_dir_all(dir).unwrap();
        }
        std::fs::write(root.join("new-binary"), "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::write(prefix.join("bin/soundera"), "old").unwrap();
        std::fs::write(prefix.join("share/vizamba/installed"), "prefix").unwrap();
        std::fs::write(apps.join("soundera.desktop"), format!("[Desktop Entry]\nExec=\"{}/bin/soundera\"\n", prefix.display())).unwrap();
        std::fs::write(icons.join("soundera.png"), "old").unwrap();
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/linux/build-tarball.sh");
        let built = std::process::Command::new("bash").arg(script).arg("9.9.9").arg(root.join("new-binary")).arg(root.join("dist")).status().unwrap();
        assert!(built.success());
        apply_installed_update(&root.join("dist/Vizamba-9.9.9-linux-x86_64.tar.gz"), &prefix).unwrap();
        assert!(apps.join("vizamba.desktop").exists());
        assert!(!apps.join("soundera.desktop").exists() && !icons.join("soundera.png").exists(), "the old menu entry and icon are gone");
        assert_eq!(std::fs::read_link(prefix.join("bin/soundera")).unwrap(), std::path::Path::new("vizamba"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_zoom_list_runs_from_the_least_to_the_most_in_steps_and_snaps_odd_values() {
        let all = ZoomChoice::all();
        assert_eq!((all.first().copied(), all.last().copied()), (Some(ZoomChoice(60)), Some(ZoomChoice(200))));
        assert_eq!(all.len(), 15);
        assert_eq!(ZoomChoice::of(1.0), ZoomChoice(100));
        assert_eq!(ZoomChoice::of(1.05), ZoomChoice(110));
        assert_eq!(ZoomChoice::of(9.0), ZoomChoice(200));
        assert_eq!(ZoomChoice(120).to_string(), "120%");
        assert!((ZoomChoice(120).factor() - 1.2).abs() < 1e-6);
    }

    #[test]
    fn wide_scripts_wrap_much_sooner_than_latin() {
        // 280 px at 18 px holds about 14 wide characters, but over 20 Latin ones.
        let cjk = "あいうえおかきくけこさしすせそた"; // 16 wide characters
        assert!(App::lyric_rows(cjk, 18.0, 280.0) >= 2, "16 CJK characters do not fit one row");
        assert_eq!(App::lyric_rows("sixteen letters.", 18.0, 280.0), 1);
        // Cyrillic is wider than Latin too.
        assert!(App::lyric_rows(&"привет мир ".repeat(4), 18.0, 280.0) > App::lyric_rows(&"hello you ".repeat(4), 18.0, 280.0) - 1);
        // One long word breaks across rows instead of overflowing.
        assert!(App::lyric_rows(&"a".repeat(80), 18.0, 280.0) >= 3);
        assert_eq!(App::lyric_rows("", 18.0, 280.0), 1);
    }
}
