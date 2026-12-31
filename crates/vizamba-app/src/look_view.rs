use iced::widget::{column, row, stack};

use super::*;

/// Everything the Colour and Size pages choose.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Look {
    pub bar_glow: bool,
    pub glow_strength: u32,
    pub bar_motion: glow::BarMotion,
    pub motion: bool,
    pub animations: bool,
    pub pointer_light: bool,
    pub pointer_accent: bool,
    pub accent_from_cover: bool,
    pub dock: bool,
    pub logo_accent: bool,
    pub zoom: f32,
    pub auto_scale: bool,
    pub theme: ui::palette::Style,
    pub theme_light: bool,
    pub own: ui::palette::Own,
}

/// What has been chosen and not yet applied: only what differs, so the rest keeps following the program (Ctrl and plus
/// still zooms while a colour waits to be applied).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Draft {
    bar_glow: Option<bool>,
    glow_strength: Option<u32>,
    bar_motion: Option<glow::BarMotion>,
    motion: Option<bool>,
    animations: Option<bool>,
    pointer_light: Option<bool>,
    pointer_accent: Option<bool>,
    accent_from_cover: Option<bool>,
    dock: Option<bool>,
    logo_accent: Option<bool>,
    zoom: Option<f32>,
    auto_scale: Option<bool>,
    theme: Option<ui::palette::Style>,
    theme_light: Option<bool>,
    own: Option<ui::palette::Own>,
}

/// The pages whose choices wait for APPLY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LookPage {
    Colour,
    Size,
    Theme,
}

impl Draft {
    fn between(applied: Look, wanted: Look) -> Draft {
        fn changed<T: PartialEq>(applied: T, wanted: T) -> Option<T> {
            (applied != wanted).then_some(wanted)
        }
        Draft {
            bar_glow: changed(applied.bar_glow, wanted.bar_glow),
            glow_strength: changed(applied.glow_strength, wanted.glow_strength),
            bar_motion: changed(applied.bar_motion, wanted.bar_motion),
            motion: changed(applied.motion, wanted.motion),
            animations: changed(applied.animations, wanted.animations),
            pointer_light: changed(applied.pointer_light, wanted.pointer_light),
            pointer_accent: changed(applied.pointer_accent, wanted.pointer_accent),
            accent_from_cover: changed(applied.accent_from_cover, wanted.accent_from_cover),
            dock: changed(applied.dock, wanted.dock),
            logo_accent: changed(applied.logo_accent, wanted.logo_accent),
            zoom: changed(applied.zoom, wanted.zoom),
            auto_scale: changed(applied.auto_scale, wanted.auto_scale),
            theme: changed(applied.theme, wanted.theme),
            theme_light: changed(applied.theme_light, wanted.theme_light),
            own: changed(applied.own, wanted.own),
        }
    }

    fn over(self, applied: Look) -> Look {
        Look {
            bar_glow: self.bar_glow.unwrap_or(applied.bar_glow),
            glow_strength: self.glow_strength.unwrap_or(applied.glow_strength),
            bar_motion: self.bar_motion.unwrap_or(applied.bar_motion),
            motion: self.motion.unwrap_or(applied.motion),
            animations: self.animations.unwrap_or(applied.animations),
            pointer_light: self.pointer_light.unwrap_or(applied.pointer_light),
            pointer_accent: self.pointer_accent.unwrap_or(applied.pointer_accent),
            accent_from_cover: self.accent_from_cover.unwrap_or(applied.accent_from_cover),
            dock: self.dock.unwrap_or(applied.dock),
            logo_accent: self.logo_accent.unwrap_or(applied.logo_accent),
            zoom: self.zoom.unwrap_or(applied.zoom),
            auto_scale: self.auto_scale.unwrap_or(applied.auto_scale),
            theme: self.theme.unwrap_or(applied.theme),
            theme_light: self.theme_light.unwrap_or(applied.theme_light),
            own: self.own.unwrap_or(applied.own),
        }
    }

