//! What is remembered between runs: the layout, the shortcuts and the playback options.
//!
//! One JSON file in the user's config directory. Layouts live in named *profiles* (only
//! `default` is used for now, but the file is ready for more). Anything missing from the
//! file keeps its default, so files from older versions keep working, and a damaged file
//! is moved aside (`.bad`) instead of being lost.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::ui::palette;
use serde::{Deserialize, Serialize};

use crate::layout::Layout;

pub const VERSION: u32 = 1;
const DEFAULT_PROFILE: &str = "default";

/// A pin as the old versions wrote it into `settings.json` (read once by the importer).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LegacyPin {
    pub kind: String,
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub layout: Layout,
}

fn yes() -> bool {
    true
}

/// The LOCAL label: only when it is switched on, there is a server's library to tell a thing apart from, and the thing
/// is only on this device.
pub fn shows_local_label(setting: bool, has_server_library: bool, local: bool) -> bool {
    setting && has_server_library && local
}

/// What happens to a music folder's songs once there may be a server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalAfter {
    /// They join the library without a question.
    Include,
    /// The user is asked.
    Ask,
    /// Nothing to do.
    Leave,
}

/// `used_without_server`: the songs were the library until the server came, so they stay in it.
pub fn local_after(choice: Option<bool>, used_without_server: bool, has_server: bool, has_folder: bool) -> LocalAfter {
    if !has_folder || choice.is_some() || !has_server {
        LocalAfter::Leave
    } else if used_without_server {
        LocalAfter::Include
    } else {
        LocalAfter::Ask
    }
}

/// Are the local songs part of the library's lists? Without a server they are the library.
pub fn include_local(choice: Option<bool>, has_server: bool) -> bool {
    !has_server || choice == Some(true)
}

/// Settings added with the settings sub-pages. Each has a default, so a file written before it existed still loads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Colour behind the player bar, and how strong it is (percent).
    pub bar_glow: bool,
    pub glow_strength: u32,
    /// Automatic actions: Next and Previous while paused stay paused; what a skip does to Repeat One (0 keep, 1 repeat all);
    /// whether Repeat One survives closing (0 remember, 1 off); whether a "stop" from outside is ignored.
    pub skip_keeps_pause: bool,
    pub repeat_one_skip: u8,
    pub repeat_one_after: u8,
    pub ignore_remote_stop: bool,
    /// What one, two and three presses of the Play/Pause key do (places in `presses`).
    pub presses: [u8; 3],
    /// The sound moves to another output that exists (chosen, the system's default changed, a new device took over):
    /// pause instead of going on there. Unplugging is `keep_playing_on_device_loss`.
    pub pause_on_output_change: bool,
    /// Where downloaded songs are kept (`None`: the usual cache folder).
    pub cache_dir: Option<String>,
    /// Room for the playing song and those loaded ahead, in MB.
    pub playback_mb: u32,
    pub downloads_at_once: u32,
    /// How many of the next songs are loaded ahead, and whether the first song of a list opened is.
    pub next_songs: u32,
    pub first_of_list: bool,
    pub keep_covers: bool,
    pub full_covers: bool,
    /// Kept offline by rule: favourites, chosen playlists, this many of the newest albums; at most this much (MB, 0: no limit).
    pub auto_favourites: bool,
    pub auto_playlists: Vec<String>,
    pub auto_newest: u32,
    pub auto_most_mb: u64,
    /// Recently played songs not listened to for this many months are removed (0: never).
    pub unplayed_months: u32,
    /// Advanced > Diagnostics.
    pub detailed_log: bool,
    pub outlines: bool,
    pub figures: bool,
    /// The outputs that have been seen, by the system's name for them.
    pub outputs: BTreeMap<String, Output>,
    /// Smart fade picks each join from the songs' loudness, overlapping at most `smart_most` seconds.
    pub smart_fade: bool,
    pub smart_most: u32,
    /// Added to loudness levelling, in dB.
    pub preamp_db: i32,
    /// The most kbit/s asked of the server for playing (0: the original), and whether it was typed rather than picked.
    pub stream_kbps: u32,
    pub stream_custom: bool,
    /// The server converts to MP3 instead of Opus.
    pub converted_mp3: bool,
    /// The most kbit/s for songs kept offline (0: the original).
    pub kept_kbps: u32,
    /// The version that ran last (so an update is said once) and the newest one already rung for.
    pub ran_version: String,
}

/// The sound settings an output can have of its own.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub gap_ms: u32,
    pub crossfade: usize,
    pub smart_fade: bool,
    pub smart_most: u32,
    pub replay_gain: usize,
    pub preamp_db: i32,
    pub eq_on: bool,
    pub eq_gains: Vec<f32>,
}

/// What an output is: decides its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OutputKind {
    #[default]
    Speaker,
    Earphones,
    Headset,
}

/// One output: what the system calls it, and its own sound settings when it does not use the defaults.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Output {
    pub name: String,
    pub kind: OutputKind,
    pub own: Option<Sound>,
}

