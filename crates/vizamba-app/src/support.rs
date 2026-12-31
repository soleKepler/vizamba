use iced::widget::column;

use super::*;

/// Off until GitHub has approved the Sponsors page. While off there is no settings page and no box.
pub const LIVE: bool = false;
pub const URL: &str = "https://github.com/sponsors/ennuiLife";
const DAY: u64 = 86_400;
/// Nobody is asked in their first week.
const FIRST_AFTER: u64 = 7 * DAY;
const EVERY: u64 = 3 * DAY;

/// The kept times, made sense of at a start: the first one is set, and neither lies ahead of the clock
/// (a clock that was wrong once must not silence or repeat the box for ever).
pub fn settle(since: u64, asked: u64, now: u64) -> (u64, u64) {
    let since = if since == 0 { now } else { since.min(now) };
    (since, asked.min(now))
}

/// Whether the box is due. `since` is when this program first ran with the reminder, `asked` when the box
/// was last shown (0: never). All in seconds.
pub fn due(on: bool, since: u64, asked: u64, now: u64) -> bool {
    on && since != 0 && now.saturating_sub(since) >= FIRST_AFTER && (asked == 0 || now.saturating_sub(asked) >= EVERY)
}

/// What the program holds of it. `on`, `since` and `asked` are kept in the settings.
#[derive(Default)]
pub struct Support {
    pub on: bool,
    pub since: u64,
    pub asked: u64,
    /// Due at this start, and not shown yet (Home may not be open).
    pending: bool,
    open: bool,
    /// The box's "Don't ask again".
    quiet: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum Msg {
    /// The settings page's "Remind me now and then".
    Toggle,
    /// The box's "Don't ask again".
    Quiet,
    Give,
    Later,
    Escape,
}

impl Support {
    /// An answer to the box, or the settings switch. True: the Sponsors page was asked for.
    fn answer(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Toggle => self.on = !self.on,
            Msg::Quiet => self.quiet = !self.quiet,
            Msg::Escape => (self.quiet, self.open) = (false, false),
            Msg::Give | Msg::Later => {
                if std::mem::take(&mut self.quiet) {
                    self.on = false;
                }
                self.open = false;
            }
        }
        matches!(msg, Msg::Give)
    }
}

impl App {
    /// Decided once, at a start: whether this run asks.
    pub(super) fn support_start(&mut self) {
        let now = now_secs().max(0) as u64;
        (self.support.since, self.support.asked) = settle(self.support.since, self.support.asked, now);
        self.support.pending = LIVE && due(self.support.on, self.support.since, self.support.asked, now);
    }

    /// Home, with nothing else asking for attention.
    fn support_clear(&self) -> bool {
        self.welcomed
            && self.nav == Nav::Home
            && self.album_page.is_none()
            && self.playlist_page.is_none()
            && self.artist_page.is_none()
            && self.all_page.is_none()
            && self.search.is_empty()
            && !self.edit
            && !self.lyrics_full
            && self.mini_window.is_none()
            && self.party.is_none()
            && self.dialog.is_none()
            && self.choice.is_none()
            && self.filling.ask.is_none()
    }

    pub(super) fn support_visible(&self) -> bool {
        self.support.open && self.support_clear()
    }

    /// The box comes the first time Home is clear in a run that is due; it counts as asked from then.
    pub(super) fn support_show_if_free(&mut self) {
        // (Not while the start-up sync runs: its own question follows it, and would cover a box already counted as shown.)
        let settled = !self.syncing && !self.connecting && (self.server.is_none() || self.library.is_some());
        if self.support.pending && settled && self.support_clear() {
            self.support.pending = false;
            self.support.open = true;
            self.support.asked = now_secs().max(0) as u64;
        }
    }

    pub(super) fn support_update(&mut self, msg: Msg) {
        if self.support.answer(msg) {
            // (The link warning asks before the browser opens.)
            self.update_inner(Message::OpenUrl(URL.to_string()));
        }
    }

    pub(super) fn support_box(&self, width: f32) -> Option<Element<'_, Message>> {
        if !self.support_visible() {
            return None;
        }
        let col = column![
            text(i18n::tr("Vizamba is free. If it is useful to you, you can support its development.")).size(ty::BODY).wrapping(iced::widget::text::Wrapping::Word),
            self.box_switch(i18n::tr("Don't ask again"), None, self.support.quiet, Message::Support(Msg::Quiet)),
            text(i18n::tr("Settings > Support Vizamba changes this.")).size(ty::CAPTION).color(pal().text_secondary),
            container(row![primary_button(i18n::tr("SUPPORT"), self.accent).on_press(Message::Support(Msg::Give)), quiet_button(i18n::tr("NOT NOW"), self.accent).on_press(Message::Support(Msg::Later))].spacing(space::XS).wrap())
                .width(Length::Fill)
                .align_x(Alignment::End),
        ]
        .spacing(space::S);
        Some(container(col).width(Length::Fixed(width)).padding(space::M).style(|_| card_style()).into())
    }

    pub(super) fn settings_support(&self) -> Element<'_, Message> {
        let sponsor = primary_button(i18n::tr("SPONSOR"), self.accent).on_press(Message::OpenUrl(URL.to_string()));
        column![
            self.settings_head(SettingsCategory::Support),
            boxed_group(None, vec![
            self.setting_row(i18n::tr("Sponsor on GitHub"), i18n::tr("No perks and no promises: the app is the same either way."), sponsor),
            self.setting_switch_row(i18n::tr("Remind me now and then"), i18n::tr("A small box on Home, at most every 3 days."), self.support.on, Message::Support(Msg::Toggle)),
            ]),
            self.settings_note(i18n::tr("Vizamba is free. If it is useful to you, you can support its development."), pal().text_secondary),
        ]
        .spacing(space::M)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 2_000 * DAY;

    #[test]
    fn nobody_is_asked_in_their_first_week() {
        assert!(!due(true, NOW, 0, NOW));
        assert!(!due(true, NOW - 7 * DAY + 1, 0, NOW));
        assert!(due(true, NOW - 7 * DAY, 0, NOW));
    }

    #[test]
    fn after_being_shown_it_waits_three_days() {
        assert!(!due(true, NOW - 30 * DAY, NOW - 3 * DAY + 1, NOW));
        assert!(due(true, NOW - 30 * DAY, NOW - 3 * DAY, NOW));
    }

    #[test]
    fn switched_off_it_never_comes() {
        assert!(!due(false, NOW - 30 * DAY, 0, NOW));
    }

    #[test]
    fn dont_ask_again_counts_with_either_button_and_not_with_escape() {
        let shown = || Support { on: true, open: true, quiet: true, ..Support::default() };
        for (msg, give) in [(Msg::Give, true), (Msg::Later, false)] {
            let mut s = shown();
            assert_eq!(s.answer(msg), give);
            assert!(!s.on && !s.open);
        }
        let mut s = shown();
        assert!(!s.answer(Msg::Escape));
        assert!(s.on && !s.open && !s.quiet);
    }

    #[test]
    fn a_start_time_not_kept_yet_is_not_a_long_time_ago() {
        assert!(!due(true, 0, 0, NOW));
    }

    #[test]
    fn the_first_start_is_remembered_and_times_ahead_of_the_clock_are_pulled_back() {
        assert_eq!(settle(0, 0, NOW), (NOW, 0));
        assert_eq!(settle(NOW - DAY, NOW - DAY, NOW), (NOW - DAY, NOW - DAY));
        assert_eq!(settle(NOW + DAY, NOW + 9 * DAY, NOW), (NOW, NOW));
    }
}
