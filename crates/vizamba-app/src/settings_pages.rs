//! Settings, the connect screen and their rows.

use iced::widget::column;

use super::*;

/// The room inside a setting's row in its box.
pub(super) const BOX_ROW: [f32; 2] = [space::S, space::M];
/// The same in a popover, whose rows have a height of their own.
const BARE_ROW: [f32; 2] = [space::XXS, space::S];

/// One piece of the list of categories.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ListPart {
    Heading(SettingsGroup),
    /// Between two groups where there are only icons.
    Line,
    Category(SettingsCategory),
}

/// The list of categories from top to bottom.
fn list_parts(compact: bool) -> Vec<ListPart> {
    let mut parts = Vec::new();
    let mut last = None;
    for c in SettingsCategory::ALL.into_iter().filter(|c| c.shown()) {
        if last != Some(c.group()) {
            match (compact, last) {
                (false, _) => parts.push(ListPart::Heading(c.group())),
                (true, Some(_)) => parts.push(ListPart::Line),
                (true, None) => {}
            }
            last = Some(c.group());
        }
        parts.push(ListPart::Category(c));
    }
    parts
}

/// Read from the right, the page's scroll bar stands between the page and the list: this much of the gap there is the bar's.
fn bar_room() -> f32 {
    if i18n::is_rtl() { space::S } else { 0.0 }
}

/// Where a category stands in that list.
fn list_place(compact: bool, open: SettingsCategory) -> Option<usize> {
    list_parts(compact).iter().position(|p| *p == ListPart::Category(open))
}

/// What is no ordinary row, with a row's room round it, to stand in a box.
pub(super) fn box_cell<'a>(e: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(e).width(Length::Fill).padding(BOX_ROW).into()
}

/// A row and what it has to say under it, in its words' column.
pub(super) fn with_note<'a>(line: Element<'a, Message>, note: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![line, container(note).padding(Padding { left: space::M, right: space::M, bottom: space::S, top: 0.0 })].into()
}

