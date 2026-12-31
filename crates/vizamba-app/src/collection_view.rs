use iced::border::Radius;
use iced::widget::{column, row};

use super::*;
use crate::namebox::{cover_inks, still_box, Inks};

/// What the page of a mix says.
const RENEWS: &str = "Renews every day.";
const REPLACED: &str = "Songs you add are replaced. KEEP saves a copy.";

/// How a collection page is laid out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum PageShape {
    /// The cover and its box stay at the left while the songs scroll; what is under them comes after the songs when there is
    /// no room for it.
    Columns { cover: f32, gap: f32, about_below: bool },
    /// A card above the songs.
    Card,
}

/// The shape of a page `content_w` wide with `room_h` under its header, whose left column would like `under_h` more under
/// its buttons.
pub(super) fn page_shape(content_w: f32, room_h: f32, under_h: f32) -> PageShape {
    let rest = ui::theme::namebox::HANG_H + size::COLLECTION_ACTIONS_H + space::M;
    let on_grid = |v: f32| (v / space::XXS).floor() * space::XXS;
    let tallest = on_grid(room_h - rest);
    if content_w < bp::COLUMNS_W || tallest < size::COLLECTION_COVER_MIN {
        return PageShape::Card;
    }
    let cover = on_grid(content_w / 3.0).clamp(size::COLLECTION_COVER_MIN, size::COLLECTION_COVER_MAX).min(tallest);
    let gap = if content_w < bp::WIDE_W { space::L } else { space::XL };
    PageShape::Columns { cover, gap, about_below: under_h > 0.0 && cover + rest + space::L + under_h > room_h }
}

/// The room a name has in the box under a cover, beside Play.
fn words_beside_play(cover: f32) -> f32 {
    cover - space::S - size::TARGET - 2.0 * space::XS
}

/// A name for a box, and how many lines it takes: one, or two with "…" where two are not enough.
fn box_name(name: &str, room: f32, px: f32) -> (String, usize) {
    let one = fit(name, room, px);
    if one == name && drawn_width(name, px, title_font()) <= room {
        return (one, 1);
    }
    (fit(name, room * size::TWO_LINES, px), 2)
}

/// One thing the page can do beside Play: a button, or an entry of the three dots.
pub(super) struct HeadAction {
    pub glyph: char,
    pub on: bool,
    /// What the button's tooltip says.
    pub label: String,
    /// None: it cannot be done now.
    pub msg: Option<Message>,
    pub group: Group,
}

impl HeadAction {
    pub fn new(group: Group, glyph: char, label: impl Into<String>, msg: Option<Message>) -> Self {
        HeadAction { glyph, on: false, label: label.into(), msg, group }
    }

    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
}

/// The actions that stand beside Play in a box, the first `open` of them, and those its three dots hold.
pub(super) fn beside_play(actions: Vec<HeadAction>, open: usize) -> (Vec<HeadAction>, Vec<MenuItem>) {
    let mut shown = actions;
    let rest = shown.split_off(shown.len().min(open));
    let menu = rest.into_iter().filter_map(|a| a.msg.map(|msg| MenuItem::new(a.group, a.glyph, a.label, msg).on(a.on))).collect();
    (shown, menu)
}

/// What an album page's actions depend on.
pub(super) struct AlbumState<'a> {
    pub id: &'a str,
    pub name: &'a str,
    /// Where a radio would start, if one can be asked for.
    pub radio: Option<discover_view::RadioFrom>,
    pub server: bool,
    /// Whether it is kept offline, and the words for that.
    pub kept: (bool, String),
    pub pinned: bool,
    pub avoided: bool,
}

/// An album page's actions beside Play; one made of this device's files has none that needs the server.
pub(super) fn album_actions(a: AlbumState<'_>) -> Vec<HeadAction> {
    let local = vizamba_storage::is_local(a.id);
    let (id, name) = (a.id.to_string(), a.name.to_string());
    let mut out = vec![HeadAction::new(Group::Play, ph::SHUFFLE, i18n::tr("Shuffle album"), Some(Message::ShuffleAlbum(id.clone())))];
    if let Some(from) = a.radio.filter(|_| !local) {
        out.push(HeadAction::new(Group::Play, ph::RADIO, i18n::tr("Start radio"), Some(discover_view::radio_message(from))));
    }
    if !local {
        out.push(HeadAction::new(Group::Library, ph::DOWNLOAD_SIMPLE, a.kept.1, a.server.then(|| Message::ToggleOffline(id.clone(), name.clone()))).on(a.kept.0));
    }
    let words = if a.pinned { i18n::tr("Unpin") } else { i18n::tr("Pin to the sidebar") };
    out.push(HeadAction::new(Group::Library, ph::PUSH_PIN, words, Some(Message::TogglePin(sm::PinKind::Album, id.clone(), name.clone()))).on(a.pinned));
    out.push(avoid_head_action(avoid::Kind::Album, id, name, a.avoided));
    out
}

/// Avoid an album or an artist, or stop avoiding it.
pub(super) fn avoid_head_action(kind: avoid::Kind, id: String, name: String, on: bool) -> HeadAction {
    let what = [kind.name().to_string()];
    let words = if on { i18n::trf("Stop avoiding this {}", &what) } else { i18n::trf("Avoid this {}: it is never suggested", &what) };
    HeadAction::new(Group::Avoid, ph::PROHIBIT, words, Some(Message::ToggleAvoid(avoid::Item { kind, id, name }))).on(on)
}

/// What a playlist's page depends on.
pub(super) struct PlaylistState {
    pub favourites: bool,
    /// Vizamba fills it from people's listening, and does so again every day while `renews`.
    pub mix: bool,
    pub renews: bool,
    /// The server fills it by rules.
    pub smart: bool,
    pub mine: bool,
    pub playable: bool,
    pub pinned: bool,
    /// It has a picture chosen here.
    pub pictured: bool,
    /// Songs that stand in it a second time and could be taken out.
    pub repeats: usize,
}

