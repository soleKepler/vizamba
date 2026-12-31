//! Keyboard shortcuts as data.
//!
//! The app only ever asks "which `Action` does this key press mean?"; the
//! bindings live in a `Keymap` that is plain data (every binding can be written
//! as text such as `"shift+arrowup"` and read back), so a settings page can
//! edit them and a config file can store them without touching any other code.

// Parts of this API (rebinding, saving, loading) wait for the settings page.
#![allow(dead_code)]

use std::fmt;

use crate::i18n;

/// Everything a shortcut can trigger. Add new actions here and give them a
/// default binding in `Keymap::default`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    SelectLeft,
    SelectRight,
    SelectUp,
    SelectDown,
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    /// Panels: toggle eating the bar's row.
    ToggleEat,
    /// Panels: toggle eating. Player bar: extend over the neighbour on that side.
    EatLeft,
    EatRight,
    /// Ctrl+Shift: the section eats itself. Player bar: shrink from that side;
    /// panels: stop eating.
    ShrinkLeft,
    ShrinkRight,
    Release,
    /// Esc also cancels a drag in progress first.
    Cancel,
    /// Leave Edit Mode, keeping the layout.
    Apply,
    /// Delete the selected section.
    Delete,
    /// Enter or leave Edit Mode from anywhere.
    ToggleEditMode,
    /// Take back the last layout change (Edit Mode).
    Undo,
    /// Do a layout change again that was taken back (Edit Mode).
    Redo,
    // ---- playback (outside Edit Mode) ----
    /// Play/pause right away.
    TogglePlay,
    /// Tap: play/pause. Hold: 2x speed while held.
    PlayPauseHold,
    SeekBack,
    SeekForward,
    /// The next / the previous song (the way a keyboard alone gets past the one that plays).
    NextSong,
    PreviousSong,
    VolumeUp,
    VolumeDown,
    /// Grow the bar until the lyrics show; again to restore it.
    ToggleLyrics,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    /// Put the keyboard in the search field.
    FocusSearch,
    // ---- moving around (the keys browsers and file managers use) ----
    Back,
    Forward,
    OpenSettings,
    PageUp,
    PageDown,
    PageTop,
    PageBottom,
    Quit,
}

/// When a shortcut is live. Keys may repeat across contexts (the arrows select
/// sections in Edit Mode and seek/change volume otherwise).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    Global,
    Edit,
    Playback,
}

impl Action {
    pub const ALL: [Action; 41] = [
        Action::SelectLeft,
        Action::SelectRight,
        Action::SelectUp,
        Action::SelectDown,
        Action::MoveLeft,
        Action::MoveRight,
        Action::MoveUp,
        Action::MoveDown,
        Action::ToggleEat,
        Action::EatLeft,
        Action::EatRight,
        Action::ShrinkLeft,
        Action::ShrinkRight,
        Action::Release,
        Action::Cancel,
        Action::Apply,
        Action::Delete,
        Action::ToggleEditMode,
        Action::Undo,
        Action::Redo,
        Action::TogglePlay,
        Action::PlayPauseHold,
        Action::SeekBack,
        Action::SeekForward,
        Action::NextSong,
        Action::PreviousSong,
        Action::VolumeUp,
        Action::VolumeDown,
        Action::ToggleLyrics,
        Action::ZoomIn,
        Action::ZoomOut,
        Action::ZoomReset,
        Action::FocusSearch,
        Action::Back,
        Action::Forward,
        Action::OpenSettings,
        Action::PageUp,
        Action::PageDown,
        Action::PageTop,
        Action::PageBottom,
        Action::Quit,
    ];

    pub fn context(self) -> Context {
        match self {
            Action::Cancel | Action::Apply | Action::ToggleEditMode | Action::ZoomIn | Action::ZoomOut | Action::ZoomReset | Action::FocusSearch => Context::Global,
            Action::TogglePlay
            | Action::PlayPauseHold
            | Action::SeekBack
            | Action::SeekForward
            | Action::NextSong
            | Action::PreviousSong
            | Action::VolumeUp
            | Action::VolumeDown
            | Action::ToggleLyrics
            | Action::Back
            | Action::Forward
            | Action::OpenSettings
            | Action::PageUp
            | Action::PageDown
            | Action::PageTop
            | Action::PageBottom
            // Outside Edit Mode only: there Ctrl+Q would sit beside the eating keys (Ctrl+W, Ctrl+A).
            | Action::Quit => Context::Playback,
            _ => Context::Edit,
        }
    }