    /// What of this page's choices wait, and the rest.
    fn split(self, page: LookPage) -> (Draft, Draft) {
        let size = Draft { zoom: self.zoom, auto_scale: self.auto_scale, ..Draft::default() };
        let theme = Draft { theme: self.theme, theme_light: self.theme_light, own: self.own, ..Draft::default() };
        let colour = Draft { zoom: None, auto_scale: None, theme: None, theme_light: None, own: None, ..self };
        match page {
            LookPage::Colour => (colour, Draft { zoom: self.zoom, auto_scale: self.auto_scale, ..theme }),
            LookPage::Size => (size, Draft { zoom: None, auto_scale: None, ..self }),
            LookPage::Theme => (theme, Draft { theme: None, theme_light: None, own: None, ..self }),
        }
    }

    pub(super) fn waits(self, page: LookPage) -> bool {
        self.split(page).0 != Draft::default()
    }
}

/// A way out of a page whose choices still wait: where it led, kept until they are applied or discarded.
#[derive(Debug, Clone)]
pub(super) struct Leaving {
    page: LookPage,
    to: PageState,
    back: Vec<PageState>,
    forward: Vec<PageState>,
}

/// One choice on the Colour or Size page.
#[derive(Debug, Clone, Copy)]
pub(super) enum LookEdit {
    Glow,
    BarMotion(glow::BarMotion),
    Motion,
    Animations,
    PointerLight,
    PointerAccent,
    AccentFromCover,
    Dock,
    LogoAccent,
    Zoom(f32),
    AutoScale,
    Theme(ui::palette::Style),
    ThemeLight(bool),
    /// A change to My theme.
    Own(ui::palette::Own),
}

impl App {
    fn applied_look(&self) -> Look {
        Look {
            bar_glow: self.prefs.bar_glow,
            glow_strength: self.prefs.glow_strength,
            bar_motion: self.bar_motion,
            motion: self.motion,
            animations: self.animations,
            pointer_light: self.pointer_light,
            pointer_accent: self.pointer_accent,
            accent_from_cover: self.accent_from_cover,
            dock: self.dock_visible,
            logo_accent: self.logo_accent,
            zoom: self.zoom,
            auto_scale: self.auto_scale,
            theme: self.theme,
            theme_light: self.theme_light,
            own: self.own_theme,
        }
    }

    /// The look as the Colour and Size pages show it: what is applied, with what waits laid over it.
    pub(super) fn look(&self) -> Look {
        self.look_draft.over(self.applied_look())
    }

    pub(super) fn change_look(&mut self, change: impl FnOnce(&mut Look)) {
        let applied = self.applied_look();
        let mut wanted = self.look();
        change(&mut wanted);
        self.look_draft = Draft::between(applied, wanted);
    }

    pub(super) fn edit_look(&mut self, edit: LookEdit) {
        self.change_look(|l| match edit {
            LookEdit::Glow => l.bar_glow = !l.bar_glow,
            LookEdit::BarMotion(m) => l.bar_motion = m,
            LookEdit::Motion => l.motion = !l.motion,
            LookEdit::Animations => l.animations = !l.animations,
            LookEdit::PointerLight => l.pointer_light = !l.pointer_light,
            LookEdit::PointerAccent => l.pointer_accent = !l.pointer_accent,
            LookEdit::AccentFromCover => l.accent_from_cover = !l.accent_from_cover,
            LookEdit::Dock => l.dock = !l.dock,
            LookEdit::LogoAccent => l.logo_accent = !l.logo_accent,
            LookEdit::Zoom(z) => l.zoom = z,
            LookEdit::AutoScale => l.auto_scale = !l.auto_scale,
            LookEdit::Theme(t) => l.theme = t,
            LookEdit::ThemeLight(light) => l.theme_light = light,
            LookEdit::Own(own) => l.own = own,
        });
    }

    /// "Restore defaults" on these pages fills in the defaults; like any other choice there they wait for APPLY.
    pub(super) fn draft_defaults(&mut self, page: LookPage) {
        let d = settings::Settings::default();
        self.hex_typed = None;
        self.change_look(|l| match page {
            LookPage::Size => {
                l.zoom = d.zoom;
                l.auto_scale = d.auto_scale;
            }
            LookPage::Theme => {
                l.theme = d.theme;
                l.theme_light = d.theme_light;
                l.own = d.own_theme;
            }
            LookPage::Colour => {
                l.bar_glow = d.prefs.bar_glow;
                l.glow_strength = d.prefs.glow_strength;
                l.bar_motion = glow::BarMotion::ALL[d.bar_motion.min(glow::BarMotion::ALL.len() - 1)];
                l.motion = d.background_motion;
                l.animations = d.animations;
                l.pointer_light = d.pointer_light;
                l.pointer_accent = d.pointer_accent;
                l.accent_from_cover = d.accent_from_cover;
                l.dock = d.dock_visible;
                l.logo_accent = d.logo_accent;
            }
        });
    }