/// The most downloads at once and songs loaded ahead; the room for recently played songs on a new install, in MB.
pub const DOWNLOADS_MOST: u32 = 6;
pub const NEXT_MOST: u32 = 5;
pub const NEW_CACHE_MB: u32 = 10_240;

/// The longest smart fade's range and default, in seconds.
pub const SMART_LEAST: u32 = 2;
pub const SMART_MOST: u32 = 12;
pub const SMART_DEFAULT: u32 = 8;

/// The levelling preamp's range, in dB.
pub const PREAMP_MOST: i32 = 12;

impl Default for Prefs {
    fn default() -> Self {
        Prefs { bar_glow: true, glow_strength: crate::ui::theme::glow::STRENGTH_DEFAULT, smart_fade: false, smart_most: SMART_DEFAULT, outputs: BTreeMap::new(), auto_favourites: false, auto_playlists: Vec::new(), auto_newest: 0, auto_most_mb: 10_240, unplayed_months: 0, detailed_log: false, outlines: false, figures: false, cache_dir: None, playback_mb: 512, downloads_at_once: 2, next_songs: 1, first_of_list: false, keep_covers: true, full_covers: false, skip_keeps_pause: false, repeat_one_skip: 0, repeat_one_after: 0, ignore_remote_stop: false, presses: crate::presses::DEFAULT, pause_on_output_change: false, preamp_db: 0, stream_kbps: 0, stream_custom: false, converted_mp3: false, kept_kbps: 0, ran_version: String::new() }
    }
}

impl Prefs {
    /// Every number back inside its range (the file may have been edited by hand).
    pub fn checked(mut self) -> Self {
        use crate::ui::theme::glow as g;
        use vizamba_core::download::{BITRATE_LEAST, BITRATE_MOST};
        self.glow_strength = self.glow_strength.clamp(g::STRENGTH_LEAST, g::STRENGTH_MOST);
        self.preamp_db = self.preamp_db.clamp(-PREAMP_MOST, PREAMP_MOST);
        self.smart_most = self.smart_most.clamp(SMART_LEAST, SMART_MOST);
        self.downloads_at_once = self.downloads_at_once.clamp(1, DOWNLOADS_MOST);
        self.next_songs = self.next_songs.clamp(1, NEXT_MOST);
        for kbps in [&mut self.stream_kbps, &mut self.kept_kbps] {
            if *kbps > 0 {
                *kbps = (*kbps).clamp(BITRATE_LEAST, BITRATE_MOST);
            }
        }
        self
    }
}