impl App {
    /// The list of settings categories, beside the page that scrolls (`middle`): it stays in place, and scrolls by itself
    /// only in a window too short for it.
    pub(super) fn settings_list(&self) -> Element<'_, Message> {
        let accent = self.accent;
        let compact = self.settings_compact();
        let nav_w = if compact { size::SETTINGS_NAV_ICON_W } else { size::SETTINGS_NAV_W };
        // The same rows as the navigation widget's: `space.xxs` between them, the same height, padding and icon-to-name gap.
        let mut cats = column![].spacing(space::XXS).width(Length::Fixed(nav_w));
        // The search stands on top of the categories; an icon-only list has an icon that opens it above the page.
        cats = cats.push(if compact {
            self.settings_search_icon()
        } else {
            container(self.settings_search_field(Length::Fixed(nav_w))).padding(Padding { bottom: space::XS, ..Padding::ZERO }).into()
        });
        let inks = namebox::place_inks(pal().bg_base, accent);
        for part in list_parts(compact) {
            let c = match part {
                ListPart::Category(c) => c,
                ListPart::Heading(group) => {
                    // On the icons' edge; each group a step from the one before.
                    let top = if group == SettingsGroup::Music { space::XS } else { space::M };
                    cats = cats.push(container(label(group.name())).padding(Padding { top, left: space::M, bottom: space::XXS, ..Padding::ZERO }));
                    continue;
                }
                ListPart::Line => {
                    cats = cats.push(container(hairline_h()).padding([space::XS, space::S]));
                    continue;
                }
            };
            let words = if compact {
                button(container(icon(c.icon(), icon_size::M)).width(Length::Fill).align_x(Alignment::Center)).padding([space::S, 0.0])
            } else {
                button(row![icon(c.icon(), icon_size::M), Space::new().width(Length::Fixed(space::S)), text(c.name()).size(ty::BODY)].align_y(Alignment::Center)).padding([space::S, space::M])
            };
            let words = words.width(Length::Fill).on_press(Message::SettingsCategory(c));
            let entry = if self.settings_cat == c { words.style(place_button(inks.words)) } else { words.style(nav_button(accent, false)) };
            cats = cats.push(if compact { tip_at(entry, c.name(), iced::widget::tooltip::Position::Right) } else { entry.into() });
        }
        // The open category is a dimmed name box, which slides from one to the next (after the search, the list's first).
        let open = list_place(compact, self.settings_cat).map(|at| vec![at + 1]);
        let look = namebox::Look { inks, dot: accent, corners: pal().soft.into() };
        let cats = container(motion::sliding_place(cats, open, look)).padding(Padding { top: space::XS, bottom: size::NAV_FADE_H, ..Padding::ZERO });
        // (It ends above the page's outline, which its fade would hide.)
        container(container(fading_scroll(cats)).width(Length::Fixed(nav_w)))
            .padding(Padding { left: space::XL, right: self.settings_gap() - bar_room(), bottom: stroke::HAIRLINE, ..Padding::ZERO })
            .into()
    }

    /// The gap between the list of categories and the page beside it.
    fn settings_gap(&self) -> f32 {
        if self.settings_compact() { space::M } else { space::XL }
    }

    /// The Settings page beside its list of categories.
    pub(super) fn settings_page(&self) -> Element<'_, Message> {
        let compact = self.settings_compact();
        let searching = !self.settings_search.is_empty() || (compact && self.settings_search_open);
        let content: Element<'_, Message> = match (searching, compact) {
            (false, _) => self.settings_content(),
            (true, false) => self.settings_results(),
            (true, true) => column![self.settings_search_field(Length::Fill), self.settings_results()].spacing(space::M).into(),
        };
        // Another category or settings page comes in; the list of categories stays.
        let content = motion::appear(motion::key(self.settings_place()), pal().bg_base, content).settled().length(motion::PAGE);
        // The cap sits on an inner box: a box that fills its share of a row is given that width as its minimum, which would undo
        // a cap put on the box itself.
        container(container(content).width(Length::Fill).max_width(size::SETTINGS_CONTENT_W)).width(Length::Fill).padding(Padding { left: bar_room(), ..Padding::ZERO }).into()
    }

    /// The title of a settings page: its icon (the one in the list) and its name.
    pub(super) fn settings_head(&self, cat: SettingsCategory) -> Element<'_, Message> {
        let restore = match cat {
            SettingsCategory::Avoided => Some(prefs_view::Group::Avoided),
            SettingsCategory::Window => Some(prefs_view::Group::Window),
            SettingsCategory::Pets => Some(prefs_view::Group::Pets),
            _ => None,
        };
        self.page_head(cat.icon(), cat.name(), false, restore.map(|g| self.restore_button(g)))
    }

    pub(super) fn settings_group<'a>(&self, title: &str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
        boxed_group(Some(title), rows)
    }

    pub(super) fn settings_note<'a>(&self, words: impl Into<String>, colour: Color) -> Element<'a, Message> {
        container(text(words.into()).size(ty::CAPTION).color(colour)).padding([0.0, space::M + pal().frame]).into()
    }

    /// One setting: its name and what it does on the left, its control on the right.
    /// The colour of the line under a setting's name: words to be read, so never the muted grey.
    pub(super) fn detail_colour(&self) -> Color {
        pal().text_secondary
    }

    /// A setting in a popover (the lyrics' options, the widget shortcut's).
    pub(super) fn popover_row<'a>(&self, title: &str, detail: &str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        self.row_inline(title, detail, control, BARE_ROW)
    }

    fn row_inline<'a>(&self, title: &str, detail: &str, control: impl Into<Element<'a, Message>>, pad: [f32; 2]) -> Element<'a, Message> {
        self.note_setting(title, detail);
        let mut words = column![text(title.to_owned()).size(ty::BODY)].spacing(space::XXS).width(Length::Fill);
        if !detail.is_empty() {
            words = words.push(text(detail.to_owned()).size(ty::CAPTION).color(self.detail_colour()));
        }
        container(row![words, control.into()].spacing(space::M).align_y(Alignment::Center)).padding(pad).into()
    }

    /// A setting: its words and its control side by side; when the settings page is too narrow for
    /// that, the control goes under the words. (Switch rows keep the switch beside the words.)
    pub(super) fn setting_row<'a>(&self, title: &str, detail: &str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        if self.settings_beside() {
            return self.row_inline(title, detail, control, BOX_ROW);
        }
        self.setting_row_stacked(title, detail, control)
    }

    /// Whether a setting's control has room beside its words (otherwise it goes under them).
    pub(super) fn settings_beside(&self) -> bool {
        self.settings_room() >= size::SETTING_STACK_W
    }

    /// The width beside the list of categories.
    pub(super) fn settings_room(&self) -> f32 {
        let list_w = if self.settings_compact() { size::SETTINGS_NAV_ICON_W } else { size::SETTINGS_NAV_W } + self.settings_gap();
        (self.page_content_width() - list_w).max(size::PAGE_FLOOR_W)
    }

    /// Whether the list of categories shows only its icons. One test for the list and for the room beside it: with two, the
    /// rows were sized for a list that was not the one drawn.
    fn settings_compact(&self) -> bool {
        self.page_width() < size::SETTINGS_COMPACT_PAGE_W
    }

    /// A setting with its control under its words (a narrow page, or a control too wide to sit beside them).
    pub(super) fn setting_row_stacked<'a>(&self, title: &str, detail: &str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        self.note_setting(title, detail);
        let mut words = column![text(title.to_owned()).size(ty::BODY)].spacing(space::XXS).width(Length::Fill);
        if !detail.is_empty() {
            words = words.push(text(detail.to_owned()).size(ty::CAPTION).color(self.detail_colour()));
        }
        container(column![words, control.into()].spacing(space::XS)).width(Length::Fill).padding(BOX_ROW).into()
    }

    pub(super) fn setting_faded_row<'a>(&self, title: &str, why: &str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        self.faded_row(title, why, control.into(), self.settings_beside())
    }

    /// The faded form of [`App::setting_row_stacked`]: the control under the words.
    pub(super) fn setting_faded_row_stacked<'a>(&self, title: &str, why: &str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
        self.faded_row(title, why, control.into(), false)
    }

    fn faded_row<'a>(&self, title: &str, why: &str, control: Element<'a, Message>, beside: bool) -> Element<'a, Message> {
        self.note_setting(title, "");
        let mut words = column![text(title.to_owned()).size(ty::BODY).color(pal().text_disabled)].spacing(space::XXS).width(Length::Fill);
        // A group whose one reason stands under it gives its rows none.
        if !why.is_empty() {
            words = words.push(text(why.to_owned()).size(ty::CAPTION).color(self.detail_colour()));
        }
        let body: Element<'a, Message> = if beside { row![words, control].spacing(space::M).align_y(Alignment::Center).into() } else { column![words, control].spacing(space::XS).into() };
        mouse_area(container(body).width(Length::Fill).padding(BOX_ROW)).interaction(mouse::Interaction::NotAllowed).into()
    }

    /// A yes/no setting: the same switch the picture dialog uses. The whole row switches it,
    /// not only the little switch.
    pub(super) fn setting_switch_row<'a>(&self, title: &str, detail: &str, on: bool, msg: Message) -> Element<'a, Message> {
        self.switch_row(title, detail, on, msg, BOX_ROW)
    }

    pub(super) fn popover_switch_row<'a>(&self, title: &str, on: bool, parent_on: bool, msg: Message) -> Element<'a, Message> {
        self.child_switch_row(title, on, parent_on, msg, BARE_ROW)
    }

    fn switch_row<'a>(&self, title: &str, detail: &str, on: bool, msg: Message, pad: [f32; 2]) -> Element<'a, Message> {
        let for_switch = msg.clone();
        let switch = toggler(on).size(size::SWITCH).on_toggle(move |_| for_switch.clone()).style(switch_style(self.accent));
        tip(button(self.row_inline(title, detail, switch, pad)).width(Length::Fill).padding(0.0).style(row_button(self.accent, false)).on_press(msg), i18n::tr("Click to switch it on or off"))
    }

    pub(super) fn box_switch<'a>(&self, words: &str, detail: Option<&str>, on: bool, msg: impl Into<Option<Message>>) -> Element<'a, Message> {
        let msg = msg.into();
        let words_colour = if msg.is_some() { pal().text_primary } else { pal().text_disabled };
        let mut say = column![text(words.to_owned()).size(ty::BODY).color(words_colour).wrapping(iced::widget::text::Wrapping::Word)].spacing(space::XXS).width(Length::Fill);
        if let Some(detail) = detail {
            say = say.push(text(detail.to_owned()).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::Word));
        }
        let flip = msg.clone();
        let switch = toggler(on).size(size::SWITCH).on_toggle_maybe(flip.map(|m| move |_| m.clone())).style(switch_style(self.accent));
        let line = row![say, switch].spacing(space::M).align_y(Alignment::Center);
        match msg {
            Some(msg) => button(line).width(Length::Fill).padding([space::XXS, space::S]).style(row_button(self.accent, false)).on_press(msg).into(),
            None => mouse_area(container(line).padding([space::XXS, space::S])).interaction(mouse::Interaction::NotAllowed).into(),
        }
    }

    /// A name in a settings list: one line, cut with "…" to what is left of the page after `taken`, whole on hover.
    pub(super) fn settings_name<'a>(&self, name: &str, taken: f32, size: f32) -> Element<'a, Message> {
        let room = (self.settings_room().min(size::SETTINGS_CONTENT_W) - taken).max(space::XXL);
        let shown = fit(name, room, size);
        cut_tip(name, &shown, text(shown.clone()).size(size).wrapping(iced::widget::text::Wrapping::None))
    }

    pub(super) fn setting_child_switch_row<'a>(&self, title: &str, on: bool, parent_on: bool, msg: Message) -> Element<'a, Message> {
        self.child_switch_row(title, on, parent_on, msg, BOX_ROW)
    }

    fn child_switch_row<'a>(&self, title: &str, on: bool, parent_on: bool, msg: Message, pad: [f32; 2]) -> Element<'a, Message> {
        if parent_on {
            return self.switch_row(title, "", on, msg, pad);
        }
        self.note_setting(title, "");
        let switch = toggler(on).size(size::SWITCH).style(switch_style(self.accent));
        let faded = container(row![text(title.to_owned()).size(ty::BODY).color(pal().text_disabled).width(Length::Fill), switch].spacing(space::M).align_y(Alignment::Center)).padding(pad);
        mouse_area(faded).interaction(mouse::Interaction::NotAllowed).into()
    }

    /// A cycling choice: a text button, accent-framed while it is on.
    pub(super) fn setting_toggle<'a>(&self, words: String, on: bool, msg: Message) -> Element<'a, Message> {
        text_button(words, self.accent, on).on_press(msg).into()
    }

    /// The login as one box: the three fields, and `foot` (Connect, or Reconnect once signed in) along its end in the bright
    /// name box. It is never faded: with an empty field it leads there. While the server is asked it says so and takes no press.
    pub(super) fn login_box(&self, foot: &'static str) -> Element<'_, Message> {
        let accent = self.accent;
        let inner = (pal().soft - pal().frame).max(0.0);
        let input = |hint: &str, value: &str, msg: fn(String) -> Message, corners: iced::border::Radius| {
            text_input(hint, value).on_input(msg).on_submit(Message::Connect).padding(login_padding()).size(ty::BODY).line_height(field_line()).style(boxed_input_style(accent, corners))
        };
        let square = iced::border::Radius::default();
        let words = text(if self.connecting { i18n::tr("Connecting…") } else { foot }).size(ty::SUBTITLE).font(title_font()).wrapping(iced::widget::text::Wrapping::None);
        let mut line = row![words, Space::new().width(Length::Fill)].align_y(Alignment::Center);
        if !self.connecting {
            line = line.push(icon(ph::caret_end(), icon_size::M));
        }
        let inks = namebox::cover_inks(Some(accent));
        let press = button(container(line).center_y(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fixed(size::LOGIN_FOOT_H))
            .padding([0.0, space::M])
            .style(plate_button(inks.words))
            .on_press_maybe((!self.connecting).then_some(Message::Connect));
        let rows = vec![
            self.field(Field::ServerUrl, input(i18n::tr("Server address, e.g. https://music.example.com"), &self.form.url, Message::FormUrl, square.top(inner))),
            self.field(Field::ServerUser, input(i18n::tr("User name"), &self.form.user, Message::FormUser, square)),
            self.field(Field::ServerPass, input(i18n::tr("Password"), &self.form.pass, Message::FormPass, square).secure(true)),
            namebox::still_box(inks, Color::WHITE, square.bottom(inner), press),
        ];
        // As wide on the connect screen as in Settings.
        container(boxed_group(None, rows)).max_width(size::SETUP_W).into()
    }

    /// What the address in the login asks to be said right under its box: that it is not encrypted, or works only at home.
    pub(super) fn login_warnings(&self) -> Vec<Element<'_, Message>> {
        fn inset(e: Element<'_, Message>) -> Element<'_, Message> {
            container(e).max_width(size::SETUP_W).padding([0.0, space::M + pal().frame]).into()
        }
        let mut lines = Vec::new();
        if vizamba_core::net::is_exposed_plain_http(&self.form.url) {
            lines.push(inset(self.http_warning()));
        }
        lines.extend(self.reach_line().map(inset));
        lines
    }

    pub(super) fn server_type(&self) -> Element<'_, Message> {
        let pick = iced::widget::pick_list(KindChoice::ALL.to_vec(), Some(self.form.kind), Message::FormKind)
            .text_size(ty::BODY)
            .width(Length::Fill)
            .padding(pick_padding())
            .style(pick_style(self.accent))
            .menu_style(pick_menu_style(self.accent));
        column![text(i18n::tr("Server type")).size(ty::CAPTION).color(pal().text_secondary), pick].spacing(space::XXS).max_width(size::SETUP_W).into()
    }

    pub(super) fn http_warning(&self) -> Element<'_, Message> {
        if !vizamba_core::net::is_exposed_plain_http(&self.form.url) {
            return Space::new().into();
        }
        let words = i18n::tr("Careful: this address is http, not https. Everything, including the login's token, can be read on the way. Use https unless the server is on your own network.");
        row![icon(ph::WARNING, icon_size::S).color(self.accent), text(words).size(ty::CAPTION).color(self.accent).width(Length::Fill)].spacing(space::XS).align_y(Alignment::Start).into()
    }

    pub(super) fn needs_setup(&self) -> bool {
        connect_screen_covers(self.server.is_some(), self.queue.len() == 0, self.setup_later)
    }

    /// The logo's picture, made with as many pixels as `height` takes on this screen at this zoom.
    pub(super) fn logo_handle(&self, plate: Option<[u8; 3]>, height: f32, symbol_only: bool) -> iced::widget::image::Handle {
        let pixels = (height * self.screen_scale * self.scale()).round() as u32;
        self.logos.borrow_mut().handle(plate, symbol_only, pixels)
    }

    pub(super) fn logo(&self, height: f32, symbol_only: bool) -> Element<'_, Message> {
        let handle = self.logo_handle(self.logo_accent.then_some([(self.accent.r * 255.0) as u8, (self.accent.g * 255.0) as u8, (self.accent.b * 255.0) as u8]), height, symbol_only);
        let width = if symbol_only { height } else { height * brand::aspect() };
        iced::widget::image(handle).width(Length::Fixed(width)).height(Length::Fixed(height)).content_fit(iced::ContentFit::Contain).into()
    }

    pub(super) fn logo_link(&self, height: f32, symbol_only: bool) -> Element<'_, Message> {
        let t = self.logo_t * self.logo_t * (3.0 - 2.0 * self.logo_t);
        let handle = self.logo_handle(self.logo_accent.then_some([(self.accent.r * 255.0) as u8, (self.accent.g * 255.0) as u8, (self.accent.b * 255.0) as u8]), height, symbol_only);
        let width = if symbol_only { height } else { height * brand::aspect() };
        let image = iced::widget::image(handle)
            .width(Length::Fixed(width))
            .height(Length::Fixed(height))
            .content_fit(iced::ContentFit::Contain)
            .opacity(1.0 - (1.0 - tint::LOGO_HOVER) * t);
        let link = iced::widget::mouse_area(image)
            .on_press(Message::Navigate(Nav::Home))
            .on_enter(Message::LogoHover(true))
            .on_exit(Message::LogoHover(false))
            .interaction(iced::mouse::Interaction::Pointer);
        tip_at(link, i18n::tr("Home"), iced::widget::tooltip::Position::Bottom)
    }

    /// A row for a file the library has not read yet: the cover, the title and artist, the album and the length.
    pub(super) fn local_row(&self, cover: Option<&str>, (title, artist, album): (&str, &str, &str), secs: u32, play: Message, menu: Message) -> Element<'_, Message> {
        let list = self.page_room();
        let lead = size::SONG_COVER + space::S;
        let (room, album_w) = list.widths(lead, 0.0);
        let line = |words: &str, room: f32, px: f32, colour: Color| -> Element<'_, Message> {
            let shown = fit(words, room, px);
            cut_tip(words, &shown, text(shown.clone()).size(px).color(colour).wrapping(iced::widget::text::Wrapping::None))
        };
        let names = column![line(title, room, ty::BODY, pal().text_primary), line(artist, room, ty::CAPTION, pal().text_secondary)];
        let card = SongCard {
            lead: vec![self.art(cover, size::SONG_COVER), container(clip::clip(names)).width(Length::Fixed(room)).into()],
            lead_w: lead + room,
            rest: if list.roomy() { vec![container(clip::clip(line(album, album_w, ty::BODY, pal().text_secondary))).width(Length::Fill).into(), song_length(Some(secs))] } else { Vec::new() },
            actions: None,
            actions_w: 0.0,
            words: i18n::trf("Play “{}”", &[title.to_string()]),
            play,
            wash: None,
            height: size::SONG_CARD_H,
        };
        mouse_area(self.song_card(card)).on_right_press(menu).into()
    }

    pub(super) fn local_page(&self) -> Element<'_, Message> {
        let more = |shown: usize, total: usize, msg: Message| -> Element<'_, Message> {
            if shown < total {
                text_button(i18n::trf("SHOW MORE ({} of {})", &[i18n::number(shown as u64), i18n::number(total as u64)]), self.accent, false).on_press(msg).into()
            } else {
                Space::new().height(Length::Fixed(0.0)).into()
            }
        };
        let mut page = column![].spacing(space::XS);

        // Downloaded from the server: playable without it.
        let downloaded = self.downloaded_songs();
        if !downloaded.is_empty() {
            let list = self.song_rows(downloaded.iter().take(self.downloaded_shown).copied(), self.page_room());
            page = page
                .push(label(i18n::tr("Downloaded")))
                // The line over the cards, then the cards as far under it as on the Songs page.
                .push(column![
                    text(i18n::tr("Songs you downloaded from your server. They play without it.")).size(ty::CAPTION).color(pal().text_secondary),
                    Space::new().height(Length::Fixed(space::M)),
                    list,
                    more(downloaded.len().min(self.downloaded_shown), downloaded.len(), Message::MoreDownloaded),
                ])
                .push(Space::new().height(Length::Fixed(space::XL)));
        }

        // The folder.
        page = page.push(label(i18n::tr("On this computer")));
        let Some(folder) = &self.local_folder else {
            let block = self.empty_state(
                ph::FOLDER_OPEN,
                i18n::tr("Play the music on this computer"),
                i18n::tr("Choose the folder where your music files are. Everything in it is added here, and plays straight from the disk."),
                Some(primary_button(i18n::tr("CHOOSE FOLDER"), self.accent).on_press(Message::ChooseLocalFolder).into()),
            );
            return page.push(block).into();
        };
        let actions = row![
            self.header_action(ph::PLAY, i18n::tr("Play all songs"), (!self.local_songs.is_empty()).then_some(Message::PlayLocal(0))),
            self.header_action(ph::SHUFFLE, i18n::tr("Shuffle all songs"), (!self.local_songs.is_empty()).then_some(Message::ShuffleLocal)),
            text_button(i18n::tr("CHANGE FOLDER"), self.accent, false).on_press(Message::ChooseLocalFolder),
            text_button(i18n::tr("SCAN AGAIN"), self.accent, false).on_press_maybe((!self.local_scanning).then_some(Message::RescanLocal)),
        ]
        .spacing(space::XS)
        .align_y(Alignment::Center).wrap();
        let status = if self.local_scanning {
            i18n::tr("Looking for music in this folder…").to_string()
        } else if self.local_unreadable {
            format!("{}  ·  {}", folder.display(), i18n::tr("This folder cannot be read."))
        } else if self.local_songs.is_empty() {
            i18n::trf("No music files were found in {}.", &[folder.display().to_string()])
        } else {
            format!("{}  ·  {}", folder.display(), count(self.local_songs.len(), "song"))
        };
        // Cards, as far apart as on the Songs page.
        let mut list = column![].spacing(space::XS);
        for (i, s) in self.local_songs.iter().enumerate().take(self.local_shown) {
            let song = self.library.as_ref().and_then(|l| l.song(&vizamba_storage::local_song_id(&s.key)));
            list = list.push(match song {
                Some(song) => self.song_row(song, self.page_room(), Message::PlayLocal(i), SongRef::Local(i)),
                // The library is not read yet: the file's own facts stand in.
                None => self.local_row(s.cover.as_deref(), (&s.title, s.artist.as_deref().unwrap_or(""), s.album.as_deref().unwrap_or("")), s.secs, Message::PlayLocal(i), Message::SongMenu(SongRef::Local(i))),
            });
        }
        page.push(actions)
            .push(column![
                text(status).size(ty::CAPTION).color(pal().text_secondary),
                Space::new().height(Length::Fixed(space::M)),
                list,
                more(self.local_shown.min(self.local_songs.len()), self.local_songs.len(), Message::MoreLocal),
            ])
            .into()
    }

    pub(super) fn setup_view(&self) -> Element<'_, Message> {
        let left = halves(self.window.width);
        // Colour with the logo at its foot; where a theme has no gradients, a plain panel.
        let colour: Element<'_, Message> = if pal().gradients {
            // Only the logo lies on it, which reads as the names do.
            let cap = flowfield::limit(pal().bg_base, pal().text_primary, ui::theme::flowfield::WORDS);
            flowfield::flowfield(SETUP_WASH, self.accent, pal().bg_base, cap, self.window.height).moving(self.motion && self.animations).into()
        } else {
            container(Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style { background: Some(Background::Color(pal().bg_raised)), ..Default::default() }).into()
        };
        let logo = container(self.logo(size::LOGO_SETUP_H, false)).width(Length::Fill).height(Length::Fill).align_y(iced::alignment::Vertical::Bottom).padding(space::XL);
        let half = container(stack![colour, logo]).width(Length::Fixed(left)).height(Length::Fill).clip(true);

        let mut login = column![text(i18n::tr("Connect to your music server")).size(ty::TITLE).font(title_font()), self.login_box(i18n::tr("Connect"))].spacing(space::S);
        for line in self.login_warnings() {
            login = login.push(line);
        }
        // What came of it stands right under the button that was pressed.
        if self.reach_has_result() {
            login = login.push(container(self.reach_result()).padding([0.0, space::M + pal().frame]));
        } else if !self.server_status.is_empty() && !self.connecting {
            login = login.push(self.settings_note(self.server_status.clone(), pal().text_secondary));
        }
        if self.connect_failed {
            login = login.push(self.server_type()).push(self.reach_button());
        }
        // The other sources: a folder of this computer, or neither for now.
        let folder = row![
            icon(ph::FOLDER_OPEN, icon_size::M).color(pal().text_secondary),
            column![
                text(i18n::tr("Choose a music folder")).size(ty::BODY),
                text(i18n::tr("Your own music files work without a server. Connect any time in Settings > Server.")).size(ty::CAPTION).color(pal().text_secondary),
            ]
            .spacing(space::XXS)
            .width(Length::Fill),
            icon(ph::caret_end(), icon_size::S).color(pal().text_muted),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center);
        let folder = button(folder).width(Length::Fill).padding(BOX_ROW).style(row_button(self.accent, false)).on_press(Message::ChooseLocalFolder);
        let other = column![
            boxed_group(Some(i18n::tr("Or without a server")), vec![folder.into()]),
            // Its words stand in the column of the card's icon.
            container(quiet_button(i18n::tr("I'LL ADD A SERVER LATER"), self.accent).on_press(Message::SetupLater)).padding([0.0, pal().frame]),
        ]
        .spacing(space::S);
        let note = self.settings_note(i18n::tr("Works with Navidrome, other OpenSubsonic servers and Jellyfin. The password is kept in your system keyring, not in a file."), pal().text_secondary);
        let body = column![login, other, note].spacing(space::L).max_width(size::SETUP_W);
        // A window too low for it scrolls this half only.
        let right = container(themed_scroll(container(body).center_x(Length::Fill).padding(space::XL), self.accent)).center(Length::Fill);
        container(row![half, hairline_v(), right])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(Background::Color(pal().bg_base)), ..Default::default() })
            .into()
    }

    /// The two ways of signing in with a code: this computer gives the phone its login, or gets the phone's.
    pub(super) fn code_rows(&self) -> Vec<Element<'_, Message>> {
        let accent = self.accent;
        let (title, detail) = (i18n::tr("Set up your phone"), i18n::tr("Shows a code your phone scans: the address, user name and password are typed in for it."));
        let give: Element<'_, Message> = if self.server.is_some() {
            self.setting_row(title, detail, text_button(i18n::tr("QR CODE FOR YOUR PHONE"), accent, false).on_press(Message::OpenPhoneQr))
        } else {
            self.setting_faded_row(title, i18n::tr("Connect to a server first."), text_button(i18n::tr("QR CODE FOR YOUR PHONE"), accent, false))
        };
        let take = self.setting_row(
            i18n::tr("Sign in with your phone"),
            i18n::tr("Shows a code your phone scans to send its login here; nothing is typed on this computer."),
            text_button(i18n::tr("SIGN IN WITH YOUR PHONE"), accent, false).on_press(Message::OpenPhoneLogin),
        );
        let faded = self.server.is_none();
        // With the button under the words, the icon stays on the title's line instead of floating between words and button.
        let align = if self.settings_beside() { Alignment::Center } else { Alignment::Start };
        [(ph::QR_CODE, give, faded), (ph::DEVICE_MOBILE, take, false)]
            .into_iter()
            // The icon starts where the words of the rows without one start (the row's own inset).
            .map(|(glyph, line, faded)| row![container(icon(glyph, icon_size::M).color(if faded { pal().text_disabled } else { pal().text_muted })).width(Length::Fixed(space::M + icon_size::M)).padding(Padding { left: space::M, top: if self.settings_beside() { 0.0 } else { space::S }, ..Padding::ZERO }), line].align_y(align).into())
            .collect()
    }

    /// One step of a code dialog: what it is about, as an icon, and what to do.
    pub(super) fn code_step<'a>(&self, glyph: char, words: &str) -> Element<'a, Message> {
        row![container(icon(glyph, icon_size::M).color(pal().text_secondary)).width(Length::Fixed(icon_size::M)), text(words.to_owned()).size(ty::BODY).width(Length::Fill)]
            .spacing(space::XS)
            .align_y(Alignment::Center)
            .into()
    }

    /// A code beside the steps for scanning it.
    pub(super) fn code_panel<'a>(&self, image: Option<iced::widget::image::Handle>, steps: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
        let code: Element<'a, Message> = match image {
            Some(h) => iced::widget::image(h).width(Length::Fixed(size::QR_SIDE)).height(Length::Fixed(size::QR_SIDE)).filter_method(iced::widget::image::FilterMethod::Nearest).into(),
            None => container(text(i18n::tr("The code could not be made.")).size(ty::BODY)).center(Length::Fixed(size::QR_SIDE)).into(),
        };
        row![steps.spacing(space::M).width(Length::Fill), code].spacing(space::L).align_y(Alignment::Center).into()
    }

    /// A small remark under a code, with the icon saying what kind.
    pub(super) fn code_note<'a>(&self, glyph: char, words: &str) -> Element<'a, Message> {
        row![container(icon(glyph, icon_size::S).color(pal().text_muted)).width(Length::Fixed(icon_size::M)), text(words.to_owned()).size(ty::CAPTION).color(pal().text_secondary).width(Length::Fill)]
            .spacing(space::XS)
            .align_y(Alignment::Center)
            .into()
    }

    /// The language drop-down: each language by its own name.
    pub(super) fn language_pick(&self) -> Element<'_, Message> {
        iced::widget::pick_list(i18n::Language::ALL.to_vec(), Some(self.language), Message::SetLanguage)
            .text_size(ty::BODY)
            .width(Length::Fixed(size::LANGUAGE_PICK_W))
            .padding(pick_padding()).style(pick_style(self.accent))
            .menu_style(pick_menu_style(self.accent))
            .into()
    }

    pub(super) fn language_row(&self) -> Element<'_, Message> {
        self.setting_row(i18n::tr("Language"), "", self.language_pick())
    }

    /// SYNC LIBRARY: disabled (and says so) while a sync runs or when there is no server.
    pub(super) fn sync_button(&self) -> Element<'_, Message> {
        let words = if self.syncing { i18n::tr("SYNCING…") } else { i18n::tr("SYNC LIBRARY") };
        let button = text_button(words, self.accent, self.syncing)
            .on_press_maybe((!self.syncing && self.server.is_some()).then_some(Message::SyncLibrary));
        if self.server.is_none() { tip(button, i18n::tr("Connect to a server first")) } else { button.into() }
    }

    /// The albums kept offline, each with its progress and a way to let it go.
    pub(super) fn settings_avoided(&self) -> Element<'_, Message> {
        let mut none: Option<Element<'_, Message>> = None;
        let mut rows: Vec<Element<'_, Message>> = Vec::new();
        if self.avoided.is_empty() {
            none = Some(self.empty_compact(
                ph::PROHIBIT,
                i18n::tr("Nothing is avoided"),
                i18n::tr("The prohibit icon on an artist or an album page, and Avoid in a song's menu, add to this list."),
                self.empty_way(&i18n::upper(i18n::tr("Browse albums")), Message::Navigate(Nav::Albums)),
            ));
        }
        let query = vizamba_storage::textmatch::fold(self.avoided_filter.trim());
        let shown: Vec<&avoid::Item> = self.avoided.items().iter().filter(|i| query.is_empty() || holds(&i.name, &query) || holds(i.kind.name(), &query)).collect();
        if !self.avoided.is_empty() && shown.is_empty() {
            let line = i18n::trf("Nothing avoided matches “{}”.", &[(self.avoided_filter.trim()).to_string()]);
            let clear = self.empty_way(&i18n::upper(i18n::tr("Clear search")), Message::AvoidedFilter(String::new()));
            none = Some(self.empty_compact(ph::MAGNIFYING_GLASS, i18n::tr("No matches"), &line, clear));
        }
        for item in shown {
            rows.push(
                row![
                    container(column![self.settings_name(&item.name, space::M + 2.0 * space::XS + size::TARGET, ty::BODY), text(item.kind.name().to_string()).size(ty::CAPTION).color(pal().text_secondary)].spacing(space::XXS))
                        .width(Length::Fill)
                        .padding(Padding { top: space::XS, bottom: space::XS, left: space::M, right: 0.0 }),
                    self.item_action(ph::PROHIBIT, true, i18n::tr("Stop avoiding it"), Some(Message::ToggleAvoid(item.clone()))),
                ]
                .spacing(space::XS)
                .padding(Padding { right: space::XS, ..Padding::ZERO })
                .align_y(Alignment::Center)
                .into(),
            );
        }
        let play_words = [i18n::tr("Ask"), i18n::tr("Play them"), i18n::tr("Leave them out")].map(str::to_string).to_vec();
        let remove_words = [i18n::tr("Ask"), i18n::tr("Remove them"), i18n::tr("Keep them")].map(str::to_string).to_vec();
        // Both lists as wide as the longest choice of either, so their edges meet.
        let pick_w = pick_width(play_words.iter().chain(&remove_words), size::SYNC_PICK_W);
        column![
            self.settings_head(SettingsCategory::Avoided),
            boxed_group(None, vec![self.choice_row(
                i18n::tr("Playing an album or playlist with avoided songs"),
                i18n::tr("Ask each time, play them anyway, or leave them out."),
                play_words,
                self.avoid_play,
                pick_w,
                Message::SetAvoidPlay,
            ),
            self.choice_row(
                i18n::tr("Avoiding something that is in the queue"),
                i18n::tr("Ask each time, take its songs out of the queue, or keep them there."),
                remove_words,
                self.avoid_remove,
                pick_w,
                Message::SetAvoidRemove,
            ),
            self.setting_switch_row(i18n::tr("Hide avoided things in search"), i18n::tr("Search results leave out what is avoided."), self.avoid_search, Message::ToggleAvoidSearch),
            self.setting_switch_row(i18n::tr("Tell me when search hides something"), i18n::tr("A note under the results says so and links here."), self.avoid_search_note, Message::ToggleAvoidSearchNote),
            ]),
            self.settings_note(i18n::tr("What is avoided is never suggested: it is left out of Home, of the shuffles and of Surprise me. You can still open and play it yourself."), pal().text_secondary),
            row![label(i18n::tr("On the list")), Space::new().width(Length::Fill), self.search_box(SearchBox::Avoided, &self.avoided_filter, i18n::tr("Search avoided"), size::SEARCH_COMPACT_W)].align_y(Alignment::Center),
            none.unwrap_or_else(|| boxed_group(None, rows)),
        ]
        .spacing(space::M)
        .into()
    }

    pub(super) fn settings_window(&self) -> Element<'_, Message> {
        let row: Element<'_, Message> = if self.tray.is_some() {
            self.setting_switch_row(i18n::tr("Close button hides to the tray"), i18n::tr("The music keeps playing from the system tray."), self.close_to_tray, Message::ToggleCloseToTray)
        } else {
            self.setting_row(i18n::tr("Close button hides to the tray"), i18n::tr("The music keeps playing from the system tray."), text(i18n::tr("No system tray found")).size(ty::CAPTION).color(pal().text_secondary))
        };
        #[allow(unused_mut)]
        let mut rows = vec![
            self.setting_switch_row(i18n::tr("Own title bar"), i18n::tr("Vizamba draws its own title bar and window buttons instead of the system's. Takes effect at once."), self.custom_title, Message::ToggleCustomTitle),
            row,
        ];
        if cfg!(target_os = "linux") && std::env::var_os("APPIMAGE").is_some() {
            rows.push(self.setting_switch_row(
                i18n::tr("Application menu entry"),
                i18n::tr("Adds Vizamba and its icon to ~/.local/share/applications and ~/.local/share/icons, pointing at this AppImage, so the menu and taskbar show the icon. Turning it off removes them. Turn it off before deleting the AppImage."),
                self.desktop_entry,
                Message::ToggleDesktopEntry,
            ));
        }
        #[allow(unused_mut)]
        let mut col = column![self.settings_head(SettingsCategory::Window), boxed_group(None, rows)].spacing(space::M);
        #[cfg(windows)]
        if let Some(tray) = &self.tray {
            col = col.push(self.settings_note(i18n::trf("System tray icon: {}", &[(tray.status()).to_string()]), pal().text_secondary));
        }
        col.into()
    }

    /// The groups of the shortcut list in the order shown: playback first, then the layout keys.
    pub(super) fn shortcut_groups() -> [&'static keymap::Group; 8] {
        [&GROUPS[4], &GROUPS[7], &GROUPS[5], &GROUPS[6], &GROUPS[0], &GROUPS[1], &GROUPS[2], &GROUPS[3]]
    }

    /// About how far down the page an action's row is (to bring a lit-up row into view).
    pub(super) fn shortcut_scroll_y(&self, action: Action) -> f32 {
        let mut y = size::SHORTCUT_TOP_H;
        for g in Self::shortcut_groups() {
            y += size::SHORTCUT_GROUP_H;
            for a in g.actions {
                if *a == action {
                    return (y - size::SHORTCUT_GROUP_H).max(0.0);
                }
                y += size::SHORTCUT_ROW_H;
            }
        }
        0.0
    }

    pub(super) fn settings_shortcuts(&self) -> Element<'_, Message> {
        let accent = self.accent;
        let mut col = column![].spacing(0.0);
        for g in Self::shortcut_groups() {
            col = col.push(
                container(
                    column![label(i18n::tr(g.title)), text(i18n::tr(g.blurb)).size(ty::CAPTION).color(pal().text_secondary)].spacing(space::XXS),
                )
                .height(Length::Fixed(size::SHORTCUT_GROUP_H))
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(Padding { bottom: space::XS, ..Padding::ZERO }),
            );
            let mut rows: Vec<Element<'_, Message>> = Vec::new();
            for a in g.actions {
                self.note_setting(i18n::tr(a.label()), "");
                let bindings = self.keymap.bindings_for(*a);
                let n = bindings.len();
                // The keys stand under the name in cells of one width, so they are in columns from row to row: the chip, and its
                // remove button once there is more than one (the room is kept, so nothing moves).
                let mut chips = row![].spacing(space::XS).align_y(Alignment::Center);
                let room = size::SHORTCUT_CHIP_W - 2.0 * space::M;
                for (i, b) in bindings.iter().enumerate() {
                    let capturing = self.key_capture == Some((*a, Some(i)));
                    let words = if capturing { i18n::tr("Press a key…").to_string() } else { b.label_that(|l| fit(l, room, ty::CAPTION) == l) };
                    let shown = fit(&words, room, ty::CAPTION);
                    let chip = tip(
                        text_button(shown, accent, capturing)
                            .width(Length::Fill)
                            .on_press(if capturing { Message::CancelKeyCapture } else { Message::StartKeyCapture(*a, Some(i)) }),
                        i18n::tr("Click, then press the new keys (Esc cancels)"),
                    );
                    let remove: Element<'_, Message> = if n > 1 {
                        self.item_action(ph::X, false, i18n::tr("Remove this shortcut"), Some(Message::RemoveKey(*a, i)))
                    } else {
                        Space::new().width(Length::Fixed(size::TARGET)).into()
                    };
                    chips = chips.push(row![container(chip).width(Length::Fixed(size::SHORTCUT_CHIP_W)), remove].spacing(space::XS).align_y(Alignment::Center));
                }
                let adding = self.key_capture == Some((*a, None));
                chips = chips.push(if adding {
                    container(text_button(fit(i18n::tr("Press a key…"), size::SHORTCUT_CHIP_W - 2.0 * space::M, ty::CAPTION), accent, true).width(Length::Fill).on_press(Message::CancelKeyCapture)).width(Length::Fixed(size::SHORTCUT_CHIP_W)).into()
                } else {
                    self.item_action(ph::PLUS, false, i18n::tr("Add another shortcut"), Some(Message::StartKeyCapture(*a, None)))
                });
                let lit = self.key_focus == Some(*a);
                // The name takes the room and wraps (two lines at most), never cut in a word.
                let name = container(text(i18n::tr(a.label())).size(ty::BODY).width(Length::Fill)).max_height(size::SHORTCUT_NAME_MAX_H).clip(true);
                rows.push(
                    container(column![name, chips.wrap().vertical_spacing(space::XS)].spacing(space::XS))
                        .width(Length::Fill)
                        .padding(BOX_ROW)
                        // Only the row being pointed at has a frame (the one that holds the key you wanted).
                        .style(move |_| if lit { frame_style(accent, true, false) } else { container::Style::default() })
                        .into(),
                );
            }
            col = col.push(boxed_group(None, rows));
        }
        let mut top = column![self.settings_head(SettingsCategory::Shortcuts)].spacing(space::S);
        if let Some((action, binding, other)) = &self.key_conflict {
            top = top.push(
                container(
                    column![
                        text(i18n::trf("{} is already used by “{}”, so “{}” did not get it.", &[binding.label(), i18n::tr(other.label()).to_string(), i18n::tr(action.label()).to_string()])).size(ty::BODY),
                        row![
                            primary_button(i18n::tr("SHOW IT"), accent).on_press(Message::ShowKeyConflict(*other)),
                            quiet_button(i18n::tr("DISMISS"), accent).on_press(Message::DismissKeyConflict),
                        ]
                        .spacing(space::XS),
                    ]
                    .spacing(space::S),
                )
                .padding(space::M)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(alpha(accent, tint::TOOLBAR))),
                    border: iced::Border { color: accent, width: stroke::HAIRLINE, radius: RADIUS.into() },
                    ..Default::default()
                }),
            );
        }
        top = top.push(container(
            row![
                text(i18n::tr("Click a shortcut to change it, + adds another. A key that already means something is refused, and you can go to it."))
                    .size(ty::CAPTION)
                    .color(pal().text_secondary)
                    .width(Length::Fill),
                text_button(i18n::tr("RESET ALL"), accent, false).on_press(Message::ResetKeys),
            ]
            .spacing(space::M)
            .align_y(Alignment::Center),
        ));
        column![top, col].spacing(space::S).into()
    }

    pub(super) fn settings_about(&self) -> Element<'_, Message> {
        let hero = column![
            self.logo(size::LOGO_SETUP_H, false),
            text(format!("Vizamba {}", APP_VERSION)).size(ty::DISPLAY).font(title_font()),
            text(i18n::tr("A music player for your OpenSubsonic server (Navidrome and others).")).size(ty::BODY).color(pal().text_secondary),
        ]
        .spacing(space::S);
        // ("working" is also how the program tells itself that it is; the other answers are in the user's language already.)
        let status = |s: &str| if s == "working" { i18n::tr("working").to_string() } else { s.to_string() };
        let line = |words: String, colour: Color| box_cell(text(words).size(ty::CAPTION).color(colour));
        let details = self.settings_group(
            i18n::tr("This computer"),
            vec![
                line(i18n::trf("Cache folder: {}", &[(self.cache_dir.display()).to_string()]), pal().text_secondary),
                line(i18n::trf("System media controls and media keys: {}", &[status(&self.media_status)]), if self.media_status == "working" { pal().text_secondary } else { pal().text_primary }),
                line(i18n::trf("KRunner (KDE's search, Alt+Space): {}", &[status(&self.krunner_status)]), if self.krunner_status == "working" { pal().text_secondary } else { pal().text_primary }),
            ],
        );
        column![self.settings_head(SettingsCategory::About), container(hero).padding([space::L, 0.0]), details].spacing(space::L).into()
    }

    pub(super) fn changelog_groups(&self, groups: &[changelog::Group]) -> Element<'_, Message> {
        let mut col = column![].spacing(space::M);
        for g in groups {
            let mut items = column![].spacing(space::XS);
            if !g.name.is_empty() {
                items = items.push(text(i18n::upper(&g.name)).size(ty::CAPTION).font(body_bold()).color(pal().text_secondary));
            }
            for item in &g.items {
                items = items.push(
                    row![
                        text("•").size(ty::BODY).color(pal().text_muted).width(Length::Fixed(space::M)),
                        text(item.clone()).size(ty::BODY).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::Word).width(Length::Fill),
                    ]
                    .spacing(space::XS),
                );
            }
            col = col.push(items);
        }
        col.into()
    }

    pub(super) fn changelog_dropdown(&self) -> Element<'_, Message> {
        let head = |open: bool, words: String, size_px: f32, msg: Message| -> Element<'_, Message> {
            button(
                row![icon(if open { ph::CARET_DOWN } else { ph::caret_end() }, icon_size::S).color(pal().text_secondary), text(words).size(size_px).font(body_bold())]
                    .spacing(space::S)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([space::S, space::M])
            .style(row_button(self.accent, false))
            .on_press(msg)
            .into()
        };
        // What is closed is not built at all, except while it closes.
        let closing = |which: Option<usize>| self.changelog_shut.is_some_and(|(w, since)| w == which && since.elapsed() < motion::PAGE);
        let mut inside: Element<'_, Message> = Space::new().into();
        if self.changelog_open || closing(None) {
            let mut list = column![].spacing(space::L).padding(Padding { top: space::S, left: space::M, right: space::M, bottom: space::M });
            for (i, v) in changelog::localized(self.language).iter().enumerate() {
                let open = self.changelog_versions.contains(&i);
                let installed = v.title.split(' ').next() == Some(APP_VERSION);
                let title = if installed { i18n::trf("{} (installed)", &[v.title.clone()]) } else { v.title.clone() };
                let groups: Element<'_, Message> = if open || closing(Some(i)) {
                    container(self.changelog_groups(&v.groups)).padding(Padding { top: space::S, left: space::L, right: space::M, ..Padding::ZERO }).into()
                } else {
                    Space::new().into()
                };
                list = list.push(column![head(open, title, ty::SUBTITLE, Message::ToggleChangelogVersion(i)), motion::reveal(open, groups)]);
            }
            inside = list.into();
        }
        let col = column![head(self.changelog_open, i18n::tr("Changelog").to_string(), ty::BODY, Message::ToggleChangelog), motion::reveal(self.changelog_open, inside)];
        boxed_group(None, vec![col.into()])
    }

    pub(super) fn settings_updates(&self) -> Element<'_, Message> {
        let status: String = match &self.update {
            UpdateState::Idle => String::new(),
            UpdateState::Checking => i18n::tr("Looking for a newer version…").into(),
            UpdateState::UpToDate => i18n::tr("You have the newest version.").into(),
            UpdateState::Available(r) => i18n::trf("Version {} is available.", &[(r.version).to_string()]),
            UpdateState::Downloading(r, install, _) => {
                if *install { i18n::trf("Installing version {}…", &[(r.version).to_string()]) } else { i18n::trf("Downloading version {}…", &[(r.version).to_string()]) }
            }
            UpdateState::Ready(r, _) => self.ready_words(i18n::trf("Version {} is downloaded and checked.", &[(r.version).to_string()])),
            UpdateState::External(r) => i18n::trf("Version {} is available. This copy cannot update itself: download it from the releases page.", &[(r.version).to_string()]),
            UpdateState::Failed(e) => i18n::trf("Could not update: {}", &[(e).to_string()]),
        };
        // A copy that cannot update itself gets the way to the download instead.
        let button: Element<'_, Message> = match &self.update {
            UpdateState::External(_) => text_button(i18n::tr("RELEASES PAGE"), self.accent, false).on_press(Message::OpenUrl(RELEASES_PAGE.to_string())).into(),
            _ if self.update.button() == update_state::Button::None => Space::new().into(),
            UpdateState::Downloading(_, false, _) => row![self.update_button(), self.cancel_update_button()].spacing(space::XS).wrap().into(),
            _ => self.update_button(),
        };
        // The bar and its line start where the rows' own words start.
        let newest = self.setting_row(i18n::tr("Newest version"), &status, button);
        let newest = match self.update.progress() {
            Some(seen) => with_note(newest, self.download_meter(seen)),
            None => newest,
        };
        let notes: Option<Element<'_, Message>> = match &self.update {
            UpdateState::Available(r) | UpdateState::Ready(r, _) | UpdateState::External(r) if !r.notes.trim().is_empty() => {
                let groups = changelog::groups(&r.notes);
                let body: Element<'_, Message> = if groups.is_empty() {
                    text(r.notes.trim().to_string()).size(ty::BODY).color(pal().text_primary).wrapping(iced::widget::text::Wrapping::Word).into()
                } else {
                    self.changelog_groups(&groups)
                };
                Some(boxed_group(None, vec![container(column![text(i18n::trf("What is new in {}", &[(r.version).to_string()])).size(ty::SUBTITLE).font(body_bold()), body].spacing(space::S)).padding(space::M).width(Length::Fill).into()]))
            }
            _ => None,
        };
        column![
            self.settings_head(SettingsCategory::Updates),
            boxed_group(None, vec![
            box_cell(text(i18n::trf("This is Vizamba {}", &[(APP_VERSION).to_string()])).size(ty::BODY).color(pal().text_secondary)),
            newest,
            self.setting_switch_row(
                i18n::tr("Download updates automatically"),
                i18n::tr("A new version is looked for at start. With this on it is downloaded and checked for you, and you choose when to restart."),
                self.auto_update,
                Message::ToggleAutoUpdate,
            ),
            ]),
            notes,
            self.changelog_dropdown(),
        ]
        .spacing(space::M)
        .into()
    }
}