    /// Why APPLY is held back on this page, when it is.
    pub(super) fn held_back(&self, page: LookPage) -> Option<&'static str> {
        let look = self.look();
        (page == LookPage::Theme && look.theme == ui::palette::Style::Mine).then(|| ui::palette::unreadable(&look.own)).flatten()
    }

    /// The page whose choices are waiting, while it is the page on screen: it is not left until they are applied or discarded.
    pub(super) fn holding_page(&self) -> Option<LookPage> {
        if self.nav != Nav::Settings {
            return None;
        }
        let page = match self.settings_sub? {
            prefs_view::Sub::Colour => LookPage::Colour,
            prefs_view::Sub::Size => LookPage::Size,
            prefs_view::Sub::Themes => LookPage::Theme,
            _ => return None,
        };
        self.look_draft.waits(page).then_some(page)
    }

    /// Handles a message, and takes back a step that would leave such a page, saying what to do about it.
    pub(super) fn update_held(&mut self, msg: Message) -> bool {
        let Some(page) = self.holding_page() else {
            self.update_inner(msg);
            return false;
        };
        let (here, back, forward) = (self.page_state(), self.history_back.clone(), self.history_forward.clone());
        self.update_inner(msg);
        if self.holding_page() == Some(page) || !self.look_draft.waits(page) {
            return false;
        }
        let leaving = Leaving { page, to: self.page_state(), back: self.history_back.clone(), forward: self.history_forward.clone() };
        self.history_back = back;
        self.history_forward = forward;
        self.restore_page(here);
        self.notify(match self.held_back(page) {
            Some(why) => format!("{} {}", i18n::tr(why), i18n::tr("Change it or discard it before leaving this page.")),
            None => i18n::tr("Apply or discard your changes before leaving this page.").to_string(),
        });
        self.notice_leave = Some(leaving);
        true
    }

    /// APPLY or DISCARD on that notice: settles the choices and goes where the way out led.
    pub(super) fn leave_look(&mut self, keep: bool) {
        let Some(leaving) = self.notice_leave.take() else { return };
        self.settle_look(leaving.page, keep);
        if self.look_draft.waits(leaving.page) {
            return;
        }
        self.notice = None;
        self.history_back = leaving.back;
        self.history_forward = leaving.forward;
        self.restore_page(leaving.to);
    }

    /// The notice's buttons, while it is about leaving.
    pub(super) fn leave_buttons(&self) -> Option<Element<'_, Message>> {
        let leaving = self.notice_leave.as_ref()?;
        let mut line = row![].spacing(space::XS).align_y(Alignment::Center);
        if self.held_back(leaving.page).is_none() {
            line = line.push(primary_button(i18n::tr("APPLY"), self.accent).on_press(Message::LeaveLook(true)));
        }
        Some(line.push(quiet_button(i18n::tr("DISCARD"), self.accent).on_press(Message::LeaveLook(false))).into())
    }

    /// Put what waits on one of these pages to use (or, with `keep` false, forget it).
    pub(super) fn settle_look(&mut self, page: LookPage, keep: bool) {
        if keep && self.held_back(page).is_some() {
            return;
        }
        let wanted = self.look();
        self.look_draft = self.look_draft.split(page).1;
        self.hex_typed = None;
        if page == LookPage::Theme {
            // DISCARD goes back to the own theme in use; APPLY makes the one edited the one in use.
            if !keep {
                self.own_index = self.own_applied.min(self.own_themes.len().saturating_sub(1));
                self.picker_open = None;
            } else if wanted.theme == ui::palette::Style::Mine {
                self.own_applied = self.own_index;
            }
        }
        if !keep {
            return;
        }
        match page {
            LookPage::Size => {
                if wanted.auto_scale != self.auto_scale {
                    self.update_inner(Message::ToggleAutoScale);
                }
                if wanted.zoom != self.zoom {
                    self.set_zoom(wanted.zoom);
                }
            }
            LookPage::Theme => {
                self.theme = wanted.theme;
                self.theme_light = wanted.theme_light;
                self.own_theme = wanted.own;
                // What My theme is made of goes back into the own theme being edited.
                if wanted.theme == ui::palette::Style::Mine {
                    if let Some(t) = self.own_themes.get_mut(self.own_index) {
                        t.own = wanted.own;
                    }
                }
                self.apply_theme();
            }
            LookPage::Colour => {
                self.prefs.bar_glow = wanted.bar_glow;
                self.prefs.glow_strength = wanted.glow_strength;
                self.bar_motion = wanted.bar_motion;
                self.motion = wanted.motion;
                self.set_animations(wanted.animations);
                self.set_pointer_light(wanted.pointer_light);
                self.set_pointer_accent(wanted.pointer_accent);
                self.accent_from_cover = wanted.accent_from_cover;
                self.logo_accent = wanted.logo_accent;
                if wanted.dock != self.dock_visible {
                    self.update_inner(Message::ToggleDock);
                }
            }
        }
    }

    /// The try-then-apply page on screen whose choices wait, if any.
    fn waiting_look_page(&self) -> Option<LookPage> {
        if self.nav != Nav::Settings || self.edit || !self.settings_search.is_empty() {
            return None;
        }
        let page = match self.settings_sub? {
            prefs_view::Sub::Colour => LookPage::Colour,
            prefs_view::Sub::Size => LookPage::Size,
            prefs_view::Sub::Themes => LookPage::Theme,
            _ => return None,
        };
        self.look_draft.waits(page).then_some(page)
    }

    /// Room the page keeps under its last item while the floating APPLY and DISCARD show, so they never cover it.
    pub(super) fn look_float_room(&self) -> f32 {
        if self.waiting_look_page().is_some() { size::APPLY_FLOAT_ROOM } else { 0.0 }
    }

    pub(super) fn look_float(&self) -> Option<Element<'_, Message>> {
        let page = self.waiting_look_page()?;
        let held = self.held_back(page);
        let settle = |keep: bool| Message::Prefs(prefs_view::Msg::SettleLook(page, keep));
        let line = row![
            text(i18n::tr("Not applied yet")).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None),
            quiet_button(i18n::tr("DISCARD"), self.accent).on_press(settle(false)),
            primary_button(i18n::tr("APPLY"), self.accent).on_press_maybe(held.is_none().then(|| settle(true))),
        ]
        .spacing(space::S)
        .align_y(Alignment::Center);
        let body: Element<'_, Message> = match held {
            Some(why) => column![text(i18n::tr(why)).size(ty::CAPTION).color(pal().text_primary), line].spacing(space::XS).align_x(Alignment::End).into(),
            None => line.into(),
        };
        let card = container(body).padding(space::S).max_width(size::SETUP_W).style(|_| card_style());
        Some(container(card).width(Length::Fill).height(Length::Fill).align_right(Length::Fill).align_bottom(Length::Fill).padding(space::L).into())
    }

    /// The Colour page's example: the logo, the widget shortcut and a small player bar, drawn with what is chosen.
    pub(super) fn colour_example(&self) -> Element<'_, Message> {
        let look = self.look();
        let current = self.queue.current().and_then(|id| self.queue.meta(id));
        let cover = current.and_then(|m| m.cover_art.as_deref());
        let accent = cover.and_then(|c| self.cover_accents.get(c)).copied().filter(|_| look.accent_from_cover).map(on_theme).unwrap_or_else(default_accent);
        let plate = look.logo_accent.then_some([(accent.r * 255.0) as u8, (accent.g * 255.0) as u8, (accent.b * 255.0) as u8]);
        let logo = iced::widget::image(self.logo_handle(plate, size::LOGO_BAR_H, false)).height(Length::Fixed(size::LOGO_BAR_H)).width(Length::Fixed(size::LOGO_BAR_H * brand::aspect()));
        let shortcut: Element<'_, Message> = if look.dock {
            container(icon(ph::QUEUE, icon_size::M).color(pal().text_secondary)).center(Length::Fixed(size::DOCK_BTN)).style(|_| card_style()).into()
        } else {
            Space::new().width(Length::Fixed(size::DOCK_BTN)).height(Length::Fixed(size::DOCK_BTN)).into()
        };
        let top = row![logo, Space::new().width(Length::Fill), shortcut].align_y(Alignment::Center);
        let (title, artist) = match current {
            Some(m) => (m.title.clone(), m.artist.clone().unwrap_or_default()),
            None => (i18n::tr("Example song").to_string(), i18n::tr("Example artist").to_string()),
        };
        // The names are shortened to what is left beside the cover and the two buttons, never cut through a letter.
        // On a narrow page the example keeps play only, so the names have the room.
        let roomy = self.settings_beside();
        let skip = if roomy { icon_size::M + space::S } else { 0.0 };
        // The example's glyphs lie on the fill as the bar's do.
        let seen = |want: Color| if look.bar_glow { glow::icon_on_fill(want, pal().bg_raised, accent, accent::second_colour(accent), look.glow_strength as f32 / 100.0) } else { want };
        let room = self.settings_room().min(size::SETTINGS_CONTENT_W) - 2.0 * space::S - size::ROW_COVER - icon_size::L - 2.0 * space::S - skip;
        let words = column![
            text(fit(&title, room, ty::BODY)).size(ty::BODY).wrapping(iced::widget::text::Wrapping::None),
            text(fit(&artist, room, ty::CAPTION)).size(ty::CAPTION).color(if look.bar_glow { glow::words_on_fill(pal().text_secondary, pal().bg_raised, accent, accent::second_colour(accent), look.glow_strength as f32 / 100.0) } else { pal().text_secondary }).wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(space::XXS)
        .width(Length::Fill);
        let mut song = row![self.art(cover, size::ROW_COVER), container(words).clip(true).width(Length::Fill), icon(ph::PLAY, icon_size::L).color(seen(accent))]
            .spacing(space::S)
            .align_y(Alignment::Center)
            .padding([space::S, space::S]);
        if roomy {
            song = song.push(icon(ph::SKIP_FORWARD, icon_size::M).color(seen(pal().text_secondary)));
        }
        let played = |part: u16, colour: Color| container(Space::new().height(Length::Fixed(stroke::SEEK_BAR))).width(Length::FillPortion(part)).style(move |_| container::Style { background: Some(Background::Color(colour)), ..Default::default() });
        let content = column![song, row![played(2, accent), played(3, pal().track)]];
        let fill: Element<'_, Message> = if look.bar_glow {
            glow::bar(look.bar_motion, accent, accent::second_colour(accent), look.motion, look.glow_strength as f32 / 100.0).into()
        } else {
            Space::new().into()
        };
        let bar = container(stack![content].push_under(fill)).width(Length::Fill).style(|_| panel_card_style());
        column![container(top).padding([space::S, 0.0]), bar].spacing(space::XXS).into()
    }

    /// The Size page's example: a song row drawn as much bigger or smaller as the chosen zoom would make it.
    pub(super) fn size_example(&self) -> Element<'_, Message> {
        let look = self.look();
        let grown = |zoom: f32, auto: bool| zoom * if auto { Self::auto_scale_for(self.phys) } else { 1.0 };
        let ratio = grown(look.zoom, look.auto_scale) / grown(self.zoom, self.auto_scale);
        let words = column![
            text(i18n::tr("Example song")).size(ty::BODY * ratio).wrapping(iced::widget::text::Wrapping::None),
            text(i18n::tr("Example artist")).size(ty::CAPTION * ratio).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(space::XXS * ratio)
        .width(Length::Fill);
        let song = row![
            self.placeholder_cover(size::ROW_COVER * ratio, ph::MUSIC_NOTES),
            container(words).clip(true).width(Length::Fill),
            icon(ph::PLAY, icon_size::L * ratio).color(self.accent),
        ]
        .spacing(space::S * ratio)
        .align_y(Alignment::Center);
        // A box of one height, so the controls below do not move while a size is tried.
        container(song).width(Length::Fill).height(Length::Fixed(size::LOOK_EXAMPLE_H)).align_y(iced::alignment::Vertical::Center).padding([0.0, space::S]).clip(true).style(|_| panel_card_style()).into()
    }
}
