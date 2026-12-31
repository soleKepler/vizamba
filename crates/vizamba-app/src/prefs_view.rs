use iced::widget::{column, row};

use super::*;
use crate::presses;

/// A page inside a category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Sub {
    Transitions,
    SoundQuality,
    Outputs,
    OneOutput,
    Speakers,
    AutoActions,
    Headset,
    Connection,
    SignCode,
    Devices,
    LibrarySync,
    OfflineFiles,
    KeptList,
    KeptPlaylists,
    LocalMusic,
    Language,
    Themes,
    Colour,
    Size,
    Activity,
    Lookups,
    Storage,
    Downloads,
    Ahead,
    Images,
    Diagnostics,
    Cleanup,
    Reset,
}

impl Sub {
    /// The page this one was opened from, when that is not its category's list.
    fn parent(self) -> Option<Sub> {
        match self {
            Sub::OneOutput => Some(Sub::Outputs),
            Sub::KeptList | Sub::KeptPlaylists => Some(Sub::OfflineFiles),
            _ => None,
        }
    }

    pub(super) fn category(self) -> SettingsCategory {
        use SettingsCategory as C;
        match self {
            Sub::Transitions | Sub::SoundQuality | Sub::Outputs | Sub::OneOutput | Sub::Speakers | Sub::AutoActions | Sub::Headset => C::Playback,
            Sub::Connection | Sub::SignCode | Sub::Devices => C::Server,
            Sub::LibrarySync | Sub::OfflineFiles | Sub::LocalMusic | Sub::KeptList | Sub::KeptPlaylists => C::MusicSources,
            Sub::Language | Sub::Themes | Sub::Colour | Sub::Size => C::Appearance,
            Sub::Activity | Sub::Lookups => C::Online,
            Sub::Storage | Sub::Downloads | Sub::Ahead | Sub::Images => C::Offline,
            Sub::Diagnostics | Sub::Cleanup | Sub::Reset => C::Advanced,
        }
    }

    pub(super) fn icon(self) -> char {
        match self {
            Sub::Transitions => ph::INTERSECT,
            Sub::SoundQuality => ph::WAVEFORM,
            Sub::AutoActions => ph::MAGIC_WAND,
            Sub::Headset => ph::HEADSET,
            Sub::Outputs | Sub::OneOutput => ph::SPEAKER_HIFI,
            Sub::Speakers => ph::SCREENCAST,
            Sub::Connection => ph::LINK,
            Sub::SignCode => ph::QR_CODE,
            Sub::Devices => ph::DEVICES,
            Sub::LibrarySync => ph::CLOUD_CHECK,
            Sub::OfflineFiles => ph::FILES,
            Sub::KeptList => ph::DOWNLOAD_SIMPLE,
            Sub::KeptPlaylists => ph::PLAYLIST,
            Sub::LocalMusic => ph::FOLDER_OPEN,
            Sub::Language => ph::TRANSLATE,
            Sub::Colour => ph::SPARKLE,
            Sub::Size => ph::MAGNIFYING_GLASS_PLUS,
            Sub::Themes => ph::SWATCHES,
            Sub::Activity => ph::PULSE,
            Sub::Lookups => ph::CLOUD_ARROW_DOWN,
            Sub::Storage => ph::HARD_DRIVES,
            Sub::Downloads => ph::ARROW_LINE_DOWN,
            Sub::Ahead => ph::HOURGLASS_SIMPLE,
            Sub::Images => ph::IMAGES,
            Sub::Diagnostics => ph::BUG,
            Sub::Cleanup => ph::BROOM,
            Sub::Reset => ph::ARROW_COUNTER_CLOCKWISE,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Sub::Transitions => i18n::tr("Transitions"),
            Sub::SoundQuality => i18n::tr("Sound quality"),
            Sub::AutoActions => i18n::tr("Automatic actions"),
            Sub::Headset => i18n::tr("Headset buttons"),
            Sub::Outputs | Sub::OneOutput => i18n::tr("Outputs"),
            Sub::Speakers => i18n::tr("Speakers and screens"),
            Sub::Connection => i18n::tr("Connection"),
            Sub::SignCode => i18n::tr("Sign in with a code"),
            Sub::Devices => i18n::tr("Your devices"),
            Sub::LibrarySync => i18n::tr("Library sync"),
            Sub::OfflineFiles => i18n::tr("Offline files"),
            Sub::KeptList => i18n::tr("Kept offline"),
            Sub::KeptPlaylists => i18n::tr("Keep chosen playlists"),
            Sub::LocalMusic => i18n::tr("Local music"),
            Sub::Language => i18n::tr("Language"),
            Sub::Colour => i18n::tr("Colour and motion"),
            Sub::Size => i18n::tr("Size"),
            Sub::Themes => i18n::tr("Themes"),
            Sub::Activity => i18n::tr("Activity"),
            Sub::Lookups => i18n::tr("Information lookups"),
            Sub::Storage => i18n::tr("Storage"),
            Sub::Downloads => i18n::tr("Downloads"),
            Sub::Ahead => i18n::tr("Loading ahead"),
            Sub::Images => i18n::tr("Images"),
            Sub::Diagnostics => i18n::tr("Diagnostics"),
            Sub::Cleanup => i18n::tr("Clean-up"),
            Sub::Reset => i18n::tr("Reset"),
        }
    }

    /// One line under its name in the category's list.
    pub(super) fn line(self) -> &'static str {
        match self {
            Sub::Transitions => i18n::tr("Pauses, fades and overlaps between songs"),
            Sub::SoundQuality => i18n::tr("Loudness levelling and streaming quality"),
            Sub::AutoActions => i18n::tr("What Vizamba does by itself"),
            Sub::Headset => i18n::tr("What presses of the headset's button do"),
            Sub::Outputs | Sub::OneOutput => i18n::tr("Own settings for headphones, speakers and other outputs"),
            Sub::Speakers => i18n::tr("Play on speakers and screens on your network"),
            Sub::Connection => i18n::tr("Your server, user name and password"),
            Sub::SignCode => i18n::tr("Pass a login between your computer and phone"),
            Sub::Devices => i18n::tr("Move music between your own devices"),
            Sub::LibrarySync => i18n::tr("When your library is fetched from the server"),
            Sub::OfflineFiles | Sub::KeptList | Sub::KeptPlaylists => i18n::tr("What is kept to play without the server"),
            Sub::LocalMusic => i18n::tr("Music files on this computer"),
            Sub::Language => i18n::tr("The language of every word"),
            Sub::Colour => i18n::tr("Accent, moving colour and the player bar"),
            Sub::Size => i18n::tr("How big everything is drawn"),
            Sub::Themes => i18n::tr("Colours, fonts and your own themes"),
            Sub::Activity => i18n::tr("What others see, and the Activity service"),
            Sub::Lookups => i18n::tr("Biographies, pictures and lyrics from the internet"),
            Sub::Storage => i18n::tr("The room songs may take on this computer"),
            Sub::Downloads => i18n::tr("Quality of kept songs and how many download at once"),
            Sub::Ahead => i18n::tr("What is fetched before it is needed"),
            Sub::Images => i18n::tr("Covers on this computer"),
            Sub::Diagnostics => i18n::tr("Logs and figures for finding problems"),
            Sub::Cleanup => i18n::tr("Free the room taken by pictures and details"),
            Sub::Reset => i18n::tr("Start over with the defaults"),
        }
    }

    /// The settings its page can put back to their defaults.
    fn group(self) -> Option<Group> {
        match self {
            Sub::Transitions => Some(Group::Transitions),
            Sub::SoundQuality => Some(Group::SoundQuality),
            Sub::AutoActions => Some(Group::AutoActions),
            Sub::Headset => Some(Group::Headset),
            Sub::OneOutput => Some(Group::OneOutput),
            Sub::Storage => Some(Group::Storage),
            Sub::Downloads => Some(Group::Downloads),
            Sub::Ahead => Some(Group::Ahead),
            Sub::Images => Some(Group::Images),
            Sub::Diagnostics => Some(Group::Diagnostics),
            Sub::Devices => Some(Group::Devices),
            Sub::Colour => Some(Group::Colour),
            Sub::Size => Some(Group::Size),
            Sub::Themes => Some(Group::Theme),
            Sub::Lookups => Some(Group::Lookups),
            _ => None,
        }
    }
}

impl SettingsCategory {
    /// The pages of a category, the most used first; none for a category that is one page.
    pub(super) fn subs(self) -> &'static [Sub] {
        use SettingsCategory as C;
        match self {
            C::Playback => &[Sub::Transitions, Sub::SoundQuality, Sub::Outputs, Sub::Speakers, Sub::AutoActions, Sub::Headset],
            C::Server => &[Sub::Connection, Sub::SignCode, Sub::Devices],
            C::MusicSources => &[Sub::LibrarySync, Sub::OfflineFiles, Sub::LocalMusic],
            C::Appearance => &[Sub::Language, Sub::Themes, Sub::Colour, Sub::Size],
            C::Online => &[Sub::Activity, Sub::Lookups],
            C::Offline => &[Sub::Storage, Sub::Downloads, Sub::Ahead, Sub::Images],
            C::Advanced => &[Sub::Diagnostics, Sub::Cleanup, Sub::Reset],
            _ => &[],
        }
    }
}

/// Settings that "Restore defaults" puts back together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Group {
    SoundQuality,
    AutoActions,
    Headset,
    Transitions,
    Devices,
    Colour,
    Size,
    Theme,
    Lookups,
    Avoided,
    Window,
    Pets,
    OneOutput,
    Storage,
    Downloads,
    Ahead,
    Images,
    Rules,
    Diagnostics,
}

/// A number chosen with a slider and a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Num {
    GlowStrength,
    Preamp,
    StreamKbps,
    SmartMost,
    AtOnce,
    NextSongs,
    KeptKbps,
}

impl Num {
    pub(super) const ALL: [Num; 7] = [Num::GlowStrength, Num::Preamp, Num::StreamKbps, Num::SmartMost, Num::AtOnce, Num::NextSongs, Num::KeptKbps];