/// Where the user was when the program was last used. Empty: Home.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LastPage {
    /// The navigation entry, and on Settings its category.
    pub page: String,
    pub category: String,
    /// What was open on that page.
    pub artist: Option<(String, String)>,
    pub genre: Option<String>,
    pub album: Option<String>,
    pub playlist: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub active_profile: String,
    pub profiles: BTreeMap<String, Profile>,
    /// Keyboard shortcuts, one `action = binding` line each (see `Keymap::to_lines`).
    pub keymap: Vec<String>,
    /// Indexes into the app's option lists (transition and ReplayGain buttons).
    pub crossfade: usize,
    /// The silent pause between a song that ends and the next one, in milliseconds (0 = off).
    #[serde(default)]
    pub gap_ms: u32,
    pub replay_gain: usize,
    /// When the sound device goes away (headphones unplugged): keep playing on the next one instead of pausing.
    pub keep_playing_on_device_loss: bool,
    pub volume: f32,
    /// Closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// The window draws its own title bar instead of the system one.
    pub custom_title_bar: bool,
    pub desktop_entry: bool,
    /// Download a new version as soon as one is found (a new version is always looked for
    /// when the program starts).
    pub auto_update: bool,
    pub cache_limit_mb: u32,
    /// The server in use (address and user name; the password is in the keyring).
    pub server_url: String,
    pub server_user: String,
    /// "subsonic" or "jellyfin": which API the server speaks (found out when connecting).
    pub server_kind: String,
    /// Set once a login was made (or removed) on the Settings page: the
    /// `VIZAMBA_*` environment variables are then ignored.
    pub ignore_env_login: bool,
    /// Take the accent colour from the playing album's cover.
    pub accent_from_cover: bool,
    /// Slowly move the gradient behind the player bar.
    pub background_motion: bool,
    /// Things move to their new place instead of jumping (the Animations switch).
    pub animations: bool,
    /// The edges of buttons light up near the pointer (the Pointer light switch).
    pub pointer_light: bool,
    /// The pointer light takes the accent colour instead of the text colour (a child of Pointer light).
    pub pointer_accent: bool,
    /// A cat or a dog follows the pointer (Settings > Pets); off unless chosen.
    pub pet: bool,
    /// Which one (its id), and its size, speed and distance from the pointer: 0, 1 or 2, small to large.
    pub pet_kind: String,
    pub pet_size: usize,
    pub pet_speed: usize,
    pub pet_distance: usize,
    /// How many frames the strip of the user's own pet is cut into (0: not chosen, or a GIF, which has its own).
    pub pet_own_frames: usize,
    pub theme: palette::Style,
    pub theme_light: bool,
    pub own_theme: palette::Own,
    /// The user's own themes, each with a name (the first one is the old single My theme), and which one is chosen.
    #[serde(default)]
    pub own_themes: Vec<NamedOwn>,
    #[serde(default)]
    pub own_index: usize,
    /// The settings that came with the settings sub-pages.
    pub prefs: Prefs,
    /// Which way it moves: a place in `glow::BarMotion::ALL`.
    pub bar_motion: usize,
    /// How Home's most played albums look: cards (the default) or the classic row.
    pub home_albums: crate::home::HomeAlbums,
    #[serde(default)]
    pub home_cards: crate::home::HomeCards,
    /// The album page's large cover moves when its file is animated (off at first).
    #[serde(default)]
    pub animated_covers: bool,
    /// The lyrics section in the queue panel is open.
    pub lyrics_open: bool,
    /// The height the user gave the lyrics section (none: half of the queue panel).
    #[serde(default)]
    pub lyrics_h: Option<f32>,
    pub lyric_size: usize,
    pub lyric_gap: usize,
    pub lyric_line_height: usize,
    pub lyric_bold: bool,
    pub lyric_jump_plays: bool,
    pub lyric_karaoke: bool,
    #[serde(alias = "lyric_soundera")]
    pub lyric_vizamba: bool,
    pub online_server_bio: bool,
    pub online_wikipedia: bool,
    pub online_audiodb: bool,
    pub online_lrclib: bool,
    /// Filling artists after a sync from the server and then from the internet (0 ask, 1 always, 2 never), lyrics saved
    /// ahead, the step that was running, and how many songs lacked timed lyrics when the internet was last offered.
    #[serde(default)]
    pub fill_server: u8,
    #[serde(default)]
    pub fill_web: u8,
    #[serde(default)]
    pub lyrics_ahead: bool,
    #[serde(default)]
    pub fill_running: u8,
    #[serde(default)]
    pub fill_quiet_songs: usize,
    #[serde(default)]
    pub fill_parts: u8,
    /// The biography question of a first connect to a server is still owed: it is asked at the next start.
    #[serde(default)]
    pub fill_later: bool,
    pub lyric_full_queue: bool,
    pub lyric_queue_left: bool,
    /// The floating widget shortcut on Home: which widget, how big its popup is (0 to 2), and whether it is shown.
    pub dock_item: crate::layout::Item,
    pub dock_size: usize,
    pub dock_visible: bool,
    /// The shortcut's background (2 soft accent, anything else the default; 1 was Black, gone 2026-12-25) and whether it slides away while its widget is open.
    pub dock_bg: usize,
    pub dock_auto_hide: bool,
    /// Whether a click on the page outside the popup closes it.
    pub dock_close_outside: bool,
    /// Where the shortcut is between the page's corners: 0 to 1 from the right and from the bottom (0, 0 is the bottom right corner).
    pub dock_fx: f32,
    pub dock_fy: f32,
    pub avoided: crate::avoid::Avoided,
    pub avoid_play: usize,
    pub avoid_remove: usize,
    pub avoid_search: bool,
    pub avoid_search_note: bool,
    pub zoom: f32,
    pub visualizer: usize,
    /// The full screen shows the visualizer in place of the lyrics.
    #[serde(default)]
    pub full_visualizer: bool,
    pub eq_on: bool,
    pub eq_gains: Vec<f32>,
    pub eq_profiles: Vec<crate::equalizer::Profile>,
    pub auto_scale: bool,
    #[serde(rename = "accent_logo")]
    pub logo_accent: bool,
    /// When the library is fetched from the server by itself: an index into `autosync::CHOICES`.
    pub library_sync: usize,
    /// The language's code (`i18n::Language::code`); none means "as the system says".
    pub language: Option<String>,
    /// A server has connected once, or "later" was chosen.
    pub welcomed: bool,
    /// Edit Mode's quick tip has been shown: it comes once, and then stands under INFO only.
    pub edit_tip_seen: bool,
    /// The first close to the tray said where Vizamba goes.
    pub tray_hint_seen: bool,
    pub support_reminder: bool,
    pub support_since: u64,
    pub support_asked: u64,
    /// The progress line's right-hand time shows what is left instead of the length.
    pub show_remaining: bool,
    /// Gather the lyrics of the library for the lyrics search (on by default).
    pub lyrics_index: bool,
    /// Online activity: share what plays now and see what the others play (on by default).
    pub share_activity: bool,
    /// "Show this device to my other devices" (on by default), this install's id on that list and the name it goes by.
    #[serde(default = "yes")]
    pub show_devices: bool,
    /// Look for speakers and screens on the local network to cast to (off until the user says so).
    #[serde(default)]
    pub cast_scan: bool,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub device_name: String,
    /// Address of an optional Vizamba Activity service next to the server (empty = only the server).
    #[serde(default)]
    pub activity_service: String,
    /// Online activity widget: show only the people you follow.
    #[serde(default)]
    pub activity_only_following: bool,
    /// The user chose "I'll add a server later" on the setup screen.
    pub setup_later: bool,
    /// The question about mixes was answered (or the setup's own switch was passed), by any login.
    pub mixes_asked: bool,
    /// The logins (user@server) that answered it.
    pub mixes_asked_for: Vec<String>,
    /// The mixes this computer pinned once: one that is unpinned stays unpinned.
    pub mixes_pinned: Vec<String>,
    /// The page that was open, so the next start opens on it.
    pub last_page: LastPage,
    /// The folder with the user's own music files (Local music).
    pub local_folder: Option<String>,
    /// "Include local music in your library", beside a server's; none until the user is asked.
    pub local_included: Option<bool>,
    /// "Show the Local label" on local songs beside a server's (on by default).
    pub local_label: bool,
    /// The small lyrics window's size (width and the height below its title bar), remembered
    /// separately for the form with lyrics and the short form without them.
    pub mini_full: Option<(f32, f32)>,
    pub mini_compact: Option<(f32, f32)>,
    /// Which Home sections are shown, in what order, and which are pinned.
    pub home: crate::home::HomeLayout,
    /// Pins now live in the database; this is only read from an old file, and never written.
    #[serde(rename = "pinned", skip_serializing)]
    pub legacy_pins: Vec<LegacyPin>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            active_profile: DEFAULT_PROFILE.to_string(),
            profiles: BTreeMap::from([(DEFAULT_PROFILE.to_string(), Profile { layout: Layout::default() })]),
            keymap: Vec::new(), // empty = all defaults
            lyrics_h: None,
            crossfade: 0,
            gap_ms: 0,
            keep_playing_on_device_loss: false,
            replay_gain: 0,
            volume: 1.0,
            close_to_tray: false,
            custom_title_bar: true,
            desktop_entry: true,
            auto_update: true,
            cache_limit_mb: 2048,
            server_url: String::new(),
            server_user: String::new(),
            server_kind: String::new(),
            ignore_env_login: false,
            accent_from_cover: true,
            background_motion: true,
            animations: true,
            pointer_light: true,
            pointer_accent: true,
            pet: false,
            pet_kind: "cat-ginger".into(),
            pet_size: 1,
            pet_speed: 1,
            pet_distance: 1,
            pet_own_frames: 0,
            theme: palette::Style::Vizamba,
            theme_light: false,
            own_theme: palette::Own::default(),
            own_themes: Vec::new(),
            own_index: 0,
            prefs: Prefs::default(),
            bar_motion: 0,
            home_albums: Default::default(),
            home_cards: Default::default(),
            animated_covers: false,
            lyrics_open: false,
            lyric_size: 1,
            lyric_gap: 1,
            lyric_line_height: 1,
            lyric_bold: false,
            lyric_jump_plays: true,
            lyric_karaoke: true,
            lyric_vizamba: true,
            online_server_bio: true,
            online_wikipedia: false,
            online_audiodb: false,
            online_lrclib: false,
            fill_server: 0,
            fill_web: 0,
            lyrics_ahead: false,
            fill_running: 0,
            fill_quiet_songs: 0,
            fill_parts: 0,
            fill_later: false,
            lyric_full_queue: false,
            lyric_queue_left: false,
            dock_item: crate::layout::Item::Equalizer,
            dock_size: 1,
            dock_visible: true,
            dock_bg: 0,
            dock_auto_hide: false,
            dock_close_outside: false,
            dock_fx: 0.0,
            dock_fy: 0.0,
            avoided: crate::avoid::Avoided::default(),
            avoid_play: 0,
            avoid_remove: 0,
            avoid_search: false,
            avoid_search_note: true,
            zoom: crate::ui::theme::zoom::DEFAULT,
            visualizer: 0,
            full_visualizer: false,
            eq_on: false,
            eq_gains: vec![0.0; vizamba_audio::eq::BANDS],
            eq_profiles: Vec::new(),
            auto_scale: true,
            logo_accent: false,
            library_sync: crate::autosync::DEFAULT,
            language: None,
            welcomed: false,
            edit_tip_seen: false,
            tray_hint_seen: false,
            support_reminder: true,
            support_since: 0,
            support_asked: 0,
            show_remaining: false,
            lyrics_index: true,
            share_activity: true,
            show_devices: true,
            cast_scan: false,
            device_id: String::new(),
            device_name: String::new(),
            // No Activity service is filled in: each person connects their own.
            activity_service: String::new(),
            activity_only_following: false,
            setup_later: false,
            mixes_asked: false,
            mixes_asked_for: Vec::new(),
            mixes_pinned: Vec::new(),
            last_page: LastPage::default(),
            local_folder: None,
            local_included: None,
            local_label: true,
            mini_full: None,
            mini_compact: None,
            home: crate::home::HomeLayout::default(),
            legacy_pins: Vec::new(),
        }
    }
}