    /// Stable name for config files.
    pub fn id(self) -> &'static str {
        match self {
            Action::SelectLeft => "select_left",
            Action::SelectRight => "select_right",
            Action::SelectUp => "select_up",
            Action::SelectDown => "select_down",
            Action::MoveLeft => "move_left",
            Action::MoveRight => "move_right",
            Action::MoveUp => "move_up",
            Action::MoveDown => "move_down",
            Action::ToggleEat => "toggle_eat",
            Action::EatLeft => "eat_left",
            Action::EatRight => "eat_right",
            Action::ShrinkLeft => "shrink_left",
            Action::ShrinkRight => "shrink_right",
            Action::Release => "release",
            Action::Cancel => "cancel",
            Action::Apply => "apply",
            Action::Delete => "delete",
            Action::ToggleEditMode => "toggle_edit_mode",
            Action::Undo => "undo",
            Action::Redo => "redo",
            Action::TogglePlay => "toggle_play",
            Action::PlayPauseHold => "play_pause_hold",
            Action::SeekBack => "seek_back",
            Action::SeekForward => "seek_forward",
            Action::NextSong => "next_song",
            Action::PreviousSong => "previous_song",
            Action::VolumeUp => "volume_up",
            Action::VolumeDown => "volume_down",
            Action::ToggleLyrics => "toggle_lyrics",
            Action::ZoomIn => "zoom_in",
            Action::ZoomOut => "zoom_out",
            Action::ZoomReset => "zoom_reset",
            Action::FocusSearch => "focus_search",
            Action::Back => "back",
            Action::Forward => "forward",
            Action::OpenSettings => "open_settings",
            Action::PageUp => "page_up",
            Action::PageDown => "page_down",
            Action::PageTop => "page_top",
            Action::PageBottom => "page_bottom",
            Action::Quit => "quit",
        }
    }

    /// Human-readable name for the shortcuts list.
    pub fn label(self) -> &'static str {
        match self {
            Action::SelectLeft => "Select widget to the left",
            Action::SelectRight => "Select widget to the right",
            Action::SelectUp => "Select widget above",
            Action::SelectDown => "Select widget below",
            Action::MoveLeft => "Move widget left",
            Action::MoveRight => "Move widget right",
            Action::MoveUp => "Move widget up",
            Action::MoveDown => "Move widget down",
            Action::ToggleEat => "Eat bar row (panel)",
            Action::EatLeft => "Eat left (bar) / eat bar row (panel)",
            Action::EatRight => "Eat right (bar) / eat bar row (panel)",
            Action::ShrinkLeft => "Pull the left edge in (bar) / stop eating",
            Action::ShrinkRight => "Pull the right edge in (bar) / stop eating",
            Action::Release => "Stop eating the bar row",
            Action::Cancel => "Cancel drag / close popup / leave",
            Action::Apply => "Apply layout and leave Edit Mode",
            Action::Delete => "Delete selected widget",
            Action::ToggleEditMode => "Enter / leave Edit Mode",
            Action::Undo => "Undo the last layout change",
            Action::Redo => "Redo it",
            Action::TogglePlay => "Play / pause",
            Action::PlayPauseHold => "Play / pause (hold: 2x speed)",
            Action::SeekBack => "Rewind 5 s",
            Action::SeekForward => "Forward 5 s",
            Action::NextSong => "Next song",
            Action::PreviousSong => "Previous song",
            Action::VolumeUp => "Volume up",
            Action::VolumeDown => "Volume down",
            Action::ToggleLyrics => "Show / hide lyrics",
            Action::ZoomIn => "Zoom in",
            Action::ZoomOut => "Zoom out",
            Action::ZoomReset => "Zoom: back to 100%",
            Action::FocusSearch => "Go to the search",
            Action::Back => "Back",
            Action::Forward => "Forward",
            Action::OpenSettings => "Open Settings",
            Action::PageUp => "Scroll up a page",
            Action::PageDown => "Scroll down a page",
            Action::PageTop => "Go to the top",
            Action::PageBottom => "Go to the bottom",
            Action::Quit => "Quit Vizamba",
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() == id)
    }
}

/// Shortcuts of one kind, shown together in the shortcuts popup.
pub struct Group {
    pub title: &'static str,
    /// One short line on what they do.
    pub blurb: &'static str,
    pub actions: &'static [Action],
}