/// What a playlist says about itself under its buttons, and the rare things it offers there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Note {
    Updates,
    EditRules,
    Renews,
    Replaced,
    Keep,
    Duplicates(usize),
}

/// A playlist page's actions beside Play. The favourites are not a playlist of the server, and Vizamba fills a mix.
pub(super) fn playlist_actions(id: &str, name: &str, s: &PlaylistState) -> Vec<HeadAction> {
    let mut out = vec![HeadAction::new(Group::Play, ph::SHUFFLE, i18n::tr("Shuffle playlist"), s.playable.then(|| Message::ShufflePlaylist(id.to_string())))];
    if s.favourites {
        return out;
    }
    let words = if s.pinned { i18n::tr("Unpin") } else { i18n::tr("Pin to the sidebar") };
    out.push(HeadAction::new(Group::Library, ph::PUSH_PIN, words, Some(Message::TogglePin(sm::PinKind::Playlist, id.to_string(), name.to_string()))).on(s.pinned));
    if !s.mix {
        out.push(HeadAction::new(Group::Library, ph::IMAGE, i18n::tr("Choose a picture"), Some(Message::OpenPlaylistImage(id.to_string(), name.to_string()))).on(s.pictured));
        out.push(HeadAction::new(Group::Destructive, ph::TRASH, i18n::tr("Delete playlist"), Some(Message::AskDeletePlaylist(id.to_string(), name.to_string()))));
    }
    out
}

/// What stands under a playlist's buttons, lines before the words buttons that go with them.
pub(super) fn playlist_notes(s: &PlaylistState) -> Vec<Note> {
    let mut out = Vec::new();
    if s.favourites {
        return out;
    }
    if s.smart {
        out.push(Note::Updates);
        // Another person's playlist is theirs to change.
        out.extend(s.mine.then_some(Note::EditRules));
    }
    if s.mix {
        // Only while sharing is on: without it (or with another service) nothing renews this list.
        if s.renews {
            out.extend([Note::Renews, Note::Replaced]);
        }
        out.push(Note::Keep);
    }
    if !s.mix && !s.smart && s.repeats > 0 {
        out.push(Note::Duplicates(s.repeats));
    }
    out
}

/// The colour of a playlist: its first song's cover's, once that is known.
pub(super) fn first_colour(covers: &[String], accents: &HashMap<String, Color>) -> Option<Color> {
    accents.get(covers.first()?).copied()
}

/// Draws the page's picture as large as it is asked to be, with these corners.
type Picture<'a> = Box<dyn Fn(Size, Radius) -> Element<'a, Message> + 'a>;
/// Draws the line under the name in this room and colour.
type Line<'a> = Box<dyn Fn(f32, Color) -> Element<'a, Message> + 'a>;

/// What stands at the head of a collection page.
pub(super) struct Head<'a> {
    pub picture: Picture<'a>,
    pub name: &'a str,
    pub line: Line<'a>,
    pub inks: Inks,
    /// None: there is nothing to play.
    pub play: Option<Message>,
    pub play_words: &'a str,
    pub actions: Vec<HeadAction>,
    pub facts: String,
    /// What stands under the buttons.
    pub under: Option<Element<'a, Message>>,
}

/// The artist an album page tells about.
pub(super) struct AlbumArtist {
    pub id: String,
    pub name: String,
    pub cover: Option<String>,
    pub albums: usize,
    pub songs: usize,
    /// The start of the biography saved here, if there is one.
    pub text: Option<String>,
}

/// How far down the page a turn of the wheel goes.
fn page_wheel(delta: mouse::ScrollDelta) -> f32 {
    match delta {
        mouse::ScrollDelta::Lines { y, .. } => -y * size::WHEEL_LINE,
        mouse::ScrollDelta::Pixels { y, .. } => -y,
    }
}