impl Settings {
    /// The layout of the active profile (the factory layout if it is missing).
    pub fn layout(&self) -> Layout {
        self.profiles.get(&self.active_profile).map(|p| p.layout.clone()).unwrap_or_default()
    }

    pub fn set_layout(&mut self, layout: Layout) {
        self.profiles.insert(self.active_profile.clone(), Profile { layout });
    }
}

/// `~/.config/vizamba/settings.json` (or the platform's equivalent).
pub fn default_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("vizamba").join("settings.json")
}

/// Read the settings. A missing file is normal (defaults); an unreadable one is moved
/// aside and reported in the returned note.
/// One of the user's own themes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedOwn {
    pub name: String,
    pub own: palette::Own,
}

impl Settings {
    /// Every setting back to its default. What is the user's own stays: the login, the layout and Home, the local folder,
    /// the volume, and the data kept in the settings file (the avoided list, own themes, equalizer profiles, the Activity
    /// address).
    pub fn reset(&self) -> Settings {
        let before = self;
        let mut fresh = Settings {
            active_profile: before.active_profile.clone(),
            profiles: before.profiles.clone(),
            server_url: before.server_url.clone(),
            server_user: before.server_user.clone(),
            server_kind: before.server_kind.clone(),
            ignore_env_login: before.ignore_env_login,
            welcomed: before.welcomed,
            edit_tip_seen: before.edit_tip_seen,
            tray_hint_seen: before.tray_hint_seen,
            support_reminder: before.support_reminder,
            support_since: before.support_since,
            support_asked: before.support_asked,
            setup_later: before.setup_later,
            device_id: before.device_id.clone(),
            device_name: before.device_name.clone(),
            // A reset never shows a hidden device again.
            show_devices: before.show_devices && Settings::default().show_devices,
            local_folder: before.local_folder.clone(),
            home: before.home.clone(),
            volume: before.volume,
            cache_limit_mb: NEW_CACHE_MB,
            avoided: before.avoided.clone(),
            eq_profiles: before.eq_profiles.clone(),
            activity_service: before.activity_service.clone(),
            // A reset never turns sharing on: someone who switched it off stays private.
            share_activity: before.share_activity && Settings::default().share_activity,
            own_themes: before.own_themes.clone(),
            own_index: before.own_index,
            own_theme: before.own_theme,
            ..Default::default()
        };
        fresh.prefs.cache_dir = before.prefs.cache_dir.clone();
        fresh
    }
}