pub const GROUPS: [Group; 8] = [
    Group {
        title: "Select",
        blurb: "pick a widget",
        actions: &[Action::SelectLeft, Action::SelectRight, Action::SelectUp, Action::SelectDown],
    },
    Group {
        title: "Move",
        blurb: "move the selected widget",
        actions: &[Action::MoveLeft, Action::MoveRight, Action::MoveUp, Action::MoveDown],
    },
    Group {
        title: "Eat",
        blurb: "eat the widget next to it, in the direction you press",
        actions: &[Action::EatLeft, Action::EatRight, Action::ToggleEat],
    },
    Group {
        title: "Eat itself",
        blurb: "the widget retreats the way you press (→ pulls its left edge in)",
        actions: &[Action::ShrinkLeft, Action::ShrinkRight, Action::Release],
    },
    Group {
        title: "Playback",
        blurb: "outside Edit Mode: Space taps play/pause, holds 2x",
        actions: &[
            Action::PlayPauseHold,
            Action::TogglePlay,
            Action::SeekBack,
            Action::SeekForward,
            Action::NextSong,
            Action::PreviousSong,
            Action::VolumeUp,
            Action::VolumeDown,
            Action::ToggleLyrics,
        ],
    },
    Group {
        title: "View",
        blurb: "everything on screen, bigger or smaller",
        actions: &[Action::ZoomIn, Action::ZoomOut, Action::ZoomReset],
    },
    Group {
        title: "Other",
        blurb: "finish, delete, undo and redo, enter Edit Mode",
        actions: &[Action::Apply, Action::Cancel, Action::Delete, Action::Undo, Action::Redo, Action::ToggleEditMode, Action::FocusSearch, Action::Quit],
    },
    Group {
        title: "Pages",
        blurb: "move around outside Edit Mode",
        actions: &[Action::Back, Action::Forward, Action::OpenSettings, Action::PageUp, Action::PageDown, Action::PageTop, Action::PageBottom],
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// One key plus the modifiers that must be held with it (exactly these).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    /// Lower-case: a character (`"w"`) or a name (`"arrowup"`, `"escape"`, `"space"`).
    pub key: String,
    pub mods: Mods,
}

impl Binding {
    pub fn new(key: &str, ctrl: bool, shift: bool) -> Self {
        Binding { key: key.to_lowercase(), mods: Mods { ctrl, shift, alt: false } }
    }

    /// Parse `"ctrl+shift+w"` (modifier order does not matter).
    pub fn parse(text: &str) -> Option<Binding> {
        let mut mods = Mods::default();
        let mut key = None;
        for part in text.split('+').map(|p| p.trim().to_lowercase()) {
            match part.as_str() {
                "ctrl" | "control" => mods.ctrl = true,
                "shift" => mods.shift = true,
                "alt" => mods.alt = true,
                "" => return None,
                "plus" => key = Some("+".to_string()), // a key that is a plus sign is written "plus"
                _ if key.is_none() => key = Some(part),
                _ => return None,
            }
        }
        Some(Binding { key: key?, mods })
    }
}

impl fmt::Display for Binding {
    /// Round-trips through `Binding::parse`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.mods.ctrl {
            write!(f, "ctrl+")?;
        }
        if self.mods.shift {
            write!(f, "shift+")?;
        }
        if self.mods.alt {
            write!(f, "alt+")?;
        }
        write!(f, "{}", if self.key == "+" { "plus" } else { self.key.as_str() })
    }
}

impl Binding {
    /// The same for a chip with little room: without the spaces round the pluses ("Ctrl+Shift+W") when it does not fit with them,
    /// so the key at the end is not what gets cut.
    pub fn label_that(&self, fits: impl Fn(&str) -> bool) -> String {
        let label = self.label();
        if fits(&label) { label } else { label.replace(" + ", "+") }
    }