    /// The field's name for the keyboard (arrow up and down step the focused one).
    pub(super) fn id(self) -> &'static str {
        match self {
            Num::GlowStrength => "num-glow",
            Num::Preamp => "num-preamp",
            Num::StreamKbps => "num-stream",
            Num::SmartMost => "num-smart",
            Num::AtOnce => "num-at-once",
            Num::NextSongs => "num-next",
            Num::KeptKbps => "num-kept",
        }
    }

    /// What "Reset to default" puts back. A typed bit rate has no "original": it goes back to the highest rate listed.
    fn default_value(self) -> i32 {
        match self {
            Num::StreamKbps | Num::KeptKbps => vizamba_core::download::BITRATES[0] as i32,
            _ => self.get(&settings::Prefs::default()),
        }
    }

    /// Least, most and step.
    fn range(self) -> (i32, i32, i32) {
        use vizamba_core::download::{BITRATE_LEAST, BITRATE_MOST};
        match self {
            Num::GlowStrength => (ui::theme::glow::STRENGTH_LEAST as i32, ui::theme::glow::STRENGTH_MOST as i32, ui::theme::glow::STRENGTH_STEP as i32),
            Num::Preamp => (-settings::PREAMP_MOST, settings::PREAMP_MOST, 1),
            Num::StreamKbps => (BITRATE_LEAST as i32, BITRATE_MOST as i32, 8),
            Num::SmartMost => (settings::SMART_LEAST as i32, settings::SMART_MOST as i32, 1),
            Num::AtOnce => (1, settings::DOWNLOADS_MOST as i32, 1),
            Num::NextSongs => (1, settings::NEXT_MOST as i32, 1),
            Num::KeptKbps => (BITRATE_LEAST as i32, BITRATE_MOST as i32, 8),
        }
    }

    fn unit(self) -> &'static str {
        match self {
            Num::GlowStrength => "%",
            Num::Preamp => "dB",
            Num::StreamKbps => "kbit/s",
            Num::SmartMost => "s",
            Num::AtOnce | Num::NextSongs => "",
            Num::KeptKbps => "kbit/s",
        }
    }

    fn get(self, p: &settings::Prefs) -> i32 {
        match self {
            Num::GlowStrength => p.glow_strength as i32,
            Num::Preamp => p.preamp_db,
            Num::StreamKbps => p.stream_kbps as i32,
            Num::SmartMost => p.smart_most as i32,
            Num::AtOnce => p.downloads_at_once as i32,
            Num::NextSongs => p.next_songs as i32,
            Num::KeptKbps => p.kept_kbps as i32,
        }
    }

    fn set(self, p: &mut settings::Prefs, v: i32) {
        let (least, most, _) = self.range();
        let v = v.clamp(least, most);
        match self {
            Num::GlowStrength => p.glow_strength = v as u32,
            Num::Preamp => p.preamp_db = v,
            Num::StreamKbps => p.stream_kbps = v as u32,
            Num::SmartMost => p.smart_most = v as u32,
            Num::AtOnce => p.downloads_at_once = v as u32,
            Num::NextSongs => p.next_songs = v as u32,
            Num::KeptKbps => p.kept_kbps = v as u32,
        }
    }
}

/// The streaming qualities to pick from: the original, the standard rates, then one typed by the user.
fn quality_words() -> Vec<String> {
    let mut words = vec![i18n::tr("Original (no limit)").to_string()];
    words.extend(vizamba_core::download::BITRATES.iter().map(|r| format!("{r} kbit/s")));
    words.push(i18n::tr("Custom").to_string());
    words
}

/// Where a chosen quality sits in `quality_words`.
fn quality_place(kbps: u32, custom: bool) -> usize {
    let rates = vizamba_core::download::BITRATES;
    match rates.iter().position(|r| *r == kbps) {
        _ if custom => rates.len() + 1,
        _ if kbps == 0 => 0,
        Some(i) => i + 1,
        None => rates.len() + 1,
    }
}

/// The quality at a place in `quality_words`, and whether it is a typed one (which starts from `was`).
fn quality_at(place: usize, was: u32) -> (u32, bool) {
    let rates = vizamba_core::download::BITRATES;
    match place {
        0 => (0, false),
        p if p <= rates.len() => (rates[p - 1], false),
        _ => (if was == 0 { rates[0] } else { was }, true),
    }
}

#[derive(Debug, Clone)]
pub(super) enum Msg {
    Open(Sub),
    Back,
    Restore(Group),
    /// A choice on the Colour or Size page, which waits for APPLY.
    Look(look_view::LookEdit),
    /// APPLY (true) or DISCARD (false) of the Size (true) or Colour (false) page.
    SettleLook(look_view::LookPage, bool),
    /// A colour code being typed for My theme (0 background, 1 text, 2 accent).
    HexTyped(usize, String),
    /// The sliders of one colour of My theme (hue, saturation, lightness).
    /// One step up (1) or down (-1) of a number.
    Step(Num, i32),
    ResetNum(Num),
    /// The wheel over a number field (`None`: the pause between songs).
    Wheel(Option<Num>, mouse::ScrollDelta),
    GapStep(i32),
    GapReset,
    ToggleSmartFade,
    KeptQuality(usize),
    CacheRoom(usize),
    PlaybackRoom(usize),
    ToggleFirstOfList,
    ToggleKeepCovers,
    ToggleFullCovers,
    UsualFolder,
    OpenOutput(String),
    /// Take an output that is not connected out of the list, with its own settings.
    ForgetOutput(String),
    OutputDefaults(bool),
    OutputEdit(OutputField, usize),
    ToggleSkipKeepsPause,
    ToggleIgnoreStop,
    /// The action of one, two or three presses: which run (0 to 2) and the action chosen.
    Press(usize, usize),
    RepeatOneSkip(usize),
    RepeatOneAfter(usize),
    OutputChange(usize),
    Number(Num, i32),
    Levelling(usize),
    StreamQuality(usize),
    ConvertedFormat(usize),
    /// Typed into a number's field; applied on Enter or when the page is left.
    Typed(Num, String),
    TypedDone,
}

/// One of an output's own settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OutputField {
    Pause,
    Fade,
    Overlap,
    Smart,
    SmartMost,
    Levelling,
    Preamp,
    EqOn,
    EqCopy,
}

/// The pauses, fades, overlaps, smart limits and preamps offered for one output.
const OUTPUT_PAUSES: [u32; 7] = [0, 1, 2, 3, 5, 10, 30];
const OUTPUT_SMART: [u32; 5] = [2, 4, 6, 8, 12];
const OUTPUT_PREAMPS: [i32; 9] = [-12, -9, -6, -3, 0, 3, 6, 9, 12];

/// The rooms offered for recently played songs and for playback, in MB.
const CACHE_ROOMS: [u32; 7] = [512, 1024, 2048, 5120, 10240, 20480, 51200];
const PLAYBACK_ROOMS: [u32; 4] = [256, 512, 1024, 2048];

fn room_words(mb: u32) -> String {
    if mb >= 1024 { format!("{} GB", mb / 1024) } else { format!("{mb} MB") }
}

/// An entry of a drop-down: its place in the list and its words.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Opt(pub usize, pub String);

impl std::fmt::Display for Opt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

impl App {
    pub(super) fn prefs_update(&mut self, msg: Msg) {
        let before = self.prefs.clone();
        match msg {
            Msg::Open(sub) => {
                self.hex_typed = None;
                if self.nav == Nav::Settings && self.settings_sub != Some(sub) {
                    self.remember_page();
                }
                if sub == Sub::Lookups {
                    self.count_empty();
                }
                self.apply_typed();
                self.settings_cat = sub.category();
                self.settings_sub = Some(sub);
                self.scroll_page(0.0);
                self.gap_text = gap_words(self.gap_ms);
                if sub == Sub::Outputs {
                    self.output_asked_ms = 0;
                    self.look_for_output();
                }
                if sub == Sub::Storage {
                    self.refresh_cache_size();
                }
                if matches!(sub, Sub::OfflineFiles | Sub::Cleanup) {
                    self.measure_files();
                }
                if matches!(sub, Sub::OfflineFiles | Sub::KeptList | Sub::KeptPlaylists) {
                    self.request_covers();
                }
            }
            Msg::Back => {
                self.apply_typed();
                // A page opened from another page goes back to it.
                self.settings_sub = self.settings_sub.and_then(Sub::parent);
                self.scroll_page(0.0);
            }
            Msg::Restore(group @ (Group::Colour | Group::Size | Group::Theme)) => {
                self.prefs_typed = None;
                // Home albums applies at once, so its default does too; the rest wait for APPLY.
                if group == Group::Colour {
                    self.update_inner(Message::HomeView(home_view::Msg::Albums(settings::Settings::default().home_albums)));
                    self.update_inner(Message::HomeView(home_view::Msg::Cards(settings::Settings::default().home_cards)));
                    self.update_inner(Message::AnimCover(animcover_view::Msg::Set(settings::Settings::default().animated_covers)));
                }
                self.draft_defaults(match group {
                    Group::Size => look_view::LookPage::Size,
                    Group::Theme => look_view::LookPage::Theme,
                    _ => look_view::LookPage::Colour,
                });
            }
            Msg::HexTyped(part, words) => self.type_colour(part, words),
            Msg::Restore(group) => {
                self.prefs_typed = None;
                let before = self.snapshot();
                self.apply_group(group, &settings::Settings::default());
                self.notify_undo(i18n::tr("Defaults restored."), UndoAction::Defaults(group, Box::new(before)));
            }
            Msg::Look(edit) => self.edit_look(edit),
            Msg::SettleLook(page, keep) => self.settle_look(page, keep),
            Msg::Step(n, way) => self.step_number(Some(n), way),
            Msg::GapStep(way) => self.step_number(None, way),
            Msg::Wheel(n, delta) => {
                let steps = self.wheel_steps(delta);
                if steps != 0 {
                    self.step_number(n, steps);
                }
            }
            Msg::ResetNum(n) => {
                self.prefs_typed = None;
                self.set_number(n, n.default_value());
            }
            Msg::GapReset => {
                self.set_gap(settings::Settings::default().gap_ms);
                self.gap_text = gap_words(self.gap_ms);
            }
            Msg::OpenOutput(id) => {
                self.remember_page();
                self.settings_output = Some(id);
                self.settings_sub = Some(Sub::OneOutput);
                self.scroll_page(0.0);
            }
            Msg::ForgetOutput(id) => {
                let Some(output) = self.prefs.outputs.remove(&id) else { return };
                let name = output.name.clone();
                // Back to the list, as BACK would go.
                self.settings_output = None;
                self.settings_sub = Some(Sub::Outputs);
                if self.history_back.last() == Some(&self.page_state()) {
                    self.history_back.pop();
                }
                self.scroll_page(0.0);
                self.notify_undo(i18n::trf("Forgot “{}”.", &[name]), UndoAction::Output(id, Box::new(output)));
            }
            Msg::OutputDefaults(defaults) => {
                let own = (!defaults).then(|| self.default_sound());
                if let Some(o) = self.settings_output.as_ref().and_then(|id| self.prefs.outputs.get_mut(id)) {
                    o.own = own;
                }
                self.apply_sound();
            }
            Msg::OutputEdit(field, i) => {
                let (gains, on) = (self.eq_gains.to_vec(), self.eq_on);
                if let Some(s) = self.settings_output.as_ref().and_then(|id| self.prefs.outputs.get_mut(id)).and_then(|o| o.own.as_mut()) {
                    match field {
                        OutputField::Pause => s.gap_ms = OUTPUT_PAUSES[i.min(OUTPUT_PAUSES.len() - 1)] * 1000,
                        OutputField::Fade => s.crossfade = [0, 1, 2][i.min(2)],
                        OutputField::Overlap => s.crossfade = [0, 3, 4][i.min(2)],
                        OutputField::Smart => s.smart_fade = i == 1,
                        OutputField::SmartMost => s.smart_most = OUTPUT_SMART[i.min(OUTPUT_SMART.len() - 1)],
                        OutputField::Levelling => s.replay_gain = i.min(REPLAYGAIN_MODES.len() - 1),
                        OutputField::Preamp => s.preamp_db = OUTPUT_PREAMPS[i.min(OUTPUT_PREAMPS.len() - 1)],
                        OutputField::EqOn => s.eq_on = i == 1,
                        OutputField::EqCopy => (s.eq_gains, s.eq_on) = (gains, on),
                    }
                    if matches!(field, OutputField::Fade) && s.crossfade != 0 {
                        s.smart_fade = false;
                    }
                }
                self.apply_sound();
            }
            Msg::KeptQuality(place) => {
                let (kbps, custom) = quality_at(place, self.prefs.kept_kbps);
                (self.prefs.kept_kbps, self.kept_custom) = (kbps, custom);
            }
            Msg::CacheRoom(i) => {
                self.cache_limit_mb = CACHE_ROOMS[i.min(CACHE_ROOMS.len() - 1)];
                self.prune_caches_saying();
            }
            Msg::PlaybackRoom(i) => self.prefs.playback_mb = PLAYBACK_ROOMS[i.min(PLAYBACK_ROOMS.len() - 1)],
            Msg::ToggleFirstOfList => self.prefs.first_of_list = !self.prefs.first_of_list,
            Msg::ToggleKeepCovers => self.prefs.keep_covers = !self.prefs.keep_covers,
            Msg::ToggleFullCovers => self.prefs.full_covers = !self.prefs.full_covers,
            Msg::UsualFolder => {
                let usual = moved::cache_root().join("songs");
                self.choice = Some(Choice::MoveCache(usual));
            }
            Msg::ToggleSkipKeepsPause => self.prefs.skip_keeps_pause = !self.prefs.skip_keeps_pause,
            Msg::ToggleIgnoreStop => self.prefs.ignore_remote_stop = !self.prefs.ignore_remote_stop,
            Msg::Press(run, action) => {
                if let Some(chosen) = self.prefs.presses.get_mut(run) {
                    *chosen = (action as u8).min(presses::NOTHING);
                }
            }
            Msg::RepeatOneSkip(i) => self.prefs.repeat_one_skip = i.min(1) as u8,
            Msg::RepeatOneAfter(i) => self.prefs.repeat_one_after = i.min(1) as u8,
            Msg::OutputChange(i) => self.prefs.pause_on_output_change = i == 1,
            Msg::ToggleSmartFade => {
                self.prefs.smart_fade = !self.prefs.smart_fade;
                // Smart fade and fading out and in are two ways of joining songs: choosing one ends the other.
                if self.prefs.smart_fade && CROSSFADE_OPTIONS[self.crossfade].0 == CrossfadeMode::FadeOutIn {
                    self.crossfade = 0;
                    self.apply_transition();
                }
            }
            Msg::Number(n, v) => {
                self.prefs_typed = None;
                self.set_number(n, v);
            }
            Msg::Typed(n, words) => {
                if words.len() <= GAP_TYPED_MAX && words.char_indices().all(|(i, c)| c.is_ascii_digit() || (i == 0 && c == '-' && n.range().0 < 0)) {
                    self.prefs_typed = Some((n, words));
                }
            }
            Msg::TypedDone => self.apply_typed(),
            Msg::Levelling(i) => {
                self.replay_gain = i.min(REPLAYGAIN_MODES.len() - 1);
                self.apply_levelling();
            }
            Msg::StreamQuality(place) => (self.prefs.stream_kbps, self.prefs.stream_custom) = quality_at(place, self.prefs.stream_kbps),
            Msg::ConvertedFormat(i) => self.prefs.converted_mp3 = i == 1,
        }
        self.prefs_changed(&before);
    }