pub fn load(path: &Path) -> (Settings, Option<String>) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        // A new install keeps more recently played songs; one with a settings file keeps what it chose.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Settings { cache_limit_mb: NEW_CACHE_MB, ..Settings::default() }, None),
        // There is a file but it cannot be read (another encoding, a lock): not a new install.
        Err(e) => return (Settings::default(), Some(keep_aside(path, &e))),
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(s) => (s, None),
        Err(e) => (Settings::default(), Some(keep_aside(path, &e))),
    }
}

/// The settings as they are on disk, for a look before start-up: an unreadable file stays where it is, for [`load`] to report.
pub fn peek(path: &Path) -> Settings {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Files that could be neither read nor moved aside: they are not written over until the next start.
static HELD: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Moves an unreadable settings file out of the way, or holds it where it is, and says which.
fn keep_aside(path: &Path, why: &dyn std::fmt::Display) -> String {
    let aside = path.with_extension("json.bad");
    match std::fs::rename(path, &aside) {
        Ok(()) => crate::i18n::trf("Settings were unreadable ({}); the old file was kept as {}", &[why.to_string(), aside.display().to_string()]),
        Err(_) => {
            if let Ok(mut held) = HELD.lock() {
                held.push(path.to_path_buf());
            }
            crate::i18n::trf("Settings were unreadable ({}); {} is left as it is and nothing is saved until Vizamba starts again", &[why.to_string(), path.display().to_string()])
        }
    }
}

/// Write the settings (to a temporary file first, so a crash cannot leave half a file).
pub fn save(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if HELD.lock().is_ok_and(|held| held.iter().any(|p| p == path)) {
        return Err(std::io::Error::other("the settings file could not be read, so it is not written over"))
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let mut file = std::fs::File::create(&tmp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?; // not for other users to read
    }
    std::io::Write::write_all(&mut file, text.as_bytes())?;
    // On the disk before it takes the old file's place, or a power cut could leave an empty one: the login, the layout and
    // everything chosen would be gone.
    file.sync_all()?;
    drop(file); // Windows does not rename a file that is open
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_support_reminder_is_on_at_first_and_a_reset_does_not_bring_it_back() {
        let old = serde_json::from_str::<Settings>("{}").unwrap();
        assert!(old.support_reminder && old.support_since == 0 && old.support_asked == 0);
        let off = Settings { support_reminder: false, support_since: 5, support_asked: 9, ..Settings::default() }.reset();
        assert!(!off.support_reminder, "Reset all settings does not switch the reminder back on");
        assert_eq!((off.support_since, off.support_asked), (5, 9));
    }

    #[test]
    fn the_edit_mode_tip_is_seen_once_also_after_a_reset() {
        // A file from before the tip was remembered has not seen it yet.
        assert!(!serde_json::from_str::<Settings>("{}").unwrap().edit_tip_seen);
        let seen = Settings { edit_tip_seen: true, ..Settings::default() };
        assert!(seen.reset().edit_tip_seen, "Reset all settings does not bring the tip back");
        assert!(Settings { tray_hint_seen: true, ..Settings::default() }.reset().tray_hint_seen, "nor the tray hint");
    }

    #[test]
    fn resetting_every_setting_keeps_the_data_the_user_made() {
        use super::{palette, NamedOwn, Settings};
        use crate::avoid::{Item, Kind};
        let mut before = Settings { crossfade: Settings::default().crossfade + 1, activity_service: "https://activity.example".into(), ..Default::default() };
        before.eq_profiles.push(crate::equalizer::Profile { name: "Mine".into(), gains: vec![1.0] });
        before.own_themes.push(NamedOwn { name: "Mine".into(), own: palette::Own::default() });
        before.avoided.toggle(Item { kind: Kind::Artist, id: "a1".into(), name: "A".into() });
        before.show_devices = false;
        before.device_name = "Desk".into();
        let after = before.reset();
        assert_eq!(after.crossfade, Settings::default().crossfade, "a setting goes back");
        assert_eq!(after.activity_service, before.activity_service);
        assert_eq!(after.eq_profiles, before.eq_profiles);
        assert_eq!(after.own_themes, before.own_themes);
        assert_eq!(after.avoided, before.avoided);
        assert_eq!((after.show_devices, after.device_name.as_str()), (false, "Desk"), "a hidden device stays hidden");
    }

    #[test]
    fn local_songs_are_in_the_library_unless_kept_apart_beside_a_server() {
        use super::include_local;
        // Without a server they are the library, whatever was answered while there was one.
        for choice in [None, Some(false), Some(true)] {
            assert!(include_local(choice, false), "{choice:?}");
        }
        assert!(include_local(Some(true), true));
        assert!(!include_local(Some(false), true));
        assert!(!include_local(None, true), "not before the user said so");
        let d = super::Settings::default();
        assert_eq!((d.local_included, d.local_label), (None, true));
    }

    #[test]
    fn the_local_label_needs_the_setting_a_servers_library_and_a_local_thing() {
        use super::shows_local_label;
        for setting in [false, true] {
            for has_server in [false, true] {
                for local in [false, true] {
                    assert_eq!(shows_local_label(setting, has_server, local), setting && has_server && local, "{setting} {has_server} {local}");
                }
            }
        }
    }

    #[test]
    fn the_include_question_is_asked_only_when_it_means_something() {
        use super::local_after;
        use super::LocalAfter::{Ask, Include, Leave};
        assert_eq!(local_after(None, false, true, false), Leave, "no folder");
        assert_eq!(local_after(Some(false), false, true, true), Leave, "answered");
        assert_eq!(local_after(Some(true), true, true, true), Leave, "answered");
        assert_eq!(local_after(None, true, true, true), Include, "they were the library until the server came");
        assert_eq!(local_after(None, false, true, true), Ask, "a server and a folder, never answered");
        assert_eq!(local_after(None, false, false, true), Leave, "no server");
        assert_eq!(local_after(None, true, false, true), Leave, "no server");
    }

    use super::*;
    use crate::layout::{BarPos, Drop, Item};

    #[test]
    fn a_file_left_by_the_old_first_start_setup_still_loads() {
        let path = temp("first-start");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Quit midway through the setup of an earlier version: the flag is gone, the choices are not.
        std::fs::write(&path, r#"{"setup_pending": true, "welcomed": true, "server_url": "https://music.example.com"}"#).unwrap();
        let (s, note) = load(&path);
        assert!(note.is_none() && s.welcomed);
        assert_eq!(s.server_url, "https://music.example.com");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sg-settings-{}-{name}", std::process::id())).join("settings.json")
    }

    #[test]
    fn settings_round_trip_through_a_file() {
        let path = temp("rt");
        let mut s = Settings::default();
        let mut l = Layout::default();
        l.apply(Item::Bar, Drop::Bar(BarPos::Top));
        s.set_layout(l.clone());
        s.crossfade = 2;
        s.keymap = vec!["toggle_play = p".into()];
        save(&path, &s).unwrap();
        let (back, note) = load(&path);
        assert_eq!(note, None);
        assert_eq!(back, s);
        assert_eq!(back.layout(), l);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn online_sources_start_with_only_the_own_server_on() {
        let s: Settings = serde_json::from_str(r#"{"volume": 0.5}"#).unwrap();
        assert!(s.online_server_bio && !s.online_wikipedia && !s.online_audiodb && !s.online_lrclib);
        assert!(s.custom_title_bar, "the window draws its own title bar unless the user turns it off");
        assert!(!s.logo_accent, "the logo keeps its own colours unless the user asks for the accent");
        assert_eq!(s.library_sync, crate::autosync::DEFAULT);
    }

    #[test]
    fn an_old_file_without_the_vizamba_karaoke_switch_gets_it_on() {
        let s: Settings = serde_json::from_str(r#"{"volume": 0.5}"#).unwrap();
        assert!(s.lyric_vizamba);
        let off: Settings = serde_json::from_str(r#"{"lyric_vizamba": false}"#).unwrap();
        assert!(!off.lyric_vizamba);
        // Saved while the program was called SoundEra.
        let old: Settings = serde_json::from_str(r#"{"lyric_soundera": false, "theme": "SoundEra"}"#).unwrap();
        assert!(!old.lyric_vizamba);
        assert_eq!(serde_json::from_str::<crate::ui::palette::Style>(r#""SoundEra""#).unwrap(), crate::ui::palette::Style::Vizamba);
    }

    #[test]
    fn pins_in_an_old_file_are_read_but_never_written_back() {
        let old = r#"{"pinned": [{"kind": "Album", "id": "al1", "name": "Neon Hours"}], "volume": 0.5}"#;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(s.legacy_pins.len(), 1);
        let written: serde_json::Value = serde_json::to_value(&s).unwrap();
        assert!(written.get("pinned").is_none(), "the old top-level pins are not written back");
    }

    #[test]
    fn a_file_from_before_the_settings_pages_keeps_every_choice() {
        // The fields as 0.15.1d.51 wrote them.
        let old = r#"{"version":1,"crossfade":3,"gap_ms":1500,"replay_gain":1,"keep_playing_on_device_loss":true,"cache_limit_mb":2048,"background_motion":false,"accent_from_cover":false,"library_sync":2,"lyrics_index":false,"close_to_tray":true,"online_lrclib":true,"avoid_play":2,"eq_on":true}"#;
        let path = temp("before-pages");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, old).unwrap();
        let (s, note) = load(&path);
        assert_eq!(note, None);
        assert_eq!((s.crossfade, s.gap_ms, s.replay_gain, s.keep_playing_on_device_loss, s.cache_limit_mb), (3, 1500, 1, true, 2048));
        assert_eq!((s.background_motion, s.accent_from_cover, s.library_sync, s.lyrics_index, s.close_to_tray, s.online_lrclib, s.avoid_play, s.eq_on), (false, false, 2, false, true, true, 2, true));
        // What is new starts at its default, and changes nothing about how it behaved.
        assert_eq!(s.prefs, Prefs::default());
        assert!(!s.prefs.skip_keeps_pause && !s.prefs.smart_fade && s.prefs.stream_kbps == 0 && s.prefs.bar_glow && s.prefs.glow_strength == 100);
        // And it comes back the same after being written.
        save(&path, &s).unwrap();
        assert_eq!(load(&path).0, s);
    }

    #[test]
    fn a_file_that_names_a_language_taken_out_keeps_everything_else() {
        for gone in ["kk", "az", "he", "crh"] {
            let path = temp(&format!("gone-language-{gone}"));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, format!(r#"{{"version":1,"language":"{gone}","crossfade":3,"cache_limit_mb":2048,"online_lrclib":true}}"#)).unwrap();
            let (s, note) = load(&path);
            assert_eq!(note, None);
            assert_eq!((s.crossfade, s.cache_limit_mb, s.online_lrclib), (3, 2048, true));
            assert_eq!(peek(&path).language.as_deref(), Some(gone));
            // The language itself is not one of the program's any more, so the start takes the system's, else English.
            assert_eq!(s.language.as_deref().and_then(crate::i18n::Language::from_code), None);
        }
    }

    #[test]
    fn old_settings_keep_animations_on() {
        // A file from before the switch existed.
        let old = r#"{"version":1,"crossfade":3,"gap_ms":1500,"replay_gain":1,"keep_playing_on_device_loss":true,"cache_limit_mb":2048,"background_motion":false,"accent_from_cover":false,"library_sync":2,"lyrics_index":false,"close_to_tray":true,"online_lrclib":true,"avoid_play":2,"eq_on":true}"#;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert!(s.animations);
    }

    #[test]
    fn the_pointer_light_is_in_the_accent_unless_it_was_switched_off() {
        let s: Settings = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert!(s.pointer_accent, "a file that does not say gets it");
        let s: Settings = serde_json::from_str(r#"{"version":1,"pointer_accent":false}"#).unwrap();
        assert!(!s.pointer_accent, "one who chose keeps it");
        assert!(Settings::default().pointer_accent);
    }

    #[test]
    fn old_settings_get_the_pointer_light_and_off_stays_off() {
        let s: Settings = serde_json::from_str(r#"{"version":1,"animations":false}"#).unwrap();
        assert!(s.pointer_light);
        let s: Settings = serde_json::from_str(r#"{"version":1,"pointer_light":false}"#).unwrap();
        assert!(!s.pointer_light && s.animations);
    }

    #[test]
    fn home_cards_are_fanned_unless_the_mosaic_was_chosen_and_it_comes_back_the_same() {
        use crate::home::HomeCards;
        let read = |json: &str| serde_json::from_str::<Settings>(json).unwrap().home_cards;
        assert_eq!(read(r#"{"version":1}"#), HomeCards::Fanned);
        assert_eq!(read(r#"{"version":1,"home_cards":"nonsense"}"#), HomeCards::Fanned);
        assert_eq!(read(r#"{"version":1,"home_cards":"mosaic"}"#), HomeCards::Mosaic);
        assert!(serde_json::to_string(&Settings::default()).unwrap().contains(r#""home_cards":"fanned""#));
    }

    #[test]
    fn home_albums_is_classic_unless_cards_was_chosen_and_it_comes_back_the_same() {
        use crate::home::HomeAlbums;
        let read = |json: &str| serde_json::from_str::<Settings>(json).unwrap().home_albums;
        // A file from before the choice existed, one from when the cards were a fan, and one with a name nobody knows.
        assert_eq!(read(r#"{"version":1,"animations":false}"#), HomeAlbums::Classic);
        assert_eq!(read(r#"{"version":1,"home_albums":"fanned"}"#), HomeAlbums::Cards);
        assert_eq!(read(r#"{"version":1,"home_albums":"carousel"}"#), HomeAlbums::Classic);
        assert_eq!(read(r#"{"version":1,"home_albums":"cards"}"#), HomeAlbums::Cards);
        assert_eq!(read(r#"{"version":1,"home_albums":"classic"}"#), HomeAlbums::Classic);
        assert_eq!(Settings::default().home_albums, HomeAlbums::Classic);
        // The default is saved as "classic", and the old name is never written again.
        assert!(serde_json::to_string(&Settings::default()).unwrap().contains(r#""home_albums":"classic""#));
        let path = temp("home-albums");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let s = Settings { home_albums: HomeAlbums::Cards, ..Settings::default() };
        save(&path, &s).unwrap();
        assert_eq!(load(&path).0.home_albums, HomeAlbums::Cards);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn old_settings_get_no_pet_and_on_stays_on() {
        let s: Settings = serde_json::from_str(r#"{"version":1}"#).unwrap();
        assert!(!s.pet);
        let s: Settings = serde_json::from_str(r#"{"version":1,"pet":true}"#).unwrap();
        assert!(s.pet);
        // The first cat, at the middle size, speed and distance.
        assert_eq!((s.pet_kind.as_str(), s.pet_size, s.pet_speed, s.pet_distance), ("cat-ginger", 1, 1, 1));
        let s: Settings = serde_json::from_str(r#"{"version":1,"pet_kind":"dog-husky","pet_size":2,"pet_speed":0,"pet_distance":2}"#).unwrap();
        assert_eq!((s.pet_kind.as_str(), s.pet_size, s.pet_speed, s.pet_distance), ("dog-husky", 2, 0, 2));
    }

    #[test]
    fn a_removed_setting_in_an_old_file_is_ignored() {
        let s: Settings = serde_json::from_str(r#"{"version":1,"flame_visualizer":false}"#).unwrap();
        assert!(s.pointer_light);
    }

    #[test]
    fn a_missing_file_means_defaults_and_missing_fields_keep_theirs() {
        let (s, note) = load(&temp("none"));
        assert_eq!((s, note), (Settings { cache_limit_mb: NEW_CACHE_MB, ..Settings::default() }, None));
        let path = temp("old");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"volume": 0.5}"#).unwrap(); // an older, smaller file
        let (s, note) = load(&path);
        assert_eq!(note, None);
        assert_eq!(s.volume, 0.5);
        assert_eq!(s.layout(), Layout::default());
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_look_before_start_up_leaves_an_unreadable_file_for_the_load_that_reports_it() {
        let path = temp("peek");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ this is not json").unwrap();
        assert_eq!(peek(&path), Settings::default());
        let (_, note) = load(&path);
        assert!(note.is_some());
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_damaged_file_is_kept_aside_not_lost() {
        let path = temp("bad");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ this is not json").unwrap();
        let (s, note) = load(&path);
        assert_eq!(s, Settings::default());
        assert!(note.unwrap().contains("unreadable"));
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(path.with_extension("json.bad")).unwrap(), "{ this is not json");
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[test]
    fn a_file_in_another_encoding_is_kept_aside_and_is_not_a_new_install() {
        let path = temp("encoding");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let ansi = b"{\"server_username\": \"\xfe\"}"; // Windows-1254, not UTF-8
        std::fs::write(&path, ansi).unwrap();
        let (s, note) = load(&path);
        assert!(note.is_some());
        save(&path, &s).unwrap();
        assert_eq!(std::fs::read(path.with_extension("json.bad")).unwrap(), ansi);
        std::fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_can_be_neither_read_nor_moved_is_not_written_over() {
        use std::os::unix::fs::PermissionsExt;
        let path = temp("locked");
        let dir = path.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"volume": 0.25}"#).unwrap();
        let mode = |p: &std::path::Path, m| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        mode(&path, 0o000);
        mode(&dir, 0o500);
        let (s, note) = load(&path);
        // The lock goes away while the program runs: what it then saves must still not replace the file.
        mode(&dir, 0o700);
        mode(&path, 0o600);
        assert!(note.is_some());
        assert!(save(&path, &s).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), r#"{"volume": 0.25}"#);
        std::fs::remove_dir_all(dir).ok();
    }
}