    /// Short text for the on-screen help ("W", "Shift + ↑"), with the names the keys have on a keyboard of the user's language. Only
    /// for the screen: what is stored is [`fmt::Display`]'s.
    pub fn label(&self) -> String {
        // A key whose English name is also another word of the program (the Home page, to delete) has a text of its own.
        let own = |name: &'static str, text: &'static str| Some(i18n::tr(text)).filter(|t| *t != text).unwrap_or(name).to_string();
        let key = match self.key.as_str() {
            "arrowup" => "↑".to_string(),
            "arrowdown" => "↓".to_string(),
            "arrowleft" => "←".to_string(),
            "arrowright" => "→".to_string(),
            "escape" => i18n::tr("Esc").to_string(),
            "space" => i18n::tr("Space").to_string(),
            "pageup" => i18n::tr("Page Up").to_string(),
            "pagedown" => i18n::tr("Page Down").to_string(),
            "home" => own("Home", "Home (key)"),
            "end" => i18n::tr("End").to_string(),
            "enter" => own("Enter", "Enter (key)"),
            "delete" => own("Delete", "Delete (key)"),
            k => k.to_uppercase(),
        };
        let mut out = String::new();
        if self.mods.ctrl {
            out += i18n::tr("Ctrl");
            out += " + ";
        }
        if self.mods.shift {
            out += i18n::tr("Shift");
            out += " + ";
        }
        if self.mods.alt {
            out += i18n::tr("Alt");
            out += " + ";
        }
        out + &key
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Keymap {
    bindings: Vec<(Action, Binding)>,
}

impl Default for Keymap {
    fn default() -> Self {
        let mut km = Keymap { bindings: Vec::new() };
        // (action, WASD key, arrow key, with ctrl, with shift)
        let dirs = [
            // Shrinking is reversed on purpose: pressing a direction makes the section retreat
            // that way (→ pulls its left edge in), the opposite of eating.
            (Action::SelectLeft, Action::MoveLeft, Action::EatLeft, Action::ShrinkRight, "a", "arrowleft"),
            (Action::SelectRight, Action::MoveRight, Action::EatRight, Action::ShrinkLeft, "d", "arrowright"),
            (Action::SelectUp, Action::MoveUp, Action::ToggleEat, Action::Release, "w", "arrowup"),
            (Action::SelectDown, Action::MoveDown, Action::ToggleEat, Action::Release, "s", "arrowdown"),
        ];
        for (select, mv, eat, shrink, wasd, arrow) in dirs {
            for key in [wasd, arrow] {
                km.bindings.push((select, Binding::new(key, false, false)));
                km.bindings.push((mv, Binding::new(key, false, true)));
                km.bindings.push((eat, Binding::new(key, true, false)));
                km.bindings.push((shrink, Binding::new(key, true, true)));
            }
        }
        km.bindings.push((Action::Cancel, Binding::new("escape", false, false)));
        km.bindings.push((Action::Apply, Binding::new("enter", false, false)));
        km.bindings.push((Action::Delete, Binding::new("delete", false, false)));
        for (action, key) in [
            (Action::PlayPauseHold, "space"),
            (Action::TogglePlay, "k"),
            (Action::SeekBack, "arrowleft"),
            (Action::SeekBack, "j"),
            (Action::SeekForward, "arrowright"),
            (Action::SeekForward, "l"),
            (Action::VolumeUp, "arrowup"),
            (Action::VolumeDown, "arrowdown"),
            (Action::ToggleLyrics, "c"),
        ] {
            km.bindings.push((action, Binding::new(key, false, false)));
        }
        for (action, key, shift) in [
            (Action::ZoomIn, "=", false),
            (Action::ZoomIn, "+", false),
            (Action::ZoomIn, "+", true),
            (Action::ZoomOut, "-", false),
            (Action::ZoomOut, "_", true),
            (Action::ZoomReset, "0", false),
            (Action::FocusSearch, "f", false),
        ] {
            km.bindings.push((action, Binding::new(key, true, shift)));
        }
        // Ctrl and the arrows, as in desktop players: past the song that plays, from the keyboard alone. Not letters: a
        // capital letter typed outside a field starts a search.
        km.bindings.push((Action::NextSong, Binding::new("arrowright", true, false)));
        km.bindings.push((Action::PreviousSong, Binding::new("arrowleft", true, false)));
        km.bindings.push((Action::ToggleEditMode, Binding::new("e", true, false)));
        // What browsers, file managers and other players already taught: Alt and the arrows go back and forward, the page keys
        // move through the page, Ctrl+, opens Settings and Ctrl+Q quits.
        let alt = |key: &str| Binding { key: key.to_string(), mods: Mods { alt: true, ..Mods::default() } };
        km.bindings.push((Action::Back, alt("arrowleft")));
        km.bindings.push((Action::Forward, alt("arrowright")));
        km.bindings.push((Action::OpenSettings, Binding::new(",", true, false)));
        km.bindings.push((Action::Quit, Binding::new("q", true, false)));
        km.bindings.push((Action::PageUp, Binding::new("pageup", false, false)));
        km.bindings.push((Action::PageDown, Binding::new("pagedown", false, false)));
        km.bindings.push((Action::PageTop, Binding::new("home", false, false)));
        km.bindings.push((Action::PageBottom, Binding::new("end", false, false)));
        km.bindings.push((Action::Undo, Binding::new("z", true, false)));
        km.bindings.push((Action::Redo, Binding::new("z", true, true)));
        // Esc leaves Edit Mode too (after cancelling any drag), same as Enter.
        km
    }
}

impl Keymap {
    /// Which action does this key press mean, given whether Edit Mode is on?
    pub fn action_for(&self, key: &str, mods: Mods, editing: bool) -> Option<Action> {
        let key = key.to_lowercase();
        self.bindings
            .iter()
            .find(|(a, b)| {
                b.key == key
                    && b.mods == mods
                    && match a.context() {
                        Context::Global => true,
                        Context::Edit => editing,
                        Context::Playback => !editing,
                    }
            })
            .map(|(a, _)| *a)
    }

    /// Is `key` (with any modifiers) bound to `action`? Used for key releases.
    pub fn is_bound(&self, action: Action, key: &str) -> bool {
        let key = key.to_lowercase();
        self.bindings.iter().any(|(a, b)| *a == action && b.key == key)
    }

    pub fn bindings_for(&self, action: Action) -> Vec<&Binding> {
        self.bindings.iter().filter(|(a, _)| *a == action).map(|(_, b)| b).collect()
    }

    /// Replace every binding of `action` (what a settings page will call).
    /// A key combination can only mean one thing, so it is taken from any other action.
    pub fn rebind(&mut self, action: Action, new: Vec<Binding>) {
        let clash = |other: Action| {
            let (c1, c2) = (action.context(), other.context());
            c1 == c2 || c1 == Context::Global || c2 == Context::Global
        };
        self.bindings.retain(|(a, b)| *a != action && !(new.contains(b) && clash(*a)));
        self.bindings.extend(new.into_iter().map(|b| (action, b)));
    }

    /// Do two actions listen at the same time (so one key cannot mean both)?
    fn contexts_clash(a: Action, b: Action) -> bool {
        let (c1, c2) = (a.context(), b.context());
        c1 == c2 || c1 == Context::Global || c2 == Context::Global
    }

    /// The other action that already has this key combination where `action` would hear it.
    pub fn conflict(&self, action: Action, binding: &Binding) -> Option<Action> {
        self.bindings.iter().find(|(a, b)| *a != action && b == binding && Self::contexts_clash(action, *a)).map(|(a, _)| *a)
    }

    /// Give `action` one more key combination. Refused, naming the action in the way, when the
    /// combination already means something else there. (Adding one it already has does nothing.)
    pub fn add(&mut self, action: Action, binding: Binding) -> Result<(), Action> {
        if let Some(other) = self.conflict(action, &binding) {
            return Err(other);
        }
        if !self.bindings.iter().any(|(a, b)| *a == action && *b == binding) {
            self.bindings.push((action, binding));
        }
        Ok(())
    }

    /// Change the `index`th combination of `action` to `binding`, with the same refusal as `add`.
    pub fn replace(&mut self, action: Action, index: usize, binding: Binding) -> Result<(), Action> {
        if let Some(other) = self.conflict(action, &binding) {
            return Err(other);
        }
        let positions: Vec<usize> = (0..self.bindings.len()).filter(|&i| self.bindings[i].0 == action).collect();
        match positions.get(index) {
            Some(&at) => self.bindings[at].1 = binding,
            None => self.bindings.push((action, binding)),
        }
        // Two of an action's own combinations may not be the same.
        let mut seen: Vec<Binding> = Vec::new();
        self.bindings.retain(|(a, b)| {
            if *a != action {
                return true;
            }
            if seen.contains(b) {
                return false;
            }
            seen.push(b.clone());
            true
        });
        Ok(())
    }

    /// Take the `index`th combination away. An action keeps at least one.
    pub fn remove(&mut self, action: Action, index: usize) -> bool {
        let positions: Vec<usize> = (0..self.bindings.len()).filter(|&i| self.bindings[i].0 == action).collect();
        if positions.len() < 2 {
            return false;
        }
        match positions.get(index) {
            Some(&at) => {
                self.bindings.remove(at);
                true
            }
            None => false,
        }
    }

    /// Put a removed combination back as the `index`th of `action`, with the same refusal as `add`: another action may
    /// have taken it since.
    pub fn restore(&mut self, action: Action, index: usize, binding: Binding) -> Result<(), Action> {
        if let Some(other) = self.conflict(action, &binding) {
            return Err(other);
        }
        if !self.bindings.iter().any(|(a, b)| *a == action && *b == binding) {
            let at = (0..self.bindings.len()).filter(|&i| self.bindings[i].0 == action).nth(index).unwrap_or(self.bindings.len());
            self.bindings.insert(at, (action, binding));
        }
        Ok(())
    }

    /// Back to the default combinations of one action (those another action has taken since are left out).
    pub fn reset_action(&mut self, action: Action) {
        self.bindings.retain(|(a, _)| *a != action);
        for b in Keymap::default().bindings_for(action).into_iter().cloned().collect::<Vec<_>>() {
            let _ = self.add(action, b);
        }
    }

    /// One short summary for a group, e.g. "Shift + arrows · WASD". Direction keys
    /// are folded together; anything else is listed (a few at most).
    pub fn summary(&self, group: &Group) -> String {
        let bindings: Vec<&Binding> = group.actions.iter().flat_map(|a| self.bindings_for(*a)).collect();
        let is_dir = |b: &Binding| matches!(b.key.as_str(), "a" | "d" | "w" | "s" | "arrowleft" | "arrowright" | "arrowup" | "arrowdown");
        if let Some(first) = bindings.first() {
            if bindings.iter().all(|b| is_dir(b) && b.mods == first.mods) {
                let prefix = Binding { key: String::new(), mods: first.mods }.label();
                let prefix = prefix.trim_end_matches(' ').to_string();
                let sep = if prefix.is_empty() { "" } else { " " };
                return format!("{prefix}{sep}{} · WASD", i18n::tr("arrows")).trim_start().to_string();
            }
        }
        let mut labels: Vec<String> = Vec::new();
        for b in bindings {
            let l = b.label();
            if !labels.contains(&l) {
                labels.push(l);
            }
        }
        let more = labels.len() > 4;
        labels.truncate(4);
        labels.join(" · ") + if more { " …" } else { "" }
    }

    /// "W / ↑ / A / ← …" for help text.
    pub fn describe(&self, actions: &[Action]) -> String {
        let mut labels: Vec<String> = Vec::new();
        for a in actions {
            for b in self.bindings_for(*a) {
                labels.push(b.label());
            }
        }
        labels.join(" · ")
    }

    /// One `action = binding` line per binding, ready for a config file.
    pub fn to_lines(&self) -> Vec<String> {
        self.bindings.iter().map(|(a, b)| format!("{} = {}", a.id(), b)).collect()
    }

    /// The default keymap with the bindings from `lines` laid over it. An action the
    /// lines do not mention keeps its default, so a settings file from an older version
    /// still gets the newer shortcuts.
    pub fn with_overrides<'a>(lines: impl IntoIterator<Item = &'a str>) -> Keymap {
        let saved = Keymap::from_lines(lines);
        let mut km = Keymap::default();
        for action in Action::ALL {
            let mine: Vec<Binding> = saved.bindings_for(action).into_iter().cloned().collect();
            if !mine.is_empty() {
                km.rebind(action, mine);
            }
        }
        // A key the saved file gives to one action is taken from another one's defaults: an action
        // that was left with nothing that way (a newer default meeting an older file) gets its
        // own back, where nothing else uses them.
        for action in Action::ALL {
            if km.bindings_for(action).is_empty() {
                km.reset_action(action);
            }
        }
        km
    }

    /// Inverse of `to_lines`; unknown or malformed lines are skipped.
    pub fn from_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> Keymap {
        let mut km = Keymap { bindings: Vec::new() };
        for line in lines {
            let Some((a, b)) = line.split_once('=') else { continue };
            if let (Some(action), Some(binding)) = (Action::from_id(a.trim()), Binding::parse(b)) {
                km.bindings.push((action, binding));
            }
        }
        km
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(km: &Keymap, key: &str, mods: Mods) -> Option<Action> {
        km.action_for(key, mods, true)
    }

    const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };

    #[test]
    fn the_usual_keys_of_browsers_and_players_work() {
        let km = Keymap::default();
        let at = |key: &str, ctrl: bool, alt: bool, editing: bool| km.action_for(key, Mods { ctrl, shift: false, alt }, editing);
        assert_eq!(at("ArrowLeft", false, true, false), Some(Action::Back));
        assert_eq!(at("ArrowRight", false, true, false), Some(Action::Forward));
        // Without Alt the arrows still seek, and with Ctrl they still skip.
        assert_eq!(at("ArrowLeft", false, false, false), Some(Action::SeekBack));
        assert_eq!(at("ArrowLeft", true, false, false), Some(Action::PreviousSong));
        assert_eq!(at(",", true, false, false), Some(Action::OpenSettings));
        assert_eq!(at("q", true, false, false), Some(Action::Quit));
        assert_eq!(at("q", true, false, true), None, "not beside Edit Mode's Ctrl+W and Ctrl+A");
        for (key, action) in [("PageUp", Action::PageUp), ("PageDown", Action::PageDown), ("Home", Action::PageTop), ("End", Action::PageBottom)] {
            assert_eq!(at(key, false, false, false), Some(action));
            assert_eq!(at(key, false, false, true), None, "Edit Mode keeps its own keys");
        }
        assert_eq!(Binding::parse("alt+arrowleft").unwrap().label(), "Alt + ←");
        assert_eq!(Binding::parse("ctrl+,").unwrap().label(), "Ctrl + ,");
    }

    #[test]
    fn keys_are_named_in_the_users_language_and_stored_the_same_in_all() {
        let _one_at_a_time = i18n::tests::LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let names = |language: i18n::Language| {
            i18n::set(language);
            let out = ["ctrl+shift+space", "home", "delete", "enter", "escape"].map(|k| Binding::parse(k).unwrap()).map(|b| (b.label(), b.to_string()));
            i18n::set(i18n::Language::English);
            out
        };
        let (english, german, turkish) = (names(i18n::Language::English), names(i18n::Language::German), names(i18n::Language::Turkish));
        assert_eq!(english.clone().map(|n| n.0), ["Ctrl + Shift + Space", "Home", "Delete", "Enter", "Esc"]);
        assert_eq!(german.clone().map(|n| n.0), ["Strg + Shift + Leertaste", "Pos1", "Entf", "Enter", "Esc"]);
        // The key Home is not the page Home, nor the key Delete the button.
        assert_eq!(turkish.clone().map(|n| n.0), ["Ctrl + Shift + Boşluk", "Home", "Delete", "Enter", "Esc"]);
        assert_eq!(english.clone().map(|n| n.1), german.map(|n| n.1));
        assert_eq!(english.map(|n| n.1), turkish.map(|n| n.1));
    }

    #[test]
    fn no_usual_shortcut_is_cut_in_its_chip_in_any_language() {
        use crate::ui::theme::{size, space, type_size as ty};
        let _one_at_a_time = i18n::tests::LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        let room = size::SHORTCUT_CHIP_W - 2.0 * space::M;
        let fits = |l: &str| crate::fit(l, room, ty::CAPTION) == l;
        let mut cut = Vec::new();
        for language in i18n::Language::ALL {
            i18n::set(language);
            let keys = Keymap::default();
            let labels = Action::ALL.iter().flat_map(|a| keys.bindings_for(*a)).map(|b| b.label_that(|l| fits(l)));
            cut.extend(labels.filter(|l| !fits(l)).map(|l| format!("{}: {l}", language.code())));
        }
        i18n::set(i18n::Language::English);
        assert!(cut.is_empty(), "{cut:?}");
    }

    #[test]
    fn every_shortcut_name_is_translated_to_turkish_and_spanish() {
        for table in [include_str!("i18n/tr.tsv"), include_str!("i18n/es.tsv")] {
            let known: std::collections::HashSet<&str> = table.lines().filter_map(|l| l.split('\t').next()).collect();
            let words = Action::ALL.iter().map(|a| a.label()).chain(GROUPS.iter().flat_map(|g| [g.title, g.blurb]));
            let missing: Vec<&str> = words.filter(|w| !known.contains(w)).collect();
            assert!(missing.is_empty(), "{missing:?}");
        }
    }

    #[test]
    fn defaults_cover_wasd_and_arrows() {
        let km = Keymap::default();
        assert_eq!(edit(&km, "w", NONE), Some(Action::SelectUp));
        assert_eq!(edit(&km, "ArrowLeft", NONE), Some(Action::SelectLeft));
        assert_eq!(edit(&km, "D", Mods { shift: true, ..NONE }), Some(Action::MoveRight));
        assert_eq!(edit(&km, "s", Mods { ctrl: true, ..NONE }), Some(Action::ToggleEat));
        assert_eq!(edit(&km, "arrowright", Mods { ctrl: true, ..NONE }), Some(Action::EatRight));
        assert_eq!(edit(&km, "escape", NONE), Some(Action::Cancel));
        assert_eq!(edit(&km, "Enter", NONE), Some(Action::Apply));
        assert_eq!(edit(&km, "a", Mods { ctrl: true, shift: true, alt: false }), Some(Action::ShrinkRight)); // reversed: ← retreats to the left
        assert_eq!(edit(&km, "w", Mods { ctrl: true, shift: true, alt: false }), Some(Action::Release));
        assert_eq!(edit(&km, "w", Mods { ctrl: false, shift: false, alt: true }), None);
    }

    #[test]
    fn undo_and_redo_are_ctrl_z_and_ctrl_shift_z_in_edit_mode_only() {
        let km = Keymap::default();
        let ctrl = Mods { ctrl: true, shift: false, alt: false };
        let ctrl_shift = Mods { ctrl: true, shift: true, alt: false };
        assert_eq!(edit(&km, "z", ctrl), Some(Action::Undo));
        assert_eq!(edit(&km, "Z", ctrl_shift), Some(Action::Redo)); // shift makes the key a capital
        assert_eq!(km.action_for("z", ctrl, false), None, "no layout to undo outside Edit Mode");
    }

    #[test]
    fn playback_keys_only_work_outside_edit_mode() {
        let km = Keymap::default();
        assert_eq!(km.action_for("space", NONE, false), Some(Action::PlayPauseHold));
        assert_eq!(km.action_for("space", NONE, true), None);
        assert_eq!(km.action_for("arrowup", NONE, false), Some(Action::VolumeUp));
        assert_eq!(km.action_for("arrowup", NONE, true), Some(Action::SelectUp));
        assert_eq!(km.action_for("j", NONE, false), Some(Action::SeekBack));
        assert_eq!(km.action_for("c", NONE, false), Some(Action::ToggleLyrics));
        assert_eq!(km.action_for("escape", NONE, false), Some(Action::Cancel)); // global
        assert!(km.is_bound(Action::PlayPauseHold, "Space"));
    }

    #[test]
    fn zoom_keys_work_with_and_without_shift_and_in_edit_mode() {
        let km = Keymap::default();
        let ctrl = Mods { ctrl: true, shift: false, alt: false };
        let ctrl_shift = Mods { ctrl: true, shift: true, alt: false };
        for editing in [false, true] {
            assert_eq!(km.action_for("=", ctrl, editing), Some(Action::ZoomIn));
            assert_eq!(km.action_for("+", ctrl, editing), Some(Action::ZoomIn));
            assert_eq!(km.action_for("+", ctrl_shift, editing), Some(Action::ZoomIn));
            assert_eq!(km.action_for("-", ctrl, editing), Some(Action::ZoomOut));
            assert_eq!(km.action_for("0", ctrl, editing), Some(Action::ZoomReset));
        }
    }

    #[test]
    fn groups_are_summarised_briefly() {
        let km = Keymap::default();
        assert_eq!(km.summary(&GROUPS[0]), "arrows · WASD");
        assert_eq!(km.summary(&GROUPS[1]), "Shift + arrows · WASD");
        assert_eq!(km.summary(&GROUPS[2]), "Ctrl + arrows · WASD");
        assert_eq!(km.summary(&GROUPS[3]), "Ctrl + Shift + arrows · WASD");
        assert!(km.summary(&GROUPS[6]).contains("Esc"));
        // Every action belongs to exactly one group.
        for a in Action::ALL {
            assert_eq!(GROUPS.iter().filter(|g| g.actions.contains(&a)).count(), 1, "{a:?}");
        }
    }

    #[test]
    fn the_keyboard_alone_can_skip_songs() {
        let km = Keymap::default();
        let ctrl = Mods { ctrl: true, ..NONE };
        assert_eq!(km.action_for("arrowright", ctrl, false), Some(Action::NextSong));
        assert_eq!(km.action_for("arrowleft", ctrl, false), Some(Action::PreviousSong));
        // Outside Edit Mode only: in it the same keys eat a neighbouring widget.
        assert_eq!(km.action_for("arrowright", ctrl, true), Some(Action::EatRight));
        // The plain arrows still seek, and no letter is taken from the search ("Nirvana", "Prince").
        assert_eq!(km.action_for("arrowright", NONE, false), Some(Action::SeekForward));
        for typed in [NONE, Mods { shift: true, ..NONE }] {
            assert_eq!(km.action_for("n", typed, false), None);
            assert_eq!(km.action_for("p", typed, false), None);
        }
        assert_eq!(Action::from_id("next_song"), Some(Action::NextSong));
    }

    #[test]
    fn bindings_round_trip_as_text() {
        let b = Binding::parse("Shift+Ctrl+ArrowUp").unwrap();
        assert_eq!(b, Binding::new("arrowup", true, true));
        assert_eq!(Binding::parse(&b.to_string()), Some(b));
        assert_eq!(Binding::parse("ctrl+"), None);
        assert_eq!(Binding::parse("a+b"), None);
    }

    #[test]
    fn the_whole_keymap_round_trips_through_lines() {
        let km = Keymap::default();
        let lines = km.to_lines();
        let back = Keymap::from_lines(lines.iter().map(String::as_str));
        assert_eq!(km, back);
    }

    #[test]
    fn saved_bindings_override_and_missing_ones_keep_their_defaults() {
        let mut custom = Keymap::default();
        custom.rebind(Action::TogglePlay, vec![Binding::new("p", false, false)]);
        // A file written by an older version that knew only a few actions.
        let partial: Vec<String> = custom.to_lines().into_iter().filter(|l| l.starts_with("toggle_play")).collect();
        let km = Keymap::with_overrides(partial.iter().map(String::as_str));
        assert_eq!(km.action_for("p", Mods::default(), false), Some(Action::TogglePlay));
        assert_eq!(km.action_for("k", Mods::default(), false), None); // replaced
        assert_eq!(km.action_for("c", Mods::default(), false), Some(Action::ToggleLyrics)); // default kept
    }

    #[test]
    fn rebinding_replaces_and_steals_conflicts() {
        let mut km = Keymap::default();
        km.rebind(Action::MoveLeft, vec![Binding::new("j", false, true)]);
        assert_eq!(edit(&km, "a", Mods { shift: true, ..NONE }), None);
        assert_eq!(edit(&km, "j", Mods { shift: true, ..NONE }), Some(Action::MoveLeft));
        // Giving "w" to another action takes it away from SelectUp.
        km.rebind(Action::Cancel, vec![Binding::new("w", false, false)]);
        assert_eq!(edit(&km, "w", NONE), Some(Action::Cancel));
        assert!(km.bindings_for(Action::SelectUp).iter().all(|b| b.key != "w"));
    }

    #[test]
    fn adding_and_replacing_refuse_a_key_that_means_something_else_there() {
        let mut km = Keymap::default();
        let w = Binding::new("w", false, false);
        // W selects the section above in Edit Mode: it cannot also be Edit Mode's "move left".
        assert_eq!(km.conflict(Action::MoveLeft, &w), Some(Action::SelectUp));
        assert_eq!(km.add(Action::MoveLeft, w.clone()), Err(Action::SelectUp));
        // The arrows mean seek in playback and select in Edit Mode: no clash across contexts.
        assert_eq!(km.conflict(Action::SeekBack, &Binding::new("w", false, false)), None);
        // A free combination is added, a second add of it changes nothing.
        let free = Binding::new("p", false, false);
        assert_eq!(km.add(Action::TogglePlay, free.clone()), Ok(()));
        assert_eq!(km.add(Action::TogglePlay, free.clone()), Ok(()));
        assert_eq!(km.bindings_for(Action::TogglePlay).len(), 2);
        // Global actions clash with everything.
        assert_eq!(km.conflict(Action::SeekBack, &Binding::new("escape", false, false)), Some(Action::Cancel));
        // Replace changes one combination; the others stay.
        assert_eq!(km.replace(Action::TogglePlay, 0, Binding::new("o", false, false)), Ok(()));
        let labels: Vec<String> = km.bindings_for(Action::TogglePlay).iter().map(|b| b.label()).collect();
        assert_eq!(labels, ["O", "P"]);
    }

    #[test]
    fn an_action_keeps_one_shortcut_and_can_go_back_to_its_defaults() {
        let mut km = Keymap::default();
        assert!(km.remove(Action::SeekBack, 0), "it has two");
        assert!(!km.remove(Action::SeekBack, 0), "the last one stays");
        km.reset_action(Action::SeekBack);
        assert_eq!(km.bindings_for(Action::SeekBack).len(), 2);
    }

    #[test]
    fn a_removed_shortcut_comes_back_where_it_was_unless_another_action_took_it() {
        let mut km = Keymap::default();
        let labels = |km: &Keymap| km.bindings_for(Action::SeekBack).iter().map(|b| b.label()).collect::<Vec<_>>();
        let (before, first) = (labels(&km), km.bindings_for(Action::SeekBack)[0].clone());
        assert!(km.remove(Action::SeekBack, 0));
        assert_eq!(km.restore(Action::SeekBack, 0, first.clone()), Ok(()));
        assert_eq!(labels(&km), before);
        // Twice is no second copy.
        assert_eq!(km.restore(Action::SeekBack, 0, first.clone()), Ok(()));
        assert_eq!(labels(&km), before);
        // Meanwhile given to another action: it stays theirs, and a later change is not taken back.
        assert!(km.remove(Action::SeekBack, 0));
        assert_eq!(km.add(Action::TogglePlay, first.clone()), Ok(()));
        assert_eq!(km.restore(Action::SeekBack, 0, first), Err(Action::TogglePlay));
        assert_eq!(labels(&km).len(), 1);
    }

    #[test]
    fn a_plus_key_survives_saving_and_an_action_is_never_left_without_a_key() {
        let mut km = Keymap::default();
        assert_eq!(km.replace(Action::VolumeUp, 0, Binding::new("+", false, true)), Ok(()));
        let lines = km.to_lines();
        assert!(lines.iter().any(|l| l == "volume_up = shift+plus"), "{lines:?}");
        let back = Keymap::with_overrides(lines.iter().map(String::as_str));
        let keys: Vec<String> = back.bindings_for(Action::VolumeUp).iter().map(|b| b.to_string()).collect();
        assert_eq!(keys, ["shift+plus"]);
        // An older file that already uses a key for something else cannot leave an action without keys.
        let old = ["seek_back = ctrl+z"];
        let back = Keymap::with_overrides(old);
        for action in Action::ALL {
            assert!(!back.bindings_for(action).is_empty(), "{action:?} has no key");
        }
    }
}