    /// Hand what changed to the engine and the downloads.
    pub(super) fn prefs_changed(&mut self, before: &settings::Prefs) {
        let now = self.prefs.clone();
        if now.preamp_db != before.preamp_db {
            self.apply_levelling();
        }
        if (now.smart_fade, now.smart_most) != (before.smart_fade, before.smart_most) {
            self.apply_smart();
        }
        if now.full_covers != before.full_covers {
            self.refetch_covers();
        }
        if now.downloads_at_once != before.downloads_at_once {
            self.pump_downloads();
        }
        if (self.prefs.next_songs, self.prefs.playback_mb) != (before.next_songs, before.playback_mb) {
            self.preload_next();
        }
        let quality = |p: &settings::Prefs| (p.stream_kbps, p.kept_kbps, p.converted_mp3);
        if quality(&self.prefs) != quality(before) {
            self.apply_quality();
        }
    }

    /// Take what was typed in a number's field: clamped into its range; nothing typed leaves it as it was.
    pub(super) fn apply_typed(&mut self) {
        if let Some((n, words)) = self.prefs_typed.take() {
            if let Ok(v) = words.parse::<i32>() {
                self.set_number(n, v);
            }
        }
    }

    /// A number as its field shows it: the glow strength is part of the Colour page's draft.
    fn number(&self, n: Num) -> i32 {
        match n {
            Num::GlowStrength => self.look().glow_strength as i32,
            _ => n.get(&self.prefs),
        }
    }

    fn set_number(&mut self, n: Num, v: i32) {
        match n {
            Num::GlowStrength => {
                let (least, most, _) = n.range();
                self.change_look(|l| l.glow_strength = v.clamp(least, most) as u32);
            }
            _ => n.set(&mut self.prefs, v),
        }
    }

    /// Set one group of settings as `from` has them (the defaults, or what was there before an Undo).
    pub(super) fn apply_group(&mut self, group: Group, from: &settings::Settings) {
        let before = self.prefs.clone();
        match group {
            Group::Rules => {
                (self.prefs.auto_favourites, self.prefs.auto_newest, self.prefs.auto_most_mb) = (from.prefs.auto_favourites, from.prefs.auto_newest, from.prefs.auto_most_mb);
                self.prefs.auto_playlists = from.prefs.auto_playlists.clone();
                self.apply_rules();
            }
            Group::Diagnostics => {
                (self.prefs.detailed_log, self.prefs.outlines, self.prefs.figures) = (from.prefs.detailed_log, from.prefs.outlines, from.prefs.figures);
                upkeep_view::set_log_level(self.prefs.detailed_log);
            }
            Group::Storage => {
                self.cache_limit_mb = if from.cache_limit_mb == 0 { settings::NEW_CACHE_MB } else { from.cache_limit_mb };
                self.prefs.playback_mb = from.prefs.playback_mb;
            }
            Group::Downloads => {
                self.prefs.kept_kbps = from.prefs.kept_kbps;
                self.prefs.downloads_at_once = from.prefs.downloads_at_once;
                self.kept_custom = false;
            }
            Group::Ahead => {
                self.prefs.next_songs = from.prefs.next_songs;
                self.prefs.first_of_list = from.prefs.first_of_list;
            }
            Group::Images => {
                self.prefs.keep_covers = from.prefs.keep_covers;
                self.prefs.full_covers = from.prefs.full_covers;
            }
            Group::OneOutput => {
                let own = self.settings_output.as_ref().and_then(|id| from.prefs.outputs.get(id)).and_then(|o| o.own.clone());
                if let Some(o) = self.settings_output.as_ref().and_then(|id| self.prefs.outputs.get_mut(id)) {
                    o.own = own;
                }
                self.apply_sound();
            }
            Group::Headset => self.prefs.presses = from.prefs.presses,
            Group::AutoActions => {
                self.keep_playing_on_device_loss = from.keep_playing_on_device_loss;
                self.prefs.skip_keeps_pause = from.prefs.skip_keeps_pause;
                self.prefs.repeat_one_skip = from.prefs.repeat_one_skip;
                self.prefs.repeat_one_after = from.prefs.repeat_one_after;
                self.prefs.ignore_remote_stop = from.prefs.ignore_remote_stop;
                self.prefs.pause_on_output_change = from.prefs.pause_on_output_change;
            }
            Group::SoundQuality => {
                self.replay_gain = from.replay_gain.min(REPLAYGAIN_MODES.len() - 1);
                self.prefs.preamp_db = from.prefs.preamp_db;
                self.prefs.stream_kbps = from.prefs.stream_kbps;
                self.prefs.stream_custom = from.prefs.stream_custom;
                self.prefs.converted_mp3 = from.prefs.converted_mp3;
                self.apply_levelling();
            }
            Group::Transitions => {
                self.prefs.smart_fade = from.prefs.smart_fade;
                self.prefs.smart_most = from.prefs.smart_most;
                self.crossfade = from.crossfade.min(CROSSFADE_OPTIONS.len() - 1);
                self.apply_transition();
                self.set_gap(from.gap_ms);
                self.gap_text = gap_words(self.gap_ms);
            }
            Group::Devices => {
                if self.show_devices != from.show_devices {
                    self.update_inner(Message::Devices(devices_view::Msg::ToggleShow));
                }
                self.update_inner(Message::Devices(devices_view::Msg::Name(from.device_name.clone())));
            }
            Group::Theme => {
                self.theme = from.theme;
                self.theme_light = from.theme_light;
                self.own_theme = from.own_theme;
                self.apply_theme();
            }
            Group::Colour => {
                self.update_inner(Message::HomeView(home_view::Msg::Albums(from.home_albums)));
                self.update_inner(Message::HomeView(home_view::Msg::Cards(from.home_cards)));
                self.update_inner(Message::AnimCover(animcover_view::Msg::Set(from.animated_covers)));
                self.accent_from_cover = from.accent_from_cover;
                self.motion = from.background_motion;
                self.set_animations(from.animations);
                self.set_pointer_light(from.pointer_light);
                self.set_pointer_accent(from.pointer_accent);
                self.bar_motion = glow::BarMotion::ALL[from.bar_motion.min(glow::BarMotion::ALL.len() - 1)];
                self.logo_accent = from.logo_accent;
                self.prefs.bar_glow = from.prefs.bar_glow;
                self.prefs.glow_strength = from.prefs.glow_strength;
                if self.dock_visible != from.dock_visible {
                    self.update_inner(Message::ToggleDock);
                }
            }
            Group::Size => {
                if self.auto_scale != from.auto_scale {
                    self.update_inner(Message::ToggleAutoScale);
                }
                if (self.zoom - from.zoom).abs() > f32::EPSILON {
                    self.set_zoom(from.zoom);
                }
            }
            Group::Lookups => {
                for (source, now, then) in [
                    (online::Source::ServerBio, self.online_server_bio, from.online_server_bio),
                    (online::Source::Wikipedia, self.online_wikipedia, from.online_wikipedia),
                    (online::Source::AudioDb, self.online_audiodb, from.online_audiodb),
                    (online::Source::Lrclib, self.online_lrclib, from.online_lrclib),
                ] {
                    if now != then {
                        self.update_inner(Message::ToggleOnline(source));
                    }
                }
                // And the filling rows under them.
                (self.fill_server, self.fill_web) = (from.fill_server, from.fill_web);
                if self.lyrics_ahead != from.lyrics_ahead {
                    self.update_inner(Message::Fill(fill_view::Msg::LyricsAhead));
                }
            }
            Group::Avoided => {
                self.avoid_play = from.avoid_play.min(2);
                self.avoid_remove = from.avoid_remove.min(2);
                self.avoid_search = from.avoid_search;
                self.avoid_search_note = from.avoid_search_note;
            }
            Group::Pets => {
                self.pet = from.pet;
                self.pet_kind = motion::pet::Kind::from_id(&from.pet_kind);
                (self.pet_size, self.pet_speed, self.pet_distance) = (from.pet_size, from.pet_speed, from.pet_distance);
            }
            Group::Window => {
                self.close_to_tray = from.close_to_tray;
                if self.custom_title != from.custom_title_bar {
                    self.update_inner(Message::ToggleCustomTitle);
                }
                if self.desktop_entry != from.desktop_entry {
                    self.update_inner(Message::ToggleDesktopEntry);
                }
            }
        }
        self.prefs_changed(&before);
    }

    // ---- The rows every page is built from ----

    /// A settings slider's length: its own where there is room, otherwise what is left, so a field beside it is never squeezed.
    fn slider_w(&self) -> Length {
        if self.settings_beside() { Length::Fixed(size::GAP_SLIDER_W) } else { Length::Fill }
    }