/// A part of the page that stands beside its scroll or over it: the wheel there scrolls the page.
fn scrolls_page(part: Element<'_, Message>) -> Element<'_, Message> {
    mouse_area(part).on_scroll(|delta| Message::PageWheel(page_wheel(delta))).into()
}

/// A strip over the scrolled page owns the pointer where it lies; the wheel still scrolls the page.
fn owned(strip: Element<'_, Message>) -> Element<'_, Message> {
    scrolls_page(mouse_area(strip).on_press(Message::Noop).on_right_press(Message::Noop).on_middle_press(Message::Noop).interaction(mouse::Interaction::Idle).into())
}

/// Corners as the window is read: in a mirrored window the left ones are drawn at the right.
pub(super) fn reading(c: Radius) -> Radius {
    if i18n::is_rtl() {
        Radius { top_left: c.top_right, top_right: c.top_left, bottom_right: c.bottom_left, bottom_left: c.bottom_right }
    } else {
        c
    }
}

/// How many lines of the biography a card `w` wide shows.
fn about_lines(words: &str, w: f32) -> usize {
    lines_of(words, ty::BODY, (w - 2.0 * space::S).max(space::XXL)).min(size::ABOUT_LINES)
}

/// How many lines words of this size are likely to take in `room`.
pub(super) fn lines_of(words: &str, px: f32, room: f32) -> usize {
    let wide = words.chars().map(em_of).sum::<f32>() * px;
    ((wide * size::WORD_BREAK_LOSS / room).ceil() as usize).max(1)
}

/// A picture that fills a box of another shape, cut by a layer: the software renderer cuts it by nothing else.
fn cut_to_box<'a, M: 'a>(picture: Element<'a, M>) -> Element<'a, M> {
    clip::clip(picture).into()
}

impl App {
    /// The shape of the open collection page; none when the page shown is another kind.
    pub(super) fn collection_shape(&self) -> Option<PageShape> {
        let artist = self.artist_shape() == Some(artist_view::ArtistShape::Square);
        if self.all_page.is_some() || (self.album_page.is_none() && self.playlist_page.is_none() && !artist) {
            return None;
        }
        let content = self.page_content_width();
        let room = self.middle_rect().map_or(self.window.height, |r| r.height) - size::PAGE_HEADER_H - space::XS - 2.0 * stroke::HAIRLINE;
        // The column's width is a third of the page before its height is known, which is near enough for a few lines of text.
        let cover = (content / 3.0).clamp(size::COLLECTION_COVER_MIN, size::COLLECTION_COVER_MAX);
        Some(page_shape(content, room, self.under_height(cover)))
    }

    /// The room a list of songs has on a collection page.
    pub(super) fn collection_room(&self) -> ListRoom {
        let content = self.page_content_width();
        match self.collection_shape() {
            Some(PageShape::Columns { cover, gap, .. }) => ListRoom::column(content - cover - gap),
            _ => ListRoom::page(content),
        }
    }

    /// The head of the open album, playlist or artist.
    fn open_head(&self) -> Option<Head<'_>> {
        match (&self.album_page, &self.playlist_page) {
            (Some(d), _) => Some(self.album_head(d)),
            (None, Some(p)) => Some(self.playlist_head(p)),
            (None, None) => self.artist_page.as_ref().map(|p| self.artist_head(p, false)),
        }
    }

    /// What stands under the head's buttons in a column `w` wide: an album's artist, a playlist's notes.
    fn head_under(&self, w: f32) -> Option<Element<'_, Message>> {
        match (&self.album_page, &self.playlist_page) {
            (Some(_), _) => self.artist_about_card(w),
            (None, Some(p)) => self.playlist_notes_view(p),
            (None, None) => self.artist_page.as_ref().map(|p| self.artist_about(p, w)),
        }
    }

    /// How high that is; 0 where there is nothing.
    fn under_height(&self, w: f32) -> f32 {
        let p = match (&self.album_page, &self.playlist_page) {
            (Some(_), _) => return self.about_height(w),
            (None, Some(p)) => p,
            (None, None) => return self.artist_page.as_ref().map_or(0.0, |p| self.artist_about_height(p, w)),
        };
        let line = |words: &str| lines_of(words, ty::CAPTION, w) as f32 * size::CAPTION_LINE_H;
        let notes = playlist_notes(&self.playlist_state(p));
        let words: f32 = notes.iter().map(|n| match n {
            Note::Updates => size::CAPTION_LINE_H,
            Note::Renews => line(i18n::tr(RENEWS)),
            Note::Replaced => line(i18n::tr(REPLACED)),
            Note::EditRules | Note::Keep | Note::Duplicates(_) => size::BUTTON_H + space::XS,
        }).sum();
        words
    }

    /// What stays beside the scroll: the head of a page with two columns.
    pub(super) fn page_beside(&self) -> Option<Element<'_, Message>> {
        let Some(PageShape::Columns { cover, about_below, .. }) = self.collection_shape() else { return None };
        let mut head = self.open_head()?;
        head.under = if about_below { None } else { self.head_under(cover) };
        Some(scrolls_page(container(self.collection_column(head, cover)).padding(Padding { top: space::XS, left: space::XL, right: space::XS, ..Padding::ZERO }).into()))
    }

    /// The strip that stays over the scroll once the head's card has gone under it.
    pub(super) fn page_strip(&self) -> Option<Element<'_, Message>> {
        if let Some((high, box_)) = self.artist_strip() {
            return (self.page_scroll >= high - size::PAGE_HEADER_H).then(|| owned(box_));
        }
        let past = size::COLLECTION_CARD_H - ui::theme::namebox::STRIP_H;
        if self.collection_shape()? != PageShape::Card || self.page_scroll < space::XS + past {
            return None;
        }
        let strip = self.collection_strip(self.open_head()?);
        let high = self.middle_rect().map_or(self.window.height, |r| r.height).max(1.0);
        // The pane's own colours at that height, so no edge shows beside the strip.
        let at = |y: f32| glass_colour(self.accent, y / high);
        let ground = iced::gradient::Linear::new(iced::Radians(std::f32::consts::PI)).add_stop(0.0, at(size::PAGE_HEADER_H)).add_stop(1.0, at(size::PAGE_HEADER_H + ui::theme::namebox::STRIP_H + space::XS));
        let strip = container(side_margins(strip)).width(Length::Fill).padding(Padding { bottom: space::XS, ..Padding::ZERO }).style(move |_| container::Style { background: Some(Background::Gradient(ground.into())), ..Default::default() });
        Some(owned(strip.into()))
    }

    /// The name on a box and the line under it, in `room`; larger on a box as wide as the page (`large`).
    pub(super) fn box_words<'a>(&self, head: &Head<'a>, room: f32, large: bool) -> Element<'a, Message> {
        let (px, high) = if large { (ty::TITLE, size::BOX_TITLE_LINE) } else { (ty::SUBTITLE, size::BOX_NAME_LINE) };
        let (shown, lines) = box_name(head.name, room, px);
        let chunks: Vec<f32> = shown.split_inclusive([' ', '-']).map(|c| drawn_width(c, px, title_font())).collect();
        // A name whose words do not go into two lines breaks between letters instead of losing its end.
        let breaking = match lines {
            1 => iced::widget::text::Wrapping::None,
            _ if profile_pages::line_counts(&chunks, 0.0, room).len() > 2 => iced::widget::text::Wrapping::Glyph,
            _ => iced::widget::text::Wrapping::WordOrGlyph,
        };
        let name = text(shown.clone()).size(px).font(title_font()).color(head.inks.words).line_height(iced::widget::text::LineHeight::Absolute(high.into())).wrapping(breaking);
        let name = cut_tip(head.name, &shown, clip::clip(container(name).max_height(lines as f32 * high)));
        container(column![name, (head.line)(room, head.inks.words)]).width(Length::Fixed(room)).into()
    }

    /// Play, and as many of the other actions as stand in the open, with three dots for the rest. Play ends the line of a
    /// box under or beside a small cover; on a card it starts it.
    pub(super) fn box_buttons<'a>(&'a self, head: &mut Head<'a>, open: usize, play_first: bool) -> Element<'a, Message> {
        let inks = head.inks;
        let play = self.box_play(head.play_words, head.play.clone(), inks);
        let (shown, menu) = beside_play(std::mem::take(&mut head.actions), open);
        let mut others = row![].spacing(space::XS);
        for a in shown {
            others = others.push(self.box_action(a.glyph, a.on, &a.label, a.msg, inks));
        }
        if !menu.is_empty() {
            others = others.push(self.box_action(ph::DOTS_THREE, false, i18n::tr("More"), Some(Message::LinkMenu(menu)), inks));
        }
        if play_first { row![play, others] } else { row![others, play] }.spacing(space::XS).align_y(Alignment::Center).into()
    }

    /// A cover with its name box hanging from it: the name, the line under it and Play.
    pub(super) fn hung_box<'a>(&'a self, head: &Head<'a>, cover: f32) -> Element<'a, Message> {
        let r = cover_radius(cover);
        let picture = (head.picture)(Size::new(cover, cover), Radius::default().top(r));
        let words = self.box_words(head, words_beside_play(cover), false);
        let inside = row![words, self.box_play(head.play_words, head.play.clone(), head.inks)].spacing(space::XS).align_y(Alignment::Center);
        let inside = container(inside).width(Length::Fixed(cover)).height(Length::Fixed(ui::theme::namebox::HANG_H)).align_y(Alignment::Center).padding(Padding { left: space::S, right: space::XS, ..Padding::ZERO });
        column![picture, still_box(head.inks, Color::WHITE, Radius::default().bottom(r), inside)].into()
    }

    /// The head as the left column of a page: the cover, its box hanging from it, the other actions and the facts.
    pub(super) fn collection_column<'a>(&'a self, head: Head<'a>, cover: f32) -> Element<'a, Message> {
        let hung = self.hung_box(&head, cover);
        let buttons = head.actions.len() as f32;
        let taken = buttons * size::TARGET + (buttons - 1.0).max(0.0) * space::XS;
        let mut actions = row![].spacing(space::XS);
        for a in head.actions {
            actions = actions.push(self.title_action(a.glyph, a.on, &a.label, a.msg));
        }
        let facts = |room: f32| {
            let shown = fit(&head.facts, room, ty::CAPTION);
            cut_tip(&head.facts, &shown, text(shown.clone()).size(ty::CAPTION).color(pal().text_secondary).wrapping(iced::widget::text::Wrapping::None))
        };
        // The facts end the buttons' line where they fit, else they have a line of their own.
        let beside = cover - taken - space::S;
        let line: Element<'a, Message> = if drawn_width(&head.facts, ty::CAPTION, body_font()) <= beside {
            row![actions, Space::new().width(Length::Fill), facts(beside + ty::CAPTION)].align_y(Alignment::Center).width(Length::Fixed(cover)).into()
        } else {
            column![actions, facts(cover)].spacing(space::XS).into()
        };
        column![hung, line].spacing(space::S).push(head.under.map(|u| container(u).padding(Padding { top: space::S, ..Padding::ZERO }))).width(Length::Fixed(cover)).into()
    }

    /// The head as a card above the songs: the cover and the box side by side.
    pub(super) fn collection_card<'a>(&'a self, mut head: Head<'a>) -> Element<'a, Message> {
        let (w, high, side) = (self.page_content_width(), size::COLLECTION_CARD_H, size::COLLECTION_CARD_COVER);
        let r = cover_radius(high);
        let picture = cut_to_box((head.picture)(Size::new(side, high), reading(Radius::default().left(r))));
        let words = self.box_words(&head, w - side - 2.0 * space::S, false);
        let buttons = self.box_buttons(&mut head, 1, true);
        // (Play's glyph stands under the name's first letter: its target reaches out by what is around the glyph.)
        let reach = (size::TARGET - icon_size::L) / 2.0;
        let inside = column![container(words).padding([0.0, space::S]), Space::new().height(Length::Fill), container(buttons).padding([0.0, space::S - reach])];
        let inside = container(inside).width(Length::Fixed(w - side)).height(Length::Fixed(high)).padding(Padding { top: space::S, bottom: space::XS, ..Padding::ZERO });
        row![picture, still_box(head.inks, Color::WHITE, reading(Radius::default().right(r)), inside)].into()
    }

    /// The head as a strip over the scrolled songs.
    pub(super) fn collection_strip<'a>(&'a self, mut head: Head<'a>) -> Element<'a, Message> {
        let (w, high) = (self.page_content_width(), ui::theme::namebox::STRIP_H);
        let r = cover_radius(high);
        let picture = (head.picture)(Size::new(high, high), reading(Radius::default().left(r)));
        let roomy = bp::of(w) != bp::Width::Compact;
        let targets = if roomy { 3.0 } else { 2.0 };
        let buttons = targets * size::TARGET + (targets - 1.0) * space::XS;
        let words = self.box_words(&head, (w - high - space::S - buttons - 2.0 * space::XS).max(space::XXL), false);
        let buttons = self.box_buttons(&mut head, usize::from(roomy), false);
        let inside = container(row![words, buttons].spacing(space::XS).align_y(Alignment::Center)).width(Length::Fixed(w - high)).height(Length::Fixed(high)).align_y(Alignment::Center).padding(Padding { left: space::S, right: space::XS, ..Padding::ZERO });
        row![picture, still_box(head.inks, Color::WHITE, reading(Radius::default().right(r)), inside)].into()
    }

    /// The head of an album page.
    pub(super) fn album_head<'a>(&'a self, d: &'a AlbumDetail) -> Head<'a> {
        let a = &d.album;
        let minutes = d.songs.iter().filter_map(|s| s.duration).sum::<u32>().div_ceil(60);
        let mut facts: Vec<String> = a.year.iter().map(u32::to_string).collect();
        facts.push(count(d.songs.len(), "song"));
        if minutes > 0 {
            facts.push(i18n::trf("{} min", &[minutes.to_string()]));
        }
        let radio = self.can_radio().then(|| discover_view::RadioFrom { kind: vizamba_core::discover::Seed::Album, id: a.id.clone(), name: a.name.clone(), seed: d.songs.first().cloned().into_iter().collect() });
        let cover = a.cover_art.as_deref();
        Head {
            picture: Box::new(move |size, corners| self.album_picture(cover, size, corners)),
            name: &a.name,
            line: Box::new(move |room, ink| {
                let credits = self.album_credits(a);
                match &a.artist {
                    Some(name) if credits.is_empty() => {
                        let shown = fit(name, room, ty::BODY);
                        cut_tip(name, &shown, text(shown.clone()).size(ty::BODY).color(ink).wrapping(iced::widget::text::Wrapping::None))
                    }
                    _ => self.artist_links_on(&credits, ty::BODY, room, ink),
                }
            }),
            inks: cover_inks(cover.and_then(|c| self.cover_accents.get(c)).copied().map(on_theme)),
            play: (!d.songs.is_empty()).then_some(Message::PlayAlbumFrom(0)),
            play_words: i18n::tr("Play"),
            actions: album_actions(AlbumState {
                id: &a.id,
                name: &a.name,
                radio,
                server: self.server.is_some(),
                kept: self.offline_state(&a.id),
                pinned: is_pinned(&self.pinned, sm::PinKind::Album, &a.id),
                avoided: self.avoided.has(avoid::Kind::Album, &a.id),
            }),
            facts: facts.join(" · "),
            under: None,
        }
    }

    fn playlist_state(&self, page: &PlaylistPage) -> PlaylistState {
        let p = &page.playlist;
        PlaylistState {
            favourites: p.id == FAVOURITES_ID,
            mix: vizamba_core::mixes::is_mix(p),
            renews: self.mixes_renew(),
            smart: self.is_smart(&p.id),
            mine: p.owner.as_deref().is_none_or(|o| o.eq_ignore_ascii_case(&self.server_user)),
            playable: !page.songs.is_empty(),
            pinned: is_pinned(&self.pinned, sm::PinKind::Playlist, &p.id),
            pictured: self.playlist_images.contains_key(&download::safe_file_stem(&p.id)),
            // (A playlist of the server cannot be cleaned up without it.)
            repeats: if self.server.is_some() || vizamba_storage::is_local(&p.id) { playlist::duplicate_positions(page.songs.iter().map(|s| s.id.as_str())).len() } else { 0 },
        }
    }

    /// The head of a playlist page; the favourites are one too.
    pub(super) fn playlist_head<'a>(&'a self, page: &'a PlaylistPage) -> Head<'a> {
        let p = &page.playlist;
        let state = self.playlist_state(page);
        let minutes = page.songs.iter().filter_map(|s| s.duration).sum::<u32>().div_ceil(60);
        let mut facts = vec![count(page.songs.len(), "song")];
        if minutes > 0 {
            facts.push(i18n::trf("{} min", &[minutes.to_string()]));
        }
        let favourites = state.favourites;
        let covers = self.playlist_mosaics.get(&p.id).map(Vec::as_slice).unwrap_or(&[]);
        Head {
            picture: Box::new(move |size, corners| if favourites { self.favourites_tile(size, corners) } else { self.playlist_picture_cut(&p.id, size, corners) }),
            name: &p.name,
            line: Box::new(move |room, ink| match &p.owner {
                Some(o) => {
                    let whole = i18n::trf("by {}", std::slice::from_ref(o));
                    let shown = fit(&whole, room, ty::BODY);
                    cut_tip(&whole, &shown, text(shown.clone()).size(ty::BODY).color(ink).wrapping(iced::widget::text::Wrapping::None))
                }
                None => Space::new().into(),
            }),
            inks: cover_inks(first_colour(covers, &self.cover_accents).map(on_theme)),
            play: state.playable.then_some(Message::PlayPlaylistFrom(0)),
            play_words: i18n::tr("Play"),
            actions: playlist_actions(&p.id, &p.name, &state),
            facts: facts.join(" · "),
            under: None,
        }
    }

    /// What a playlist says and offers under its buttons, if anything.
    pub(super) fn playlist_notes_view<'a>(&'a self, page: &'a PlaylistPage) -> Option<Element<'a, Message>> {
        let notes = playlist_notes(&self.playlist_state(page));
        let line = |words: &'static str| text(i18n::tr(words)).size(ty::CAPTION).color(pal().text_secondary);
        let mut lines = column![].spacing(space::XXS);
        let mut buttons: Vec<Element<'a, Message>> = Vec::new();
        for n in &notes {
            match n {
                Note::Updates => lines = lines.push(self.smart_line()),
                Note::Renews => lines = lines.push(line(RENEWS)),
                Note::Replaced => lines = lines.push(line(REPLACED)),
                Note::EditRules => buttons.push(self.smart_edit_button(&page.playlist)),
                Note::Keep => buttons.push(self.keep_button(page.songs.len())),
                // Rare and destructive: words, not an icon.
                Note::Duplicates(n) => {
                    let words = if *n == 1 { i18n::tr("REMOVE 1 DUPLICATE").to_string() } else { i18n::trf("REMOVE {} DUPLICATES", &[n.to_string()]) };
                    buttons.push(text_button(words, self.accent, false).on_press(Message::RemoveDuplicates).into());
                }
            }
        }
        if notes.is_empty() {
            return None;
        }
        let has_lines = notes.iter().any(|n| matches!(n, Note::Updates | Note::Renews | Note::Replaced));
        let buttons = (!buttons.is_empty()).then(|| row(buttons).spacing(space::XS).wrap());
        Some(column![].push(has_lines.then_some(lines)).push(buttons).spacing(space::XS).into())
    }

    /// The picture of Favourites: the star on a box in the accent.
    pub(super) fn favourites_tile(&self, area: Size, corners: Radius) -> Element<'_, Message> {
        let inks = cover_inks(Some(self.accent));
        let star = container(icon(ph::STAR, area.width.min(area.height) * size::TILE_GLYPH).color(inks.words)).center_x(Length::Fixed(area.width)).center_y(Length::Fixed(area.height));
        still_box(inks, Color::WHITE, corners, star)
    }

    /// The artist an album page tells about: the first one it names, if the library has them.
    pub(super) fn artist_of_album(&self, a: &Album) -> Option<AlbumArtist> {
        let lib = self.library.as_ref()?;
        let id = self.album_credits(a).into_iter().next()?.id?;
        let artist = lib.artists.iter().find(|x| x.id == id)?;
        let albums = lib.albums_of_artist(&id);
        let text = artist_store::load(&self.artist_dir, &id).map(|i| i.text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
        Some(AlbumArtist { name: artist.name.clone(), cover: artist.cover_art.clone(), albums: albums.len(), songs: albums.iter().filter_map(|a| a.song_count).sum::<u32>() as usize, text, id })
    }

    /// Does the artist's card have a picture across it? Only where the picture is not blown up, and there is one.
    fn about_is_wide(&self, a: &AlbumArtist, w: f32) -> bool {
        w <= size::ABOUT_WIDE_MAX && a.cover.as_ref().is_some_and(|c| !self.artist_no_picture.contains(c) && !self.cover_failed.contains(c))
    }

    /// How high the artist's card is with its title, at this width; 0 without one.
    fn about_height(&self, w: f32) -> f32 {
        let Some(a) = &self.album_artist else { return 0.0 };
        let face = if self.about_is_wide(a, w) { size::ABOUT_PICTURE_H } else { size::SONG_CARD_H };
        let words = a.text.as_ref().map_or(0.0, |t| about_lines(t, w) as f32 * size::BOX_LINE_H + 2.0 * space::S);
        size::CAPTION_LINE_H + space::XS + face + words
    }

    /// About the artist, under the cover or after the songs: the picture with the name and counts, and the start of the
    /// biography saved here. A press opens the artist.
    pub(super) fn artist_about_card(&self, w: f32) -> Option<Element<'_, Message>> {
        let a = self.album_artist.as_ref()?;
        let counts = format!("{} · {}", count(a.albums, "album"), count(a.songs, "song"));
        let open = Message::ShowArtist(a.id.clone(), a.name.clone());
        let r = cover_radius(size::SONG_CARD_H);
        let face: Element<'_, Message> = if self.about_is_wide(a, w) {
            let corners = if a.text.is_some() { Radius::default().top(r) } else { r.into() };
            let picture = WidePicture { id: Some(&a.id), cover: a.cover.as_deref(), large: None, name: &a.name, line: counts, open: open.clone(), pin: false, words: 1.0 };
            self.wide_face(&picture, Size::new(w, size::ABOUT_PICTURE_H), corners)
        } else {
            let room = (w - 2.0 * space::S - size::SONG_COVER - space::S).max(space::XXL);
            let line = |words: &str, px: f32, font: iced::Font, colour: Color| text(fit(words, room, px)).size(px).font(font).color(colour).wrapping(iced::widget::text::Wrapping::None);
            let names = column![line(&a.name, ty::BODY, body_bold(), pal().text_primary), line(&counts, ty::CAPTION, body_font(), pal().text_secondary)];
            container(row![self.artist_art(a.cover.as_deref(), size::SONG_COVER), names].spacing(space::S).align_y(Alignment::Center)).height(Length::Fixed(size::SONG_CARD_H)).align_y(Alignment::Center).padding([0.0, space::S]).into()
        };
        let mut inside = column![face].width(Length::Fixed(w));
        if let Some(words) = &a.text {
            let lines = about_lines(words, w);
            let room = (w - 2.0 * space::S).max(space::XXL);
            let shown = fit(words, room * lines as f32 / size::WORD_BREAK_LOSS, ty::BODY);
            // ("sound.…" reads as a slip.)
            let shown = shown.strip_suffix('…').map(|cut| format!("{}…", cut.trim_end_matches([' ', '.', ',', ';', ':']))).unwrap_or(shown);
            let words = text(shown).size(ty::BODY).color(pal().text_secondary).line_height(iced::widget::text::LineHeight::Absolute(size::BOX_LINE_H.into())).wrapping(iced::widget::text::Wrapping::WordOrGlyph);
            inside = inside.push(container(clip::clip(container(words).max_height(lines as f32 * size::BOX_LINE_H))).padding(space::S));
        }
        let card = button(inside).padding(0.0).style(bare_tile_button(pal().text_primary, pal().text_primary, r)).on_press(open);
        let card = veil::veil(card, alpha(self.accent, tint::HOVER)).rounded(r);
        let card = container(card).style(card_face(self.accent, None));
        Some(column![label(i18n::tr("About the artist")), tip(card, &i18n::trf("Open {}", std::slice::from_ref(&a.name)))].spacing(space::XS).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cover_in_a_taller_box_stays_inside_it_without_a_graphics_card() {
        use iced::advanced::{Layout, layout, mouse, renderer::{self, Headless}, widget::Tree};
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let mut renderer = runtime.block_on(<iced::Renderer as Headless>::new(iced::Font::DEFAULT, iced::Pixels(14.0), Some("tiny-skia"))).unwrap();
        let handle = iced::widget::image::Handle::from_rgba(40, 40, vec![255u8; 40 * 40 * 4]);
        let cover = iced::widget::image(handle).width(Length::Fixed(20.0)).height(Length::Fixed(40.0)).content_fit(iced::ContentFit::Cover);
        let mut card: Element<'_, ()> = cut_to_box(cover.into());
        let whole = iced::Rectangle::with_size(Size::new(80.0, 40.0));
        let mut tree = Tree::new(&card);
        let node = card.as_widget_mut().layout(&mut tree, &renderer, &layout::Limits::new(Size::ZERO, whole.size())).move_to(iced::Point::new(30.0, 0.0));
        iced::advanced::Renderer::reset(&mut renderer, whole);
        card.as_widget().draw(&tree, &mut renderer, &iced::Theme::Dark, &renderer::Style { text_color: Color::WHITE }, Layout::new(&node), mouse::Cursor::Unavailable, &whole);
        let pixels = renderer.screenshot(Size::new(80, 40), 1.0, Color::BLACK);
        let lit: Vec<usize> = (0..80).filter(|x| pixels[(20 * 80 + x) * 4] > 128).collect();
        assert_eq!(lit, (30..50).collect::<Vec<_>>());
    }

    /// What a part of the page says when the wheel is turned one notch down over its middle.
    fn said_to_the_wheel(mut part: Element<'_, Message>) -> Vec<Message> {
        use iced::advanced::{Layout, layout, mouse, renderer::Headless, widget::Tree, Shell};
        let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let renderer = runtime.block_on(<iced::Renderer as Headless>::new(iced::Font::DEFAULT, iced::Pixels(14.0), Some("tiny-skia"))).unwrap();
        let whole = iced::Rectangle::with_size(Size::new(80.0, 40.0));
        let mut tree = Tree::new(&part);
        let node = part.as_widget_mut().layout(&mut tree, &renderer, &layout::Limits::new(Size::ZERO, whole.size()));
        let mut said = Vec::new();
        let turned = iced::Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 } });
        let pointer = mouse::Cursor::Available(whole.center());
        part.as_widget_mut().update(&mut tree, &turned, Layout::new(&node), pointer, &renderer, &mut iced::advanced::clipboard::Null, &mut Shell::new(&mut said), &whole);
        said
    }

    #[test]
    fn the_wheel_over_the_strip_or_the_column_scrolls_the_page() {
        let part = || Space::new().width(Length::Fill).height(Length::Fill).into();
        for (what, said) in [("strip", said_to_the_wheel(owned(part()))), ("column", said_to_the_wheel(scrolls_page(part())))] {
            assert!(matches!(said[..], [Message::PageWheel(y)] if y == size::WHEEL_LINE), "{what}: {} messages", said.len());
        }
    }

    #[test]
    fn a_touchpad_moves_the_page_as_far_as_the_fingers() {
        assert_eq!(page_wheel(mouse::ScrollDelta::Pixels { x: 3.0, y: 12.5 }), -12.5);
    }

    #[test]
    fn the_shape_follows_width_and_height() {
        let columns = |cover: f32, gap: f32, about_below: bool| PageShape::Columns { cover, gap, about_below };
        assert_eq!(page_shape(998.0, 765.0, 230.0), columns(320.0, 32.0, false));
        assert_eq!(page_shape(678.0, 565.0, 230.0), columns(240.0, 24.0, true));
        assert_eq!(page_shape(639.0, 765.0, 230.0), PageShape::Card);
        assert_eq!(page_shape(998.0, 300.0, 230.0), PageShape::Card, "too low for the cover and its box");
        // Low, but not too low: the cover gives way.
        assert_eq!(page_shape(998.0, 440.0, 230.0), columns(284.0, 32.0, true));
        // Nothing to say about the artist: nothing waits below the songs.
        assert_eq!(page_shape(678.0, 565.0, 0.0), columns(240.0, 24.0, false));
    }

    #[test]
    fn the_shape_changes_once_across_a_limit() {
        let kind = |s: PageShape| matches!(s, PageShape::Card);
        let widths: Vec<bool> = (600..=760).map(|w| kind(page_shape(w as f32, 565.0, 230.0))).collect();
        assert_eq!(widths.windows(2).filter(|p| p[0] != p[1]).count(), 1);
        let heights: Vec<bool> = (200..=900).map(|h| kind(page_shape(998.0, h as f32, 230.0))).collect();
        assert_eq!(heights.windows(2).filter(|p| p[0] != p[1]).count(), 1);
        // The cover only grows with the room.
        let covers: Vec<f32> = (640..=1200).filter_map(|w| match page_shape(w as f32, 700.0, 0.0) { PageShape::Columns { cover, .. } => Some(cover), PageShape::Card => None }).collect();
        assert!(covers.windows(2).all(|p| p[0] <= p[1]) && covers.iter().all(|c| c % 4.0 == 0.0));
    }

    #[test]
    fn a_long_name_never_takes_plays_room() {
        let names = ["Hush Money", "The Collected Letters of a Lighthouse Keeper, Volume Three (Remastered and Expanded Edition)", "Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaft", "夜明け前の海辺で聴いた長い長い長い長い長い長い長い歌", ""];
        for cover in [240.0, 284.0, 320.0] {
            let room = words_beside_play(cover);
            assert_eq!(room + space::S + size::TARGET + 2.0 * space::XS, cover);
            for name in names {
                let (shown, lines) = box_name(name, room, ty::SUBTITLE);
                assert!((1..=2).contains(&lines), "{name}");
                assert!(drawn_width(&shown, ty::SUBTITLE, title_font()) <= room * lines as f32 + ty::SUBTITLE, "{name} in {room}: {shown}");
                assert!(lines == 2 || shown == name, "{name} was cut on one line");
            }
        }
        // Two lines and the line under them stay inside the box.
        const { assert!(2.0 * size::BOX_NAME_LINE + size::BOX_LINE_H <= ui::theme::namebox::HANG_H) };
    }

    fn glyphs(actions: &[HeadAction]) -> Vec<char> {
        actions.iter().map(|a| a.glyph).collect()
    }

    fn album(local: bool, radio: bool, server: bool) -> Vec<HeadAction> {
        let seed = radio.then(|| discover_view::RadioFrom { kind: vizamba_core::discover::Seed::Album, id: "al1".into(), name: "Hush Money".into(), seed: Vec::new() });
        album_actions(AlbumState { id: if local { "local:al1" } else { "al1" }, name: "Hush Money", radio: seed, server, kept: (false, "Keep offline".into()), pinned: false, avoided: false })
    }

    #[test]
    fn a_local_album_offers_no_server_action() {
        assert_eq!(glyphs(&album(false, true, true)), [ph::SHUFFLE, ph::RADIO, ph::DOWNLOAD_SIMPLE, ph::PUSH_PIN, ph::PROHIBIT]);
        assert_eq!(glyphs(&album(true, true, true)), [ph::SHUFFLE, ph::PUSH_PIN, ph::PROHIBIT]);
        // Offline: keeping offline is there, faded; the radio is not offered.
        let away = album(false, false, false);
        assert_eq!(glyphs(&away), [ph::SHUFFLE, ph::DOWNLOAD_SIMPLE, ph::PUSH_PIN, ph::PROHIBIT]);
        assert!(away[1].msg.is_none());
    }

    #[test]
    fn the_dots_hold_what_left() {
        let (shown, menu) = beside_play(album(false, true, true), 1);
        assert_eq!(glyphs(&shown), [ph::SHUFFLE]);
        assert_eq!(menu.iter().map(|m| m.icon).collect::<Vec<_>>(), [ph::RADIO, ph::DOWNLOAD_SIMPLE, ph::PUSH_PIN, ph::PROHIBIT]);
        // In a strip with little room shuffle goes in as well, first.
        let (shown, menu) = beside_play(album(false, true, true), 0);
        assert!(shown.is_empty());
        assert_eq!(menu[0].icon, ph::SHUFFLE);
        // What cannot be done now is not in the menu.
        assert!(beside_play(album(false, false, false), 1).1.iter().all(|m| m.icon != ph::DOWNLOAD_SIMPLE));
    }

    fn playlist() -> PlaylistState {
        PlaylistState { favourites: false, mix: false, renews: false, smart: false, mine: true, playable: true, pinned: false, pictured: false, repeats: 0 }
    }

    #[test]
    fn a_playlist_takes_its_first_songs_colour() {
        let (red, blue) = (Color::from_rgb(0.8, 0.1, 0.1), Color::from_rgb(0.1, 0.1, 0.8));
        let accents = HashMap::from([("a".to_string(), red), ("b".to_string(), blue)]);
        assert_eq!(first_colour(&["b".into(), "a".into()], &accents), Some(blue));
        assert_eq!(first_colour(&["c".into(), "a".into()], &accents), None, "the first cover's colour is not known yet: no other cover's stands in");
        assert_eq!(first_colour(&[], &accents), None);
    }

    #[test]
    fn a_mix_and_a_smart_playlist_keep_their_lines_and_buttons() {
        let mix = playlist_notes(&PlaylistState { mix: true, renews: true, repeats: 2, ..playlist() });
        assert_eq!(mix, [Note::Renews, Note::Replaced, Note::Keep]);
        // Nothing renews it while sharing is off, but a copy can still be kept.
        assert_eq!(playlist_notes(&PlaylistState { mix: true, ..playlist() }), [Note::Keep]);
        assert_eq!(playlist_notes(&PlaylistState { smart: true, repeats: 2, ..playlist() }), [Note::Updates, Note::EditRules]);
        assert_eq!(playlist_notes(&PlaylistState { smart: true, mine: false, ..playlist() }), [Note::Updates]);
        assert_eq!(playlist_notes(&PlaylistState { repeats: 2, ..playlist() }), [Note::Duplicates(2)]);
        assert!(playlist_notes(&playlist()).is_empty());
        // Vizamba fills a mix: no picture and no delete.
        assert_eq!(glyphs(&playlist_actions("p1", "Mine", &PlaylistState { mix: true, ..playlist() })), [ph::SHUFFLE, ph::PUSH_PIN]);
        assert_eq!(glyphs(&playlist_actions("p1", "Mine", &playlist())), [ph::SHUFFLE, ph::PUSH_PIN, ph::IMAGE, ph::TRASH]);
    }

    #[test]
    fn favourites_have_no_delete_or_picture() {
        let liked = PlaylistState { favourites: true, repeats: 3, ..playlist() };
        assert_eq!(glyphs(&playlist_actions(FAVOURITES_ID, "Favourites", &liked)), [ph::SHUFFLE]);
        assert!(playlist_notes(&liked).is_empty());
        // Empty: shuffle is there, faded.
        assert!(playlist_actions(FAVOURITES_ID, "Favourites", &PlaylistState { playable: false, ..liked })[0].msg.is_none());
    }
}