/// The field Connect leads to: the first with nothing in it.
pub(super) fn first_empty(url: &str, user: &str, password: &str) -> Option<Field> {
    if url.trim().is_empty() {
        Some(Field::ServerUrl)
    } else if user.trim().is_empty() {
        Some(Field::ServerUser)
    } else {
        password.is_empty().then_some(Field::ServerPass)
    }
}

/// How wide the connect screen's coloured half is: its share of the window, unless the other half needs the room.
fn halves(window_w: f32) -> f32 {
    let w = (window_w * size::SETUP_COLOUR_SHARE).min(window_w - size::SETUP_HALF_MIN_W).max(0.0);
    (w / space::XXS).floor() * space::XXS
}

/// Whether the connect screen stands where the program would be: no server, nothing queued and no "later".
fn connect_screen_covers(server: bool, queue_empty: bool, later: bool) -> bool {
    !server && queue_empty && !later
}

#[cfg(test)]
mod connect_screen_tests {
    use super::{connect_screen_covers, first_empty, halves, Field};

    #[test]
    fn connect_leads_to_the_first_empty_field() {
        assert_eq!(first_empty("", "", ""), Some(Field::ServerUrl));
        assert_eq!(first_empty("  ", "alex", "x"), Some(Field::ServerUrl));
        assert_eq!(first_empty("https://a.example", " ", ""), Some(Field::ServerUser));
        assert_eq!(first_empty("https://a.example", "alex", ""), Some(Field::ServerPass));
        // A password of spaces is a password.
        assert_eq!(first_empty("https://a.example", "alex", " "), None);
    }