    /// The head of a settings page: Back on a page inside a category, the icon and name, then the page's own button.
    pub(super) fn page_head<'a>(&self, glyph: char, name: &str, back: bool, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
        let mut head = row![].spacing(space::S).align_y(Alignment::Center);
        if back {
            head = head.push(tip(icon_button(ph::caret_start(), icon_size::M).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::GoBack), i18n::tr("Back")));
        }
        // A narrow page takes a smaller name, which may run onto a second line: a name is never cut.
        let words = text(name.to_owned()).size(if self.settings_beside() { ty::TITLE } else { ty::SUBTITLE }).font(title_font());
        // As high with a button of its own as without, so what is under it starts at one height on every page.
        head = head.push(container(icon(glyph, icon_size::M).color(pal().text_muted)).height(Length::Fixed(size::TARGET)).align_y(Alignment::Center)).push(container(words).width(Length::Fill));
        if let Some(a) = action {
            head = head.push(a);
        }
        head.into()
    }

    /// "Restore defaults", in the head of the page or group it puts back.
    pub(super) fn restore_button<'a>(&self, group: Group) -> Element<'a, Message> {
        tip(icon_button(ph::ARROW_COUNTER_CLOCKWISE, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::Prefs(Msg::Restore(group))), i18n::tr("Restore defaults"))
    }

    /// The list of a category's pages: each with its icon, name and one line.
    fn category_list(&self, cat: SettingsCategory) -> Element<'_, Message> {
        let mut rows = Vec::new();
        for &s in cat.subs() {
            let words = column![text(s.name()).size(ty::BODY), text(s.line()).size(ty::CAPTION).color(pal().text_secondary)].spacing(space::XXS).width(Length::Fill);
            let inside = row![icon(s.icon(), icon_size::M).color(pal().text_secondary), words, icon(ph::caret_end(), icon_size::S).color(pal().text_muted)].spacing(space::M).align_y(Alignment::Center);
            rows.push(button(inside).width(Length::Fill).padding(BOX_ROW).style(row_button(self.accent, false)).on_press(Message::Prefs(Msg::Open(s))).into());
        }
        column![self.settings_head(cat), boxed_group(None, rows)].spacing(space::M).into()
    }

    /// A setting chosen from a list.
    pub(super) fn choice_row<'a>(&self, title: &str, detail: &str, words: Vec<String>, chosen: usize, width: f32, on_pick: impl Fn(usize) -> Message + 'a) -> Element<'a, Message> {
        self.setting_row(title, detail, self.choice_list(words, chosen, width, on_pick))
    }

    /// The drop-down of a setting chosen from a list, at least `width` wide.
    pub(super) fn choice_list<'a>(&self, words: Vec<String>, chosen: usize, width: f32, on_pick: impl Fn(usize) -> Message + 'a) -> Element<'a, Message> {
        let width = pick_width(&words, width);
        let options: Vec<Opt> = words.into_iter().enumerate().map(|(i, w)| Opt(i, w)).collect();
        let selected = options.get(chosen).cloned();
        iced::widget::pick_list(options, selected, move |o: Opt| on_pick(o.0))
            .text_size(ty::BODY)
            .width(Length::Fixed(width))
            .padding(pick_padding())
            .style(pick_style(self.accent))
            .menu_style(pick_menu_style(self.accent))
            .into()
    }

    /// `way` steps of a number (`None`: the pause between songs, half a second a step).
    fn step_number(&mut self, n: Option<Num>, way: i32) {
        match n {
            Some(n) => {
                self.apply_typed();
                let step = n.range().2;
                let next = self.number(n).saturating_add(way.saturating_mul(step));
                self.set_number(n, next);
            }
            None => {
                let ms = (self.gap_ms as i64 + way as i64 * GAP_STEP_MS as i64).clamp(0, GAP_MAX_MS as i64);
                self.set_gap(ms as u32);
                self.gap_text = gap_words(self.gap_ms);
            }
        }
    }

    /// Whole steps in a turn of the wheel: a notch is one, a touchpad has to travel for one.
    fn wheel_steps(&mut self, delta: mouse::ScrollDelta) -> i32 {
        match delta {
            mouse::ScrollDelta::Lines { y, .. } => {
                if y == 0.0 {
                    0
                } else {
                    y.signum() as i32
                }
            }
            mouse::ScrollDelta::Pixels { y, .. } => {
                self.wheel_rest += y;
                let steps = (self.wheel_rest / size::NUMBER_WHEEL_STEP) as i32;
                self.wheel_rest -= steps as f32 * size::NUMBER_WHEEL_STEP;
                steps
            }
        }
    }

    /// The controls of a number: the slider, then the field with its unit and the arrows (the wheel steps it too), then
    /// the way back to the default, which shows once the number has been changed (its room stays, so nothing moves).
    /// Not `live` (a faded row): the arrows and the wheel do nothing.
    fn number_controls<'a>(&self, slide: Element<'a, Message>, field: Element<'a, Message>, unit: &'static str, which: Option<Num>, changed: bool, live: bool) -> Element<'a, Message> {
        let ink = if live { pal().text_secondary } else { pal().text_disabled };
        let arrow = |glyph: char, way: i32, words: &'static str| {
            let msg = match which {
                Some(n) => Msg::Step(n, way),
                None => Msg::GapStep(way),
            };
            tip(icon_button(glyph, icon_size::S).style(ghost_button(ink, pal().text_primary)).on_press_maybe(live.then_some(Message::Prefs(msg))), i18n::tr(words))
        };
        // The unit stands inside the field, at its right end, so the arrows of every row line up right after their fields.
        let unit = container(text(unit).size(ty::BODY).color(ink)).width(Length::Fixed(size::NUMBER_FIELD_W)).height(Length::Fixed(size::FIELD_H)).padding([0.0, space::XS]).align_x(Alignment::End).align_y(iced::alignment::Vertical::Center);
        let entry = mouse_area(
            row![
                stack![field, unit],
                arrow(ph::ARROW_DOWN, -1, "Decrease"),
                arrow(ph::ARROW_UP, 1, "Increase"),
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center),
        );
        let entry = if live { entry.on_scroll(move |delta| Message::Prefs(Msg::Wheel(which, delta))) } else { entry };
        let back: Element<'a, Message> = if changed {
            let msg = match which {
                Some(n) => Msg::ResetNum(n),
                None => Msg::GapReset,
            };
            tip(icon_button(ph::ARROW_COUNTER_CLOCKWISE, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::Prefs(msg)), i18n::tr("Reset to default"))
        } else {
            Space::new().width(Length::Fixed(size::TARGET)).height(Length::Fixed(size::TARGET)).into()
        };
        let end = row![entry, back].spacing(space::XS).align_y(Alignment::Center);
        let slide = container(slide).width(self.slider_w());
        // On a narrow page the slider has a line of its own, so nothing is squeezed.
        if self.settings_beside() {
            row![slide, end].spacing(space::XS).align_y(Alignment::Center).into()
        } else {
            column![slide, end].spacing(space::XS).into()
        }
    }

    pub(super) fn number_row<'a>(&self, title: &str, detail: &str, n: Num) -> Element<'a, Message> {
        let (least, most, step) = n.range();
        let value = self.number(n);
        let shown = match &self.prefs_typed {
            Some((m, words)) if *m == n => words.clone(),
            _ => value.to_string(),
        };
        let slide = slider(least..=most, value, move |v| Message::Prefs(Msg::Number(n, v))).step(step).style(slider_style(self.accent)).height(size::TARGET);
        let field = text_input("", &shown)
            .id(iced::widget::Id::new(n.id()))
            .on_input(move |w| Message::Prefs(Msg::Typed(n, w)))
            .on_submit(Message::Prefs(Msg::TypedDone))
            .padding(field_padding())
            .size(ty::BODY)
            .line_height(field_line())
            .style(input_style(self.accent))
            .width(Length::Fixed(size::NUMBER_FIELD_W));
        let control = self.number_controls(slide.into(), field.into(), n.unit(), Some(n), value != n.default_value(), true);
        self.setting_row_stacked(title, detail, control)
    }

    fn faded_number_row<'a>(&self, title: &str, why: &str, n: Num) -> Element<'a, Message> {
        let (least, most, _) = n.range();
        let value = self.number(n);
        let slide = slider(least..=most, value, |_| Message::Noop).style(slider_style(pal().text_disabled)).height(size::TARGET);
        let accent = self.accent;
        // (A field with no `on_input` takes nothing.)
        let field = text_input("", &value.to_string())
            .padding(field_padding())
            .size(ty::BODY)
            .line_height(field_line())
            .style(move |theme, status| text_input::Style { value: pal().text_disabled, ..input_style(accent)(theme, status) })
            .width(Length::Fixed(size::NUMBER_FIELD_W));
        let control = self.number_controls(slide.into(), field.into(), n.unit(), Some(n), false, false);
        self.setting_faded_row_stacked(title, why, control)
    }

    // ---- The pages ----

    /// What stands beside the list of categories.
    pub(super) fn settings_content(&self) -> Element<'_, Message> {
        if let Some(sub) = self.settings_sub.filter(|s| s.category() == self.settings_cat) {
            let head = self.page_head(sub.icon(), sub.name(), true, sub.group().map(|g| self.restore_button(g)));
            return column![head, self.sub_page(sub)].spacing(space::M).into();
        }
        self.category_page(self.settings_cat)
    }

    /// A category's own page: its list of pages, or its settings.
    pub(super) fn category_page(&self, category: SettingsCategory) -> Element<'_, Message> {
        match category {
            c if !c.subs().is_empty() => self.category_list(c),
            SettingsCategory::Pets => self.settings_pets(),
            SettingsCategory::Library => self.library_settings(),
            SettingsCategory::Avoided => self.settings_avoided(),
            SettingsCategory::Updates => self.settings_updates(),
            SettingsCategory::Window => self.settings_window(),
            SettingsCategory::Shortcuts => self.settings_shortcuts(),
            SettingsCategory::Changelog => self.changelog_page(),
            SettingsCategory::Support => self.settings_support(),
            _ => self.settings_about(),
        }
    }

    pub(super) fn sub_page(&self, sub: Sub) -> Element<'_, Message> {
        match sub {
            Sub::Transitions => self.transitions_page(),
            Sub::SoundQuality => self.sound_page(),
            Sub::AutoActions => self.auto_page(),
            Sub::Headset => self.headset_page(),
            Sub::Outputs => self.outputs_page(),
            Sub::OneOutput => self.output_page(),
            Sub::Speakers => self.speakers_page(),
            Sub::Connection => self.connection_page(),
            Sub::SignCode => boxed_group(None, self.code_rows()),
            Sub::Devices => boxed_group(None, self.device_rows()),
            Sub::LibrarySync => self.sync_page(),
            Sub::OfflineFiles => self.offline_upkeep(self.offline_files_page(Some(KEPT_SHOWN))),
            Sub::KeptList => self.offline_files_page(None),
            Sub::KeptPlaylists => self.kept_playlists_page(),
            Sub::LocalMusic => self.local_folder_page(),
            Sub::Language => boxed_group(None, vec![self.language_row()]),
            Sub::Colour => self.colour_page(),
            Sub::Size => self.size_page(),
            Sub::Themes => self.themes_page(),
            Sub::Activity => self.activity_page(),
            Sub::Lookups => self.lookups_page(),
            Sub::Storage => self.storage_page(),
            Sub::Downloads => self.downloads_page(),
            Sub::Ahead => self.ahead_page(),
            Sub::Images => self.images_page(),
            Sub::Diagnostics => self.diagnostics_page(),
            Sub::Cleanup => self.cleanup_page(),
            Sub::Reset => self.reset_page(),
        }
    }

    fn transitions_page(&self) -> Element<'_, Message> {
        let (mode, secs) = CROSSFADE_OPTIONS[self.crossfade];
        let seconds = |s: u32| if s == 0 { i18n::tr("Off").to_string() } else { format!("{s} s") };
        let overlap = if mode == CrossfadeMode::Overlap { secs } else { 0 };
        // Off, then the two lengths each way has (`CROSSFADE_OPTIONS`).
        let lengths = |first: usize| vec![seconds(0), seconds(CROSSFADE_OPTIONS[first].1), seconds(CROSSFADE_OPTIONS[first + 1].1)];
        let fade_place = if mode == CrossfadeMode::FadeOutIn { self.crossfade } else { 0 };
        let overlap_place = self.crossfade.saturating_sub(2);
        let gap = self.number_controls(
            slider(0.0..=GAP_SLIDER_SECS, (self.gap_ms as f32 / 1000.0).min(GAP_SLIDER_SECS), Message::GapSlider).step(GAP_STEP_MS as f32 / 1000.0).style(slider_style(self.accent)).height(size::TARGET).into(),
            self.field(
                Field::Pause,
                text_input("0", &self.gap_text).on_input(Message::GapInput).on_submit(Message::GapSubmit).padding(field_padding()).size(ty::BODY).line_height(field_line()).style(input_style(self.accent)).width(Length::Fixed(size::NUMBER_FIELD_W)),
            ),
            "s",
            None,
            self.gap_ms != settings::Settings::default().gap_ms,
            true,
        );
        // Songs cannot overlap across a pause: the row is faded out while there is one, and keeps its choice.
        let overlap_row: Element<'_, Message> = if self.gap_ms == 0 {
            self.choice_row(i18n::tr("Overlap"), i18n::tr("The end of a song plays over the start of the next. Choosing it turns fading off."), lengths(3), overlap_place, size::ZOOM_PICK_W, Message::SetOverlap)
        } else {
            self.setting_faded_row(i18n::tr("Overlap"), i18n::tr("Songs cannot overlap across a pause. Set the pause to 0 to use it."), text_button(seconds(overlap), self.accent, false))
        };
        let smart = i18n::tr("Smart fade");
        let smart_words = i18n::tr("Picks each overlap from how loudly one song ends and the next begins. Until a song has been measured, Overlap applies; albums that run on are left alone.");
        let smart_row: Element<'_, Message> = if self.gap_ms == 0 {
            self.setting_switch_row(smart, smart_words, self.prefs.smart_fade, Message::Prefs(Msg::ToggleSmartFade))
        } else {
            self.setting_faded_row(smart, i18n::tr("Songs cannot overlap across a pause. Set the pause to 0 to use it."), toggler(self.prefs.smart_fade).size(size::SWITCH).style(switch_style(self.accent)))
        };
        let longest: Element<'_, Message> = if self.prefs.smart_fade && self.gap_ms == 0 {
            self.number_row(i18n::tr("Longest smart fade"), "", Num::SmartMost)
        } else {
            self.faded_number_row(i18n::tr("Longest smart fade"), i18n::tr("Switch Smart fade on to set it."), Num::SmartMost)
        };
        boxed_group(None, vec![
            self.setting_row_stacked(i18n::tr("Pause between songs"), i18n::tr("Silence after a song ends by itself, before the next one starts; up to 5 minutes, 0 is off. Play or Next skips it."), gap),
            self.choice_row(i18n::tr("Fade out and in"), i18n::tr("A song fades out at its end and the next one fades in. Choosing it turns overlap and Smart fade off."), lengths(1), fade_place, size::ZOOM_PICK_W, Message::SetFade),
            overlap_row,
            smart_row,
            longest,
        ])
    }

    fn sound_page(&self) -> Element<'_, Message> {
        let p = &self.prefs;
        let levels = [i18n::tr("By track"), i18n::tr("By album"), i18n::tr("Off")].map(str::to_string).to_vec();
        let mut rows = vec![
            self.choice_row(i18n::tr("Loudness levelling"), i18n::tr("ReplayGain: evens out the loudness between songs, by track or by album."), levels, self.replay_gain, size::SYNC_PICK_W, |i| Message::Prefs(Msg::Levelling(i))),
            self.number_row(i18n::tr("Levelling preamp"), i18n::tr("Makes levelled songs louder or quieter."), Num::Preamp),
            self.choice_row(i18n::tr("Streaming quality"), i18n::tr("The highest bit rate asked of the server. Original sends your files as they are."), quality_words(), quality_place(p.stream_kbps, p.stream_custom), size::SYNC_PICK_W, |i| Message::Prefs(Msg::StreamQuality(i))),
        ];
        if p.stream_custom {
            rows.push(self.number_row(i18n::tr("Custom bit rate"), "", Num::StreamKbps));
        }
        rows.push(self.choice_row(i18n::tr("Converted format"), i18n::tr("The format the server converts to when a limit applies."), vec!["Opus".to_string(), "MP3".to_string()], p.converted_mp3 as usize, size::SYNC_PICK_W, |i| Message::Prefs(Msg::ConvertedFormat(i))));
        boxed_group(None, rows)
    }

    /// Every output that has been seen; each opens its page.
    fn outputs_page(&self) -> Element<'_, Message> {
        let mut rows = Vec::new();
        if self.prefs.outputs.is_empty() {
            rows.push(box_cell(text(i18n::tr("Looking for your outputs…")).size(ty::BODY).color(pal().text_secondary)));
        }
        for (id, o) in &self.prefs.outputs {
            let current = self.output_id.as_ref() == Some(id);
            let here = self.outputs_here.contains(id);
            let mut line = if o.own.is_some() { i18n::tr("Own settings") } else { i18n::tr("Uses the default settings") }.to_string();
            if current {
                line = format!("{}  ·  {line}", i18n::tr("In use"));
            } else if !here && !self.outputs_here.is_empty() {
                line = format!("{}  ·  {line}", i18n::tr("Not connected"));
            }
            let glyph = match o.kind {
                settings::OutputKind::Speaker => ph::SPEAKER_HIFI,
                settings::OutputKind::Earphones => ph::HEADPHONES,
                settings::OutputKind::Headset => ph::HEADSET,
            };
            let taken = 2.0 * space::M + icon_size::M + icon_size::S + 2.0 * space::M;
            let words = column![self.settings_name(&o.name, taken, ty::BODY), text(line).size(ty::CAPTION).color(if current { self.accent } else { pal().text_secondary })].spacing(space::XXS).width(Length::Fill);
            let inside = row![icon(glyph, icon_size::M).color(pal().text_secondary), words, icon(ph::caret_end(), icon_size::S).color(pal().text_muted)].spacing(space::M).align_y(Alignment::Center);
            rows.push(button(inside).width(Length::Fill).padding(BOX_ROW).style(row_button(self.accent, false)).on_press(Message::Prefs(Msg::OpenOutput(id.clone()))).into());
        }
        column![
            boxed_group(None, rows),
            self.settings_note(i18n::tr("An output without its own settings uses the ones on the Transitions and Sound quality pages and the equalizer."), pal().text_secondary),
        ]
        .spacing(space::S)
        .into()
    }

    fn output_page(&self) -> Element<'_, Message> {
        let Some((id, o)) = self.settings_output.as_ref().and_then(|id| self.prefs.outputs.get(id).map(|o| (id, o))) else { return self.outputs_page() };
        let in_use = self.output_id.as_ref() == Some(id);
        let in_use_words = i18n::tr("Send Vizamba’s sound here. The system keeps its own choice, and Vizamba follows it again the next time it starts.");
        let use_here = if in_use || self.outputs_here.contains(id) {
            // (IN USE answers a press with nothing: a disabled button would lose its "on" look.)
            let button = text_button(if in_use { i18n::tr("IN USE") } else { i18n::tr("USE THIS OUTPUT") }, self.accent, in_use).on_press(if in_use { Message::Noop } else { Message::PickOutput(id.clone()) });
            self.setting_row(i18n::tr("Sound output"), in_use_words, button)
        } else {
            self.setting_faded_row(i18n::tr("Sound output"), i18n::tr("Connect this output to use it."), text_button(i18n::tr("USE THIS OUTPUT"), self.accent, false))
        };
        let system_line = (self.output_system.as_ref() == Some(id)).then(|| text(i18n::tr("System’s choice")).size(ty::CAPTION).color(pal().text_secondary));
        let name = column![self.settings_name(&o.name, 0.0, ty::SUBTITLE)].push(system_line).spacing(space::XXS);
        let mut rows = vec![
            use_here,
            self.setting_switch_row(i18n::tr("Use the default settings"), i18n::tr("Off: this output has its own transitions, levelling and equalizer."), o.own.is_none(), Message::Prefs(Msg::OutputDefaults(o.own.is_some()))),
        ];
        // Only one that is gone: a connected output would be back in the list at the next look.
        if !in_use && !self.outputs_here.is_empty() && !self.outputs_here.contains(id) {
            let forget = text_button(i18n::tr("FORGET"), self.accent, false).on_press(Message::Prefs(Msg::ForgetOutput(id.clone())));
            rows.push(self.setting_row(i18n::tr("Forget this output"), i18n::tr("Takes it out of the list, with its own settings."), forget));
        }
        let col = column![name, boxed_group(None, rows)].spacing(space::M);
        let Some(s) = &o.own else { return col.into() };
        let seconds = |v: u32| if v == 0 { i18n::tr("Off").to_string() } else { format!("{v} s") };
        let pick = |field: OutputField| move |i: usize| Message::Prefs(Msg::OutputEdit(field, i));
        let near = |list: &[u32], v: u32| list.iter().position(|x| *x >= v).unwrap_or(list.len() - 1);
        let (mode, secs) = CROSSFADE_OPTIONS[s.crossfade.min(CROSSFADE_OPTIONS.len() - 1)];
        let fade = if mode == CrossfadeMode::FadeOutIn && secs > 0 { s.crossfade } else { 0 };
        let overlap = match s.crossfade { 3 => 1, 4 => 2, _ => 0 };
        let own = vec![
            self.choice_row(i18n::tr("Pause between songs"), "", OUTPUT_PAUSES.iter().map(|v| seconds(*v)).collect(), near(&OUTPUT_PAUSES, s.gap_ms / 1000), size::SYNC_PICK_W, pick(OutputField::Pause)),
            self.choice_row(i18n::tr("Fade out and in"), "", [0, 3, 6].map(seconds).to_vec(), fade.min(2), size::SYNC_PICK_W, pick(OutputField::Fade)),
            self.choice_row(i18n::tr("Overlap"), "", [0, 4, 8].map(seconds).to_vec(), overlap, size::SYNC_PICK_W, pick(OutputField::Overlap)),
            self.choice_row(i18n::tr("Smart fade"), "", [i18n::tr("Off"), i18n::tr("On")].map(str::to_string).to_vec(), s.smart_fade as usize, size::SYNC_PICK_W, pick(OutputField::Smart)),
            self.choice_row(i18n::tr("Longest smart fade"), "", OUTPUT_SMART.iter().map(|v| format!("{v} s")).collect(), near(&OUTPUT_SMART, s.smart_most), size::SYNC_PICK_W, pick(OutputField::SmartMost)),
            self.choice_row(i18n::tr("Loudness levelling"), "", [i18n::tr("By track"), i18n::tr("By album"), i18n::tr("Off")].map(str::to_string).to_vec(), s.replay_gain, size::SYNC_PICK_W, pick(OutputField::Levelling)),
            self.choice_row(i18n::tr("Levelling preamp"), "", OUTPUT_PREAMPS.iter().map(|v| format!("{v:+} dB")).collect(), OUTPUT_PREAMPS.iter().position(|v| *v >= s.preamp_db).unwrap_or(OUTPUT_PREAMPS.len() - 1), size::SYNC_PICK_W, pick(OutputField::Preamp)),
            self.choice_row(i18n::tr("Equalizer"), "", [i18n::tr("Off"), i18n::tr("On")].map(str::to_string).to_vec(), s.eq_on as usize, size::SYNC_PICK_W, pick(OutputField::EqOn)),
            self.setting_row(i18n::tr("Equalizer bands"), i18n::tr("Gives this output the bands the equalizer shows now."), self.setting_toggle(i18n::tr("USE THE CURRENT ONES").into(), false, Message::Prefs(Msg::OutputEdit(OutputField::EqCopy, 0)))),
        ];
        col.push(boxed_group(None, own)).into()
    }

    fn auto_page(&self) -> Element<'_, Message> {
        let p = &self.prefs;
        let skip = [i18n::tr("Keep Repeat One"), i18n::tr("Repeat all")].map(str::to_string).to_vec();
        let after = [i18n::tr("Remember it"), i18n::tr("Turn it off")].map(str::to_string).to_vec();
        let change = [i18n::tr("Keep playing"), i18n::tr("Pause")].map(str::to_string).to_vec();
        boxed_group(None, vec![
            self.setting_switch_row(
                i18n::tr("Pause when the output goes away"),
                i18n::tr("Unplugging the headphones, or losing the sound device, pauses the music. Off: it goes on through the device in use then."),
                !self.keep_playing_on_device_loss,
                Message::ToggleKeepPlayingOnDeviceLoss,
            ),
            self.choice_row(
                i18n::tr("When the output device changes"),
                i18n::tr("The sound moves to another output that is there: you chose it, the system's default changed, or a new device took over."),
                change,
                p.pause_on_output_change as usize,
                size::SYNC_PICK_W,
                |i| Message::Prefs(Msg::OutputChange(i)),
            ),
            self.setting_switch_row(i18n::tr("Skipping keeps the pause"), i18n::tr("Next and Previous while paused stay paused."), p.skip_keeps_pause, Message::Prefs(Msg::ToggleSkipKeepsPause)),
            self.choice_row(i18n::tr("Skipping with Repeat One"), i18n::tr("What Next or Previous does to Repeat One."), skip, p.repeat_one_skip as usize, size::SYNC_PICK_W, |i| Message::Prefs(Msg::RepeatOneSkip(i))),
            self.choice_row(i18n::tr("Repeat One after closing"), i18n::tr("Whether it is still on the next time Vizamba starts."), after, p.repeat_one_after as usize, size::SYNC_PICK_W, |i| Message::Prefs(Msg::RepeatOneAfter(i))),
            self.setting_switch_row(i18n::tr("Ignore remote stop"), i18n::tr("A \"stop\" from a headset, a car or another program does nothing; pause still pauses."), p.ignore_remote_stop, Message::Prefs(Msg::ToggleIgnoreStop)),
        ])
    }

    fn speakers_page(&self) -> Element<'_, Message> {
        let switch = self.setting_switch_row(
            i18n::tr("Look for speakers on the network"),
            i18n::tr("Looks for speakers and screens that Vizamba can play to (Chromecast and UPnP/DLNA) while the list of devices is open. It sends searches to your local network and nothing to the internet."),
            self.cast_scan,
            Message::Cast(cast_view::Msg::ToggleScan),
        );
        let notes = [
            i18n::tr("A speaker fetches the song itself, from your server’s address (not “localhost”) or, for a file of this computer, from a small web server that runs only while that song is cast."),
            i18n::tr("The server’s address, your user name and a login token are in the address the speaker is given; on a UPnP speaker they travel over your network unencrypted."),
            i18n::tr("Songs are sent one after another: no gapless, crossfade or equalizer while casting."),
        ];
        let mut col = column![boxed_group(None, vec![switch])].spacing(space::S);
        for words in notes {
            col = col.push(self.settings_note(words, pal().text_secondary));
        }
        col.into()
    }

    fn headset_page(&self) -> Element<'_, Message> {
        let actions = [i18n::tr("Play / pause"), i18n::tr("Next"), i18n::tr("Previous"), i18n::tr("Favourite"), i18n::tr("Repeat"), i18n::tr("Shuffle"), i18n::tr("Nothing")];
        let remark = i18n::tr("The computer cannot tell a headset's button from a keyboard's play/pause key or the system's media controls, so this is for all of them. With two and three presses set to Nothing, one press acts at once.");
        let mut rows = Vec::new();
        for (run, title) in [i18n::tr("One press"), i18n::tr("Two presses"), i18n::tr("Three presses")].into_iter().enumerate() {
            let words = actions.iter().map(|a| a.to_string()).collect();
            rows.push(self.choice_row(title, "", words, self.prefs.presses[run] as usize, size::SYNC_PICK_W, move |i| Message::Prefs(Msg::Press(run, i))));
        }
        column![boxed_group(None, rows), self.settings_note(remark, pal().text_secondary)].spacing(space::S).into()
    }

    fn connection_page(&self) -> Element<'_, Message> {
        let accent = self.accent;
        let connected = self.server.is_some();
        let mut buttons = row![self.reach_button()].spacing(space::XS);
        if connected {
            buttons = buttons.push(text_button(i18n::tr("DISCONNECT"), accent, false).on_press(Message::AskDisconnect));
        }
        // On a narrow page the buttons go on a second line instead of being cut off.
        let buttons = buttons.wrap().vertical_spacing(space::XS);
        // Only the notes that have something to say take room.
        let mut notes = column![].spacing(space::S).padding([0.0, space::M + pal().frame]);
        if self.reach_has_result() {
            notes = notes.push(self.reach_result());
        }
        // While it connects, the box's foot says so.
        if !self.server_status.is_empty() && !self.connecting {
            notes = notes.push(text(self.server_status.clone()).size(ty::CAPTION).color(pal().text_secondary));
        }
        // A play the server did not take is said beside the connection's state (it is sent again by itself).
        if connected && !self.scrobble_note.is_empty() {
            notes = notes.push(text(self.scrobble_note.clone()).size(ty::CAPTION).color(pal().text_secondary));
        }
        if self.env_login_active {
            notes = notes.push(text(i18n::tr("This session is logged in through the VIZAMBA_URL / VIZAMBA_USER / VIZAMBA_PASS environment variables. Connect or Disconnect here makes the app ignore them from now on.")).size(ty::CAPTION).color(pal().text_secondary));
        }
        let notes = notes.push(text(i18n::tr("The password is kept in your system keyring (for example KDE Wallet), not in a file.")).size(ty::CAPTION).color(pal().text_secondary));
        let status = if connected { i18n::trf("Using {} as {}", &[self.server_url.clone(), self.server_user.clone()]) } else { i18n::tr("Not connected to a server.").to_string() };
        let mut login = column![self.login_box(if connected { i18n::tr("Reconnect") } else { i18n::tr("Connect") })].spacing(space::S);
        for line in self.login_warnings() {
            login = login.push(line);
        }
        column![text(status).size(ty::CAPTION).color(pal().text_secondary), login, self.server_type(), buttons, notes].spacing(space::M).into()
    }

    fn sync_page(&self) -> Element<'_, Message> {
        let counts = self.library.as_ref().map_or(i18n::tr("The library has not loaded yet.").to_string(), |l| {
            format!("{}  ·  {}  ·  {}", count(l.counts.artists as usize, "artist"), count(l.counts.albums as usize, "album"), count(l.counts.songs as usize, "song"))
        });
        let status = match self.library.as_ref().and_then(|l| l.last_sync) {
            Some(t) if !self.syncing => i18n::trf("Library: {}  ·  last synced {}", &[(self.library_status).to_string(), (autosync::ago(now_secs() - t)).to_string()]),
            _ => i18n::trf("Library: {}", &[self.library_status.to_string()]),
        };
        let often: Vec<String> = autosync::CHOICES.iter().map(|c| i18n::tr(c.name).to_string()).collect();
        boxed_group(None, vec![
            with_note(self.setting_row(i18n::tr("Songs on this computer"), &counts, self.sync_button()), text(status).size(ty::CAPTION).color(pal().text_secondary)),
            self.choice_row(
                i18n::tr("Sync automatically"),
                i18n::tr("How often Vizamba fetches new songs, albums and artists from your server. An empty library is always filled when you start Vizamba."),
                often,
                autosync::valid(self.library_sync),
                size::SYNC_PICK_W,
                Message::SetLibrarySync,
            ),
        ])
    }

    fn local_folder_page(&self) -> Element<'_, Message> {
        let folder = self.local_folder.as_ref().map_or(i18n::tr("No folder is chosen.").to_string(), |f| format!("{}  ·  {}", f.display(), count(self.local_songs.len(), "song")));
        let mut actions = row![text_button(if self.local_folder.is_some() { i18n::tr("CHANGE FOLDER") } else { i18n::tr("CHOOSE FOLDER") }, self.accent, false).on_press(Message::ChooseLocalFolder)].spacing(space::XS);
        if self.local_folder.is_some() {
            actions = actions.push(text_button(i18n::tr("SCAN AGAIN"), self.accent, false).on_press_maybe((!self.local_scanning).then_some(Message::RescanLocal)));
        }
        let mut rows = vec![self.setting_row_stacked(i18n::tr("Folder"), &folder, actions.wrap().vertical_spacing(space::XS))];
        // Both only mean something beside a server's library; without one the folder is the library.
        let switches = [
            (i18n::tr("Include local music in your library"), i18n::tr("Its songs show beside the server's in Home, Artists, Albums, Songs, Genres and search."), self.includes_local(), Message::ToggleIncludeLocal, i18n::tr("Without a server your local music is your library.")),
            (i18n::tr("Show the Local label"), i18n::tr("Marks what is only on this computer."), self.local_label, Message::ToggleLocalLabel, i18n::tr("The label shows only beside a server's library.")),
        ];
        for (title, detail, on, msg, why) in switches {
            rows.push(if self.has_server() {
                self.setting_switch_row(title, detail, on, msg)
            } else {
                self.setting_faded_row(title, why, toggler(on).size(size::SWITCH).style(switch_style(self.accent)))
            });
        }
        boxed_group(None, rows)
    }

    fn colour_page(&self) -> Element<'_, Message> {
        let look = self.look();
        let glow_on = look.bar_glow;
        let pick = |edit| Message::Prefs(Msg::Look(edit));
        let strength: Element<'_, Message> = if glow_on {
            self.number_row(i18n::tr("Glow strength"), i18n::tr("How strong the player bar's colour is."), Num::GlowStrength)
        } else {
            self.faded_number_row(i18n::tr("Glow strength"), i18n::tr("Switch Player bar glow on to set it."), Num::GlowStrength)
        };
        let switch = |title: &str, detail: &str, on: bool, edit| self.setting_switch_row(title, detail, on, pick(edit));
        column![
            self.colour_example(),
            self.settings_group(i18n::tr("Player bar"), vec![
                switch(i18n::tr("Player bar glow"), i18n::tr("Colour behind the player bar, the full-screen lyrics and the small window."), glow_on, look_view::LookEdit::Glow),
                strength,
                switch(i18n::tr("Moving colour"), i18n::tr("The colour behind covers, headers and the player bar keeps moving."), look.motion, look_view::LookEdit::Motion),
                self.bar_motion_row(),
            ]),
            self.settings_group(i18n::tr("Motion"), vec![
                switch(i18n::tr("Animations"), i18n::tr("Things move to their new place instead of jumping."), look.animations, look_view::LookEdit::Animations),
                self.animated_covers_row(),
            ]),
            self.settings_group(i18n::tr("Colour"), vec![
                switch(i18n::tr("Accent from the cover"), i18n::tr("The accent colour follows the cover of the song that is playing."), look.accent_from_cover, look_view::LookEdit::AccentFromCover),
                switch(i18n::tr("Accent on the logo"), i18n::tr("The logo's plate and name take the accent colour."), look.logo_accent, look_view::LookEdit::LogoAccent),
                switch(i18n::tr("Pointer light"), i18n::tr("The edges of buttons light up near the pointer."), look.pointer_light, look_view::LookEdit::PointerLight),
                self.setting_child_switch_row(i18n::tr("Pointer light in the accent"), look.pointer_accent, look.pointer_light, pick(look_view::LookEdit::PointerAccent)),
            ]),
            self.settings_group(i18n::tr("Pages"), vec![
                self.home_albums_row(),
                self.home_cards_row(),
                switch(i18n::tr("Widget shortcut"), i18n::tr("A button at the bottom right of the page that opens a widget (the equalizer, the lyrics...) in a popup."), look.dock, look_view::LookEdit::Dock),
            ]),
        ]
        .spacing(space::L)
        .into()
    }

    /// How Home's most played albums look: a drop-down that applies at once (not part of the page's draft).
    pub(super) fn home_albums_row(&self) -> Element<'_, Message> {
        self.setting_row(
            i18n::tr("Home albums"),
            i18n::tr("How the most played albums look on Home."),
            iced::widget::pick_list(home::HomeAlbums::ALL, Some(self.home_albums), |m| Message::HomeView(home_view::Msg::Albums(m)))
                .text_size(ty::BODY)
                .width(Length::Fixed(pick_width(home::HomeAlbums::ALL, size::SYNC_PICK_W)))
                .padding(pick_padding())
                .style(pick_style(self.accent))
                .menu_style(pick_menu_style(self.accent)),
        )
    }

    /// How Home's three shuffle cards look: a drop-down that applies at once (not part of the page's draft), and under it an
    /// example of each look, made by the same card builder as Home's with placeholder covers, so it never goes stale. A click on
    /// an example chooses it; the chosen one is outlined in the accent.
    pub(super) fn home_cards_row(&self) -> Element<'_, Message> {
        let pick = self.setting_row(
            i18n::tr("Shuffle cards"),
            i18n::tr("How the All songs, Favourites and Surprise me cards look on Home."),
            iced::widget::pick_list(home::HomeCards::ALL, Some(self.home_cards), |m| Message::HomeView(home_view::Msg::Cards(m)))
                .text_size(ty::BODY)
                .width(Length::Fixed(pick_width(home::HomeCards::ALL, size::SYNC_PICK_W)))
                .padding(pick_padding())
                .style(pick_style(self.accent))
                .menu_style(pick_menu_style(self.accent)),
        );
        let accent = self.accent;
        let mut examples = row![].spacing(space::M);
        for look in home::HomeCards::ALL {
            let chosen = self.home_cards == look;
            let card = self.shuffle_card(home_view::CardSpec {
                glyph: Some(ph::SHUFFLE),
                title: i18n::tr("All songs").to_string(),
                detail: count(24, "song"),
                press: Some(Message::HomeView(home_view::Msg::Cards(look))),
                shape: (size::SHUFFLE_PREVIEW_W, size::SHUFFLE_PREVIEW_H, false),
                covers: vec![None; look.covers()],
                colour: Some(accent),
                look,
            });
            // The frame is always there, so choosing moves nothing; it only turns accent.
            let framed = container(card).padding(space::XXS).style(move |_| container::Style { border: iced::Border { color: if chosen { accent } else { Color::TRANSPARENT }, width: stroke::SELECTED, radius: pal().soft.into() }, ..Default::default() });
            let name = text(i18n::tr(look.name())).size(ty::CAPTION).color(if chosen { pal().text_primary } else { pal().text_secondary }).font(if chosen { body_bold() } else { body_font() });
            examples = examples.push(column![framed, container(name).padding([0.0, space::XXS])].spacing(space::XS));
        }
        with_note(pick, examples.wrap().vertical_spacing(space::M))
    }

    fn bar_motion_row(&self) -> Element<'_, Message> {
        let title = i18n::tr("Player bar animation");
        let look = self.look();
        let name = i18n::tr(look.bar_motion.name()).to_string();
        let why = match (look.bar_glow, look.motion) {
            (false, _) => Some(i18n::tr("Switch Player bar glow on to choose one.")),
            (true, false) => Some(i18n::tr("Switch Moving colour on to choose one.")),
            _ => None,
        };
        if let Some(why) = why {
            return self.setting_faded_row(title, why, text_button(name, self.accent, false));
        }
        self.setting_row(
            title,
            i18n::tr("How the colour behind the player bar moves."),
            iced::widget::pick_list(glow::BarMotion::ALL, Some(look.bar_motion), |m| Message::Prefs(Msg::Look(look_view::LookEdit::BarMotion(m))))
                .text_size(ty::BODY)
                .width(Length::Fixed(pick_width(glow::BarMotion::ALL, size::SYNC_PICK_W)))
                .padding(pick_padding())
                .style(pick_style(self.accent))
                .menu_style(pick_menu_style(self.accent)),
        )
    }

    fn size_page(&self) -> Element<'_, Message> {
        let look = self.look();
        column![
            self.size_example(),
            boxed_group(None, vec![
            self.setting_row(
                i18n::tr("Zoom"),
                i18n::tr("Makes everything bigger or smaller. Ctrl and plus or minus do the same from anywhere, Ctrl and 0 goes back to 100%."),
                iced::widget::pick_list(ZoomChoice::all(), Some(ZoomChoice::of(look.zoom)), |c| Message::Prefs(Msg::Look(look_view::LookEdit::Zoom(c.factor()))))
                    .text_size(ty::BODY)
                    .width(Length::Fixed(pick_width(ZoomChoice::all(), size::ZOOM_PICK_W)))
                    .padding(pick_padding())
                    .style(pick_style(self.accent))
                    .menu_style(pick_menu_style(self.accent)),
            ),
            self.setting_switch_row(i18n::tr("Grow with the window"), i18n::tr("A big window or an ultra-wide screen draws everything larger, so it stays easy to read."), look.auto_scale, Message::Prefs(Msg::Look(look_view::LookEdit::AutoScale))),
            ]),
        ]
        .spacing(space::M)
        .into()
    }

    fn activity_page(&self) -> Element<'_, Message> {
        if !self.can(Feature::ActivityService) {
            let reason = i18n::tr("Your Jellyfin server does not work with the Activity service: it needs a Navidrome or another Subsonic server.");
            return boxed_group(None, vec![
                self.setting_switch_row(
                    i18n::tr("Online activity"),
                    i18n::tr("Tells your own server what you are playing now. Switch it off and nothing is sent."),
                    self.share_activity,
                    Message::ToggleShareActivity,
                ),
                self.setting_faded_row_stacked(
                    i18n::tr("Activity service"),
                    reason,
                    row![
                        container(text_input(i18n::tr("https://activity.example.com"), &self.activity_input).padding(field_padding()).size(ty::BODY).line_height(field_line()).style(input_style(self.accent))).width(Length::Fixed(size::SYNC_PICK_W)),
                        primary_button(i18n::tr("APPLY"), self.accent),
                    ]
                    .spacing(space::XS)
                    .align_y(Alignment::Center),
                ),
                self.mixes_row(),
            ]);
        }
        let mut online = self.setting_switch_row(
                i18n::tr("Online activity"),
                i18n::tr("Tells your own server what you are playing now, so the other people on it can see it, and shows you what they play. Switch it off and nothing is sent or asked."),
                self.share_activity,
                Message::ToggleShareActivity,
            );
        // On here, yet refused: another device switched sharing off, and only switching it on here turns it back on.
        if self.share_activity && self.unshared.get() {
            online = with_note(online, text(i18n::tr("Others do not see you: your Activity service has this switched off, from another device. Switch it off and on here to share again.")).size(ty::CAPTION).color(pal().text_secondary));
        }
        let mut service =
            // Under its words: beside them the box and its button squeeze them into a narrow tall column.
            self.setting_row_stacked(
                i18n::tr("Activity service"),
                i18n::tr("Optional: the address of a Vizamba Activity service that runs next to your server and carries live presence. It sees your login's token (not your password) and what you play. Leave it empty to use the server only."),
                row![
                    container(self.field(
                        Field::Activity,
                        text_input(i18n::tr("https://activity.example.com"), &self.activity_input)
                            .on_input(Message::ActivityServiceInput)
                            .on_submit(Message::ApplyActivityService)
                            .padding(field_padding())
                            .size(ty::BODY)
                            .line_height(field_line())
                            .style(input_style(self.accent)),
                    ))
                    // An address is long: the field takes the row's room beside its button.
                    .width(Length::Fill),
                    primary_button(i18n::tr("APPLY"), self.accent).on_press(Message::ApplyActivityService),
                ]
                .spacing(space::XS)
                .align_y(Alignment::Center),
            );
        if !self.activity_note.is_empty() {
            service = with_note(service, text(self.activity_note.clone()).size(ty::CAPTION).color(if self.activity_note_ok { self.accent } else { pal().text_secondary }));
        }
        column![boxed_group(None, vec![online, service, self.mixes_row()])].push(self.blocked_list()).spacing(space::L).into()
    }

    fn lookups_page(&self) -> Element<'_, Message> {
        let rows = vec![
            self.setting_switch_row(i18n::tr("Biography from your server"), i18n::tr("Asks your own server for an artist's biography when you open the artist (the server may ask Last.fm itself)."), self.online_server_bio, Message::ToggleOnline(online::Source::ServerBio)),
            self.setting_switch_row(
                i18n::tr("Biography from Wikipedia"),
                i18n::tr("When you ask for a biography: sends the artist's name (and its MusicBrainz id) to MusicBrainz, Wikidata and Wikipedia, which gives the article in your language."),
                self.online_wikipedia,
                Message::ToggleOnline(online::Source::Wikipedia),
            ),
            self.setting_switch_row(i18n::tr("Artist pictures from TheAudioDB"), i18n::tr("When you ask for a biography: sends the artist's name to TheAudioDB for a picture, if the artist has none."), self.online_audiodb, Message::ToggleOnline(online::Source::AudioDb)),
            self.setting_switch_row(
                i18n::tr("Lyrics from LRCLIB"),
                i18n::tr("Automatic, as songs play, when your server has no lyrics or only lyrics without times (also for files on this computer): sends the title, artist, album and length to LRCLIB. Lyrics that are found are kept on this computer, never sent to your server."),
                self.online_lrclib,
                Message::ToggleOnline(online::Source::Lrclib),
            ),
            with_note(self.setting_row(i18n::tr("Lyrics kept from LRCLIB"), i18n::tr("Removes them from this computer."), self.setting_toggle(i18n::tr("CLEAR LYRICS").into(), false, Message::ClearOnlineLyrics)),
            row![
                text(i18n::tr("LRCLIB is made by one developer. You can support them:")).size(ty::CAPTION).color(pal().text_secondary),
                self.text_link("Buy Me a Coffee".to_string(), ty::CAPTION, true, pal().text_secondary, Message::OpenUrl(LRCLIB_SUPPORT_URL.to_string())),
            ]
            .spacing(space::XS)
            .align_y(iced::Alignment::Center)
            .wrap()),
        ];
        let about = column![
            boxed_group(None, rows),
            self.settings_note(i18n::tr("Nothing is sent unless its switch is on. Whatever is asked, the service sees your IP address."), pal().text_secondary),
            self.settings_note(i18n::tr("Turning a switch off stops new lookups. Biographies, pictures and lyrics that are already saved stay on this computer."), pal().text_secondary),
        ]
        .spacing(space::S);
        column![about, self.fill_rows()].spacing(space::L).into()
    }

    fn library_settings(&self) -> Element<'_, Message> {
        column![
            self.settings_head(SettingsCategory::Library),
            boxed_group(None, vec![with_note(self.setting_switch_row(i18n::tr("Gather lyrics for search"), i18n::tr("Asks your own server for the lyrics of your songs, one at a time in the background, and keeps them on this computer so lyrics can be searched instantly."), self.lyrics_index_on, Message::ToggleLyricsIndex),
            text(match &self.library {
                Some(l) if self.server.is_some() => {
                    let songs = server_songs(l) as usize;
                    i18n::trf("Lyrics search: {} of {} songs looked at", &[i18n::number(self.lyrics_known.len().min(songs) as u64), i18n::number(songs as u64)])
                }
                _ => i18n::tr("Lyrics search needs your server to look at the lyrics once.").to_string(),
            }).size(ty::CAPTION).color(pal().text_secondary))]),
        ]
        .spacing(space::M)
        .into()
    }

    fn storage_page(&self) -> Element<'_, Message> {
        let place = self.cache_dir.display().to_string();
        let mut folder = row![text_button(i18n::tr("CHANGE FOLDER"), self.accent, false).on_press(Message::ChooseCacheDir)].spacing(space::XS);
        if self.prefs.cache_dir.is_some() {
            folder = folder.push(text_button(i18n::tr("USE THE USUAL ONE"), self.accent, false).on_press(Message::Prefs(Msg::UsualFolder)));
        }
        boxed_group(None, vec![
            self.setting_row_stacked(i18n::tr("Where songs are kept"), &place, folder.wrap().vertical_spacing(space::XS)),
            self.choice_row(
                i18n::tr("Space for recently played"),
                i18n::tr("Finished songs you may play again; the ones played longest ago go first. Songs kept offline and the queue are never removed."),
                CACHE_ROOMS.map(room_words).to_vec(),
                CACHE_ROOMS.iter().position(|v| *v >= self.cache_limit_mb).unwrap_or(CACHE_ROOMS.len() - 1),
                size::SYNC_PICK_W,
                |i| Message::Prefs(Msg::CacheRoom(i)),
            ),
            self.choice_row(
                i18n::tr("Space for playback"),
                i18n::tr("The playing song and those loaded ahead: nothing more is loaded ahead once it is full."),
                PLAYBACK_ROOMS.map(room_words).to_vec(),
                PLAYBACK_ROOMS.iter().position(|v| *v >= self.prefs.playback_mb).unwrap_or(PLAYBACK_ROOMS.len() - 1),
                size::SYNC_PICK_W,
                |i| Message::Prefs(Msg::PlaybackRoom(i)),
            ),
            self.setting_row(i18n::tr("Recently played songs"), &i18n::trf("{} on this computer", &[self.cache_used.map_or("…".to_string(), human_size)]), self.setting_toggle(i18n::tr("CLEAR CACHE").into(), false, Message::ClearCache)),
        ])
    }

    fn downloads_page(&self) -> Element<'_, Message> {
        let p = &self.prefs;
        let mut rows = vec![self.choice_row(i18n::tr("Quality of saved files"), i18n::tr("For songs kept offline, apart from the streaming quality. Changing it fetches them again."), quality_words(), quality_place(p.kept_kbps, self.kept_custom), size::SYNC_PICK_W, |i| Message::Prefs(Msg::KeptQuality(i)))];
        if self.kept_custom {
            rows.push(self.number_row(i18n::tr("Custom bit rate"), "", Num::KeptKbps));
        }
        rows.push(self.number_row(i18n::tr("Downloads at once"), "", Num::AtOnce));
        boxed_group(None, rows)
    }

    fn ahead_page(&self) -> Element<'_, Message> {
        boxed_group(None, vec![
            self.number_row(i18n::tr("Next songs"), i18n::tr("How many of the coming songs are fetched while one plays."), Num::NextSongs),
            self.setting_switch_row(i18n::tr("First song of a list you open"), i18n::tr("Fetched as soon as you open an album or playlist, so it starts at once."), self.prefs.first_of_list, Message::Prefs(Msg::ToggleFirstOfList)),
        ])
    }

    fn images_page(&self) -> Element<'_, Message> {
        boxed_group(None, vec![
            self.setting_switch_row(i18n::tr("Keep covers on this computer"), i18n::tr("Off: covers are fetched again after Vizamba has been closed."), self.prefs.keep_covers, Message::Prefs(Msg::ToggleKeepCovers)),
            self.setting_switch_row(i18n::tr("Full-size covers"), i18n::tr("Sharper covers that take more room and data."), self.prefs.full_covers, Message::Prefs(Msg::ToggleFullCovers)),
        ])
    }

    /// The albums and songs kept offline, each with its progress and a way to let it go.
    /// The songs and albums kept offline, each with its cover; the first `limit` of them, with SHOW ALL to a page of its own.
    fn offline_files_page(&self, limit: Option<usize>) -> Element<'_, Message> {
        let mut rows: Vec<Element<'_, Message>> = Vec::new();
        if self.offline.is_empty() {
            let albums = self.empty_way(&i18n::upper(i18n::tr("Browse albums")), Message::Navigate(Nav::Albums));
            rows.push(self.empty_compact(ph::DOWNLOAD_SIMPLE, i18n::tr("Nothing kept offline yet"), i18n::tr("The download icon on an album keeps it."), albums));
        }
        for o in self.offline.iter().take(limit.unwrap_or(usize::MAX)) {
            let status = match album_progress(o, &self.offline_ready) {
                (n, t) if n >= t => format!("{}  ·  {}", count(t, "song"), i18n::tr("available offline")),
                (n, t) => i18n::trf("Downloading: {} of {}", &[n.to_string(), t.to_string()]),
            };
            // A kept song opens its album (when the library knows it); a kept album, itself.
            let open = match o.id.strip_prefix("song:") {
                Some(song) => self.library.as_ref().and_then(|l| l.song(song)).and_then(|s| s.album_id.clone()).map(Message::OpenAlbumPage),
                None => Some(Message::OpenAlbumPage(o.id.clone())),
            };
            let taken = 2.0 * space::M + size::ROW_COVER + space::S + space::XS + size::TARGET;
            let words = column![self.settings_name(&o.name, taken, ty::BODY), text(status).size(ty::CAPTION).color(pal().text_secondary)].spacing(space::XXS).width(Length::Fill);
            let inside = row![self.kept_picture(o), words].spacing(space::S).align_y(Alignment::Center);
            rows.push(
                row![
                    button(inside).width(Length::Fill).padding([space::XS, space::M]).style(row_button(self.accent, false)).on_press_maybe(open),
                    self.item_action(ph::CLOUD_SLASH, false, i18n::tr("Stop keeping it offline"), Some(Message::ToggleOffline(o.id.clone(), o.name.clone()))),
                ]
                .spacing(space::XS)
                .padding(Padding { right: space::XS, ..Padding::ZERO })
                .align_y(Alignment::Center)
                .into(),
            );
        }
        let about = self.settings_note(i18n::tr("Albums you keep offline stay playable without the server. Letting one go leaves its files until the cache needs the room."), pal().text_secondary);
        if limit.is_some_and(|n| self.offline.len() > n) {
            rows.push(self.show_all(Sub::KeptList, self.offline.len()));
        }
        column![boxed_group(None, rows), about].spacing(space::S).into()
    }

    /// The picture of something kept: a playlist's own, the star for the favourites, otherwise a cover.
    fn kept_picture<'a>(&'a self, kept: &sm::OfflineAlbum) -> Element<'a, Message> {
        let id = kept.id.strip_prefix(vizamba_storage::auto_offline::AUTO).unwrap_or(&kept.id);
        if let Some(playlist) = id.strip_prefix("playlist:") {
            self.playlist_picture(playlist, size::ROW_COVER)
        } else if id == "favourites" {
            self.placeholder_cover(size::ROW_COVER, ph::STAR)
        } else {
            self.art(self.kept_cover(kept), size::ROW_COVER)
        }
    }

    /// The cover of something kept: the song's or the album's, else that of its first song with one.
    pub(super) fn kept_cover(&self, kept: &sm::OfflineAlbum) -> Option<&str> {
        let library = self.library.as_ref()?;
        let id = kept.id.strip_prefix(vizamba_storage::auto_offline::AUTO).unwrap_or(&kept.id);
        let own = match id.strip_prefix("song:") {
            Some(song) => library.song(song).and_then(|s| s.cover_art.as_deref()),
            None => library.album(id.strip_prefix("newest:").unwrap_or(id)).and_then(|a| a.cover_art.as_deref()),
        };
        own.or_else(|| kept.songs.iter().find_map(|(song, _)| library.song(song)?.cover_art.as_deref()))
    }

    /// SHOW ALL as the last row of a shortened list, with how many there are.
    pub(super) fn show_all<'a>(&self, page: Sub, total: usize) -> Element<'a, Message> {
        let words = format!("{} ({total})", i18n::tr("SHOW ALL"));
        box_cell(text_button(words, self.accent, false).on_press(Message::Prefs(Msg::Open(page))))
    }

    fn kept_playlists_page(&self) -> Element<'_, Message> {
        boxed_group(None, self.kept_playlist_rows(usize::MAX))
    }


    /// The newest version's changes; older ones are on the releases page.
    fn changelog_page(&self) -> Element<'_, Message> {
        let older = tip(
            icon_button(ph::ARROW_SQUARE_OUT, icon_size::S).style(ghost_button(pal().text_secondary, pal().text_primary)).on_press(Message::OpenUrl(RELEASES_PAGE.to_string())),
            i18n::tr("Previous versions"),
        );
        let head = self.page_head(SettingsCategory::Changelog.icon(), SettingsCategory::Changelog.name(), false, Some(older));
        let mut page = column![head].spacing(space::M);
        if let Some(v) = changelog::localized(self.language).first() {
            let title = if v.title.split(' ').next() == Some("Next") { i18n::tr("Next release").to_string() } else { v.title.clone() };
            page = page.push(text(title).size(ty::SUBTITLE).color(pal().text_primary)).push(boxed_group(None, vec![container(self.changelog_groups(&v.groups)).padding(space::M).into()]));
        }
        page.into()
    }
}