    #[test]
    fn the_left_half_gives_way() {
        assert_eq!(halves(1600.0), 672.0);
        assert_eq!(halves(900.0), 304.0);
        assert_eq!(halves(1001.0) % 4.0, 0.0);
        assert_eq!(halves(500.0), 0.0);
    }

    #[test]
    fn the_connect_screen_stands_only_with_nothing_to_show() {
        assert!(connect_screen_covers(false, true, false));
        assert!(!connect_screen_covers(true, true, false));
        assert!(!connect_screen_covers(false, false, false));
        assert!(!connect_screen_covers(false, true, true));
    }
}

#[cfg(test)]
mod list_tests {
    use super::*;

    #[test]
    fn every_category_is_in_one_group_in_the_specs_order() {
        use SettingsCategory::*;
        let of = |g: SettingsGroup| SettingsCategory::ALL.into_iter().filter(|c| c.group() == g).collect::<Vec<_>>();
        assert_eq!(of(SettingsGroup::Music), [Playback, Server, MusicSources, Offline, Library, Avoided]);
        assert_eq!(of(SettingsGroup::Look), [Appearance, Pets, Window]);
        assert_eq!(of(SettingsGroup::App), [Shortcuts, Online, Updates, Advanced, Changelog, Support, About]);
        // The groups follow each other, so each is headed once.
        let mut groups: Vec<SettingsGroup> = SettingsCategory::ALL.into_iter().map(SettingsCategory::group).collect();
        groups.dedup();
        assert_eq!(groups, [SettingsGroup::Music, SettingsGroup::Look, SettingsGroup::App]);
    }

    #[test]
    fn the_open_category_is_found_in_the_grouped_list() {
        let list = list_parts(false);
        assert_eq!(list[0], ListPart::Heading(SettingsGroup::Music));
        for c in SettingsCategory::ALL.into_iter().filter(|c| c.shown()) {
            let at = list_place(false, c).unwrap();
            assert_eq!(list[at], ListPart::Category(c));
        }
        // Icons only: a line between two groups, none over the first.
        let list = list_parts(true);
        assert_eq!(list[0], ListPart::Category(SettingsCategory::Playback));
        assert_eq!(list.iter().filter(|p| **p == ListPart::Line).count(), 2);
        assert_eq!(list[list_place(true, SettingsCategory::Shortcuts).unwrap() - 1], ListPart::Line);
    }
}
